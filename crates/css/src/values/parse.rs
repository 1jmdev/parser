//! Tokenizes a declaration value into components on first read.

use std::cell::Cell;

use engine::{Atom, Key, Source, Span};

use super::{
    color::{self, Rgba},
    component::{Component, Function, Value},
    grammar::{self, Grammar},
    named::{COLOR_NAMES, NAMED_COLORS},
    number,
    unit::Unit,
};
use crate::names::{FUNCTIONS, KEYWORDS, keyword};

thread_local! {
    /// Components of the values being parsed, reused across calls; function arguments sit
    /// above their caller's components until the function closes.
    static STACK: Cell<Vec<Component>> = const { Cell::new(Vec::new()) };
    /// Arguments of closed functions, in the order the functions closed.
    static NESTED: Cell<Vec<Component>> = const { Cell::new(Vec::new()) };
}

/// Parses the value at `span` with the grammar of `property`.
pub(crate) fn parse(source: &Source, span: Span, property: Atom) -> Value {
    let mut parser = Parser {
        source,
        position: span.start(),
        end: span.end(),
        grammar: grammar::of(property),
        stack: STACK.take(),
        nested: NESTED.take(),
    };
    parser.list(false);
    let value = Value::new(&parser.stack, &parser.nested);
    parser.stack.clear();
    parser.nested.clear();
    STACK.set(parser.stack);
    NESTED.set(parser.nested);
    value
}

/// Bytes that continue an identifier, escapes aside.
const IDENT: [bool; 256] = {
    let mut table = [false; 256];
    let mut byte = 0;
    while byte < 256 {
        let value = byte as u8;
        table[byte] =
            value.is_ascii_alphanumeric() || value == b'-' || value == b'_' || value >= 0x80;
        byte += 1;
    }
    table
};

struct Parser<'s> {
    source: &'s Source,
    position: u32,
    end: u32,
    grammar: Grammar,
    stack: Vec<Component>,
    nested: Vec<Component>,
}

