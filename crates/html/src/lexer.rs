//! The tokenizer: a state machine whose states are stop sets. Tokens go straight to the
//! tree builder, which answers with the content state to continue in.

use std::borrow::Cow;

use engine::{Atom, ClassSet, Cursor, Interner, Key, Source, Span, Workspace, classes};

use crate::{
    doctype::Doctype,
    document::Tree,
    entities::{self, Context},
    names::Names,
    tags::{ATTRS, TAGS, attr},
    tree::{Builder, Content, FragmentContext, StartTag},
};

classes! {
    /// Bytes the HTML tokenizer stops on.
    HtmlByte {
        Lt = b'<',
        Gt = b'>',
        Quote = b'"' | b'\'',
        Slash = b'/',
        Space = b' ' | b'\t' | b'\n' | 0x0c,
        Irregular = b'&' | b'\r' | 0,
    }
}

const DATA: ClassSet<HtmlByte> = HtmlByte::Lt.union(HtmlByte::Irregular);
const TAG_NAME: ClassSet<HtmlByte> = HtmlByte::Space
    .union(HtmlByte::Irregular)
    .union(HtmlByte::Slash)
    .union(HtmlByte::Gt);
const QUOTED: ClassSet<HtmlByte> = HtmlByte::Quote.union(HtmlByte::Irregular);
const UNQUOTED: ClassSet<HtmlByte> = HtmlByte::Space
    .union(HtmlByte::Irregular)
    .union(HtmlByte::Gt);
const CLOSING: ClassSet<HtmlByte> = HtmlByte::Gt;
/// Setting bit 5 lowercases ASCII letters and leaves the letters of raw-text tag names exact.
const FOLD: u64 = 0x2020_2020_2020_2020;

/// States of the script data escape machinery after `<!--`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Escape {
    Escaped,
    Dash,
    DashDash,
    Double,
    DoubleDash,
    DoubleDashDash,
}

/// Tokenizes `source` into `tree`.
pub(crate) fn run(
    source: &Source,
    tree: &mut Tree,
    workspace: &mut Workspace,
    scripting: bool,
    context: Option<FragmentContext>,
) {
    let builder = Builder::new(tree, source, workspace, scripting, context);
    let content = builder.initial_content();
    let mut lexer = Lexer {
        source,
        cursor: Cursor::new(source),
        builder,
        len: source.len(),
        text_start: 0,
        text_dirty: false,
        text_nul: false,
    };
    let start = lexer.content(content, 0, b"");
    lexer.text_start = start;
    lexer.data(start);
}

struct Lexer<'a> {
    source: &'a Source,
    cursor: Cursor<'a, HtmlByte>,
    builder: Builder<'a>,
    len: u32,
    text_start: u32,
    text_dirty: bool,
    text_nul: bool,
}

