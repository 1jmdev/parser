//! Recursive-descent selector parser.

use crate::{
    error::{Error, Result},
    escape,
    selectors::ast::{
        AttributeOperator, AttributeSelector, Combinator, Compound, Nth, PseudoClass, Selector,
        SelectorList, Simple,
    },
};

/// Pseudo-elements that may be written with a single colon.
const LEGACY_ELEMENTS: [&str; 4] = ["before", "after", "first-line", "first-letter"];

/// Pseudo-classes for user-interaction and validation states.
const STATES: [&str; 25] = [
    "hover",
    "active",
    "focus",
    "focus-within",
    "focus-visible",
    "visited",
    "target",
    "target-within",
    "current",
    "past",
    "future",
    "playing",
    "paused",
    "fullscreen",
    "modal",
    "popover-open",
    "user-invalid",
    "user-valid",
    "invalid",
    "valid",
    "in-range",
    "out-of-range",
    "indeterminate",
    "default",
    "autofill",
];

pub(crate) struct Parser<'t> {
    text: &'t str,
    position: usize,
}

impl<'t> Parser<'t> {
    pub(crate) fn new(text: &'t str) -> Self {
        Self { text, position: 0 }
    }

    /// Parses a list that must span the whole input.
    pub(crate) fn complete(mut self, relative: bool) -> Result<SelectorList> {
        let list = self.list(relative)?;
        self.skip_space();
        if self.position < self.text.len() {
            return Err(self.error("unexpected token"));
        }
        Ok(list)
    }

    fn list(&mut self, relative: bool) -> Result<SelectorList> {
        let mut selectors = vec![self.selector(relative)?];
        while self.eat(b',') {
            selectors.push(self.selector(relative)?);
        }
        Ok(SelectorList(selectors.into_boxed_slice()))
    }

    /// Parses a forgiving list as `:is()` and `:where()` take: invalid selectors are dropped.
    fn forgiving(&mut self) -> SelectorList {
        let mut selectors = Vec::new();
        loop {
            let start = self.position;
            match self.selector(false) {
                Ok(selector) if matches!(self.peek(), Some(b',' | b')') | None) => {
                    selectors.push(selector);
                }
                _ => {
                    self.position = start;
                    self.skip_argument();
                }
            }
            if !self.eat(b',') {
                return SelectorList(selectors.into_boxed_slice());
            }
        }
    }

    fn selector(&mut self, relative: bool) -> Result<Selector> {
        self.skip_space();
        let leading = if relative {
            self.combinator_symbol()
        } else {
            None
        };
        let mut compounds = Vec::new();
        let mut combinators = Vec::new();
        loop {
            self.skip_space();
            let (compound, pseudo_element) = self.compound()?;
            compounds.push(compound);
            let spaced = self.skip_space();
            if pseudo_element.is_some() {
                return Ok(Selector::new(
                    compounds,
                    combinators,
                    leading,
                    pseudo_element,
                ));
            }
            match self.combinator_symbol() {
                Some(combinator) => combinators.push(combinator),
                None if matches!(self.peek(), None | Some(b',' | b')')) => break,
                None if spaced => combinators.push(Combinator::Descendant),
                None => return Err(self.error("expected a combinator")),
            }
        }
        Ok(Selector::new(compounds, combinators, leading, None))
    }

    fn combinator_symbol(&mut self) -> Option<Combinator> {
        let combinator = match self.peek()? {
            b'>' => Combinator::Child,
            b'+' => Combinator::NextSibling,
            b'~' => Combinator::SubsequentSibling,
            _ => return None,
        };
        self.position += 1;
        Some(combinator)
    }

