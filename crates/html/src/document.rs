//! The parsed document: a pre-order node tape in struct-of-arrays columns.

use std::{borrow::Cow, ops::Range};

use engine::{Atom, Column, Interner, Key, Source, Span, Workspace};

use crate::{
    doctype::{Doctype, QuirksMode},
    entities::{self, Context},
    error::Result,
    lexer,
    names::{self, Names},
    node::{Attribute, Attributes, Children, Namespace, Node, NodeKind},
    tags::{ATTRS, TAGS, attr},
    tree::{FragmentContext, OWNED},
};

/// Marks a node without a parent.
pub(crate) const NO_PARENT: u32 = u32::MAX;

/// Node and attribute columns written by the builder.
#[derive(Debug, Clone, Default)]
pub(crate) struct Tree {
    pub(crate) kinds: Column<u8>,
    pub(crate) atoms: Column<u16>,
    pub(crate) namespaces: Column<u8>,
    pub(crate) parents: Column<u32>,
    pub(crate) ends: Column<u32>,
    pub(crate) spans: Column<Span>,
    pub(crate) attribute_starts: Column<u32>,
    pub(crate) attribute_ends: Column<u32>,
    pub(crate) blooms: Column<u32>,
    pub(crate) attribute_atoms: Column<u16>,
    pub(crate) attribute_names: Column<Span>,
    pub(crate) attribute_values: Column<Span>,
    pub(crate) tag_interner: Interner,
    pub(crate) attribute_interner: Interner,
    pub(crate) tag_names: Names,
    pub(crate) attribute_names_lower: Names,
    /// Text the builder had to decode or join, referenced by spans of `OWNED` nodes.
    pub(crate) owned: String,
    pub(crate) doctype: Option<Doctype>,
    pub(crate) quirks: QuirksMode,
}

impl Tree {
    fn clear(&mut self) {
        self.kinds.clear();
        self.atoms.clear();
        self.namespaces.clear();
        self.parents.clear();
        self.ends.clear();
        self.spans.clear();
        self.attribute_starts.clear();
        self.attribute_ends.clear();
        self.blooms.clear();
        self.attribute_atoms.clear();
        self.attribute_names.clear();
        self.attribute_values.clear();
        self.tag_interner.clear();
        self.attribute_interner.clear();
        self.tag_names.clear();
        self.attribute_names_lower.clear();
        self.owned.clear();
        self.doctype = None;
        self.quirks = QuirksMode::NoQuirks;
    }
}

/// How a document is parsed.
#[derive(Debug, Clone, Copy)]
pub struct Options<'a> {
    /// Whether scripting is enabled, which makes `noscript` content raw text, as in browsers.
    pub scripting: bool,
    /// Parses a fragment as the content of an element with this namespace and tag name.
    pub context: Option<(Namespace, &'a str)>,
}

impl Default for Options<'_> {
    fn default() -> Self {
        Self {
            scripting: true,
            context: None,
        }
    }
}

/// A parsed HTML document.
///
/// Parsing follows the WHATWG tree construction algorithm, so every document has `html`,
/// `head` and `body` elements. The children of a `template` element are its template
/// contents.
///
/// Node `i` owns the subtree `[i, end(i))`; its first child is `i + 1` when that lies inside
/// the subtree, and its next sibling is `end(i)`. Text is never copied: spans point into the
/// source and are decoded on read.
///
/// ```ignore
/// let document = Document::parse("<ul><li>a<li>b</ul><p>x")?;
/// assert_eq!(document.end(0), 10);
/// assert_eq!(document.text(5), "a");
/// ```
#[derive(Debug, Clone, Default)]
pub struct Document {
    source: Source,
    tree: Tree,
}

impl Document {
    /// Parses `text` into a new document.
    ///
    /// # Errors
    ///
    /// Fails only when the input exceeds [`engine::MAX_LEN`].
    pub fn parse(text: &str) -> Result<Self> {
        let mut document = Self::default();
        Workspace::with_shared(|workspace| document.parse_with(workspace, text))?;
        Ok(document)
    }

    /// Parses `text` into this document, reusing its columns and the workspace buffers.
    ///
    /// # Errors
    ///
    /// Fails only when the input exceeds [`engine::MAX_LEN`].
    pub fn parse_with(&mut self, workspace: &mut Workspace, text: &str) -> Result<()> {
        self.parse_with_options(workspace, text, Options::default())
    }

    /// Parses `text` as the content of a context element, as `innerHTML` does.
    ///
    /// ```ignore
    /// let fragment = Document::parse_fragment("<td>a", Namespace::Html, "tr")?;
    /// assert_eq!(fragment.name(0), "td");
    /// ```
    ///
    /// # Errors
    ///
    /// Fails only when the input exceeds [`engine::MAX_LEN`].
    pub fn parse_fragment(text: &str, namespace: Namespace, context: &str) -> Result<Self> {
        let mut document = Self::default();
        let options = Options {
            context: Some((namespace, context)),
            ..Options::default()
        };
        Workspace::with_shared(|workspace| document.parse_with_options(workspace, text, options))?;
        Ok(document)
    }

