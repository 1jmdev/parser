//! The list of active formatting elements and the adoption agency algorithm.

use engine::Atom;

use crate::{
    entities::{self, Context},
    node::Namespace,
    tree::builder::{Builder, Place, Scope},
};

impl Builder<'_> {
    /// Pushes an element onto the list, dropping the earliest of three identical entries
    /// after the last marker.
    pub(crate) fn push_formatting(&mut self, node: u32) {
        let mut same = Vec::new();
        for (index, entry) in self.formatting.iter().enumerate().rev() {
            match entry {
                None => break,
                Some(other) if self.same_token(*other, node) => same.push(index),
                Some(_) => {}
            }
        }
        if same.len() >= 3 {
            self.formatting_stale = true;
            self.formatting.remove(same[same.len() - 1]);
        }
        self.formatting.push(Some(node));
    }

    pub(crate) fn push_marker(&mut self) {
        self.formatting.push(None);
    }

    pub(crate) fn clear_to_marker(&mut self) {
        self.formatting_stale = true;
        while let Some(entry) = self.formatting.pop() {
            if entry.is_none() {
                return;
            }
        }
    }

    /// Returns the list index of the last element `atom` after the last marker.
    pub(crate) fn formatting_after_marker(&self, atom: Atom) -> Option<usize> {
        for (index, entry) in self.formatting.iter().enumerate().rev() {
            match entry {
                None => return None,
                Some(node) if self.is(*node, atom) => return Some(index),
                Some(_) => {}
            }
        }
        None
    }

    pub(crate) fn remove_formatting(&mut self, node: u32) {
        if let Some(index) = self
            .formatting
            .iter()
            .position(|&entry| entry == Some(node))
        {
            self.formatting_stale = true;
            self.formatting.remove(index);
        }
    }

    /// Reopens formatting elements closed by misnested markup.
    #[inline]
    pub(crate) fn reconstruct(&mut self) {
        if std::mem::take(&mut self.formatting_stale) {
            self.reopen_formatting();
        }
    }

    fn reopen_formatting(&mut self) {
        let Some(&Some(last)) = self.formatting.last() else {
            return;
        };
        if self.stack.contains(&last) {
            return;
        }
        let mut index = self.formatting.len() - 1;
        while index > 0 {
            match self.formatting[index - 1] {
                Some(node) if !self.stack.contains(&node) => index -= 1,
                _ => break,
            }
        }
        for entry in index..self.formatting.len() {
            let Some(node) = self.formatting[entry] else {
                continue;
            };
            let clone = self.clone_element(node);
            let place = self.appropriate_place(None);
            self.attach(clone, place);
            self.push_open(clone);
            self.formatting[entry] = Some(clone);
        }
    }

    /// Runs the adoption agency algorithm for an end tag; returns false when the tag must
    /// be handled as any other end tag.
    pub(crate) fn adoption(&mut self, subject: Atom) -> bool {
        if let Some(current) = self.current()
            && self.is(current, subject)
            && !self.formatting.contains(&Some(current))
        {
            self.pop();
            return true;
        }
        for _ in 0..8 {
            let Some(mut bookmark) = self.formatting_after_marker(subject) else {
                return false;
            };
            let Some(element) = self.formatting[bookmark] else {
                return false;
            };
            let Some(element_depth) = self.stack.iter().position(|&node| node == element) else {
                self.formatting_stale = true;
                self.formatting.remove(bookmark);
                return true;
            };
            if !self.in_scope_where(Scope::Default, |_, node| node == element) {
                return true;
            }
            let furthest = (element_depth + 1..self.stack.len())
                .find(|&depth| self.is_special(self.stack[depth]));
            let Some(furthest_depth) = furthest else {
                self.pop_until_node(element);
                self.remove_formatting(element);
                return true;
            };
            let ancestor = self.stack[element_depth - 1];
            let furthest = self.stack[furthest_depth];
            let mut last = furthest;
            let mut depth = furthest_depth;
            let mut inner = 0;
            loop {
                inner += 1;
                depth -= 1;
                let node = self.stack[depth];
                if node == element {
                    break;
                }
                let mut entry = self
                    .formatting
                    .iter()
                    .position(|&entry| entry == Some(node));
                if inner > 3
                    && let Some(index) = entry
                {
                    self.formatting_stale = true;
                    self.formatting.remove(index);
                    if index < bookmark {
                        bookmark -= 1;
                    }
                    entry = None;
                }
                let Some(index) = entry else {
                    self.remove_from_stack(depth);
                    continue;
                };
                let clone = self.clone_element(node);
                self.formatting[index] = Some(clone);
                self.stack[depth] = clone;
                if last == furthest {
                    bookmark = index + 1;
                }
                self.detach(last);
                self.attach(
                    last,
                    Place {
                        parent: clone,
                        before: None,
                    },
                );
                last = clone;
            }
            self.detach(last);
            let place = self.appropriate_place(Some(ancestor));
            self.attach(last, place);
            let clone = self.clone_element(element);
            self.move_children(furthest, clone);
            self.attach(
                clone,
                Place {
                    parent: furthest,
                    before: None,
                },
            );
            let index = self
                .formatting
                .iter()
                .position(|&entry| entry == Some(element))
                .expect("the formatting element is still listed");
            self.formatting_stale = true;
            self.formatting.remove(index);
            if index < bookmark {
                bookmark -= 1;
            }
            self.formatting
                .insert(bookmark.min(self.formatting.len()), Some(clone));
            let element_depth = self
                .stack
                .iter()
                .position(|&node| node == element)
                .expect("the formatting element is still open");
            self.stack.remove(element_depth);
            self.count_open(element, -1);
            let furthest_depth = self
                .stack
                .iter()
                .position(|&node| node == furthest)
                .expect("the furthest block is still open");
            self.stack.insert(furthest_depth + 1, clone);
            self.count_open(clone, 1);
        }
        true
    }

    /// Removes an element from the stack; elements below the top switch to sibling links,
    /// because their subtree end is no longer known when they are popped.
    pub(crate) fn remove_from_stack(&mut self, depth: usize) {
        if depth + 1 == self.stack.len() {
            self.pop();
            return;
        }
        self.ensure_linked();
        let node = self.stack.remove(depth);
        self.count_open(node, -1);
    }

    /// Creates a new element for the token that created `node`.
    pub(crate) fn clone_element(&mut self, node: u32) -> u32 {
        let attributes = self.node_attributes(node);
        let (atom, namespace) = (self.atom(node), self.namespace(node));
        let (name, bloom) = (self.tree.spans[node], self.tree.blooms[node]);
        self.create_element(atom, namespace, name, attributes, bloom)
    }

    /// Reports whether two elements have the same tag, namespace and attributes.
    fn same_token(&self, left: u32, right: u32) -> bool {
        if self.tree.atoms[left] != self.tree.atoms[right]
            || self.namespace(left) != self.namespace(right)
            || self.namespace(left) != Namespace::Html
        {
            return false;
        }
        let (left, right) = (self.node_attributes(left), self.node_attributes(right));
        left.len() == right.len()
            && left.clone().all(|index| {
                let atom = Atom(self.tree.attribute_atoms[index]);
                self.attribute(right.clone(), atom)
                    .is_some_and(|value| value == self.value(index))
            })
    }

    fn value(&self, index: u32) -> String {
        let span = self.tree.attribute_values[index];
        entities::decode(self.source.text(span), Context::Attribute).into_owned()
    }
}
