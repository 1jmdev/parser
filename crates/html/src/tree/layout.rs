//! Keeping the tape in pre-order while nodes are inserted out of order.
//!
//! Insertions into the current node append to the tape and need nothing else. Appending to
//! an open ancestor seals the elements above it, which then must stay unchanged. Every other
//! out-of-order insertion switches to sibling links, and `finish` lays the tape out again in
//! pre-order.

use engine::Column;

use crate::{
    document::{NO_PARENT, Tree},
    node::NodeKind,
    tags::attr,
    tree::builder::{Builder, OWNED, Place},
};

/// Parent placeholder of a node created but not yet inserted.
pub(crate) const DETACHED: u32 = u32::MAX - 1;
const NONE: u32 = u32::MAX;

/// Child and sibling links for every node, plus the document's own child list.
#[derive(Debug, Default)]
pub(crate) struct Links {
    first: Vec<u32>,
    last: Vec<u32>,
    next: Vec<u32>,
    previous: Vec<u32>,
    root_first: u32,
    root_last: u32,
}

impl Links {
    /// Links every attached node in tape order, which is already pre-order.
    fn build(tree: &Tree) -> Self {
        let len = tree.kinds.len() as usize;
        let mut links = Self {
            first: vec![NONE; len],
            last: vec![NONE; len],
            next: vec![NONE; len],
            previous: vec![NONE; len],
            root_first: NONE,
            root_last: NONE,
        };
        for node in 0..tree.kinds.len() {
            let parent = tree.parents[node];
            if parent != DETACHED {
                links.append(parent, node);
            }
        }
        links
    }

    /// Makes room for a newly created node.
    pub(crate) fn grow(&mut self) {
        self.first.push(NONE);
        self.last.push(NONE);
        self.next.push(NONE);
        self.previous.push(NONE);
    }

    fn last_child(&self, parent: u32) -> u32 {
        match parent {
            NO_PARENT => self.root_last,
            _ => self.last[parent as usize],
        }
    }

    fn set_ends(&mut self, parent: u32, first: u32, last: u32) {
        match parent {
            NO_PARENT => (self.root_first, self.root_last) = (first, last),
            _ => (self.first[parent as usize], self.last[parent as usize]) = (first, last),
        }
    }

    fn first_child(&self, parent: u32) -> u32 {
        match parent {
            NO_PARENT => self.root_first,
            _ => self.first[parent as usize],
        }
    }

    fn append(&mut self, parent: u32, node: u32) {
        let last = self.last_child(parent);
        self.previous[node as usize] = last;
        self.next[node as usize] = NONE;
        if last == NONE {
            self.set_ends(parent, node, node);
        } else {
            self.next[last as usize] = node;
            let first = self.first_child(parent);
            self.set_ends(parent, first, node);
        }
    }

    fn insert_before(&mut self, parent: u32, node: u32, before: u32) {
        let previous = self.previous[before as usize];
        self.previous[node as usize] = previous;
        self.next[node as usize] = before;
        self.previous[before as usize] = node;
        if previous == NONE {
            let last = self.last_child(parent);
            self.set_ends(parent, node, last);
        } else {
            self.next[previous as usize] = node;
        }
    }

    fn remove(&mut self, parent: u32, node: u32) {
        let (previous, next) = (self.previous[node as usize], self.next[node as usize]);
        let (mut first, mut last) = (self.first_child(parent), self.last_child(parent));
        if previous == NONE {
            first = next;
        } else {
            self.next[previous as usize] = next;
        }
        if next == NONE {
            last = previous;
        } else {
            self.previous[next as usize] = previous;
        }
        self.set_ends(parent, first, last);
    }
}

