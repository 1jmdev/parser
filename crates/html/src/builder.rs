//! Tree builder driven by the rule table: implied closes, void elements and misnesting are
//! all handled by the scans in `open` and `close`.

use engine::{Atom, Span, Workspace};

use crate::{
    document::{NO_PARENT, Tree},
    node::NodeKind,
    rules::{self, CLOSE_GROUP, FOREIGN, FOREIGN_ROOT, KEEP_OPEN, Rule, UNIQUE, VOID},
    tags::tag,
};

/// A start tag as lexed, ready to be opened.
pub(crate) struct StartTag {
    pub(crate) atom: Atom,
    pub(crate) name: Span,
    pub(crate) attribute_start: u32,
    pub(crate) bloom: u32,
    pub(crate) self_closing: bool,
}

/// What a start tag produced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Opened {
    Ignored,
    Leaf,
    Container,
}

pub(crate) struct Builder<'a> {
    pub(crate) tree: &'a mut Tree,
    stack: &'a mut Vec<u32>,
    open_counts: &'a mut Vec<u32>,
    group_counts: [u32; 32],
    open_groups: u32,
}

impl<'a> Builder<'a> {
    pub(crate) fn new(tree: &'a mut Tree, workspace: &'a mut Workspace, len: u32) -> Self {
        workspace.stack.clear();
        workspace.counts.clear();
        workspace.counts.resize(Atom::FIRST_DYNAMIC as usize, 0);
        let estimate = len as usize / 24;
        tree.kinds.reserve(estimate);
        tree.atoms.reserve(estimate);
        tree.parents.reserve(estimate);
        tree.ends.reserve(estimate);
        tree.spans.reserve(estimate);
        tree.attribute_starts.reserve(estimate);
        tree.blooms.reserve(estimate);
        Self {
            tree,
            stack: &mut workspace.stack,
            open_counts: &mut workspace.counts,
            group_counts: [0; 32],
            open_groups: 0,
        }
    }

    /// Reports whether an `svg` or `math` element is open, where `/>` closes elements.
    #[inline]
    pub(crate) fn in_foreign(&self) -> bool {
        self.open_groups & FOREIGN_ROOT != 0
    }

    #[inline]
    pub(crate) fn is_open(&mut self, atom: Atom) -> bool {
        *self.count(atom) > 0
    }

    pub(crate) fn leaf(&mut self, kind: NodeKind, span: Span) {
        let node = self.push(kind, Atom::NONE, span, 0);
        self.tree.ends[node] = node + 1;
    }

    /// Opens an element, closing whatever its rule implies first.
    pub(crate) fn open(&mut self, start: &StartTag, rule: Rule) -> Opened {
        if rule.has(UNIQUE) && self.is_open(start.atom) {
            self.discard_attributes(start.attribute_start);
            return Opened::Ignored;
        }
        self.close_implied(rule);
        let node = self.push(NodeKind::Element, start.atom, start.name, start.bloom);
        self.tree.attribute_starts[node] = start.attribute_start;
        let foreign = rule.has(FOREIGN) || self.in_foreign();
        if rule.has(VOID) || (start.self_closing && foreign) {
            self.tree.ends[node] = node + 1;
            return Opened::Leaf;
        }
        self.stack.push(node);
        *self.count(start.atom) += 1;
        self.enter_group(rule.group());
        Opened::Container
    }

    /// Closes the nearest open element matching an end tag, unless a boundary hides it.
    pub(crate) fn close(&mut self, atom: Atom, name: Span) {
        let rule = rules::of(atom);
        if rule.has(KEEP_OPEN) {
            return;
        }
        if atom == tag::BR {
            self.open(&self.start_without_attributes(atom, name), rule);
            return;
        }
        let by_group = rule.has(CLOSE_GROUP);
        let candidate = if by_group {
            self.open_groups & rule.group() != 0
        } else {
            self.is_open(atom)
        };
        let found = candidate
            .then(|| self.find_open(atom, rule, by_group))
            .flatten();
        match found {
            Some(depth) => self.pop_to(depth),
            None if atom == tag::P => {
                self.open(&self.start_without_attributes(atom, name), rule);
                self.pop_to(self.stack.len() - 1);
            }
            None => {}
        }
    }