impl Lexer<'_> {
    /// DATA state: stops on `<`, `&`, carriage return and NUL.
    fn data(mut self, mut at: u32) {
        loop {
            at = self.cursor.seek(at, DATA);
            if at >= self.len {
                break;
            }
            match self.byte(at) {
                b'&' | b'\r' => {
                    self.text_dirty = true;
                    at += 1;
                }
                0 => {
                    self.text_nul = true;
                    at += 1;
                }
                _ => at = self.markup(at),
            }
        }
        self.flush_text(self.len);
        self.builder.eof();
    }

    /// Dispatches on the byte after `<`; anything that is not markup stays text.
    fn markup(&mut self, lt: u32) -> u32 {
        let resume = match self.byte(lt + 1) {
            byte if byte.is_ascii_alphabetic() => {
                self.flush_text(lt);
                self.tag(lt + 1, false)
            }
            b'/' => match self.byte(lt + 2) {
                byte if byte.is_ascii_alphabetic() => {
                    self.flush_text(lt);
                    self.tag(lt + 2, true)
                }
                b'>' => {
                    self.flush_text(lt);
                    lt + 3
                }
                _ if lt + 2 >= self.len => return lt + 2,
                _ => {
                    self.flush_text(lt);
                    self.bogus_comment(lt + 2)
                }
            },
            b'!' => {
                self.flush_text(lt);
                self.declaration(lt + 2)
            }
            b'?' => {
                self.flush_text(lt);
                self.bogus_comment(lt + 1)
            }
            _ => return lt + 1,
        };
        self.text_start = resume;
        self.text_dirty = false;
        self.text_nul = false;
        resume
    }

    /// TAG NAME and attribute states, then the builder on `>`.
    fn tag(&mut self, name_start: u32, closing: bool) -> u32 {
        let name_end = self.seek_name(name_start);
        let name = Span::new(name_start, name_end);
        let atom = self.tag_atom(name);
        let attribute_start = self.builder.tree.attribute_atoms.len();
        let mut bloom = 0;
        let Some((end, self_closing)) = self.attributes(name_end, attribute_start, &mut bloom)
        else {
            self.discard_attributes(attribute_start);
            return self.len;
        };
        if closing {
            self.discard_attributes(attribute_start);
            self.builder.end_tag(atom);
            return end;
        }
        let start = StartTag {
            atom,
            name,
            attributes: attribute_start..self.builder.tree.attribute_atoms.len(),
            bloom,
            self_closing,
        };
        match self.builder.start_tag(&start) {
            Content::Data => end,
            content => self.content(content, end, TAGS.name(atom).unwrap_or_default().as_bytes()),
        }
    }

    /// Runs a non-data content state from `from`, returning where data resumes.
    fn content(&mut self, content: Content, from: u32, name: &[u8]) -> u32 {
        match content {
            Content::Data => from,
            Content::RcData => self.raw_text(from, name, true),
            Content::RawText => self.raw_text(from, name, false),
            Content::ScriptData => self.script_data(from, from, name),
            Content::PlainText => {
                self.raw_node(from, self.len, false);
                self.len
            }
        }
    }

    /// Seeks the end of a name, stepping over `&` and NUL, which belong to the name.
    fn seek_name(&mut self, from: u32) -> u32 {
        let mut at = from;
        loop {
            at = self.cursor.seek(at, TAG_NAME);
            if at >= self.len || !matches!(self.byte(at), b'&' | 0) {
                return at;
            }
            at += 1;
        }
    }

    /// Attribute names are short, so a byte loop finds their end.
    fn attribute_name_end(&self, mut at: u32) -> u32 {
        while at < self.len
            && !matches!(
                self.byte(at),
                b' ' | b'\t' | b'\n' | b'\r' | 0x0c | b'/' | b'>' | b'='
            )
        {
            at += 1;
        }
        at
    }

    fn discard_attributes(&mut self, start: u32) {
        let tree = &mut *self.builder.tree;
        tree.attribute_atoms.truncate(start);
        tree.attribute_names.truncate(start);
        tree.attribute_values.truncate(start);
    }

    /// Returns the offset after `>` and whether the tag ended with `/>`, or `None` when the
    /// input ends inside the tag.
    fn attributes(&mut self, from: u32, start: u32, bloom: &mut u32) -> Option<(u32, bool)> {
        let mut at = from;
        loop {
            at = self.skip_space(at);
            match self.byte(at) {
                b'>' => return Some((at + 1, false)),
                b'/' if self.byte(at + 1) == b'>' => return Some((at + 2, true)),
                b'/' => {
                    at += 1;
                    continue;
                }
                _ if at >= self.len => return None,
                _ => {}
            }
            let name_end = self.attribute_name_end(at + 1);
            let name = Span::new(at, name_end);
            at = self.skip_space(name_end);
            let mut value = Span::new(at, at);
            if self.byte(at) == b'=' {
                (value, at) = self.value(self.skip_space(at + 1))?;
            }
            self.attribute(name, value, start, bloom);
        }
    }

    /// Attribute value states: quoted values stop on quotes, `&`, CR and NUL; unquoted ones
    /// also on whitespace and `>`.
    fn value(&mut self, at: u32) -> Option<(Span, u32)> {
        let quote = self.byte(at);
        let quoted = quote == b'"' || quote == b'\'';
        let start = if quoted { at + 1 } else { at };
        let stop = if quoted { QUOTED } else { UNQUOTED };
        let mut dirty = false;
        let mut at = start;
        loop {
            at = self.cursor.seek(at, stop);
            if at >= self.len {
                return if quoted {
                    None
                } else {
                    Some((Span::new(start, at).with_dirty(dirty), at))
                };
            }
            let byte = self.byte(at);
            if byte == b'&' || byte == 0 || (quoted && byte == b'\r') {
                dirty = true;
                at += 1;
            } else if quoted && byte != quote {
                at += 1;
            } else {
                let value = Span::new(start, at).with_dirty(dirty);
                return Some((value, at + u32::from(quoted)));
            }
        }
    }

    /// Appends an attribute unless the tag already has one of the same name.
    fn attribute(&mut self, name: Span, value: Span, start: u32, bloom: &mut u32) {
        let atom = self.attribute_atom(name);
        let tree = &mut *self.builder.tree;
        if tree.attribute_atoms.as_slice()[start as usize..].contains(&atom.0) {
            return;
        }
        tree.attribute_atoms.push(atom.0);
        tree.attribute_names.push(name);
        tree.attribute_values.push(value);
        if atom == attr::CLASS {
            *bloom |= self.class_bloom(value);
        } else if atom == attr::ID {
            *bloom |= Key::from_bytes(self.decoded(value).as_bytes(), false).id_bloom();
        }
    }

    fn class_bloom(&self, value: Span) -> u32 {
        self.decoded(value)
            .split_ascii_whitespace()
            .fold(0, |bloom, class| {
                bloom | Key::from_bytes(class.as_bytes(), false).class_bloom()
            })
    }

    fn decoded(&self, value: Span) -> Cow<'_, str> {
        let text = self.source.text(value);
        if value.is_dirty() {
            entities::decode(text, Context::Attribute)
        } else {
            text.into()
        }
    }

    /// RAWTEXT and RCDATA states: stop only on `<` and check for the appropriate end tag with
    /// one eight-byte case-folded compare.
    fn raw_text(&mut self, from: u32, name: &[u8], rcdata: bool) -> u32 {
        let mut at = from;
        loop {
            at = self.cursor.seek(at, HtmlByte::Lt);
            if at >= self.len || self.ends_raw_text(at, name) {
                let end = at.min(self.len);
                self.raw_node(from, end, rcdata);
                return end;
            }
            at += 1;
        }
    }

    /// SCRIPT DATA state from `at`, for a script element whose content starts at `from`.
    fn script_data(&mut self, from: u32, mut at: u32, name: &[u8]) -> u32 {
        loop {
            at = self.cursor.seek(at, HtmlByte::Lt);
            if at >= self.len || self.ends_raw_text(at, name) {
                let end = at.min(self.len);
                self.raw_node(from, end, false);
                return end;
            }
            if self.source.slice(at, at + 4) == b"<!--" {
                return self.script_escaped(from, at + 4, name);
            }
            at += 1;
        }
    }

    /// The escaped and double-escaped script data states, entered after `<!--`.
    fn script_escaped(&mut self, from: u32, mut at: u32, name: &[u8]) -> u32 {
        let mut state = Escape::DashDash;
        while at < self.len {
            let byte = self.byte(at);
            let double = matches!(
                state,
                Escape::Double | Escape::DoubleDash | Escape::DoubleDashDash
            );
            state = match (byte, state) {
                (b'-', Escape::Escaped) => Escape::Dash,
                (b'-', Escape::Dash | Escape::DashDash) => Escape::DashDash,
                (b'-', Escape::Double) => Escape::DoubleDash,
                (b'-', Escape::DoubleDash | Escape::DoubleDashDash) => Escape::DoubleDashDash,
                (b'>', Escape::DashDash | Escape::DoubleDashDash) => {
                    return self.script_data(from, at + 1, name);
                }
                (b'<', _) if !double => {
                    if self.ends_raw_text(at, name) {
                        self.raw_node(from, at, false);
                        return at;
                    }
                    if self.script_name_at(at + 1) {
                        at += 7;
                        state = Escape::Double;
                        continue;
                    }
                    Escape::Escaped
                }
                (b'<', _) => {
                    if self.byte(at + 1) == b'/' && self.script_name_at(at + 2) {
                        at += 8;
                        state = Escape::Escaped;
                        continue;
                    }
                    Escape::Double
                }
                _ if double => Escape::Double,
                _ => Escape::Escaped,
            };
            at += 1;
        }
        self.raw_node(from, self.len, false);
        self.len
    }

    /// Reports whether `script` followed by whitespace, `/` or `>` starts at `at`.
    fn script_name_at(&self, at: u32) -> bool {
        self.source
            .slice(at, at + 6)
            .eq_ignore_ascii_case(b"script")
            && matches!(
                self.byte(at + 6),
                b'\t' | b'\n' | b'\r' | 0x0c | b' ' | b'/' | b'>'
            )
    }

    fn ends_raw_text(&self, lt: u32, name: &[u8]) -> bool {
        if name.is_empty() || self.byte(lt + 1) != b'/' {
            return false;
        }
        let len = name.len().min(8);
        let expected = name[..len]
            .iter()
            .rev()
            .fold(0u64, |bytes, &byte| bytes << 8 | u64::from(byte));
        let mask = u64::MAX >> (64 - 8 * len as u32);
        let probe = self.source.load_u64(lt + 2) | FOLD;
        let after = lt + 2 + name.len() as u32;
        after < self.len
            && probe & mask == expected
            && self
                .source
                .slice(lt + 10, after.max(lt + 10))
                .eq_ignore_ascii_case(&name[len..])
            && matches!(
                self.byte(after),
                b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r' | 0x0c
            )
    }

    fn raw_node(&mut self, start: u32, end: u32, rcdata: bool) {
        if end > start {
            self.builder.raw_text(Span::new(start, end), rcdata);
        }
    }

    /// Handles `<!`: comments, doctypes, CDATA in foreign content, and bogus comments.
    fn declaration(&mut self, at: u32) -> u32 {
        if self.source.slice(at, at + 2) == b"--" {
            return self.comment(at + 2);
        }
        if self
            .source
            .slice(at, at + 7)
            .eq_ignore_ascii_case(b"doctype")
        {
            return self.doctype(at + 7);
        }
        if self.builder.in_foreign() && self.source.slice(at, at + 7) == b"[CDATA[" {
            return self.cdata(at + 7);
        }
        self.bogus_comment(at)
    }

    /// COMMENT state: stops on `>` and accepts it after `--` or `--!`.
    fn comment(&mut self, start: u32) -> u32 {
        for (prefix, consumed) in [(&b">"[..], 1), (b"->", 2)] {
            if self.source.slice(start, start + consumed) == prefix {
                self.builder.comment(Span::new(start, start));
                return start + consumed;
            }
        }
        let mut at = start;
        loop {
            at = self.cursor.seek(at, CLOSING);
            if at >= self.len {
                let mut end = self.len;
                for suffix in [&b"--!"[..], b"--", b"-"] {
                    let len = suffix.len() as u32;
                    if end >= start + len && self.source.slice(end - len, end) == suffix {
                        end -= len;
                        break;
                    }
                }
                self.builder.comment(Span::new(start, end));
                return self.len;
            }
            for terminator in [&b"--"[..], b"--!"] {
                let len = terminator.len() as u32;
                if at >= start + len && self.source.slice(at - len, at) == terminator {
                    self.builder.comment(Span::new(start, at - len));
                    return at + 1;
                }
            }
            at += 1;
        }
    }

    fn doctype(&mut self, start: u32) -> u32 {
        let end = self.cursor.seek(start, CLOSING);
        let closed = end < self.len;
        let doctype = Doctype::parse(self.source.text(Span::new(start, end)), closed);
        let content = self.skip_space(start).min(end);
        let trimmed = self.source.slice(content, end).trim_ascii_end().len() as u32;
        self.builder
            .doctype(Span::new(content, content + trimmed), &doctype);
        (end + 1).min(self.len)
    }

    fn bogus_comment(&mut self, start: u32) -> u32 {
        let end = self.cursor.seek(start, CLOSING);
        self.builder.comment(Span::new(start, end));
        (end + 1).min(self.len)
    }

    /// CDATA section: character data with newlines normalized and no references.
    fn cdata(&mut self, start: u32) -> u32 {
        let mut at = start;
        let end = loop {
            at = self.cursor.seek(at, CLOSING);
            if at >= self.len {
                break self.len;
            }
            if at >= start + 2 && self.source.slice(at - 2, at) == b"]]" {
                break at - 2;
            }
            at += 1;
        };
        let text = self
            .source
            .text(Span::new(start, end))
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        self.builder.chars(&text, None);
        (end + 3).min(self.len)
    }

    fn flush_text(&mut self, end: u32) {
        if end > self.text_start {
            let span = Span::new(self.text_start, end).with_dirty(self.text_dirty);
            self.builder.characters(span, self.text_nul);
        }
    }

    fn tag_atom(&mut self, name: Span) -> Atom {
        let key = Key::at(self.source, name.start(), name.end(), true);
        let bytes = self.source.slice(name.start(), name.end());
        if let Some(atom) = TAGS.lookup(&key, bytes) {
            return atom;
        }
        let tree = &mut *self.builder.tree;
        intern(
            &mut tree.tag_interner,
            &mut tree.tag_names,
            self.source,
            name,
            key,
        )
    }

    fn attribute_atom(&mut self, name: Span) -> Atom {
        let key = Key::at(self.source, name.start(), name.end(), true);
        let bytes = self.source.slice(name.start(), name.end());
        if let Some(atom) = ATTRS.lookup(&key, bytes) {
            return atom;
        }
        let tree = &mut *self.builder.tree;
        intern(
            &mut tree.attribute_interner,
            &mut tree.attribute_names_lower,
            self.source,
            name,
            key,
        )
    }

    #[inline]
    fn skip_space(&self, mut at: u32) -> u32 {
        while matches!(self.byte(at), b' ' | b'\t' | b'\n' | b'\r' | 0x0c) {
            at += 1;
        }
        at
    }

    #[inline]
    fn byte(&self, at: u32) -> u8 {
        self.source.byte(at)
    }
}

/// Interns a dynamic name, recording its lowercase form the first time it is seen.
fn intern(
    interner: &mut Interner,
    names: &mut Names,
    source: &Source,
    name: Span,
    key: Key,
) -> Atom {
    let known = interner.len();
    let atom = interner.intern(source, name, key, true);
    if interner.len() > known {
        names.push(source.text(name));
    }
    atom
}
