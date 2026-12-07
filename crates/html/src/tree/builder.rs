//! Tree builder state and the insertion primitives shared by every insertion mode.

use std::{borrow::Cow, ops::Range};

use engine::{Atom, Source, Span, Workspace};

use crate::{
    doctype::QuirksMode,
    document::{NO_PARENT, Tree},
    entities::{self, Context},
    node::{Namespace, NodeKind},
    rules::{self, FORMATTING, IMPLIED_END, SCOPE, SPECIAL, THOROUGH_END},
    tags::{attr, tag},
    tree::layout::{DETACHED, Links},
};

/// A start tag as lexed; its attributes are `attributes` of the attribute columns.
#[derive(Clone, Debug)]
pub(crate) struct StartTag {
    pub(crate) atom: Atom,
    pub(crate) name: Span,
    pub(crate) attributes: Range<u32>,
    pub(crate) bloom: u32,
    pub(crate) self_closing: bool,
}

/// The tokenizer state the builder asks for after a start tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Content {
    Data,
    RcData,
    RawText,
    ScriptData,
    PlainText,
}

/// Insertion modes of the HTML standard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Initial,
    BeforeHtml,
    BeforeHead,
    InHead,
    InHeadNoscript,
    AfterHead,
    InBody,
    Text,
    InTable,
    InTableText,
    InCaption,
    InColumnGroup,
    InTableBody,
    InRow,
    InCell,
    InTemplate,
    AfterBody,
    InFrameset,
    AfterFrameset,
    AfterAfterBody,
    AfterAfterFrameset,
}

/// Whether a token was consumed or must be processed again in the new mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Flow {
    Done,
    Reprocess,
}

/// Character data: a slice of the source, or text decoded or synthesized by the builder.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Text<'t> {
    Source(Span),
    Owned(&'t str),
}

/// Scopes of the "has an element in scope" algorithms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    Default,
    ListItem,
    Button,
    Table,
}

/// Where a node goes: appended to `parent`, or inserted before `before`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place {
    pub(crate) parent: u32,
    pub(crate) before: Option<u32>,
}

/// The element a fragment is parsed for.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FragmentContext {
    pub(crate) namespace: Namespace,
    pub(crate) atom: Atom,
}

pub(crate) struct Builder<'a> {
    pub(crate) tree: &'a mut Tree,
    pub(crate) source: &'a Source,
    pub(crate) stack: &'a mut Vec<u32>,
    pub(crate) formatting: Vec<Option<u32>>,
    pub(crate) templates: Vec<Mode>,
    pub(crate) mode: Mode,
    pub(crate) original: Mode,
    pub(crate) head: Option<u32>,
    pub(crate) form: Option<u32>,
    pub(crate) frameset_ok: bool,
    pub(crate) scripting: bool,
    pub(crate) foster: bool,
    pub(crate) skip_newline: bool,
    pub(crate) table_text: Vec<Owned>,
    pub(crate) table_text_dirty: bool,
    pub(crate) context: Option<FragmentContext>,
    pub(crate) links: Option<Links>,
    pub(crate) sealed: Vec<u32>,
    pub(crate) content: Content,
    pub(crate) open: [u16; tag::COUNT],
    pub(crate) selected_content: Option<u32>,
    pub(crate) option_mirrored: bool,
    pub(crate) formatting_stale: bool,
    node_capacity: usize,
}

/// Pending table character data, kept as source spans when possible.
#[derive(Clone, Debug)]
pub(crate) enum Owned {
    Source(Span),
    Text(String),
}

