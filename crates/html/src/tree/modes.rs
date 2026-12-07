//! Token dispatch, character handling, and the insertion modes outside body and tables.

use engine::{Atom, Span};

use crate::{
    doctype::{Doctype, QuirksMode},
    document::NO_PARENT,
    entities::{self, Context},
    node::{Namespace, NodeKind},
    rules::{self, CLOSES_P, FORMATTING, ORDINARY},
    tags::tag,
    tree::builder::{
        Builder, Content, Flow, Mode, OWNED, Owned, Place, StartTag, Text, is_mathml_text_point,
        is_space, normalize_raw,
    },
};

/// A token other than character data.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Token<'t> {
    Start(&'t StartTag),
    End(Atom),
    Comment(Span),
    Doctype(Span, &'t Doctype),
    Eof,
}

impl Builder<'_> {
    /// Processes a start tag and returns the tokenizer state to continue in.
    pub(crate) fn start_tag(&mut self, start: &StartTag) -> Content {
        self.skip_newline = false;
        self.content = Content::Data;
        if self.in_plain_body() {
            let flags = rules::of(start.atom);
            if flags & ORDINARY != 0 {
                self.reconstruct();
                self.insert_html(start);
                return Content::Data;
            }
            if flags & CLOSES_P != 0 {
                self.close_p_in_button_scope();
                self.insert_html(start);
                return Content::Data;
            }
            if flags & FORMATTING != 0
                && start.atom != tag::NOBR
                && (start.atom != tag::A || self.formatting_after_marker(tag::A).is_none())
            {
                self.reconstruct();
                let node = self.insert_html(start);
                self.push_formatting(node);
                return Content::Data;
            }
            if self.mode == Mode::InBody && self.body_start(start) == Flow::Done {
                return self.content;
            }
        }
        self.process(Token::Start(start));
        self.content
    }

    pub(crate) fn end_tag(&mut self, atom: Atom) {
        self.skip_newline = false;
        if self.in_plain_body()
            && self.current_is(atom)
            && !matches!(
                atom,
                tag::BODY
                    | tag::HTML
                    | tag::BR
                    | tag::FORM
                    | tag::TEMPLATE
                    | tag::APPLET
                    | tag::MARQUEE
                    | tag::OBJECT
                    | tag::CAPTION
                    | tag::TD
                    | tag::TH
            )
        {
            if rules::of(atom) & FORMATTING != 0 {
                if self.formatting.last() != Some(&self.current()) {
                    self.process(Token::End(atom));
                    return;
                }
                self.formatting.pop();
            }
            self.pop();
            return;
        }
        if self.mode == Mode::InBody && self.in_plain_body() && self.body_end(atom) == Flow::Done {
            return;
        }
        self.process(Token::End(atom));
    }

    /// Reports whether the token goes to the in-body rules with nothing foreign or fostered;
    /// cells and captions use those rules for every tag that is not part of a table.
    #[inline]
    pub(crate) fn in_plain_body(&self) -> bool {
        matches!(self.mode, Mode::InBody | Mode::InCell | Mode::InCaption)
            && !self.foster
            && self.stack.len() > 1
            && self
                .current()
                .is_some_and(|node| self.tree.namespaces[node] == Namespace::Html as u8)
    }

    pub(crate) fn comment(&mut self, span: Span) {
        self.skip_newline = false;
        self.process(Token::Comment(span));
    }

    pub(crate) fn doctype(&mut self, span: Span, doctype: &Doctype) {
        self.skip_newline = false;
        self.process(Token::Doctype(span, doctype));
    }

    pub(crate) fn eof(&mut self) {
        self.process(Token::Eof);
        self.finish();
    }

    /// Asks the tokenizer for a content state; only start tags change it.
    pub(crate) fn switch(&mut self, content: Content) {
        self.content = content;
    }

    pub(crate) fn process(&mut self, token: Token<'_>) {
        loop {
            let flow = if self.uses_foreign_rules(&token) {
                self.foreign(token)
            } else {
                self.step(self.mode, token)
            };
            if flow == Flow::Done {
                return;
            }
        }
    }

    /// Processes a token with the rules of `mode`, which need not be the current mode.
    pub(crate) fn step(&mut self, mode: Mode, token: Token<'_>) -> Flow {
        match mode {
            Mode::Initial => self.initial(token),
            Mode::BeforeHtml => self.before_html(token),
            Mode::BeforeHead => self.before_head(token),
            Mode::InHead => self.in_head(token),
            Mode::InHeadNoscript => self.in_head_noscript(token),
            Mode::AfterHead => self.after_head(token),
            Mode::InBody => self.in_body(token),
            Mode::Text => self.text_mode(token),
            Mode::InTable => self.in_table(token),
            Mode::InTableText => self.in_table_text(token),
            Mode::InCaption => self.in_caption(token),
            Mode::InColumnGroup => self.in_column_group(token),
            Mode::InTableBody => self.in_table_body(token),
            Mode::InRow => self.in_row(token),
            Mode::InCell => self.in_cell(token),
            Mode::InTemplate => self.in_template(token),
            Mode::AfterBody => self.after_body(token),
            Mode::InFrameset => self.in_frameset(token),
            Mode::AfterFrameset => self.after_frameset(token),
            Mode::AfterAfterBody => self.after_after_body(token),
            Mode::AfterAfterFrameset => self.after_after_frameset(token),
        }
    }

    fn uses_foreign_rules(&self, token: &Token<'_>) -> bool {
        let Some((namespace, atom, node)) = self.adjusted_current() else {
            return false;
        };
        if namespace == Namespace::Html || matches!(token, Token::Eof) {
            return false;
        }
        match token {
            Token::Start(start) => {
                let text_point = namespace == Namespace::MathMl
                    && is_mathml_text_point(atom)
                    && !matches!(start.atom, tag::MGLYPH | tag::MALIGNMARK);
                let svg_in_annotation = namespace == Namespace::MathMl
                    && atom == tag::ANNOTATION_XML
                    && start.atom == tag::SVG;
                !(text_point
                    || svg_in_annotation
                    || self.is_html_integration_point(namespace, atom, node))
            }
            _ => true,
        }
    }

    fn uses_foreign_text(&self) -> bool {
        self.adjusted_current()
            .is_some_and(|(namespace, atom, node)| {
                namespace != Namespace::Html
                    && !(namespace == Namespace::MathMl && is_mathml_text_point(atom))
                    && !self.is_html_integration_point(namespace, atom, node)
            })
    }

    /// Processes character data from the source; `nul` reports a U+0000 inside the span.
    pub(crate) fn characters(&mut self, span: Span, nul: bool) {
        if span.is_empty() {
            return;
        }
        if !nul && !self.skip_newline && !self.frameset_ok && self.in_plain_body() {
            self.reconstruct();
            if self.links.is_some() || !self.sealed.is_empty() {
                self.insert_text(Text::Source(span));
                return;
            }
            let parent = self.stack[self.stack.len() - 1];
            let last = self.tree.kinds.len() - 1;
            if self.tree.kinds[last] & !OWNED == NodeKind::Text as u8
                && self.tree.parents[last] == parent
            {
                self.merge_text(last, Text::Source(span));
            } else {
                let node = self.create_leaf(NodeKind::Text as u8, span);
                self.tree.parents[node] = parent;
            }
            return;
        }
        if matches!(self.mode, Mode::InTable | Mode::InTableBody | Mode::InRow)
            && !nul
            && !span.is_dirty()
            && self.table_text.is_empty()
            && self.current().is_some_and(|node| {
                [tag::TABLE, tag::TBODY, tag::TFOOT, tag::THEAD, tag::TR]
                    .iter()
                    .any(|&atom| self.is(node, atom))
            })
            && self.source.text(span).bytes().all(is_space)
        {
            self.insert_text(Text::Source(span));
            return;
        }
        if !nul && !self.skip_newline && self.in_plain_body() {
            self.reconstruct();
            if self.frameset_ok && !self.whitespace_only(span) {
                self.frameset_ok = false;
            }
            self.insert_text(Text::Source(span));
            return;
        }
        let source = self.source;
        if span.is_dirty() {
            let decoded = entities::decode(source.text(span), Context::Text).into_owned();
            self.chars(&decoded, None);
        } else {
            self.chars(source.text(span), Some(span.start()));
        }
    }

    fn whitespace_only(&self, span: Span) -> bool {
        let text = self.source.text(span);
        if span.is_dirty() {
            return entities::decode(text, Context::Text).bytes().all(is_space);
        }
        text.bytes().all(is_space)
    }

    /// Processes the content of a raw text or RCDATA element.
    pub(crate) fn raw_text(&mut self, span: Span, rcdata: bool) {
        if self.mode == Mode::InBody {
            self.reconstruct();
        }
        let text = self.source.text(span);
        let mut owned = None;
        if text.contains(['\r', '\0']) {
            let decoded = match rcdata {
                true => entities::decode(text, Context::Text).into_owned(),
                false => text.to_owned(),
            };
            owned = Some(normalize_raw(&decoded));
        } else if rcdata && text.contains('&') {
            owned = Some(entities::decode(text, Context::Text).into_owned());
        }
        let skip = std::mem::take(&mut self.skip_newline);
        match owned {
            Some(text) => {
                let text = if skip {
                    text.strip_prefix('\n').unwrap_or(&text)
                } else {
                    &text
                };
                self.insert_text(Text::Owned(text));
            }
            None => {
                let start = span.start() + u32::from(skip && text.starts_with('\n'));
                self.insert_text(Text::Source(Span::new(start, span.end())));
            }
        }
    }

    /// Processes character data that is not a plain source span, splitting it as the
    /// insertion modes require.
    pub(crate) fn chars(&mut self, mut text: &str, mut origin: Option<u32>) {
        if std::mem::take(&mut self.skip_newline) && text.starts_with('\n') {
            text = &text[1..];
            origin = origin.map(|origin| origin + 1);
        }
        while !text.is_empty() {
            let used = if self.uses_foreign_text() {
                self.foreign_chars(text, origin)
            } else {
                self.chars_step(self.mode, text, origin)
            };
            text = &text[used..];
            origin = origin.map(|origin| origin + used as u32);
        }
    }

    /// Handles a prefix of `text` in `mode`, returning how many bytes it consumed; zero means
    /// the mode changed and the text is processed again.
    pub(crate) fn chars_step(&mut self, mode: Mode, text: &str, origin: Option<u32>) -> usize {
        let space = leading_space(text);
        match mode {
            Mode::Initial if space > 0 => space,
            Mode::Initial => {
                self.set_quirks(QuirksMode::Quirks);
                self.mode = Mode::BeforeHtml;
                0
            }
            Mode::BeforeHtml if space > 0 => space,
            Mode::BeforeHtml => {
                self.insert_root(None);
                0
            }
            Mode::BeforeHead if space > 0 => space,
            Mode::BeforeHead => {
                let head = self.insert_implied(tag::HEAD);
                self.head = Some(head);
                self.mode = Mode::InHead;
                0
            }
            Mode::InHead
            | Mode::InHeadNoscript
            | Mode::AfterHead
            | Mode::InColumnGroup
            | Mode::InFrameset
            | Mode::AfterFrameset
                if space > 0 =>
            {
                self.insert_piece(&text[..space], origin);
                space
            }
            Mode::InHead => {
                self.pop();
                self.mode = Mode::AfterHead;
                0
            }
            Mode::InHeadNoscript => {
                self.pop();
                self.mode = Mode::InHead;
                0
            }
            Mode::AfterHead => {
                self.insert_implied(tag::BODY);
                self.mode = Mode::InBody;
                0
            }
            Mode::InBody | Mode::InCaption | Mode::InCell | Mode::InTemplate => {
                self.body_chars(text, origin)
            }
            Mode::Text => {
                self.insert_piece(text, origin);
                text.len()
            }
            Mode::InTable | Mode::InTableBody | Mode::InRow => {
                let tabular = self.current().is_some_and(|node| {
                    [
                        tag::TABLE,
                        tag::TBODY,
                        tag::TEMPLATE,
                        tag::TFOOT,
                        tag::THEAD,
                        tag::TR,
                    ]
                    .iter()
                    .any(|&atom| self.is(node, atom))
                });
                if tabular {
                    self.table_text.clear();
                    self.table_text_dirty = false;
                    self.original = self.mode;
                    self.mode = Mode::InTableText;
                    return 0;
                }
                self.foster = true;
                let used = self.body_chars(text, origin);
                self.foster = false;
                used
            }
            Mode::InTableText => {
                let kept: String = text
                    .chars()
                    .filter(|&character| character != '\0')
                    .collect();
                self.table_text_dirty |= !kept.bytes().all(is_space);
                match origin {
                    Some(origin) if kept.len() == text.len() => self
                        .table_text
                        .push(Owned::Source(Span::new(origin, origin + text.len() as u32))),
                    _ => self.table_text.push(Owned::Text(kept)),
                }
                text.len()
            }
            Mode::InColumnGroup => {
                if !self.current_is(tag::COLGROUP) {
                    return non_space(text);
                }
                self.pop();
                self.mode = Mode::InTable;
                0
            }
            Mode::AfterBody | Mode::AfterAfterBody if space > 0 => {
                self.body_chars(&text[..space], origin)
            }
            Mode::AfterBody | Mode::AfterAfterBody => {
                self.mode = Mode::InBody;
                0
            }
            Mode::InFrameset | Mode::AfterFrameset | Mode::AfterAfterFrameset => {
                if space > 0 {
                    self.body_chars(&text[..space], origin)
                } else {
                    non_space(text)
                }
            }
        }
    }

    /// The in-body rules for character data: NUL is dropped, the rest is inserted.
    pub(crate) fn body_chars(&mut self, text: &str, origin: Option<u32>) -> usize {
        if let Some(rest) = text.strip_prefix('\0') {
            return text.len() - rest.len();
        }
        let end = text.find('\0').unwrap_or(text.len());
        let piece = &text[..end];
        self.reconstruct();
        if !piece.bytes().all(is_space) {
            self.frameset_ok = false;
        }
        self.insert_piece(piece, origin);
        end
    }

    pub(crate) fn foreign_chars(&mut self, text: &str, origin: Option<u32>) -> usize {
        if let Some(rest) = text.strip_prefix('\0') {
            self.insert_text(Text::Owned("\u{fffd}"));
            return text.len() - rest.len();
        }
        let end = text.find('\0').unwrap_or(text.len());
        let piece = &text[..end];
        if !piece.bytes().all(is_space) {
            self.frameset_ok = false;
        }
        self.insert_piece(piece, origin);
        end
    }

    pub(crate) fn insert_piece(&mut self, text: &str, origin: Option<u32>) {
        match origin {
            Some(origin) => {
                self.insert_text(Text::Source(Span::new(origin, origin + text.len() as u32)))
            }
            None => self.insert_text(Text::Owned(text)),
        }
    }

    /// Inserts a comment as the last child of the document.
    pub(crate) fn document_comment(&mut self, span: Span) {
        self.insert_comment(
            span,
            Some(Place {
                parent: NO_PARENT,
                before: None,
            }),
        );
    }

    /// Creates the root `html` element, from a token or implied.
    fn insert_root(&mut self, start: Option<&StartTag>) {
        let start = start.cloned().unwrap_or_else(|| self.implied(tag::HTML));
        let node =
            self.create_element(start.atom, Namespace::Html, start.name, start.attributes, 0);
        self.attach(
            node,
            Place {
                parent: NO_PARENT,
                before: None,
            },
        );
        self.push_open(node);
        self.mode = Mode::BeforeHead;
    }

    fn initial(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Comment(span) => self.document_comment(span),
            Token::Doctype(span, doctype) => {
                self.insert_doctype(span);
                self.tree.doctype = Some(doctype.clone());
                self.set_quirks(doctype.quirks_mode());
                self.mode = Mode::BeforeHtml;
            }
            _ => {
                self.set_quirks(QuirksMode::Quirks);
                self.mode = Mode::BeforeHtml;
                return Flow::Reprocess;
            }
        }
        Flow::Done
    }

    fn before_html(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Doctype(..) => {}
            Token::Comment(span) => self.document_comment(span),
            Token::Start(start) if start.atom == tag::HTML => self.insert_root(Some(start)),
            Token::End(atom) if !matches!(atom, tag::HEAD | tag::BODY | tag::HTML | tag::BR) => {}
            _ => {
                self.insert_root(None);
                return Flow::Reprocess;
            }
        }
        Flow::Done
    }

    fn before_head(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Comment(span) => self.insert_comment(span, None),
            Token::Doctype(..) => {}
            Token::Start(start) if start.atom == tag::HTML => return self.in_body(token),
            Token::Start(start) if start.atom == tag::HEAD => {
                self.head = Some(self.insert_html(start));
                self.mode = Mode::InHead;
            }
            Token::End(atom) if !matches!(atom, tag::HEAD | tag::BODY | tag::HTML | tag::BR) => {}
            _ => {
                self.head = Some(self.insert_implied(tag::HEAD));
                self.mode = Mode::InHead;
                return Flow::Reprocess;
            }
        }
        Flow::Done
    }

    pub(crate) fn in_head(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Comment(span) => self.insert_comment(span, None),
            Token::Doctype(..) => {}
            Token::Start(start) => match start.atom {
                tag::HTML => return self.in_body(token),
                tag::BASE | tag::BASEFONT | tag::BGSOUND | tag::LINK | tag::META => {
                    self.insert_void(start, Namespace::Html);
                }
                tag::TITLE => {
                    let content = self.raw(start, Content::RcData);
                    self.switch(content);
                }
                tag::NOSCRIPT if self.scripting => {
                    let content = self.raw(start, Content::RawText);
                    self.switch(content);
                }
                tag::NOFRAMES | tag::STYLE => {
                    let content = self.raw(start, Content::RawText);
                    self.switch(content);
                }
                tag::NOSCRIPT => {
                    self.insert_html(start);
                    self.mode = Mode::InHeadNoscript;
                }
                tag::SCRIPT => {
                    let content = self.raw(start, Content::ScriptData);
                    self.switch(content);
                }
                tag::TEMPLATE => {
                    self.insert_html(start);
                    self.push_marker();
                    self.frameset_ok = false;
                    self.mode = Mode::InTemplate;
                    self.templates.push(Mode::InTemplate);
                }
                tag::HEAD => {}
                _ => return self.leave_head(),
            },
            Token::End(tag::HEAD) => {
                self.pop();
                self.mode = Mode::AfterHead;
            }
            Token::End(tag::TEMPLATE) => self.end_template(),
            Token::End(tag::BODY | tag::HTML | tag::BR) | Token::Eof => return self.leave_head(),
            Token::End(_) => {}
        }
        Flow::Done
    }

    fn leave_head(&mut self) -> Flow {
        self.pop();
        self.mode = Mode::AfterHead;
        Flow::Reprocess
    }

    pub(crate) fn end_template(&mut self) {
        if !self.stack.iter().any(|&node| self.is(node, tag::TEMPLATE)) {
            return;
        }
        self.generate_thorough();
        self.pop_until(tag::TEMPLATE);
        self.clear_to_marker();
        self.templates.pop();
        self.reset_mode();
    }

    fn in_head_noscript(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Doctype(..) => Flow::Done,
            Token::Start(start) if start.atom == tag::HTML => self.in_body(token),
            Token::End(tag::NOSCRIPT) => {
                self.pop();
                self.mode = Mode::InHead;
                Flow::Done
            }
            Token::Comment(_) => self.in_head(token),
            Token::Start(start)
                if matches!(
                    start.atom,
                    tag::BASEFONT
                        | tag::BGSOUND
                        | tag::LINK
                        | tag::META
                        | tag::NOFRAMES
                        | tag::STYLE
                ) =>
            {
                self.in_head(token)
            }
            Token::Start(start) if matches!(start.atom, tag::HEAD | tag::NOSCRIPT) => Flow::Done,
            Token::End(atom) if atom != tag::BR => Flow::Done,
            _ => {
                self.pop();
                self.mode = Mode::InHead;
                Flow::Reprocess
            }
        }
    }

    fn after_head(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Comment(span) => self.insert_comment(span, None),
            Token::Doctype(..) => {}
            Token::Start(start) => match start.atom {
                tag::HTML => return self.in_body(token),
                tag::BODY => {
                    self.insert_html(start);
                    self.frameset_ok = false;
                    self.mode = Mode::InBody;
                }
                tag::FRAMESET => {
                    self.insert_html(start);
                    self.mode = Mode::InFrameset;
                }
                tag::BASE
                | tag::BASEFONT
                | tag::BGSOUND
                | tag::LINK
                | tag::META
                | tag::NOFRAMES
                | tag::SCRIPT
                | tag::STYLE
                | tag::TEMPLATE
                | tag::TITLE => {
                    let Some(head) = self.head else {
                        return Flow::Done;
                    };
                    if self.tree.ends[head] != self.tree.kinds.len() {
                        self.ensure_linked();
                    }
                    self.push_open(head);
                    self.in_head(token);
                    if let Some(depth) = self.stack.iter().position(|&node| node == head) {
                        self.remove_from_stack(depth);
                    }
                }
                tag::HEAD => {}
                _ => return self.leave_after_head(),
            },
            Token::End(tag::TEMPLATE) => return self.in_head(token),
            Token::End(tag::BODY | tag::HTML | tag::BR) | Token::Eof => {
                return self.leave_after_head();
            }
            Token::End(_) => {}
        }
        Flow::Done
    }

    fn leave_after_head(&mut self) -> Flow {
        self.insert_implied(tag::BODY);
        self.mode = Mode::InBody;
        Flow::Reprocess
    }

    fn text_mode(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Eof => {
                self.pop();
                self.mode = self.original;
                Flow::Reprocess
            }
            Token::End(_) => {
                self.pop();
                self.mode = self.original;
                Flow::Done
            }
            _ => Flow::Done,
        }
    }

    fn after_body(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Comment(span) => {
                let root = self.stack[0];
                self.insert_comment(
                    span,
                    Some(Place {
                        parent: root,
                        before: None,
                    }),
                );
            }
            Token::Doctype(..) | Token::Eof => {}
            Token::Start(start) if start.atom == tag::HTML => return self.in_body(token),
            Token::End(tag::HTML) => {
                if self.context.is_none() {
                    self.mode = Mode::AfterAfterBody;
                }
            }
            _ => {
                self.mode = Mode::InBody;
                return Flow::Reprocess;
            }
        }
        Flow::Done
    }

    fn in_frameset(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Comment(span) => self.insert_comment(span, None),
            Token::Start(start) => match start.atom {
                tag::HTML => return self.in_body(token),
                tag::FRAMESET => {
                    self.insert_html(start);
                }
                tag::FRAME => self.insert_void(start, Namespace::Html),
                tag::NOFRAMES => return self.in_head(token),
                _ => {}
            },
            Token::End(tag::FRAMESET) => {
                if self.stack.len() > 1 {
                    self.pop();
                    if self.context.is_none() && !self.current_is(tag::FRAMESET) {
                        self.mode = Mode::AfterFrameset;
                    }
                }
            }
            _ => {}
        }
        Flow::Done
    }

    fn after_frameset(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Comment(span) => self.insert_comment(span, None),
            Token::Start(start) if start.atom == tag::HTML => return self.in_body(token),
            Token::Start(start) if start.atom == tag::NOFRAMES => return self.in_head(token),
            Token::End(tag::HTML) => self.mode = Mode::AfterAfterFrameset,
            _ => {}
        }
        Flow::Done
    }

    fn after_after_body(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Comment(span) => self.document_comment(span),
            Token::Doctype(..) | Token::Eof => {}
            Token::Start(start) if start.atom == tag::HTML => return self.in_body(token),
            _ => {
                self.mode = Mode::InBody;
                return Flow::Reprocess;
            }
        }
        Flow::Done
    }

    fn after_after_frameset(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Comment(span) => self.document_comment(span),
            Token::Start(start) if start.atom == tag::HTML => return self.in_body(token),
            Token::Start(start) if start.atom == tag::NOFRAMES => return self.in_head(token),
            _ => {}
        }
        Flow::Done
    }
}

/// Length of the leading run of HTML whitespace.
pub(crate) fn leading_space(text: &str) -> usize {
    text.bytes().take_while(|&byte| is_space(byte)).count()
}

/// Length of the leading run of non-whitespace.
fn non_space(text: &str) -> usize {
    text.bytes().take_while(|&byte| !is_space(byte)).count()
}
