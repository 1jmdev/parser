//! The "in body" insertion mode.

use engine::Atom;

use crate::{
    doctype::QuirksMode,
    node::Namespace,
    rules::{CLOSES_P, FORMATTING, HEADING},
    tags::{attr, tag},
    tree::{
        builder::{Builder, Content, Flow, Mode, Scope, StartTag},
        modes::Token,
    },
};

/// End tags that close their element in default scope after generating implied end tags.
const BLOCK_ENDS: [Atom; 28] = [
    tag::ADDRESS,
    tag::ARTICLE,
    tag::ASIDE,
    tag::BLOCKQUOTE,
    tag::BUTTON,
    tag::CENTER,
    tag::DETAILS,
    tag::DIALOG,
    tag::DIR,
    tag::DIV,
    tag::DL,
    tag::FIELDSET,
    tag::FIGCAPTION,
    tag::FIGURE,
    tag::FOOTER,
    tag::HEADER,
    tag::HGROUP,
    tag::LISTING,
    tag::MAIN,
    tag::MENU,
    tag::NAV,
    tag::OL,
    tag::PRE,
    tag::SEARCH,
    tag::SECTION,
    tag::SELECT,
    tag::SUMMARY,
    tag::UL,
];

impl Builder<'_> {
    pub(crate) fn in_body(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Comment(span) => self.insert_comment(span, None),
            Token::Doctype(..) => {}
            Token::Start(start) => return self.body_start(start),
            Token::End(atom) => return self.body_end(atom),
            Token::Eof => {
                if !self.templates.is_empty() {
                    return self.in_template(token);
                }
            }
        }
        Flow::Done
    }

    pub(crate) fn body_start(&mut self, start: &StartTag) -> Flow {
        let atom = start.atom;
        let flags = crate::rules::of(atom);
        match atom {
            tag::HTML => {
                if !self.template_open() {
                    let root = self.stack[0];
                    self.merge_attributes(root, start.attributes.clone());
                }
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
            | tag::TITLE => return self.in_head(Token::Start(start)),
            tag::BODY => {
                if self.stack.len() > 1
                    && self.is(self.stack[1], tag::BODY)
                    && !self.template_open()
                {
                    self.frameset_ok = false;
                    let body = self.stack[1];
                    self.merge_attributes(body, start.attributes.clone());
                }
            }
            tag::FRAMESET => {
                if self.stack.len() > 1 && self.is(self.stack[1], tag::BODY) && self.frameset_ok {
                    let body = self.stack[1];
                    self.detach(body);
                    while self.stack.len() > 1 {
                        self.pop();
                    }
                    self.insert_html(start);
                    self.mode = Mode::InFrameset;
                }
            }
            _ if flags & CLOSES_P != 0 => {
                self.close_p_in_button_scope();
                self.insert_html(start);
            }
            _ if flags & HEADING != 0 => {
                self.close_p_in_button_scope();
                if self
                    .current()
                    .is_some_and(|node| self.has_flags(node, HEADING))
                {
                    self.pop();
                }
                self.insert_html(start);
            }
            tag::PRE | tag::LISTING => {
                self.close_p_in_button_scope();
                self.insert_html(start);
                self.skip_newline = true;
                self.frameset_ok = false;
            }
            tag::FORM => {
                let template = self.template_open();
                if self.form.is_none() || template {
                    self.close_p_in_button_scope();
                    let node = self.insert_html(start);
                    if !template {
                        self.form = Some(node);
                    }
                }
            }
            tag::LI => {
                self.frameset_ok = false;
                self.close_list_item(&[tag::LI]);
                self.close_p_in_button_scope();
                self.insert_html(start);
            }
            tag::DD | tag::DT => {
                self.frameset_ok = false;
                self.close_list_item(&[tag::DD, tag::DT]);
                self.close_p_in_button_scope();
                self.insert_html(start);
            }
            tag::PLAINTEXT => {
                self.close_p_in_button_scope();
                self.insert_html(start);
                self.switch(Content::PlainText);
            }
            tag::BUTTON => {
                if self.in_scope(tag::BUTTON, Scope::Default) {
                    self.generate_implied(None);
                    self.pop_until(tag::BUTTON);
                }
                self.reconstruct();
                self.insert_html(start);
                self.frameset_ok = false;
            }
            tag::A => {
                if let Some(index) = self.formatting_after_marker(tag::A) {
                    let node = self.formatting[index].expect("entries after a marker are elements");
                    self.adoption(tag::A);
                    self.remove_formatting(node);
                    if let Some(depth) = self.stack.iter().position(|&open| open == node) {
                        self.remove_from_stack(depth);
                    }
                }
                self.reconstruct();
                let node = self.insert_html(start);
                self.push_formatting(node);
            }
            tag::NOBR => {
                self.reconstruct();
                if self.in_scope(tag::NOBR, Scope::Default) {
                    if !self.adoption(tag::NOBR) {
                        self.any_other_end(tag::NOBR);
                    }
                    self.reconstruct();
                }
                let node = self.insert_html(start);
                self.push_formatting(node);
            }
            _ if flags & FORMATTING != 0 => {
                self.reconstruct();
                let node = self.insert_html(start);
                self.push_formatting(node);
            }
            tag::APPLET | tag::MARQUEE | tag::OBJECT => {
                self.reconstruct();
                self.insert_html(start);
                self.push_marker();
                self.frameset_ok = false;
            }
            tag::TABLE => {
                if self.tree.quirks != QuirksMode::Quirks {
                    self.close_p_in_button_scope();
                }
                self.insert_html(start);
                self.frameset_ok = false;
                self.mode = Mode::InTable;
            }
            tag::AREA | tag::BR | tag::EMBED | tag::IMG | tag::KEYGEN | tag::WBR => {
                self.reconstruct();
                self.insert_void(start, Namespace::Html);
                self.frameset_ok = false;
            }
            tag::IMAGE => {
                let start = StartTag {
                    atom: tag::IMG,
                    ..start.clone()
                };
                return self.body_start(&start);
            }
            tag::INPUT => {
                if self.select_context() {
                    return Flow::Done;
                }
                if self.in_scope(tag::SELECT, Scope::Default) {
                    self.pop_until(tag::SELECT);
                }
                self.reconstruct();
                self.insert_void(start, Namespace::Html);
                if !self.hidden_input(start) {
                    self.frameset_ok = false;
                }
            }
            tag::PARAM | tag::SOURCE | tag::TRACK => self.insert_void(start, Namespace::Html),
            tag::HR => {
                self.close_p_in_button_scope();
                if self.in_scope(tag::SELECT, Scope::Default) {
                    self.generate_implied(None);
                }
                self.insert_void(start, Namespace::Html);
                self.frameset_ok = false;
            }
            tag::TEXTAREA => {
                self.insert_html(start);
                self.skip_newline = true;
                self.original = self.mode;
                self.frameset_ok = false;
                self.mode = Mode::Text;
                self.switch(Content::RcData);
            }
            tag::XMP => {
                self.close_p_in_button_scope();
                self.reconstruct();
                self.frameset_ok = false;
                let content = self.raw(start, Content::RawText);
                self.switch(content);
            }
            tag::IFRAME => {
                self.frameset_ok = false;
                let content = self.raw(start, Content::RawText);
                self.switch(content);
            }
            tag::NOEMBED => {
                let content = self.raw(start, Content::RawText);
                self.switch(content);
            }
            tag::NOSCRIPT if self.scripting => {
                let content = self.raw(start, Content::RawText);
                self.switch(content);
            }
            tag::SELECT => {
                if self.select_context() {
                    return Flow::Done;
                }
                if self.in_scope(tag::SELECT, Scope::Default) {
                    self.pop_until(tag::SELECT);
                    return Flow::Done;
                }
                self.reconstruct();
                self.insert_html(start);
                self.frameset_ok = false;
            }
            tag::OPTGROUP | tag::OPTION => {
                if self.in_scope(tag::SELECT, Scope::Default) {
                    self.generate_implied((atom == tag::OPTION).then_some(tag::OPTGROUP));
                } else if self.current_is(tag::OPTION) {
                    self.pop();
                }
                self.reconstruct();
                self.insert_html(start);
            }
            tag::SELECTEDCONTENT => {
                self.reconstruct();
                let node = self.insert_html(start);
                if self.selected_content.is_none() && self.in_scope(tag::SELECT, Scope::Default) {
                    self.selected_content = Some(node);
                }
            }
            tag::RB | tag::RTC => {
                if self.in_scope(tag::RUBY, Scope::Default) {
                    self.generate_implied(None);
                }
                self.insert_html(start);
            }
            tag::RP | tag::RT => {
                if self.in_scope(tag::RUBY, Scope::Default) {
                    self.generate_implied(Some(tag::RTC));
                }
                self.insert_html(start);
            }
            tag::MATH | tag::SVG => {
                self.reconstruct();
                let namespace = if atom == tag::MATH {
                    Namespace::MathMl
                } else {
                    Namespace::Svg
                };
                self.insert_element(start, namespace);
                if start.self_closing {
                    self.pop();
                }
            }
            tag::CAPTION
            | tag::COL
            | tag::COLGROUP
            | tag::FRAME
            | tag::HEAD
            | tag::TBODY
            | tag::TD
            | tag::TFOOT
            | tag::TH
            | tag::THEAD
            | tag::TR => {}
            _ => {
                self.reconstruct();
                self.insert_html(start);
            }
        }
        Flow::Done
    }

    pub(crate) fn body_end(&mut self, atom: Atom) -> Flow {
        match atom {
            tag::TEMPLATE => return self.in_head(Token::End(atom)),
            tag::BODY | tag::HTML => {
                if !self.in_scope(tag::BODY, Scope::Default) {
                    return Flow::Done;
                }
                self.mode = Mode::AfterBody;
                if atom == tag::HTML {
                    return Flow::Reprocess;
                }
            }
            _ if BLOCK_ENDS.contains(&atom) => {
                if self.in_scope(atom, Scope::Default) {
                    self.generate_implied(None);
                    self.pop_until(atom);
                }
            }
            tag::FORM => self.end_form(),
            tag::P => {
                if !self.in_scope(tag::P, Scope::Button) {
                    self.insert_implied(tag::P);
                }
                self.close_p();
            }
            tag::LI => {
                if self.in_scope(tag::LI, Scope::ListItem) {
                    self.generate_implied(Some(tag::LI));
                    self.pop_until(tag::LI);
                }
            }
            tag::DD | tag::DT => {
                if self.in_scope(atom, Scope::Default) {
                    self.generate_implied(Some(atom));
                    self.pop_until(atom);
                }
            }
            _ if crate::rules::of(atom) & HEADING != 0 => {
                if self.in_scope_where(Scope::Default, |builder, node| {
                    builder.has_flags(node, HEADING)
                }) {
                    self.generate_implied(None);
                    self.pop_until_any(&[tag::H1, tag::H2, tag::H3, tag::H4, tag::H5, tag::H6]);
                }
            }
            _ if crate::rules::of(atom) & FORMATTING != 0 => {
                if !self.adoption(atom) {
                    self.any_other_end(atom);
                }
            }
            tag::APPLET | tag::MARQUEE | tag::OBJECT => {
                if self.in_scope(atom, Scope::Default) {
                    self.generate_implied(None);
                    self.pop_until(atom);
                    self.clear_to_marker();
                }
            }
            tag::BR => {
                let start = self.implied(tag::BR);
                return self.body_start(&start);
            }
            _ => self.any_other_end(atom),
        }
        Flow::Done
    }

    fn end_form(&mut self) {
        if self.template_open() {
            if self.in_scope(tag::FORM, Scope::Default) {
                self.generate_implied(None);
                self.pop_until(tag::FORM);
            }
            return;
        }
        let Some(node) = self.form.take() else {
            return;
        };
        if !self.in_scope_where(Scope::Default, |_, open| open == node) {
            return;
        }
        self.generate_implied(None);
        if let Some(depth) = self.stack.iter().position(|&open| open == node) {
            self.remove_from_stack(depth);
        }
    }

    /// The "any other end tag" steps of the in-body mode.
    pub(crate) fn any_other_end(&mut self, atom: Atom) {
        for depth in (0..self.stack.len()).rev() {
            let node = self.stack[depth];
            if self.is(node, atom) {
                self.generate_implied(Some(atom));
                self.pop_until_node(node);
                return;
            }
            if self.is_special(node) {
                return;
            }
        }
    }

    /// Closes an open `li`, `dd` or `dt` before a new one, stopping at special elements
    /// other than `address`, `div` and `p`.
    fn close_list_item(&mut self, atoms: &[Atom]) {
        for depth in (0..self.stack.len()).rev() {
            let node = self.stack[depth];
            if let Some(&atom) = atoms.iter().find(|&&atom| self.is(node, atom)) {
                self.generate_implied(Some(atom));
                self.pop_until(atom);
                return;
            }
            if self.is_special(node)
                && !self.is(node, tag::ADDRESS)
                && !self.is(node, tag::DIV)
                && !self.is(node, tag::P)
            {
                return;
            }
        }
    }

    fn select_context(&self) -> bool {
        self.context.is_some_and(|context| {
            context.namespace == Namespace::Html && context.atom == tag::SELECT
        })
    }

    pub(crate) fn template_open(&self) -> bool {
        self.may_be_open(tag::TEMPLATE)
            && self.stack.iter().any(|&node| self.is(node, tag::TEMPLATE))
    }

    pub(crate) fn hidden_input(&self, start: &StartTag) -> bool {
        self.attribute(start.attributes.clone(), attr::TYPE)
            .is_some_and(|kind| kind.eq_ignore_ascii_case("hidden"))
    }
}
