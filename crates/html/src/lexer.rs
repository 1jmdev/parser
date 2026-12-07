//! The lexer: a state machine whose states are stop sets, fused with the builder so tags go
//! straight into the tape on `>`.

use std::borrow::Cow;

use engine::{ClassSet, Cursor, Key, Source, Span, Workspace, classes};

use crate::{
    builder::{Builder, Opened, StartTag},
    document::Tree,
    entities::{self, Context},
    node::NodeKind,
    rules::{self, PLAINTEXT, RAWTEXT, RCDATA},
    tags::{ATTRS, TAGS, attr},
};

classes! {
    /// Bytes the HTML lexer stops on.
    HtmlByte {
        Lt = b'<',
        Gt = b'>',
        Amp = b'&',
        Quote = b'"' | b'\'',
        Eq = b'=',
        Slash = b'/',
        Space = b' ' | b'\t' | b'\n' | b'\r' | 0x0c,
    }
}

const DATA: ClassSet<HtmlByte> = HtmlByte::Lt.union(HtmlByte::Amp);
const TAG_NAME: ClassSet<HtmlByte> = HtmlByte::Space.union(HtmlByte::Slash).union(HtmlByte::Gt);
const ATTRIBUTE_NAME: ClassSet<HtmlByte> = TAG_NAME.union(HtmlByte::Eq);
const QUOTED: ClassSet<HtmlByte> = HtmlByte::Quote.union(HtmlByte::Amp);
const UNQUOTED: ClassSet<HtmlByte> = HtmlByte::Space.union(HtmlByte::Gt).union(HtmlByte::Amp);
const CLOSING: ClassSet<HtmlByte> = HtmlByte::Gt;
/// Setting bit 5 lowercases ASCII letters and leaves the letters of raw-text tag names exact.
const FOLD: u64 = 0x2020_2020_2020_2020;

/// Lexes `source` into `tree`.
pub(crate) fn run(source: &Source, tree: &mut Tree, workspace: &mut Workspace) {
    Lexer {
        source,
        cursor: Cursor::new(source),
        builder: Builder::new(tree, workspace, source.len()),
        len: source.len(),
        text_start: 0,
        text_dirty: false,
    }
    .data();
}

struct Lexer<'a> {
    source: &'a Source,
    cursor: Cursor<'a, HtmlByte>,
    builder: Builder<'a>,
    len: u32,
    text_start: u32,
    text_dirty: bool,
}