impl<'a> Builder<'a> {
    pub(crate) fn new(
        tree: &'a mut Tree,
        source: &'a Source,
        workspace: &'a mut Workspace,
        scripting: bool,
        context: Option<FragmentContext>,
    ) -> Self {
        workspace.stack.clear();
        let estimate = source.len() as usize / 32;
        tree.attribute_atoms.reserve(estimate);
        tree.attribute_names.reserve(estimate);
        tree.attribute_values.reserve(estimate);
        let mut builder = Self {
            tree,
            source,
            stack: &mut workspace.stack,
            formatting: Vec::new(),
            templates: Vec::new(),
            mode: Mode::Initial,
            original: Mode::Initial,
            head: None,
            form: None,
            frameset_ok: true,
            scripting,
            foster: false,
            skip_newline: false,
            table_text: Vec::new(),
            table_text_dirty: false,
            context,
            links: None,
            sealed: Vec::new(),
            content: Content::Data,
            open: [0; tag::COUNT],
            selected_content: None,
            option_mirrored: false,
            formatting_stale: false,
            node_capacity: 0,
        };
        if let Some(context) = context {
            builder.start_fragment(context);
        }
        builder
    }

    /// Sets up fragment parsing: a root `html` element, the template mode stack and the
    /// insertion mode for the context element.
    fn start_fragment(&mut self, context: FragmentContext) {
        let root = self.create_element(tag::HTML, Namespace::Html, Span::EMPTY, 0..0, 0);
        self.tree.parents[root] = NO_PARENT;
        self.push_open(root);
        if context.namespace == Namespace::Html && context.atom == tag::TEMPLATE {
            self.templates.push(Mode::InTemplate);
        }
        self.reset_mode();
    }

    /// Returns the tokenizer state a fragment context starts in.
    pub(crate) fn initial_content(&self) -> Content {
        let Some(context) = self
            .context
            .filter(|context| context.namespace == Namespace::Html)
        else {
            return Content::Data;
        };
        match context.atom {
            tag::TITLE | tag::TEXTAREA => Content::RcData,
            tag::STYLE | tag::XMP | tag::IFRAME | tag::NOEMBED | tag::NOFRAMES => Content::RawText,
            tag::NOSCRIPT if self.scripting => Content::RawText,
            tag::SCRIPT => Content::ScriptData,
            tag::PLAINTEXT => Content::PlainText,
            _ => Content::Data,
        }
    }

    #[inline]
    pub(crate) fn current(&self) -> Option<u32> {
        self.stack.last().copied()
    }

    /// The current node, or the fragment context while only the root is open.
    pub(crate) fn adjusted_current(&self) -> Option<(Namespace, Atom, Option<u32>)> {
        if let Some(context) = self.context
            && self.stack.len() == 1
        {
            return Some((context.namespace, context.atom, None));
        }
        self.current()
            .map(|node| (self.namespace(node), self.atom(node), Some(node)))
    }

    /// Reports whether CDATA sections are allowed: the adjusted current node is foreign.
    pub(crate) fn in_foreign(&self) -> bool {
        self.adjusted_current()
            .is_some_and(|(namespace, ..)| namespace != Namespace::Html)
    }

    #[inline]
    pub(crate) fn atom(&self, node: u32) -> Atom {
        Atom(self.tree.atoms[node])
    }

    #[inline]
    pub(crate) fn namespace(&self, node: u32) -> Namespace {
        Namespace::from_u8(self.tree.namespaces[node])
    }

    /// Reports whether `node` is the HTML element `atom`.
    #[inline]
    pub(crate) fn is(&self, node: u32, atom: Atom) -> bool {
        self.tree.atoms[node] == atom.0 && self.tree.namespaces[node] == Namespace::Html as u8
    }

    /// Reports whether `node` is an HTML element with any of the category `flags`.
    #[inline]
    pub(crate) fn has_flags(&self, node: u32, flags: u16) -> bool {
        self.tree.namespaces[node] == Namespace::Html as u8
            && rules::of(self.atom(node)) & flags != 0
    }

    pub(crate) fn current_is(&self, atom: Atom) -> bool {
        self.current().is_some_and(|node| self.is(node, atom))
    }

    pub(crate) fn is_special(&self, node: u32) -> bool {
        match self.namespace(node) {
            Namespace::Html => rules::of(self.atom(node)) & SPECIAL != 0,
            Namespace::MathMl => {
                is_mathml_text_point(self.atom(node)) || self.atom(node) == tag::ANNOTATION_XML
            }
            Namespace::Svg => {
                matches!(self.atom(node), tag::FOREIGNOBJECT | tag::DESC | tag::TITLE)
            }
        }
    }