impl Parser<'_> {
    /// Pushes components until the end, or until the closing parenthesis when `nested`.
    fn list(&mut self, nested: bool) {
        loop {
            self.skip_trivia();
            let Some(byte) = self.peek(0) else {
                return;
            };
            if byte == b')' {
                self.position += 1;
                if nested {
                    return;
                }
                continue;
            }
            let component = self.component(byte);
            self.stack.push(component);
        }
    }

    fn component(&mut self, byte: u8) -> Component {
        match byte {
            b'"' | b'\'' => {
                let span = self.string(byte);
                Component::String(span)
            }
            b'#' => self.hash(),
            _ if number::starts(self.source, self.position, self.end) => self.numeric(),
            _ if self.ident_starts(self.position) => self.ident_like(),
            _ => {
                let character = self.source.as_str()[self.position as usize..]
                    .chars()
                    .next()
                    .unwrap_or_default();
                self.position += character.len_utf8() as u32;
                Component::Delimiter(character)
            }
        }
    }

    /// Returns the contents of the quoted string starting at the current position.
    fn string(&mut self, quote: u8) -> Span {
        let start = self.position + 1;
        let mut at = start;
        while let Some(byte) = self.byte(at) {
            if byte == quote {
                self.position = at + 1;
                return Span::new(start, at);
            }
            at += if byte == b'\\' { 2 } else { 1 };
        }
        self.position = self.end;
        Span::new(start, self.end.max(start))
    }

    fn hash(&mut self) -> Component {
        let start = self.position + 1;
        let end = self.ident_end(start);
        self.position = end;
        let len = end - start;
        let hex = self
            .source
            .slice(start, end)
            .iter()
            .all(u8::is_ascii_hexdigit);
        if hex && let Some(color) = color::hex(self.source, start, len) {
            return Component::Color(color);
        }
        Component::Hash(Span::new(start, end))
    }

    fn numeric(&mut self) -> Component {
        let Some(parsed) = number::parse(self.source, self.position, self.end) else {
            self.position += 1;
            return Component::Delimiter(char::from(self.source.byte(self.position - 1)));
        };
        self.position = parsed.end;
        let value = parsed.value as f32;
        if self.peek(0) == Some(b'%') {
            self.position += 1;
            return Component::Percentage(value);
        }
        if self.ident_starts(self.position) {
            let start = self.position;
            self.position = self.ident_end(start);
            return Component::Dimension(
                value,
                Unit::parse(self.source.slice(start, self.position)),
            );
        }
        if self.grammar == Grammar::Length && value == 0.0 {
            return Component::Dimension(0.0, Unit::Px);
        }
        Component::Number(value)
    }

    fn ident_like(&mut self) -> Component {
        let start = self.position;
        let end = self.ident_end(start);
        self.position = end;
        let name = self.source.slice(start, end);
        if self.peek(0) == Some(b'(') {
            self.position += 1;
            return self.function(Span::new(start, end), name);
        }
        if name.starts_with(b"--") {
            return Component::Ident(Span::new(start, end));
        }
        let key = Key::at(self.source, start, end, true);
        if self.grammar != Grammar::Raw
            && let Some(atom) = COLOR_NAMES.lookup(&key, name)
        {
            return Component::Color(NAMED_COLORS[atom.0 as usize]);
        }
        match KEYWORDS.lookup(&key, name) {
            Some(keyword::TRANSPARENT) if self.grammar != Grammar::Raw => {
                Component::Color(Rgba::TRANSPARENT)
            }
            Some(atom) => Component::Keyword(atom),
            None => Component::Ident(Span::new(start, end)),
        }
    }

    fn function(&mut self, span: Span, name: &[u8]) -> Component {
        if name.eq_ignore_ascii_case(b"url") {
            return self.url();
        }
        let start = self.stack.len();
        self.list(true);
        let mut lower = [0u8; 4];
        if name.len() <= 4 {
            for (slot, byte) in lower.iter_mut().zip(name) {
                *slot = byte.to_ascii_lowercase();
            }
            if let Some(color) = color::function(&lower[..name.len()], &self.stack[start..]) {
                self.stack.truncate(start);
                return Component::Color(color);
            }
        }
        let key = Key::at(self.source, span.start(), span.end(), true);
        let offset = self.nested.len() as u32;
        self.nested.extend_from_slice(&self.stack[start..]);
        self.stack.truncate(start);
        Component::Function(Function {
            name: FUNCTIONS.lookup(&key, name).unwrap_or(Atom::NONE),
            span,
            start: offset,
            len: self.nested.len() as u32 - offset,
        })
    }

    fn url(&mut self) -> Component {
        self.skip_trivia();
        let span = match self.peek(0) {
            Some(quote @ (b'"' | b'\'')) => self.string(quote),
            _ => {
                let start = self.position;
                let close = (start..self.end)
                    .find(|&at| self.source.byte(at) == b')')
                    .unwrap_or(self.end);
                let text = self.source.slice(start, close);
                let trimmed = text.trim_ascii_end().len() as u32;
                self.position = close;
                Span::new(start, start + trimmed)
            }
        };
        while let Some(byte) = self.peek(0) {
            self.position += 1;
            if byte == b')' {
                break;
            }
        }
        Component::Url(span)
    }

    fn ident_starts(&self, at: u32) -> bool {
        let starts = |byte: Option<u8>| match byte {
            Some(byte) => byte.is_ascii_alphabetic() || byte == b'_' || byte >= 0x80,
            None => false,
        };
        let escape = |at: u32| self.byte(at) == Some(b'\\') && self.byte(at + 1) != Some(b'\n');
        match self.byte(at) {
            Some(b'-') => {
                starts(self.byte(at + 1)) || self.byte(at + 1) == Some(b'-') || escape(at + 1)
            }
            Some(b'\\') => escape(at),
            byte => starts(byte),
        }
    }

    fn ident_end(&self, mut at: u32) -> u32 {
        while at < self.end {
            match self.source.byte(at) {
                byte if IDENT[byte as usize] => at += 1,
                b'\\' => at += 2,
                _ => break,
            }
        }
        at.min(self.end)
    }

    fn skip_trivia(&mut self) {
        loop {
            match self.peek(0) {
                Some(b' ' | b'\t' | b'\n' | b'\r' | 0x0c) => self.position += 1,
                Some(b'/') if self.peek(1) == Some(b'*') => {
                    let mut at = self.position + 2;
                    while at < self.end
                        && !(self.byte(at) == Some(b'*') && self.byte(at + 1) == Some(b'/'))
                    {
                        at += 1;
                    }
                    self.position = (at + 2).min(self.end);
                }
                _ => return,
            }
        }
    }

    #[inline]
    fn peek(&self, offset: u32) -> Option<u8> {
        self.byte(self.position + offset)
    }

    #[inline]
    fn byte(&self, at: u32) -> Option<u8> {
        (at < self.end).then(|| self.source.byte(at))
    }
}