impl Lexer<'_> {
    /// DATA state: stops on `<` and `&`.
    fn data(mut self) {
        let mut at = 0;
        loop {
            at = self.cursor.seek(at, DATA);
            if at >= self.len {
                break;
            }
            if self.byte(at) == b'&' {
                self.text_dirty = true;
                at += 1;
            } else {
                at = self.markup(at);
            }
        }
        self.flush_text(self.len);
        self.builder.finish();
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
        resume
    }

    /// TAG NAME and ATTRS states, then the builder on `>`.
    fn tag(&mut self, name_start: u32, closing: bool) -> u32 {
        let name_end = self.cursor.seek(name_start, TAG_NAME);
        let name = Span::new(name_start, name_end);
        let atom = self.tag_atom(name);
        let attribute_start = self.builder.tree.attribute_atoms.len();
        let mut bloom = 0;
        let Some((end, self_closing)) = self.attributes(name_end, attribute_start, &mut bloom)
        else {
            self.builder.discard_attributes(attribute_start);
            return self.len;
        };
        if closing {
            self.builder.discard_attributes(attribute_start);
            self.builder.close(atom, name);
            return end;
        }
        let rule = rules::of(atom);
        let foreign = self.builder.in_foreign();
        let start = StartTag {
            atom,
            name,
            attribute_start,
            bloom,
            self_closing,
        };
        if self.builder.open(&start, rule) != Opened::Container || foreign {
            return end;
        }
        if rule.has(PLAINTEXT) {
            self.raw_node(end, self.len, false);
            return self.len;
        }
        if rule.has(RAWTEXT | RCDATA) {
            let name = TAGS.name(atom).unwrap_or_default().as_bytes();
            return self.raw_text(end, name, rule.has(RCDATA));
        }
        end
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
            let name_end = self.cursor.seek(at + 1, ATTRIBUTE_NAME);
            let name = Span::new(at, name_end);
            at = self.skip_space(name_end);
            let mut value = Span::new(at, at);
            if self.byte(at) == b'=' {
                (value, at) = self.value(self.skip_space(at + 1))?;
            }
            self.attribute(name, value, start, bloom);
        }
    }

    /// VALUE state: quoted values stop on quotes and `&`, unquoted ones on space, `>` and `&`.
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
                    Some((Span::new(start, at), at))
                };
            }
            let byte = self.byte(at);
            if byte == b'&' {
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

    /// RAW TEXT state: stops only on `<` (and `&` for RCDATA) and checks for the end tag with
    /// one eight-byte case-folded compare.
    fn raw_text(&mut self, from: u32, name: &[u8], rcdata: bool) -> u32 {
        let stop = if rcdata { DATA } else { HtmlByte::Lt };
        let mut dirty = false;
        let mut at = from;
        loop {
            at = self.cursor.seek(at, stop);
            if at >= self.len {
                self.raw_node(from, self.len, dirty);
                return self.len;
            }
            if self.byte(at) == b'&' {
                dirty = true;
            } else if self.ends_raw_text(at, name) {
                self.raw_node(from, at, dirty);
                return at;
            }
            at += 1;
        }
    }

    fn ends_raw_text(&self, lt: u32, name: &[u8]) -> bool {
        if self.byte(lt + 1) != b'/' {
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
        probe & mask == expected
            && self
                .source
                .slice(lt + 10, after.max(lt + 10))
                .eq_ignore_ascii_case(&name[len..])
            && matches!(
                self.byte(after),
                b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r' | 0x0c | 0
            )
    }

    fn raw_node(&mut self, start: u32, end: u32, dirty: bool) {
        if end > start {
            self.builder
                .leaf(NodeKind::Text, Span::new(start, end).with_dirty(dirty));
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
                self.builder
                    .leaf(NodeKind::Comment, Span::new(start, start));
                return start + consumed;
            }
        }
        let mut at = start;
        loop {
            at = self.cursor.seek(at, CLOSING);
            if at >= self.len {
                self.builder
                    .leaf(NodeKind::Comment, Span::new(start, self.len));
                return self.len;
            }
            for terminator in [&b"--"[..], b"--!"] {
                let len = terminator.len() as u32;
                if at >= start + len && self.source.slice(at - len, at) == terminator {
                    self.builder
                        .leaf(NodeKind::Comment, Span::new(start, at - len));
                    return at + 1;
                }
            }
            at += 1;
        }
    }

    fn doctype(&mut self, start: u32) -> u32 {
        let end = self.cursor.seek(start, CLOSING);
        let content = self.skip_space(start).min(end);
        let trimmed = self.source.slice(content, end).trim_ascii_end().len() as u32;
        self.builder
            .leaf(NodeKind::Doctype, Span::new(content, content + trimmed));
        (end + 1).min(self.len)
    }

    fn bogus_comment(&mut self, start: u32) -> u32 {
        let end = self.cursor.seek(start, CLOSING);
        self.builder.leaf(NodeKind::Comment, Span::new(start, end));
        (end + 1).min(self.len)
    }

    fn cdata(&mut self, start: u32) -> u32 {
        let mut at = start;
        loop {
            at = self.cursor.seek(at, CLOSING);
            if at >= self.len {
                self.raw_node(start, self.len, false);
                return self.len;
            }
            if at >= start + 2 && self.source.slice(at - 2, at) == b"]]" {
                self.raw_node(start, at - 2, false);
                return at + 1;
            }
            at += 1;
        }
    }

    fn flush_text(&mut self, end: u32) {
        if end > self.text_start {
            let span = Span::new(self.text_start, end).with_dirty(self.text_dirty);
            self.builder.leaf(NodeKind::Text, span);
        }
    }

    fn tag_atom(&mut self, name: Span) -> engine::Atom {
        let key = Key::at(self.source, name.start(), name.end(), true);
        let bytes = self.source.slice(name.start(), name.end());
        TAGS.lookup(&key, bytes).unwrap_or_else(|| {
            self.builder
                .tree
                .tag_interner
                .intern(self.source, name, key, true)
        })
    }

    fn attribute_atom(&mut self, name: Span) -> engine::Atom {
        let key = Key::at(self.source, name.start(), name.end(), true);
        let bytes = self.source.slice(name.start(), name.end());
        ATTRS.lookup(&key, bytes).unwrap_or_else(|| {
            self.builder
                .tree
                .attribute_interner
                .intern(self.source, name, key, true)
        })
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