    /// Returns the decoded value of an attribute within a token's attribute range.
    pub(crate) fn attribute(&self, attributes: Range<u32>, name: Atom) -> Option<Cow<'a, str>> {
        let atoms = &self.tree.attribute_atoms.as_slice()
            [attributes.start as usize..attributes.end as usize];
        let index = atoms.iter().position(|&atom| atom == name.0)?;
        let span = self.tree.attribute_values[attributes.start + index as u32];
        let text = self.source.text(span);
        Some(if span.is_dirty() {
            Cow::Owned(entities::decode(text, Context::Attribute).into_owned())
        } else {
            Cow::Borrowed(text)
        })
    }

    pub(crate) fn node_attributes(&self, node: u32) -> Range<u32> {
        self.tree.attribute_starts[node]..self.tree.attribute_ends[node]
    }

    /// Reports whether the element is a MathML `annotation-xml` integration point or one of
    /// the SVG integration points.
    pub(crate) fn is_html_integration_point(
        &self,
        namespace: Namespace,
        atom: Atom,
        node: Option<u32>,
    ) -> bool {
        match namespace {
            Namespace::Svg => matches!(atom, tag::FOREIGNOBJECT | tag::DESC | tag::TITLE),
            Namespace::MathMl => {
                atom == tag::ANNOTATION_XML
                    && node
                        .and_then(|node| self.attribute(self.node_attributes(node), attr::ENCODING))
                        .is_some_and(|encoding| {
                            encoding.eq_ignore_ascii_case("text/html")
                                || encoding.eq_ignore_ascii_case("application/xhtml+xml")
                        })
            }
            Namespace::Html => false,
        }
    }

    /// Returns the current node when the next node is appended to it at the end of the tape.
    #[inline]
    fn appending(&self) -> Option<u32> {
        match self.links.is_none() && self.sealed.is_empty() && !self.foster {
            true => self.current(),
            false => None,
        }
    }

    /// Creates an element without attaching it.
    #[inline]
    pub(crate) fn create_element(
        &mut self,
        atom: Atom,
        namespace: Namespace,
        name: Span,
        attributes: Range<u32>,
        bloom: u32,
    ) -> u32 {
        self.push_node(
            NodeKind::Element as u8,
            atom,
            namespace,
            name,
            attributes,
            bloom,
        )
    }

    #[inline]
    pub(crate) fn create_leaf(&mut self, kind: u8, span: Span) -> u32 {
        let attributes = self.tree.attribute_atoms.len();
        self.push_node(
            kind,
            Atom::NONE,
            Namespace::Html,
            span,
            attributes..attributes,
            0,
        )
    }

    /// Appends a detached node to every node column.
    #[inline(always)]
    fn push_node(
        &mut self,
        kind: u8,
        atom: Atom,
        namespace: Namespace,
        span: Span,
        attributes: Range<u32>,
        bloom: u32,
    ) -> u32 {
        let node = self.tree.kinds.len();
        if node as usize >= self.node_capacity {
            self.grow_nodes();
        }
        let tree = &mut *self.tree;
        // SAFETY: `grow_nodes` made `node_capacity` the smallest capacity of the node columns,
        // which all hold `node` values, and column capacities never shrink.
        unsafe {
            tree.kinds.push_unchecked(kind);
            tree.atoms.push_unchecked(atom.0);
            tree.namespaces.push_unchecked(namespace as u8);
            tree.parents.push_unchecked(DETACHED);
            tree.ends.push_unchecked(node + 1);
            tree.spans.push_unchecked(span);
            tree.attribute_starts.push_unchecked(attributes.start);
            tree.attribute_ends.push_unchecked(attributes.end);
            tree.blooms.push_unchecked(bloom);
        }
        if let Some(links) = &mut self.links {
            links.grow();
        }
        node
    }

    #[cold]
    fn grow_nodes(&mut self) {
        let estimate = self.source.len() as usize / 24;
        let tree = &mut *self.tree;
        let additional = (tree.kinds.len() as usize).max(estimate).max(64);
        tree.kinds.reserve(additional);
        tree.atoms.reserve(additional);
        tree.namespaces.reserve(additional);
        tree.parents.reserve(additional);
        tree.ends.reserve(additional);
        tree.spans.reserve(additional);
        tree.attribute_starts.reserve(additional);
        tree.attribute_ends.reserve(additional);
        tree.blooms.reserve(additional);
        self.node_capacity = [
            tree.kinds.capacity(),
            tree.atoms.capacity(),
            tree.namespaces.capacity(),
            tree.parents.capacity(),
            tree.ends.capacity(),
            tree.spans.capacity(),
            tree.attribute_starts.capacity(),
            tree.attribute_ends.capacity(),
            tree.blooms.capacity(),
        ]
        .into_iter()
        .min()
        .unwrap_or(0);
    }

    /// Creates an element for a token and inserts it at the appropriate place.
    pub(crate) fn insert_element(&mut self, start: &StartTag, namespace: Namespace) -> u32 {
        if let Some(parent) = self.appending() {
            let node = self.create_element(
                start.atom,
                namespace,
                start.name,
                start.attributes.clone(),
                start.bloom,
            );
            self.tree.parents[node] = parent;
            self.push_open(node);
            return node;
        }
        let place = self.appropriate_place(None);
        let node = self.create_element(
            start.atom,
            namespace,
            start.name,
            start.attributes.clone(),
            start.bloom,
        );
        self.attach(node, place);
        self.push_open(node);
        node
    }

    pub(crate) fn insert_html(&mut self, start: &StartTag) -> u32 {
        self.insert_element(start, Namespace::Html)
    }

    /// Inserts an element synthesized from a tag name, such as an implied `tbody`.
    pub(crate) fn insert_implied(&mut self, atom: Atom) -> u32 {
        let start = self.implied(atom);
        self.insert_html(&start)
    }

    pub(crate) fn implied(&self, atom: Atom) -> StartTag {
        let end = self.tree.attribute_atoms.len();
        StartTag {
            atom,
            name: Span::EMPTY,
            attributes: end..end,
            bloom: 0,
            self_closing: false,
        }
    }

    /// Inserts a void element: inserted and immediately popped.
    pub(crate) fn insert_void(&mut self, start: &StartTag, namespace: Namespace) {
        self.insert_element(start, namespace);
        self.pop();
    }

    pub(crate) fn insert_comment(&mut self, span: Span, place: Option<Place>) {
        let place = place.unwrap_or_else(|| self.appropriate_place(None));
        let text = self.source.text(span);
        let node = if text.contains(['\r', '\0']) {
            let normalized = normalize_raw(text);
            let span = self.own(&normalized);
            self.create_leaf(NodeKind::Comment as u8 | OWNED, span)
        } else {
            self.create_leaf(NodeKind::Comment as u8, span)
        };
        self.attach(node, place);
    }

    pub(crate) fn insert_doctype(&mut self, span: Span) {
        let node = self.create_leaf(NodeKind::Doctype as u8, span);
        self.attach(
            node,
            Place {
                parent: NO_PARENT,
                before: None,
            },
        );
    }

    /// Inserts character data at the appropriate place, merging with a preceding text node.
    pub(crate) fn insert_text(&mut self, text: Text<'_>) {
        if matches!(text, Text::Owned("")) || matches!(text, Text::Source(span) if span.is_empty())
        {
            return;
        }
        if let Some(parent) = self.appending() {
            let last = self.tree.kinds.len() - 1;
            if self.tree.kinds[last] & !OWNED == NodeKind::Text as u8
                && self.tree.parents[last] == parent
            {
                self.merge_text(last, text);
                return;
            }
            let node = match text {
                Text::Source(span) => self.create_leaf(NodeKind::Text as u8, span),
                Text::Owned(text) => {
                    let span = self.own(text);
                    self.create_leaf(NodeKind::Text as u8 | OWNED, span)
                }
            };
            self.tree.parents[node] = parent;
            return;
        }
        let place = self.appropriate_place(None);
        if place.parent == NO_PARENT {
            return;
        }
        if let Some(previous) = self.previous_sibling(place)
            && self.tree.kinds[previous] & !OWNED == NodeKind::Text as u8
        {
            self.merge_text(previous, text);
            return;
        }
        let node = match text {
            Text::Source(span) => self.create_leaf(NodeKind::Text as u8, span),
            Text::Owned(text) => {
                let span = self.own(text);
                self.create_leaf(NodeKind::Text as u8 | OWNED, span)
            }
        };
        self.attach(node, place);
    }

    pub(crate) fn merge_text(&mut self, previous: u32, text: Text<'_>) {
        let span = self.tree.spans[previous];
        let owned = self.tree.kinds[previous] & OWNED != 0;
        if let Text::Source(next) = text
            && !owned
            && span.end() == next.start()
        {
            self.tree.spans[previous] =
                Span::new(span.start(), next.end()).with_dirty(span.is_dirty() || next.is_dirty());
            return;
        }
        let addition = match text {
            Text::Source(next) => self.decode_text(next),
            Text::Owned(text) => Cow::Borrowed(text),
        };
        if owned && span.end() as usize == self.tree.owned.len() {
            self.tree.owned.push_str(&addition);
            self.tree.spans[previous] = Span::new(span.start(), self.tree.owned.len() as u32);
            return;
        }
        let mut combined = if owned {
            self.tree.owned[span.range()].to_owned()
        } else {
            self.decode_text(span).into_owned()
        };
        combined.push_str(&addition);
        self.tree.spans[previous] = self.own(&combined);
        self.tree.kinds[previous] = NodeKind::Text as u8 | OWNED;
    }

    fn decode_text(&self, span: Span) -> Cow<'a, str> {
        let text = self.source.text(span);
        if span.is_dirty() {
            Cow::Owned(entities::decode(text, Context::Text).into_owned())
        } else {
            Cow::Borrowed(text)
        }
    }

    /// Copies text into the document's owned buffer.
    pub(crate) fn own(&mut self, text: &str) -> Span {
        let start = self.tree.owned.len() as u32;
        self.tree.owned.push_str(text);
        Span::new(start, self.tree.owned.len() as u32)
    }

    /// The appropriate place for inserting a node, with foster parenting applied.
    pub(crate) fn appropriate_place(&self, target: Option<u32>) -> Place {
        let Some(target) = target.or_else(|| self.current()) else {
            return Place {
                parent: NO_PARENT,
                before: None,
            };
        };
        let fosters = self.foster
            && [tag::TABLE, tag::TBODY, tag::TFOOT, tag::THEAD, tag::TR]
                .iter()
                .any(|&atom| self.is(target, atom));
        if fosters {
            return self.foster_place();
        }
        Place {
            parent: target,
            before: None,
        }
    }

    fn foster_place(&self) -> Place {
        let last_template = self
            .stack
            .iter()
            .rposition(|&node| self.is(node, tag::TEMPLATE));
        let last_table = self
            .stack
            .iter()
            .rposition(|&node| self.is(node, tag::TABLE));
        match (last_template, last_table) {
            (Some(template), table) if table.is_none_or(|table| template > table) => Place {
                parent: self.stack[template],
                before: None,
            },
            (_, None) => Place {
                parent: self.stack[0],
                before: None,
            },
            (_, Some(table)) => {
                let node = self.stack[table];
                match self.tree.parents[node] {
                    NO_PARENT => Place {
                        parent: self.stack[table - 1],
                        before: None,
                    },
                    parent => Place {
                        parent,
                        before: Some(node),
                    },
                }
            }
        }
    }

    /// Pops the current node.
    #[inline]
    pub(crate) fn push_open(&mut self, node: u32) {
        self.stack.push(node);
        self.count_open(node, 1);
    }

    #[inline]
    pub(crate) fn count_open(&mut self, node: u32, delta: i16) {
        let atom = Atom(self.tree.atoms[node]);
        if let Some(count) = self.open.get_mut(atom.0 as usize) {
            *count = count.wrapping_add_signed(delta);
        }
        self.formatting_stale |= delta < 0 && rules::of(atom) & FORMATTING != 0;
    }

    /// Reports whether an element named `atom` may be open; false is exact.
    #[inline]
    pub(crate) fn may_be_open(&self, atom: Atom) -> bool {
        self.open
            .get(atom.0 as usize)
            .is_none_or(|&count| count > 0)
    }

    pub(crate) fn pop(&mut self) -> Option<u32> {
        let node = self.stack.pop()?;
        self.count_open(node, -1);
        if let Some(target) = self.selected_content
            && self.tree.namespaces[node] == Namespace::Html as u8
        {
            match self.atom(node) {
                tag::OPTION => self.mirror_option(node, target),
                tag::SELECT => {
                    self.selected_content = None;
                    self.option_mirrored = false;
                }
                _ => {}
            }
        }
        if self.links.is_none() && !self.sealed.contains(&node) {
            self.tree.ends[node] = self.tree.kinds.len();
        }
        Some(node)
    }

    /// Pops until the HTML element `atom` has been popped.
    pub(crate) fn pop_until(&mut self, atom: Atom) {
        while let Some(node) = self.pop() {
            if self.is(node, atom) {
                return;
            }
        }
    }

    /// Pops until an HTML element with any of `atoms` has been popped.
    pub(crate) fn pop_until_any(&mut self, atoms: &[Atom]) {
        while let Some(node) = self.pop() {
            if atoms.iter().any(|&atom| self.is(node, atom)) {
                return;
            }
        }
    }

    /// Pops until `node` has been popped.
    pub(crate) fn pop_until_node(&mut self, node: u32) {
        while let Some(popped) = self.pop() {
            if popped == node {
                return;
            }
        }
    }

    /// Pops until the current node is one of `atoms` or the root `html` element.
    pub(crate) fn clear_to(&mut self, atoms: &[Atom]) {
        while let Some(node) = self.current() {
            if self.is(node, tag::HTML) || atoms.iter().any(|&atom| self.is(node, atom)) {
                return;
            }
            self.pop();
        }
    }

    pub(crate) fn in_scope(&self, atom: Atom, scope: Scope) -> bool {
        self.may_be_open(atom) && self.in_scope_where(scope, |builder, node| builder.is(node, atom))
    }

    pub(crate) fn in_scope_where(&self, scope: Scope, target: impl Fn(&Self, u32) -> bool) -> bool {
        for &node in self.stack.iter().rev() {
            if target(self, node) {
                return true;
            }
            if self.bounds(node, scope) {
                return false;
            }
        }
        false
    }

    fn bounds(&self, node: u32, scope: Scope) -> bool {
        let atom = self.atom(node);
        match scope {
            Scope::Table => {
                self.is(node, tag::HTML)
                    || self.is(node, tag::TABLE)
                    || self.is(node, tag::TEMPLATE)
            }
            Scope::Default | Scope::ListItem | Scope::Button => {
                let default = match self.namespace(node) {
                    Namespace::Html => rules::of(atom) & SCOPE != 0,
                    Namespace::MathMl => is_mathml_text_point(atom) || atom == tag::ANNOTATION_XML,
                    Namespace::Svg => matches!(atom, tag::FOREIGNOBJECT | tag::DESC | tag::TITLE),
                };
                default
                    || (scope == Scope::ListItem
                        && (self.is(node, tag::OL) || self.is(node, tag::UL)))
                    || (scope == Scope::Button && self.is(node, tag::BUTTON))
            }
        }
    }

    /// Pops elements with implied end tags, except `except`.
    pub(crate) fn generate_implied(&mut self, except: Option<Atom>) {
        while let Some(node) = self.current() {
            if !self.has_flags(node, IMPLIED_END) || except.is_some_and(|atom| self.is(node, atom))
            {
                return;
            }
            self.pop();
        }
    }

    pub(crate) fn generate_thorough(&mut self) {
        while let Some(node) = self.current() {
            if !self.has_flags(node, THOROUGH_END) {
                return;
            }
            self.pop();
        }
    }

    /// Closes a `p` element in button scope.
    pub(crate) fn close_p(&mut self) {
        self.generate_implied(Some(tag::P));
        self.pop_until(tag::P);
    }

    pub(crate) fn close_p_in_button_scope(&mut self) {
        if self.in_scope(tag::P, Scope::Button) {
            self.close_p();
        }
    }

    /// The generic raw text and RCDATA element parsing algorithms.
    pub(crate) fn raw(&mut self, start: &StartTag, content: Content) -> Content {
        self.insert_html(start);
        self.original = self.mode;
        self.mode = Mode::Text;
        content
    }

    /// Resets the insertion mode from the stack of open elements.
    pub(crate) fn reset_mode(&mut self) {
        for index in (0..self.stack.len()).rev() {
            let last = index == 0;
            let (namespace, atom) = match (last, self.context) {
                (true, Some(context)) => (context.namespace, context.atom),
                _ => (
                    self.namespace(self.stack[index]),
                    self.atom(self.stack[index]),
                ),
            };
            if namespace != Namespace::Html {
                if last {
                    self.mode = Mode::InBody;
                    return;
                }
                continue;
            }
            self.mode = match atom {
                tag::TD | tag::TH if !last => Mode::InCell,
                tag::TR => Mode::InRow,
                tag::TBODY | tag::THEAD | tag::TFOOT => Mode::InTableBody,
                tag::CAPTION => Mode::InCaption,
                tag::COLGROUP => Mode::InColumnGroup,
                tag::TABLE => Mode::InTable,
                tag::TEMPLATE => *self.templates.last().unwrap_or(&Mode::InTemplate),
                tag::HEAD if !last => Mode::InHead,
                tag::BODY => Mode::InBody,
                tag::FRAMESET => Mode::InFrameset,
                tag::HTML => match self.head {
                    None => Mode::BeforeHead,
                    Some(_) => Mode::AfterHead,
                },
                _ if last => Mode::InBody,
                _ => continue,
            };
            return;
        }
        self.mode = Mode::InBody;
    }

    pub(crate) fn set_quirks(&mut self, mode: QuirksMode) {
        self.tree.quirks = mode;
    }

    /// Adds the token's attributes that `node` lacks, as for a second `<html>` or `<body>`.
    pub(crate) fn merge_attributes(&mut self, node: u32, attributes: Range<u32>) {
        let existing = self.node_attributes(node);
        let tree = &mut *self.tree;
        let missing: Vec<u32> = attributes
            .filter(|&index| {
                let atom = tree.attribute_atoms[index];
                !tree.attribute_atoms.as_slice()[existing.start as usize..existing.end as usize]
                    .contains(&atom)
            })
            .collect();
        if missing.is_empty() {
            return;
        }
        let start = tree.attribute_atoms.len();
        for index in existing.clone().chain(missing) {
            let (atom, name, value) = (
                tree.attribute_atoms[index],
                tree.attribute_names[index],
                tree.attribute_values[index],
            );
            tree.attribute_atoms.push(atom);
            tree.attribute_names.push(name);
            tree.attribute_values.push(value);
        }
        tree.attribute_starts[node] = start;
        tree.attribute_ends[node] = tree.attribute_atoms.len();
    }
}

/// Kind bit marking text whose span points into the document's owned buffer.
pub(crate) const OWNED: u8 = 0x80;

pub(crate) fn is_mathml_text_point(atom: Atom) -> bool {
    matches!(atom, tag::MI | tag::MO | tag::MN | tag::MS | tag::MTEXT)
}

/// Normalizes newlines and replaces NUL, as the input stream and tokenizer do for raw text.
pub(crate) fn normalize_raw(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\0', "\u{fffd}")
}

pub(crate) fn is_space(byte: u8) -> bool {
    matches!(byte, b'\t' | b'\n' | b'\x0c' | b'\r' | b' ')
}