    /// Closes every open element at the end of input.
    pub(crate) fn finish(&mut self) {
        self.pop_to(0);
    }

    /// Drops attributes lexed for a tag that produced no element.
    pub(crate) fn discard_attributes(&mut self, start: u32) {
        self.tree.attribute_atoms.truncate(start);
        self.tree.attribute_names.truncate(start);
        self.tree.attribute_values.truncate(start);
    }

    fn start_without_attributes(&self, atom: Atom, name: Span) -> StartTag {
        StartTag {
            atom,
            name,
            attribute_start: self.tree.attribute_atoms.len(),
            bloom: 0,
            self_closing: false,
        }
    }

    /// Pops through the nearest element whose group `rule` closes, repeatedly, stopping at
    /// the first boundary. The open-group mask skips the scan when nothing closable is open.
    fn close_implied(&mut self, rule: Rule) {
        let closes = rule.closes();
        let boundary = rule.open_boundary();
        while closes & self.open_groups != 0 {
            let mut found = None;
            for (depth, &node) in self.stack.iter().enumerate().rev() {
                let group = self.group_of(node);
                if group & closes != 0 {
                    found = Some(depth);
                    break;
                }
                if group & boundary != 0 {
                    break;
                }
            }
            let Some(depth) = found else {
                return;
            };
            self.pop_to(depth);
        }
    }

    fn find_open(&self, atom: Atom, rule: Rule, by_group: bool) -> Option<usize> {
        let boundary = rule.close_boundary();
        for (depth, &node) in self.stack.iter().enumerate().rev() {
            let group = self.group_of(node);
            let matches = if by_group {
                group == rule.group()
            } else {
                self.tree.atoms[node] == atom.0
            };
            if matches {
                return Some(depth);
            }
            if group & boundary != 0 {
                return None;
            }
        }
        None
    }

    /// Pops the stack down to `depth` elements, writing each popped element's subtree end.
    fn pop_to(&mut self, depth: usize) {
        let end = self.tree.kinds.len();
        while self.stack.len() > depth {
            let Some(node) = self.stack.pop() else {
                return;
            };
            self.tree.ends[node] = end;
            let atom = Atom(self.tree.atoms[node]);
            *self.count(atom) -= 1;
            let group = rules::of(atom).group();
            let index = group.trailing_zeros() as usize;
            self.group_counts[index] -= 1;
            if self.group_counts[index] == 0 {
                self.open_groups &= !group;
            }
        }
    }

    fn enter_group(&mut self, group: u32) {
        self.group_counts[group.trailing_zeros() as usize] += 1;
        self.open_groups |= group;
    }

    #[inline]
    fn group_of(&self, node: u32) -> u32 {
        rules::of(Atom(self.tree.atoms[node])).group()
    }

    fn push(&mut self, kind: NodeKind, atom: Atom, span: Span, bloom: u32) -> u32 {
        let tree = &mut *self.tree;
        let node = tree.kinds.push(kind as u8);
        tree.atoms.push(atom.0);
        tree.parents
            .push(self.stack.last().copied().unwrap_or(NO_PARENT));
        tree.ends.push(node + 1);
        tree.spans.push(span);
        tree.attribute_starts.push(tree.attribute_atoms.len());
        tree.blooms.push(bloom);
        node
    }

    #[inline]
    fn count(&mut self, atom: Atom) -> &mut u32 {
        let index = atom.0 as usize;
        if index >= self.open_counts.len() {
            self.open_counts.resize(index + 1, 0);
        }
        &mut self.open_counts[index]
    }
}