    /// Parses `text` into this document with explicit options.
    ///
    /// # Errors
    ///
    /// Fails only when the input exceeds [`engine::MAX_LEN`].
    pub fn parse_with_options(
        &mut self,
        workspace: &mut Workspace,
        text: &str,
        options: Options<'_>,
    ) -> Result<()> {
        self.source.refill(text)?;
        self.tree.clear();
        let context = options.context.map(|(namespace, name)| FragmentContext {
            namespace,
            atom: TAGS
                .lookup(&Key::from_bytes(name.as_bytes(), true), name.as_bytes())
                .unwrap_or(Atom::NONE),
        });
        lexer::run(
            &self.source,
            &mut self.tree,
            workspace,
            options.scripting,
            context,
        );
        Ok(())
    }

    /// Returns the DOCTYPE the document started with.
    pub fn doctype(&self) -> Option<&Doctype> {
        self.tree.doctype.as_ref()
    }

    /// Returns the compatibility mode the DOCTYPE selected.
    pub fn quirks_mode(&self) -> QuirksMode {
        self.tree.quirks
    }

    pub fn source(&self) -> &Source {
        &self.source
    }

    /// Number of nodes.
    #[inline]
    pub fn len(&self) -> u32 {
        self.tree.kinds.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.tree.kinds.is_empty()
    }