    /// Returns the compound and, when it ends with one, its pseudo-element.
    fn compound(&mut self) -> Result<(Compound, Option<Box<str>>)> {
        let mut simples = Vec::new();
        if self.eat_raw(b'*') {
            let named = if self.skip_namespace() && !self.eat_raw(b'*') {
                self.ident_if_present()
            } else {
                None
            };
            simples.push(match named {
                Some(name) => Simple::Type(name.to_ascii_lowercase().into()),
                None => Simple::Universal,
            });
        } else if let Some(name) = self.ident_if_present() {
            let name = if self.skip_namespace() {
                match self.eat_raw(b'*') {
                    true => "*".into(),
                    false => self.ident()?,
                }
            } else {
                name
            };
            simples.push(if name == "*" {
                Simple::Universal
            } else {
                Simple::Type(name.to_ascii_lowercase().into())
            });
        }
        let mut pseudo_element = None;
        while let Some(byte) = self.peek() {
            match byte {
                b'#' => {
                    self.position += 1;
                    simples.push(Simple::Id(self.ident()?.into()));
                }
                b'.' => {
                    self.position += 1;
                    simples.push(Simple::Class(self.ident()?.into()));
                }
                b'[' => {
                    self.position += 1;
                    simples.push(Simple::Attribute(Box::new(self.attribute()?)));
                }
                b'&' => {
                    self.position += 1;
                    simples.push(Simple::Nesting);
                }
                b':' if self.text.as_bytes().get(self.position + 1) == Some(&b':') => {
                    self.position += 2;
                    pseudo_element = Some(self.ident()?.to_ascii_lowercase().into());
                    break;
                }
                b':' => {
                    self.position += 1;
                    let name = self.ident()?.to_ascii_lowercase();
                    if LEGACY_ELEMENTS.contains(&name.as_str()) {
                        pseudo_element = Some(name.into());
                        break;
                    }
                    simples.push(Simple::Pseudo(self.pseudo_class(&name)?));
                }
                _ => break,
            }
        }
        if simples.is_empty() && pseudo_element.is_none() {
            return Err(self.error("expected a selector"));
        }
        Ok((Compound(simples.into_boxed_slice()), pseudo_element))
    }

    fn pseudo_class(&mut self, name: &str) -> Result<PseudoClass> {
        if !self.eat_raw(b'(') {
            return self.plain_pseudo_class(name);
        }
        let pseudo = match name {
            "not" => PseudoClass::Not(self.list(false)?),
            "is" | "matches" | "-webkit-any" => PseudoClass::Is(self.forgiving()),
            "where" => PseudoClass::Where(self.forgiving()),
            "has" => PseudoClass::Has(self.list(true)?),
            "nth-child" => {
                let nth = self.nth()?;
                PseudoClass::NthChild(nth, self.of_selector()?)
            }
            "nth-last-child" => {
                let nth = self.nth()?;
                PseudoClass::NthLastChild(nth, self.of_selector()?)
            }
            "nth-of-type" => PseudoClass::NthOfType(self.nth()?),
            "nth-last-of-type" => PseudoClass::NthLastOfType(self.nth()?),
            "lang" => {
                self.skip_space();
                let language = match self.peek() {
                    Some(b'"' | b'\'') => self.string()?,
                    _ => self.ident()?,
                };
                PseudoClass::Lang(language.to_ascii_lowercase().into())
            }
            _ => return Err(self.error("unknown functional pseudo-class")),
        };
        self.skip_space();
        if !self.eat_raw(b')') {
            return Err(self.error("expected `)`"));
        }
        Ok(pseudo)
    }

    fn plain_pseudo_class(&self, name: &str) -> Result<PseudoClass> {
        Ok(match name {
            "root" => PseudoClass::Root,
            "empty" => PseudoClass::Empty,
            "first-child" => PseudoClass::FirstChild,
            "last-child" => PseudoClass::LastChild,
            "only-child" => PseudoClass::OnlyChild,
            "first-of-type" => PseudoClass::FirstOfType,
            "last-of-type" => PseudoClass::LastOfType,
            "only-of-type" => PseudoClass::OnlyOfType,
            "link" => PseudoClass::Link,
            "any-link" | "-webkit-any-link" => PseudoClass::AnyLink,
            "checked" => PseudoClass::Checked,
            "disabled" => PseudoClass::Disabled,
            "enabled" => PseudoClass::Enabled,
            "required" => PseudoClass::Required,
            "optional" => PseudoClass::Optional,
            "read-only" => PseudoClass::ReadOnly,
            "read-write" => PseudoClass::ReadWrite,
            "placeholder-shown" => PseudoClass::PlaceholderShown,
            "defined" => PseudoClass::Defined,
            "scope" => PseudoClass::Scope,
            state if STATES.contains(&state) => PseudoClass::State(state.into()),
            _ => return Err(self.error("unknown pseudo-class")),
        })
    }

