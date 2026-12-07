//! Table, select and template insertion modes.

use engine::Atom;

use crate::{
    node::Namespace,
    tags::tag,
    tree::{
        builder::{Builder, Flow, Mode, Owned, Scope, Text},
        modes::Token,
    },
};

const TABLE_CONTEXT: [Atom; 3] = [tag::TABLE, tag::TEMPLATE, tag::HTML];
const BODY_CONTEXT: [Atom; 5] = [tag::TBODY, tag::TFOOT, tag::THEAD, tag::TEMPLATE, tag::HTML];
const ROW_CONTEXT: [Atom; 3] = [tag::TR, tag::TEMPLATE, tag::HTML];
const SECTIONS: [Atom; 3] = [tag::TBODY, tag::TFOOT, tag::THEAD];

impl Builder<'_> {
    pub(crate) fn in_table(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Comment(span) => self.insert_comment(span, None),
            Token::Doctype(..) => {}
            Token::Start(start) => match start.atom {
                tag::CAPTION => {
                    self.clear_to(&TABLE_CONTEXT);
                    self.push_marker();
                    self.insert_html(start);
                    self.mode = Mode::InCaption;
                }
                tag::COLGROUP => {
                    self.clear_to(&TABLE_CONTEXT);
                    self.insert_html(start);
                    self.mode = Mode::InColumnGroup;
                }
                tag::COL => {
                    self.clear_to(&TABLE_CONTEXT);
                    self.insert_implied(tag::COLGROUP);
                    self.mode = Mode::InColumnGroup;
                    return Flow::Reprocess;
                }
                tag::TBODY | tag::TFOOT | tag::THEAD => {
                    self.clear_to(&TABLE_CONTEXT);
                    self.insert_html(start);
                    self.mode = Mode::InTableBody;
                }
                tag::TD | tag::TH | tag::TR => {
                    self.clear_to(&TABLE_CONTEXT);
                    self.insert_implied(tag::TBODY);
                    self.mode = Mode::InTableBody;
                    return Flow::Reprocess;
                }
                tag::TABLE => {
                    if self.in_scope(tag::TABLE, Scope::Table) {
                        self.pop_until(tag::TABLE);
                        self.reset_mode();
                        return Flow::Reprocess;
                    }
                }
                tag::STYLE | tag::SCRIPT | tag::TEMPLATE => return self.in_head(token),
                tag::INPUT if self.hidden_input(start) => self.insert_void(start, Namespace::Html),
                tag::FORM => {
                    if !self.template_open() && self.form.is_none() {
                        let node = self.insert_html(start);
                        self.form = Some(node);
                        self.pop();
                    }
                }
                _ => return self.foster_in_body(token),
            },
            Token::End(tag::TABLE) => {
                if self.in_scope(tag::TABLE, Scope::Table) {
                    self.pop_until(tag::TABLE);
                    self.reset_mode();
                }
            }
            Token::End(
                tag::BODY
                | tag::CAPTION
                | tag::COL
                | tag::COLGROUP
                | tag::HTML
                | tag::TBODY
                | tag::TD
                | tag::TFOOT
                | tag::TH
                | tag::THEAD
                | tag::TR,
            ) => {}
            Token::End(tag::TEMPLATE) => return self.in_head(token),
            Token::Eof => return self.in_body(token),
            Token::End(_) => return self.foster_in_body(token),
        }
        Flow::Done
    }

    fn foster_in_body(&mut self, token: Token<'_>) -> Flow {
        self.foster = true;
        let flow = self.in_body(token);
        self.foster = false;
        flow
    }

    /// Flushes pending table character data, then reprocesses the token.
    pub(crate) fn in_table_text(&mut self, _token: Token<'_>) -> Flow {
        let pending = std::mem::take(&mut self.table_text);
        self.mode = self.original;
        if self.table_text_dirty {
            self.foster = true;
            for piece in &pending {
                let text = match piece {
                    Owned::Source(span) => self.source.text(*span).to_owned(),
                    Owned::Text(text) => text.clone(),
                };
                let origin = match piece {
                    Owned::Source(span) => Some(span.start()),
                    Owned::Text(_) => None,
                };
                let mut rest = text.as_str();
                let mut origin = origin;
                while !rest.is_empty() {
                    let used = self.body_chars(rest, origin);
                    rest = &rest[used..];
                    origin = origin.map(|origin| origin + used as u32);
                }
            }
            self.foster = false;
        } else {
            for piece in &pending {
                match piece {
                    Owned::Source(span) => self.insert_text(Text::Source(*span)),
                    Owned::Text(text) => self.insert_text(Text::Owned(text)),
                }
            }
        }
        self.table_text = pending;
        self.table_text.clear();
        Flow::Reprocess
    }

    pub(crate) fn in_caption(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::End(tag::CAPTION) => {
                self.close_caption();
                Flow::Done
            }
            Token::Start(start)
                if matches!(
                    start.atom,
                    tag::CAPTION
                        | tag::COL
                        | tag::COLGROUP
                        | tag::TBODY
                        | tag::TD
                        | tag::TFOOT
                        | tag::TH
                        | tag::THEAD
                        | tag::TR
                ) =>
            {
                self.close_caption_and_reprocess()
            }
            Token::End(tag::TABLE) => self.close_caption_and_reprocess(),
            Token::End(
                tag::BODY
                | tag::COL
                | tag::COLGROUP
                | tag::HTML
                | tag::TBODY
                | tag::TD
                | tag::TFOOT
                | tag::TH
                | tag::THEAD
                | tag::TR,
            ) => Flow::Done,
            _ => self.in_body(token),
        }
    }

    fn close_caption(&mut self) -> bool {
        if !self.in_scope(tag::CAPTION, Scope::Table) {
            return false;
        }
        self.generate_implied(None);
        self.pop_until(tag::CAPTION);
        self.clear_to_marker();
        self.mode = Mode::InTable;
        true
    }

    fn close_caption_and_reprocess(&mut self) -> Flow {
        match self.close_caption() {
            true => Flow::Reprocess,
            false => Flow::Done,
        }
    }

    pub(crate) fn in_column_group(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Comment(span) => self.insert_comment(span, None),
            Token::Doctype(..) => {}
            Token::Start(start) if start.atom == tag::HTML => return self.in_body(token),
            Token::Start(start) if start.atom == tag::COL => {
                self.insert_void(start, Namespace::Html)
            }
            Token::End(tag::COLGROUP) => {
                if self.current_is(tag::COLGROUP) {
                    self.pop();
                    self.mode = Mode::InTable;
                }
            }
            Token::End(tag::COL) => {}
            Token::Start(start) if start.atom == tag::TEMPLATE => return self.in_head(token),
            Token::End(tag::TEMPLATE) => return self.in_head(token),
            Token::Eof => return self.in_body(token),
            _ => {
                if self.current_is(tag::COLGROUP) {
                    self.pop();
                    self.mode = Mode::InTable;
                    return Flow::Reprocess;
                }
            }
        }
        Flow::Done
    }

    pub(crate) fn in_table_body(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Start(start) if start.atom == tag::TR => {
                self.clear_to(&BODY_CONTEXT);
                self.insert_html(start);
                self.mode = Mode::InRow;
                Flow::Done
            }
            Token::Start(start) if matches!(start.atom, tag::TH | tag::TD) => {
                self.clear_to(&BODY_CONTEXT);
                self.insert_implied(tag::TR);
                self.mode = Mode::InRow;
                Flow::Reprocess
            }
            Token::End(atom) if SECTIONS.contains(&atom) => {
                if self.in_scope(atom, Scope::Table) {
                    self.clear_to(&BODY_CONTEXT);
                    self.pop();
                    self.mode = Mode::InTable;
                }
                Flow::Done
            }
            Token::Start(start)
                if matches!(
                    start.atom,
                    tag::CAPTION | tag::COL | tag::COLGROUP | tag::TBODY | tag::TFOOT | tag::THEAD
                ) =>
            {
                self.leave_table_body()
            }
            Token::End(tag::TABLE) => self.leave_table_body(),
            Token::End(
                tag::BODY
                | tag::CAPTION
                | tag::COL
                | tag::COLGROUP
                | tag::HTML
                | tag::TD
                | tag::TH
                | tag::TR,
            ) => Flow::Done,
            _ => self.in_table(token),
        }
    }

    fn leave_table_body(&mut self) -> Flow {
        if !SECTIONS
            .iter()
            .any(|&atom| self.in_scope(atom, Scope::Table))
        {
            return Flow::Done;
        }
        self.clear_to(&BODY_CONTEXT);
        self.pop();
        self.mode = Mode::InTable;
        Flow::Reprocess
    }

    pub(crate) fn in_row(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Start(start) if matches!(start.atom, tag::TH | tag::TD) => {
                self.clear_to(&ROW_CONTEXT);
                self.insert_html(start);
                self.mode = Mode::InCell;
                self.push_marker();
                Flow::Done
            }
            Token::End(tag::TR) => {
                self.close_row();
                Flow::Done
            }
            Token::Start(start)
                if matches!(
                    start.atom,
                    tag::CAPTION
                        | tag::COL
                        | tag::COLGROUP
                        | tag::TBODY
                        | tag::TFOOT
                        | tag::THEAD
                        | tag::TR
                ) =>
            {
                self.close_row_and_reprocess()
            }
            Token::End(tag::TABLE) => self.close_row_and_reprocess(),
            Token::End(atom) if SECTIONS.contains(&atom) => {
                if !self.in_scope(atom, Scope::Table) {
                    return Flow::Done;
                }
                self.close_row_and_reprocess()
            }
            Token::End(
                tag::BODY | tag::CAPTION | tag::COL | tag::COLGROUP | tag::HTML | tag::TD | tag::TH,
            ) => Flow::Done,
            _ => self.in_table(token),
        }
    }

    fn close_row(&mut self) -> bool {
        if !self.in_scope(tag::TR, Scope::Table) {
            return false;
        }
        self.clear_to(&ROW_CONTEXT);
        self.pop();
        self.mode = Mode::InTableBody;
        true
    }

    fn close_row_and_reprocess(&mut self) -> Flow {
        match self.close_row() {
            true => Flow::Reprocess,
            false => Flow::Done,
        }
    }

    pub(crate) fn in_cell(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::End(atom @ (tag::TD | tag::TH)) => {
                if self.in_scope(atom, Scope::Table) {
                    self.generate_implied(None);
                    self.pop_until(atom);
                    self.clear_to_marker();
                    self.mode = Mode::InRow;
                }
                Flow::Done
            }
            Token::Start(start)
                if matches!(
                    start.atom,
                    tag::CAPTION
                        | tag::COL
                        | tag::COLGROUP
                        | tag::TBODY
                        | tag::TD
                        | tag::TFOOT
                        | tag::TH
                        | tag::THEAD
                        | tag::TR
                ) =>
            {
                if !self.in_scope(tag::TD, Scope::Table) && !self.in_scope(tag::TH, Scope::Table) {
                    return Flow::Done;
                }
                self.close_cell();
                Flow::Reprocess
            }
            Token::End(tag::BODY | tag::CAPTION | tag::COL | tag::COLGROUP | tag::HTML) => {
                Flow::Done
            }
            Token::End(atom @ (tag::TABLE | tag::TBODY | tag::TFOOT | tag::THEAD | tag::TR)) => {
                if !self.in_scope(atom, Scope::Table) {
                    return Flow::Done;
                }
                self.close_cell();
                Flow::Reprocess
            }
            _ => self.in_body(token),
        }
    }

    fn close_cell(&mut self) {
        self.generate_implied(None);
        self.pop_until_any(&[tag::TD, tag::TH]);
        self.clear_to_marker();
        self.mode = Mode::InRow;
    }

    pub(crate) fn in_template(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Comment(_) | Token::Doctype(..) => self.in_body(token),
            Token::Start(start) => {
                let next = match start.atom {
                    tag::BASE
                    | tag::BASEFONT
                    | tag::BGSOUND
                    | tag::LINK
                    | tag::META
                    | tag::NOFRAMES
                    | tag::SCRIPT
                    | tag::STYLE
                    | tag::TEMPLATE
                    | tag::TITLE => return self.in_head(token),
                    tag::CAPTION | tag::COLGROUP | tag::TBODY | tag::TFOOT | tag::THEAD => {
                        Mode::InTable
                    }
                    tag::COL => Mode::InColumnGroup,
                    tag::TR => Mode::InTableBody,
                    tag::TD | tag::TH => Mode::InRow,
                    _ => Mode::InBody,
                };
                self.templates.pop();
                self.templates.push(next);
                self.mode = next;
                Flow::Reprocess
            }
            Token::End(tag::TEMPLATE) => self.in_head(token),
            Token::End(_) => Flow::Done,
            Token::Eof => {
                if !self.template_open() {
                    return Flow::Done;
                }
                self.pop_until(tag::TEMPLATE);
                self.clear_to_marker();
                self.templates.pop();
                self.reset_mode();
                Flow::Reprocess
            }
        }
    }
}