    /// Returns a handle to a node.
    #[inline]
    pub fn node(&self, node: u32) -> Node<'_> {
        Node::new(self, node)
    }

    #[inline]
    pub fn kind(&self, node: u32) -> NodeKind {
        NodeKind::from_u8(self.tree.kinds[node])
    }

    #[inline]
    pub fn namespace(&self, node: u32) -> Namespace {
        Namespace::from_u8(self.tree.namespaces[node])
    }

    #[inline]
    pub fn is_element(&self, node: u32) -> bool {
        self.tree.kinds[node] == NodeKind::Element as u8
    }

    /// Returns the tag atom of an element, or [`Atom::NONE`] for other nodes.
    #[inline]
    pub fn atom(&self, node: u32) -> Atom {
        Atom(self.tree.atoms[node])
    }

    #[inline]
    pub fn parent(&self, node: u32) -> Option<u32> {
        Some(self.tree.parents[node]).filter(|&parent| parent != NO_PARENT)
    }

    /// Returns the index one past the node's subtree, which is also its next sibling.
    #[inline]
    pub fn end(&self, node: u32) -> u32 {
        self.tree.ends[node]
    }

    /// Returns the node's subtree, including the node itself.
    #[inline]
    pub fn subtree(&self, node: u32) -> Range<u32> {
        node..self.tree.ends[node]
    }

    /// Returns the source span: the tag name of an element, the content of other nodes.
    #[inline]
    pub fn span(&self, node: u32) -> Span {
        self.tree.spans[node]
    }

    #[inline]
    pub fn first_child(&self, node: u32) -> Option<u32> {
        Some(node + 1).filter(|&child| child < self.tree.ends[node])
    }

    /// Returns the next sibling, which is `end(node)` when it shares the parent.
    #[inline]
    pub fn next_sibling(&self, node: u32) -> Option<u32> {
        let next = self.tree.ends[node];
        (next < self.len() && self.tree.parents[next] == self.tree.parents[node]).then_some(next)
    }

    /// Iterates the children of a node.
    pub fn children(&self, node: u32) -> Children<'_> {
        Children::new(self, node + 1, self.tree.ends[node])
    }

    /// Iterates the top-level nodes.
    pub fn roots(&self) -> Children<'_> {
        Children::new(self, 0, self.len())
    }

    /// Returns the tag name: lowercase, with the SVG case adjustments such as `clipPath`.
    pub fn name(&self, node: u32) -> &str {
        let atom = self.atom(node);
        let name = TAGS
            .name(atom)
            .or_else(|| {
                let index = atom.0.checked_sub(Atom::FIRST_DYNAMIC)? as usize;
                (index < self.tree.tag_names.len()).then(|| self.tree.tag_names.get(index))
            })
            .unwrap_or_else(|| self.source.text(self.tree.spans[node]));
        names::element(self.namespace(node), name).unwrap_or(name)
    }

    /// Reports whether the node's text was decoded or joined by the parser rather than
    /// borrowed from the source.
    pub(crate) fn is_owned(&self, node: u32) -> bool {
        self.tree.kinds[node] & OWNED != 0
    }

    /// Returns the decoded content of a text, comment or doctype node.
    pub fn text(&self, node: u32) -> Cow<'_, str> {
        let span = self.tree.spans[node];
        if self.is_owned(node) {
            return Cow::Borrowed(&self.tree.owned[span.range()]);
        }
        self.decode(span, Context::Text)
    }

    /// Concatenates the decoded text of every text node in the subtree.
    pub fn text_content(&self, node: u32) -> String {
        self.subtree(node)
            .filter(|&index| self.kind(index) == NodeKind::Text)
            .map(|index| self.text(index))
            .collect()
    }

    /// Iterates an element's attributes in source order.
    pub fn attributes(&self, node: u32) -> Attributes<'_> {
        Attributes::new(self, self.attribute_range(node), self.namespace(node))
    }

    /// Returns the decoded value of an attribute by atom.
    pub fn attribute(&self, node: u32, name: Atom) -> Option<Cow<'_, str>> {
        self.attribute_value(node, name)
            .map(|span| self.decode(span, Context::Attribute))
    }

    /// Returns the decoded value of an attribute by name, ignoring ASCII case.
    pub fn attribute_by_name(&self, node: u32, name: &str) -> Option<Cow<'_, str>> {
        self.attribute(node, self.attribute_atom(name)?)
    }

    /// Returns the source span of an attribute value by atom.
    pub fn attribute_value(&self, node: u32, name: Atom) -> Option<Span> {
        let range = self.attribute_range(node);
        self.tree.attribute_atoms.as_slice()[range.start as usize..range.end as usize]
            .iter()
            .position(|&atom| atom == name.0)
            .map(|index| self.tree.attribute_values[range.start + index as u32])
    }

    /// Returns the 32-bit bloom filter of the element's class names and id.
    #[inline]
    pub fn class_bloom(&self, node: u32) -> u32 {
        self.tree.blooms[node]
    }

    /// Reports whether the element's `class` attribute contains `class`.
    pub fn has_class(&self, node: u32, class: &str) -> bool {
        let bits = Key::from_bytes(class.as_bytes(), false).class_bloom();
        self.tree.blooms[node] & bits == bits
            && self
                .attribute(node, attr::CLASS)
                .is_some_and(|value| value.split_ascii_whitespace().any(|name| name == class))
    }

    /// Resolves a tag name to the atom used in this document.
    pub fn tag_atom(&self, name: &str) -> Option<Atom> {
        let key = Key::from_bytes(name.as_bytes(), true);
        TAGS.lookup(&key, name.as_bytes()).or_else(|| {
            self.tree
                .tag_interner
                .find(&self.source, key, name.as_bytes(), true)
        })
    }

    /// Resolves an attribute name to the atom used in this document.
    pub fn attribute_atom(&self, name: &str) -> Option<Atom> {
        let key = Key::from_bytes(name.as_bytes(), true);
        ATTRS.lookup(&key, name.as_bytes()).or_else(|| {
            self.tree
                .attribute_interner
                .find(&self.source, key, name.as_bytes(), true)
        })
    }

    /// Column of node kinds, as [`NodeKind`] discriminants.
    pub fn kinds(&self) -> &[u8] {
        &self.tree.kinds
    }

    /// Column of tag atoms.
    pub fn atoms(&self) -> &[u16] {
        &self.tree.atoms
    }

    /// Column of parent indices, `u32::MAX` for top-level nodes.
    pub fn parents(&self) -> &[u32] {
        &self.tree.parents
    }

    /// Column of subtree ends.
    pub fn ends(&self) -> &[u32] {
        &self.tree.ends
    }

    /// Column of class bloom filters.
    pub fn blooms(&self) -> &[u32] {
        &self.tree.blooms
    }

    pub(crate) fn attribute_range(&self, node: u32) -> Range<u32> {
        self.tree.attribute_starts[node]..self.tree.attribute_ends[node]
    }

    pub(crate) fn attribute_at(&self, index: u32, namespace: Namespace) -> Attribute<'_> {
        Attribute::new(
            self,
            Atom(self.tree.attribute_atoms[index]),
            namespace,
            self.tree.attribute_values[index],
        )
    }

    /// Returns the lowercase name of an attribute atom.
    pub(crate) fn attribute_name(&self, atom: Atom) -> &str {
        ATTRS.name(atom).unwrap_or_else(|| {
            let index = atom.0.wrapping_sub(Atom::FIRST_DYNAMIC) as usize;
            match index < self.tree.attribute_names_lower.len() {
                true => self.tree.attribute_names_lower.get(index),
                false => "",
            }
        })
    }

    pub(crate) fn decode(&self, span: Span, context: Context) -> Cow<'_, str> {
        let text = self.source.text(span);
        if span.is_dirty() {
            entities::decode(text, context)
        } else {
            Cow::Borrowed(text)
        }
    }
}