    fn of_selector(&mut self) -> Result<Option<SelectorList>> {
        self.skip_space();
        if !self.eat_word("of") {
            return Ok(None);
        }
        Ok(Some(self.list(false)?))
    }

    /// Parses `An+B`, `odd` or `even`.
    fn nth(&mut self) -> Result<Nth> {
        self.skip_space();
        if self.eat_word("odd") {
            return Ok(Nth { step: 2, offset: 1 });
        }
        if self.eat_word("even") {
            return Ok(Nth { step: 2, offset: 0 });
        }
        let sign = self.sign();
        let digits = self.integer();
        if self
            .peek()
            .is_some_and(|byte| byte.eq_ignore_ascii_case(&b'n'))
        {
            self.position += 1;
            let step = sign * digits.unwrap_or(1);
            self.skip_space();
            let offset = match self.peek() {
                Some(b'+' | b'-') => {
                    let sign = self.sign();
                    self.skip_space();
                    sign * self
                        .integer()
                        .ok_or_else(|| self.error("expected an integer"))?
                }
                _ => 0,
            };
            return Ok(Nth { step, offset });
        }
        let offset = digits.ok_or_else(|| self.error("expected `An+B`"))?;
        Ok(Nth {
            step: 0,
            offset: sign * offset,
        })
    }

    fn sign(&mut self) -> i32 {
        match self.peek() {
            Some(b'-') => {
                self.position += 1;
                -1
            }
            Some(b'+') => {
                self.position += 1;
                1
            }
            _ => 1,
        }
    }