impl Builder<'_> {
    /// Inserts a created node at `place`.
    pub(crate) fn attach(&mut self, node: u32, place: Place) {
        let parent = place.parent;
        if self.links.is_none() && place.before.is_none() && !self.sealed.contains(&parent) {
            let depth = match parent {
                NO_PARENT => Some(0),
                _ if self.stack.last() == Some(&parent) => Some(self.stack.len()),
                _ => self
                    .stack
                    .iter()
                    .rposition(|&open| open == parent)
                    .map(|depth| depth + 1),
            };
            if let Some(depth) = depth {
                for index in depth..self.stack.len() {
                    let open = self.stack[index];
                    if !self.sealed.contains(&open) {
                        self.tree.ends[open] = node;
                        self.sealed.push(open);
                    }
                }
                self.tree.parents[node] = parent;
                return;
            }
        }
        self.link(node, place);
    }

    fn link(&mut self, node: u32, place: Place) {
        let links = self.links();
        match place.before {
            Some(before) => links.insert_before(place.parent, node, before),
            None => links.append(place.parent, node),
        }
        self.tree.parents[node] = place.parent;
    }

    /// Returns the node that would precede a node inserted at `place`.
    pub(crate) fn previous_sibling(&mut self, place: Place) -> Option<u32> {
        if place.before.is_some() || self.links.is_some() {
            let links = self.links();
            let previous = match place.before {
                Some(before) => links.previous[before as usize],
                None => links.last_child(place.parent),
            };
            return Some(previous).filter(|&previous| previous != NONE);
        }
        let mut node = self.tree.kinds.len().checked_sub(1)?;
        while node != place.parent {
            match self.tree.parents[node] {
                parent if parent == place.parent => return Some(node),
                NO_PARENT | DETACHED => return None,
                parent => node = parent,
            }
        }
        None
    }

    /// Replaces the children of `selectedcontent` with a copy of the option's, when the
    /// option is the first one or carries `selected`.
    pub(crate) fn mirror_option(&mut self, option: u32, target: u32) {
        let selected = self
            .attribute(self.node_attributes(option), attr::SELECTED)
            .is_some();
        if self.option_mirrored && !selected {
            return;
        }
        self.option_mirrored = true;
        while let Some(child) =
            Some(self.links().first[target as usize]).filter(|&child| child != NONE)
        {
            self.detach(child);
        }
        self.copy_children(option, target);
    }

    fn copy_children(&mut self, from: u32, to: u32) {
        let mut child = self.links().first[from as usize];
        while child != NONE {
            let copy = match self.tree.kinds[child] & !OWNED == NodeKind::Element as u8 {
                true => self.clone_element(child),
                false => self.create_leaf(self.tree.kinds[child], self.tree.spans[child]),
            };
            self.link(
                copy,
                Place {
                    parent: to,
                    before: None,
                },
            );
            if self.tree.kinds[child] == NodeKind::Element as u8 {
                self.copy_children(child, copy);
            }
            child = self.links().next[child as usize];
        }
    }

    /// Removes a node from its parent, keeping its subtree.
    pub(crate) fn detach(&mut self, node: u32) {
        let parent = self.tree.parents[node];
        if parent == DETACHED {
            return;
        }
        self.links().remove(parent, node);
        self.tree.parents[node] = DETACHED;
    }

    /// Moves every child of `from` to the end of `to`.
    pub(crate) fn move_children(&mut self, from: u32, to: u32) {
        let links = self.links();
        let mut child = links.first[from as usize];
        let mut moved = Vec::new();
        while child != NONE {
            moved.push(child);
            child = links.next[child as usize];
        }
        for child in moved {
            self.detach(child);
            self.link(
                child,
                Place {
                    parent: to,
                    before: None,
                },
            );
        }
    }

    pub(crate) fn ensure_linked(&mut self) {
        self.links();
    }

    fn links(&mut self) -> &mut Links {
        if self.links.is_none() {
            self.links = Some(Links::build(self.tree));
        }
        self.links.as_mut().expect("links were just built")
    }

    /// Closes every open element and restores pre-order where insertions broke it.
    pub(crate) fn finish(&mut self) {
        while self.pop().is_some() {}
        if let Some(links) = self.links.take() {
            relayout(self.tree, &links);
        }
        if self.context.is_some() {
            strip_root(self.tree);
        }
    }
}

/// Rewrites every node column in the pre-order given by `links`.
fn relayout(tree: &mut Tree, links: &Links) {
    let len = tree.kinds.len() as usize;
    let mut order = Vec::with_capacity(len);
    let mut index = vec![NONE; len];
    let mut ends = vec![0; len];
    let mut node = links.root_first;
    while node != NONE {
        index[node as usize] = order.len() as u32;
        order.push(node);
        if links.first[node as usize] != NONE {
            node = links.first[node as usize];
            continue;
        }
        loop {
            ends[node as usize] = order.len() as u32;
            if links.next[node as usize] != NONE {
                node = links.next[node as usize];
                break;
            }
            match tree.parents[node] {
                NO_PARENT | DETACHED => {
                    node = NONE;
                    break;
                }
                parent => node = parent,
            }
        }
    }
    let parents = order
        .iter()
        .map(|&node| match tree.parents[node] {
            NO_PARENT => NO_PARENT,
            parent => index[parent as usize],
        })
        .collect();
    let ends = order.iter().map(|&node| ends[node as usize]).collect();
    rewrite(tree, &order, parents, ends);
}

/// Drops the root `html` element that fragment parsing wraps the result in.
fn strip_root(tree: &mut Tree) {
    let order: Vec<u32> = (1..tree.kinds.len()).collect();
    let parents = order
        .iter()
        .map(|&node| match tree.parents[node] {
            0 | NO_PARENT => NO_PARENT,
            parent => parent - 1,
        })
        .collect();
    let ends = order.iter().map(|&node| tree.ends[node] - 1).collect();
    rewrite(tree, &order, parents, ends);
}

fn rewrite(tree: &mut Tree, order: &[u32], parents: Vec<u32>, ends: Vec<u32>) {
    permute(&mut tree.kinds, order);
    permute(&mut tree.atoms, order);
    permute(&mut tree.namespaces, order);
    permute(&mut tree.spans, order);
    permute(&mut tree.attribute_starts, order);
    permute(&mut tree.attribute_ends, order);
    permute(&mut tree.blooms, order);
    replace(&mut tree.parents, parents);
    replace(&mut tree.ends, ends);
}

fn permute<T: Copy>(column: &mut Column<T>, order: &[u32]) {
    let old = column.as_slice().to_vec();
    column.clear();
    for &node in order {
        column.push(old[node as usize]);
    }
}

fn replace<T: Copy>(column: &mut Column<T>, values: Vec<T>) {
    column.clear();
    for value in values {
        column.push(value);
    }
}
