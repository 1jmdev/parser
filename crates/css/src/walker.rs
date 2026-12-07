//! Stage 2: walks the structural offsets and builds the rule and declaration tapes.
//!
//! `{` pushes a rule, `}` writes its end, and the bytes between `;`/`{` and `:` name a
//! declaration. Inside parentheses nothing is structural. Comment marks arrive in pairs and
//! only trim the edges of preludes, names and values.

use engine::{Atom, Key, Source, Span};

use crate::{
    names::{AT_RULES, PROPERTIES, at_rule},
    sheet::{NO_PARENT, OPEN, RuleKind, Tape},
};

/// Builds the tapes from the stage 1 offsets.
pub(crate) fn run(source: &Source, offsets: &[u32], tape: &mut Tape, stack: &mut Vec<u32>) {
    stack.clear();
    let mut walker = Walker {
        source,
        tape,
        stack,
        segment: 0,
        colon: None,
        depth: 0,
        comment: None,
        trail: None,
    };
    for &at in offsets {
        walker.step(at);
    }
    walker.finish();
}

struct Walker<'a> {
    source: &'a Source,
    tape: &'a mut Tape,
    stack: &'a mut Vec<u32>,
    /// Start of the current prelude or declaration.
    segment: u32,
    /// First top-level `:` of the current segment.
    colon: Option<u32>,
    depth: u32,
    /// Start of the comment being walked through.
    comment: Option<u32>,
    /// Start of the trailing run of comments and the offset after the last of them.
    trail: Option<(u32, u32)>,
}