    fn integer(&mut self) -> Option<i32> {
        let start = self.position;
        while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
            self.position += 1;
        }
        self.text[start..self.position]
            .parse::<i64>()
            .ok()
            .map(|value| value.clamp(i32::MIN.into(), i32::MAX.into()) as i32)
    }

    fn attribute(&mut self) -> Result<AttributeSelector> {
        self.skip_space();
        if self.eat_raw(b'*') || self.peek() == Some(b'|') {
            self.skip_namespace();
        }
        let mut name = self.ident()?;
        if self.skip_namespace() {
            name = self.ident()?;
        }
        self.skip_space();
        let mut selector = AttributeSelector {
            name: name.to_ascii_lowercase().into(),
            operator: None,
            value: "".into(),
            case_insensitive: false,
        };
        if self.eat_raw(b']') {
            return Ok(selector);
        }
        let operator = match self.peek() {
            Some(b'=') => AttributeOperator::Equals,
            Some(b'~') => AttributeOperator::Includes,
            Some(b'|') => AttributeOperator::DashMatch,
            Some(b'^') => AttributeOperator::Prefix,
            Some(b'$') => AttributeOperator::Suffix,
            Some(b'*') => AttributeOperator::Substring,
            _ => return Err(self.error("expected an attribute operator")),
        };
        self.position += if operator == AttributeOperator::Equals {
            1
        } else {
            2
        };
        if operator != AttributeOperator::Equals && self.text.as_bytes()[self.position - 1] != b'='
        {
            return Err(self.error("expected `=`"));
        }
        self.skip_space();
        let value = match self.peek() {
            Some(b'"' | b'\'') => self.string()?,
            _ => self.ident()?,
        };
        selector.operator = Some(operator);
        selector.value = value.into();
        self.skip_space();
        if let Some(flag) = self.ident_if_present() {
            match flag.to_ascii_lowercase().as_str() {
                "i" => selector.case_insensitive = true,
                "s" => {}
                _ => return Err(self.error("expected an attribute flag")),
            }
            self.skip_space();
        }
        if !self.eat_raw(b']') {
            return Err(self.error("expected `]`"));
        }
        Ok(selector)
    }

    fn string(&mut self) -> Result<String> {
        let quote = self.peek().ok_or_else(|| self.error("expected a string"))?;
        let start = self.position + 1;
        let mut at = start;
        let bytes = self.text.as_bytes();
        while let Some(&byte) = bytes.get(at) {
            if byte == quote {
                self.position = at + 1;
                return Ok(escape::unescape(&self.text[start..at]).into_owned());
            }
            at += if byte == b'\\' { 2 } else { 1 };
        }
        Err(self.error("unterminated string"))
    }

    fn ident(&mut self) -> Result<String> {
        self.ident_if_present()
            .ok_or_else(|| self.error("expected an identifier"))
    }

    fn ident_if_present(&mut self) -> Option<String> {
        let bytes = self.text.as_bytes();
        let start = self.position;
        let starts = |at: usize| match bytes.get(at) {
            Some(&byte) => byte.is_ascii_alphabetic() || byte == b'_' || byte >= 0x80,
            None => false,
        };
        let escape = |at: usize| bytes.get(at) == Some(&b'\\') && bytes.get(at + 1).is_some();
        let valid = match bytes.get(start) {
            Some(b'-') => {
                starts(start + 1) || bytes.get(start + 1) == Some(&b'-') || escape(start + 1)
            }
            _ => starts(start) || escape(start),
        };
        if !valid {
            return None;
        }
        let mut at = start;
        while let Some(&byte) = bytes.get(at) {
            if byte == b'\\' && at + 1 < bytes.len() {
                at += 2;
                while at < bytes.len() && !self.text.is_char_boundary(at) {
                    at += 1;
                }
            } else if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_') || byte >= 0x80 {
                at += 1;
            } else {
                break;
            }
        }
        self.position = at;
        Some(escape::unescape(&self.text[start..at]).into_owned())
    }

    /// Skips a `ns|` prefix, returning whether one was present.
    fn skip_namespace(&mut self) -> bool {
        let bytes = self.text.as_bytes();
        if bytes.get(self.position) == Some(&b'|') && bytes.get(self.position + 1) != Some(&b'=') {
            self.position += 1;
            return true;
        }
        false
    }

    /// Skips to the next `,` or `)` outside nested parentheses and strings.
    fn skip_argument(&mut self) {
        let bytes = self.text.as_bytes();
        let mut depth = 0usize;
        while let Some(&byte) = bytes.get(self.position) {
            match byte {
                b'(' | b'[' => depth += 1,
                b')' | b']' if depth > 0 => depth -= 1,
                b',' | b')' if depth == 0 => return,
                b'"' | b'\'' => {
                    if self.string().is_err() {
                        self.position = bytes.len();
                    }
                    continue;
                }
                b'\\' => self.position += 1,
                _ => {}
            }
            self.position += 1;
        }
    }

    fn eat_word(&mut self, word: &str) -> bool {
        let end = self.position + word.len();
        let matches = self
            .text
            .get(self.position..end)
            .is_some_and(|text| text.eq_ignore_ascii_case(word));
        let bounded = !self
            .text
            .as_bytes()
            .get(end)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'-');
        if matches && bounded {
            self.position = end;
        }
        matches && bounded
    }

    /// Skips whitespace and then consumes `byte` if present.
    fn eat(&mut self, byte: u8) -> bool {
        self.skip_space();
        self.eat_raw(byte)
    }

    fn eat_raw(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        self.position += usize::from(found);
        found
    }

    /// Skips whitespace and comments, returning whether anything was skipped.
    fn skip_space(&mut self) -> bool {
        let start = self.position;
        let bytes = self.text.as_bytes();
        loop {
            match bytes.get(self.position) {
                Some(b' ' | b'\t' | b'\n' | b'\r' | 0x0c) => self.position += 1,
                Some(b'/') if bytes.get(self.position + 1) == Some(&b'*') => {
                    self.position = self.text[self.position + 2..]
                        .find("*/")
                        .map_or(bytes.len(), |end| self.position + 4 + end);
                }
                _ => return self.position > start,
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.position).copied()
    }

    fn error(&self, expected: &'static str) -> Error {
        Error::Selector {
            offset: self.position,
            reason: expected,
        }
    }
}
