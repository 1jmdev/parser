//! Borrowed views of nodes and attributes.

use std::{borrow::Cow, fmt, ops::Range};

use engine::{Atom, Span};

use crate::{document::Document, entities::Context, names, tags::attr};

/// What a node on the tape represents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum NodeKind {
    Element = 0,
    Text = 1,
    Comment = 2,
    Doctype = 3,
}

impl NodeKind {
    #[inline]
    pub(crate) const fn from_u8(kind: u8) -> Self {
        match kind & 0x7f {
            0 => Self::Element,
            1 => Self::Text,
            2 => Self::Comment,
            _ => Self::Doctype,
        }
    }
}

/// The namespace of an element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum Namespace {
    #[default]
    Html = 0,
    Svg = 1,
    MathMl = 2,
}

impl Namespace {
    #[inline]
    pub(crate) const fn from_u8(namespace: u8) -> Self {
        match namespace {
            0 => Self::Html,
            1 => Self::Svg,
            _ => Self::MathMl,
        }
    }
}

/// A node of a [`Document`].
///
/// ```ignore
/// let link = document.node(4);
/// assert_eq!(link.attribute_by_name("href").as_deref(), Some("/"));
/// ```
#[derive(Clone, Copy)]
pub struct Node<'d> {
    document: &'d Document,
    index: u32,
}

impl<'d> Node<'d> {
    pub(crate) fn new(document: &'d Document, index: u32) -> Self {
        Self { document, index }
    }

    pub fn index(self) -> u32 {
        self.index
    }

    pub fn document(self) -> &'d Document {
        self.document
    }

    pub fn kind(self) -> NodeKind {
        self.document.kind(self.index)
    }

    pub fn namespace(self) -> Namespace {
        self.document.namespace(self.index)
    }

    pub fn is_element(self) -> bool {
        self.document.is_element(self.index)
    }

    pub fn atom(self) -> Atom {
        self.document.atom(self.index)
    }

    pub fn name(self) -> &'d str {
        self.document.name(self.index)
    }

    pub fn parent(self) -> Option<Node<'d>> {
        self.document
            .parent(self.index)
            .map(|index| self.document.node(index))
    }

    pub fn first_child(self) -> Option<Node<'d>> {
        self.document
            .first_child(self.index)
            .map(|index| self.document.node(index))
    }

    pub fn next_sibling(self) -> Option<Node<'d>> {
        self.document
            .next_sibling(self.index)
            .map(|index| self.document.node(index))
    }

    pub fn children(self) -> Children<'d> {
        self.document.children(self.index)
    }

    pub fn text(self) -> Cow<'d, str> {
        self.document.text(self.index)
    }

    pub fn text_content(self) -> String {
        self.document.text_content(self.index)
    }

    pub fn attributes(self) -> Attributes<'d> {
        self.document.attributes(self.index)
    }

    pub fn attribute(self, name: Atom) -> Option<Cow<'d, str>> {
        self.document.attribute(self.index, name)
    }

    pub fn attribute_by_name(self, name: &str) -> Option<Cow<'d, str>> {
        self.document.attribute_by_name(self.index, name)
    }

    pub fn id(self) -> Option<Cow<'d, str>> {
        self.attribute(attr::ID)
    }

    pub fn has_class(self, class: &str) -> bool {
        self.document.has_class(self.index, class)
    }
}

impl fmt::Debug for Node<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind() {
            NodeKind::Element => write!(f, "<{}>#{}", self.name(), self.index),
            kind => write!(f, "{kind:?}({:?})#{}", self.text(), self.index),
        }
    }
}

/// Iterator over sibling node indices, jumping from each node to its subtree end.
#[derive(Clone, Debug)]
pub struct Children<'d> {
    document: &'d Document,
    next: u32,
    end: u32,
}

impl<'d> Children<'d> {
    pub(crate) fn new(document: &'d Document, next: u32, end: u32) -> Self {
        Self {
            document,
            next,
            end,
        }
    }
}

impl Iterator for Children<'_> {
    type Item = u32;

    #[inline]
    fn next(&mut self) -> Option<u32> {
        let node = self.next;
        if node >= self.end {
            return None;
        }
        self.next = self.document.end(node);
        Some(node)
    }
}

/// An attribute of an element.
#[derive(Clone, Copy)]
pub struct Attribute<'d> {
    document: &'d Document,
    atom: Atom,
    namespace: Namespace,
    value: Span,
}

impl<'d> Attribute<'d> {
    pub(crate) fn new(
        document: &'d Document,
        atom: Atom,
        namespace: Namespace,
        value: Span,
    ) -> Self {
        Self {
            document,
            atom,
            namespace,
            value,
        }
    }

    pub fn atom(self) -> Atom {
        self.atom
    }

    /// Returns the qualified name: lowercase, with the SVG and MathML case adjustments on
    /// foreign elements, such as `viewBox` or `xlink:href`.
    pub fn name(self) -> &'d str {
        let name = self.document.attribute_name(self.atom);
        names::attribute(self.namespace, name).unwrap_or(name)
    }

    /// Returns the value with character references decoded.
    pub fn value(self) -> Cow<'d, str> {
        self.document.decode(self.value, Context::Attribute)
    }

    /// Returns the value exactly as written in the source.
    pub fn raw_value(self) -> &'d str {
        self.document.source().text(self.value)
    }
}

impl fmt::Debug for Attribute<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}={:?}", self.name(), self.value())
    }
}

/// Iterator over an element's attributes.
#[derive(Clone, Debug)]
pub struct Attributes<'d> {
    document: &'d Document,
    range: Range<u32>,
    namespace: Namespace,
}

impl<'d> Attributes<'d> {
    pub(crate) fn new(document: &'d Document, range: Range<u32>, namespace: Namespace) -> Self {
        Self {
            document,
            range,
            namespace,
        }
    }
}

impl<'d> Iterator for Attributes<'d> {
    type Item = Attribute<'d>;

    fn next(&mut self) -> Option<Attribute<'d>> {
        self.range
            .next()
            .map(|index| self.document.attribute_at(index, self.namespace))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.range.size_hint()
    }
}

impl ExactSizeIterator for Attributes<'_> {}