impl Walker<'_> {
    fn step(&mut self, at: u32) {
        match self.source.byte(at) {
            b'/' => self.comment_mark(at),
            b'(' => self.depth += 1,
            b')' => self.depth = self.depth.saturating_sub(1),
            _ if self.depth > 0 => {}
            b':' => {
                self.colon.get_or_insert(at);
            }
            b';' => self.semicolon(at),
            b'{' => self.open(at),
            b'}' => self.close(at),
            _ => {}
        }
    }

    fn finish(&mut self) {
        let len = self.source.len();
        if let Some(start) = self.comment.take() {
            self.note_comment(start, len);
        }
        self.terminate(len);
        while !self.stack.is_empty() {
            self.close_top();
        }
    }

    fn comment_mark(&mut self, at: u32) {
        match self.comment.take() {
            None => self.comment = Some(at),
            Some(start) => self.note_comment(start, at + 1),
        }
    }

    fn note_comment(&mut self, start: u32, end: u32) {
        if self.is_blank(self.segment, start) {
            self.segment = end;
            self.trail = None;
            return;
        }
        self.trail = match self.trail {
            Some((trail, after)) if self.is_blank(after, start) => Some((trail, end)),
            _ => Some((start, end)),
        };
    }

    fn semicolon(&mut self, at: u32) {
        self.terminate(at);
        self.reset(at + 1);
    }

    /// Ends the current segment as a declaration or a block-less at-rule.
    fn terminate(&mut self, at: u32) {
        if let Some(colon) = self.colon
            && !self.stack.is_empty()
        {
            let name_start = self.skip_blank(self.segment, colon);
            if self.source.byte(name_start) != b'@' {
                self.declaration(name_start, colon, at);
                return;
            }
        }
        let (start, end) = self.bounds(at);
        if start < end && self.source.byte(start) == b'@' {
            let rule = self.push_rule(start, end);
            self.tape.declaration_ends[rule] = self.tape.properties.len();
            self.tape.rule_ends[rule] = rule + 1;
        }
    }

    fn open(&mut self, at: u32) {
        let (start, end) = self.bounds(at);
        self.close_nested_declarations();
        if let Some(&parent) = self.stack.last()
            && self.tape.declaration_ends[parent] == OPEN
        {
            self.tape.declaration_ends[parent] = self.tape.properties.len();
        }
        let rule = self.push_rule(start, end);
        self.stack.push(rule);
        self.reset(at + 1);
    }

    fn close(&mut self, at: u32) {
        if self.stack.is_empty() {
            self.reset(at + 1);
            return;
        }
        self.terminate(at);
        self.close_nested_declarations();
        self.close_top();
        self.reset(at + 1);
    }

    fn close_top(&mut self) {
        let Some(rule) = self.stack.pop() else {
            return;
        };
        if self.tape.declaration_ends[rule] == OPEN {
            self.tape.declaration_ends[rule] = self.tape.properties.len();
        }
        self.tape.rule_ends[rule] = self.tape.rule_kinds.len();
    }

    fn close_nested_declarations(&mut self) {
        if let Some(&top) = self.stack.last()
            && self.tape.rule_kinds[top] == RuleKind::NestedDeclarations as u8
        {
            self.close_top();
        }
    }

    /// Appends a rule for the prelude `start..end` and returns its index.
    fn push_rule(&mut self, start: u32, end: u32) -> u32 {
        let parent = self.stack.last().copied().unwrap_or(NO_PARENT);
        let (kind, atom, name, prelude) = if start < end && self.source.byte(start) == b'@' {
            let name_end = self.ident_end(start + 1, end);
            let name = Span::new(start + 1, name_end);
            let prelude = Span::new(self.skip_blank(name_end, end), end);
            (RuleKind::At, self.at_rule_atom(name), name, prelude)
        } else {
            let keyframe = parent != NO_PARENT
                && matches!(
                    Atom(self.tape.rule_atoms[parent]),
                    at_rule::KEYFRAMES | at_rule::WEBKIT_KEYFRAMES
                );
            let kind = if keyframe {
                RuleKind::Keyframe
            } else {
                RuleKind::Style
            };
            (kind, Atom::NONE, Span::EMPTY, Span::new(start, end))
        };
        self.append_rule(kind, atom, name, prelude, parent)
    }

    fn append_rule(
        &mut self,
        kind: RuleKind,
        atom: Atom,
        name: Span,
        prelude: Span,
        parent: u32,
    ) -> u32 {
        let tape = &mut *self.tape;
        let rule = tape.rule_kinds.push(kind as u8);
        tape.rule_atoms.push(atom.0);
        tape.rule_names.push(name);
        tape.preludes.push(prelude);
        tape.rule_parents.push(parent);
        tape.rule_ends.push(OPEN);
        tape.declaration_starts.push(tape.properties.len());
        tape.declaration_ends.push(OPEN);
        rule
    }

    fn declaration(&mut self, name_start: u32, colon: u32, at: u32) {
        let name_end = self.trim_name_end(name_start, colon);
        if name_start == name_end {
            return;
        }
        let value_end = self.segment_end(colon + 1, at);
        let value_start = self.skip_blank(colon + 1, value_end);
        let (value_end, important) = self.strip_important(value_start, value_end.max(value_start));
        let Some(&top) = self.stack.last() else {
            return;
        };
        if self.tape.declaration_ends[top] != OPEN {
            let nested = self.append_rule(
                RuleKind::NestedDeclarations,
                Atom::NONE,
                Span::EMPTY,
                Span::new(at, at),
                top,
            );
            self.stack.push(nested);
        }
        let property = self.property_atom(Span::new(name_start, name_end));
        let tape = &mut *self.tape;
        tape.properties.push(property.0);
        tape.property_names.push(Span::new(name_start, name_end));
        tape.values.push(Span::new(value_start, value_end));
        tape.important.push(important);
    }

    /// Returns the value end without a trailing `!important`, and whether it was present.
    fn strip_important(&self, start: u32, end: u32) -> (u32, bool) {
        const WORD: &[u8] = b"important";
        let text = self.source.slice(start, end);
        let Some(head) = text.len().checked_sub(WORD.len()) else {
            return (end, false);
        };
        if !text[head..].eq_ignore_ascii_case(WORD) {
            return (end, false);
        }
        let before = text[..head].trim_ascii_end();
        match before.strip_suffix(b"!") {
            Some(value) => (start + value.trim_ascii_end().len() as u32, true),
            None => (end, false),
        }
    }

    /// Returns the current segment's bounds up to `at`, without surrounding whitespace and
    /// comments.
    fn bounds(&self, at: u32) -> (u32, u32) {
        let end = self.segment_end(self.segment, at);
        let start = self.skip_blank(self.segment, end);
        (start, end.max(start))
    }

    /// Returns the current segment's end up to `at`, without trailing whitespace and
    /// comments, and no lower than `floor`.
    fn segment_end(&self, floor: u32, at: u32) -> u32 {
        let end = match self.trail {
            Some((trail, after)) if self.is_blank(after, at) => trail.max(floor),
            _ => at,
        };
        floor + self.source.slice(floor, end).trim_ascii_end().len() as u32
    }

    /// Trims whitespace and comments from the end of a property name, which holds no strings.
    fn trim_name_end(&self, start: u32, end: u32) -> u32 {
        let mut text = self.source.slice(start, end).trim_ascii_end();
        while text.ends_with(b"*/") {
            let Some(open) = text.windows(2).rposition(|pair| pair == b"/*") else {
                break;
            };
            text = text[..open].trim_ascii_end();
        }
        start + text.len() as u32
    }

    /// Skips whitespace and comments forward from `at`, stopping at `end`.
    fn skip_blank(&self, mut at: u32, end: u32) -> u32 {
        while at < end {
            match self.source.byte(at) {
                b' ' | b'\t' | b'\n' | b'\r' | 0x0c => at += 1,
                b'/' if self.source.byte(at + 1) == b'*' && at + 1 < end => {
                    at = self
                        .source
                        .slice(at + 2, end)
                        .windows(2)
                        .position(|pair| pair == b"*/")
                        .map_or(end, |close| at + 4 + close as u32);
                }
                _ => break,
            }
        }
        at.min(end)
    }

    fn is_blank(&self, start: u32, end: u32) -> bool {
        start >= end || self.source.slice(start, end).trim_ascii().is_empty()
    }

    fn ident_end(&self, mut at: u32, end: u32) -> u32 {
        while at < end {
            let byte = self.source.byte(at);
            if !(byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_') || byte >= 0x80) {
                break;
            }
            at += 1;
        }
        at
    }

    fn reset(&mut self, at: u32) {
        self.segment = at;
        self.colon = None;
        self.trail = None;
    }

    fn property_atom(&mut self, name: Span) -> Atom {
        let bytes = self.source.slice(name.start(), name.end());
        let custom = bytes.starts_with(b"--");
        let key = Key::at(self.source, name.start(), name.end(), !custom);
        let fixed = if custom {
            None
        } else {
            PROPERTIES.lookup(&key, bytes)
        };
        fixed.unwrap_or_else(|| {
            self.tape
                .property_interner
                .intern(self.source, name, key, !custom)
        })
    }

    fn at_rule_atom(&mut self, name: Span) -> Atom {
        let bytes = self.source.slice(name.start(), name.end());
        let key = Key::at(self.source, name.start(), name.end(), true);
        AT_RULES.lookup(&key, bytes).unwrap_or_else(|| {
            self.tape
                .at_rule_interner
                .intern(self.source, name, key, true)
        })
    }
}
