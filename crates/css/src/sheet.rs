//! The parsed stylesheet: a rule tape plus lazily parsed declarations.

use std::{borrow::Cow, ops::Range, sync::OnceLock};

use engine::{Atom, Column, Interner, Kernel, Key, Source, Span, Workspace};

use crate::{
    error::Result,
    escape,
    names::{AT_RULES, PROPERTIES},
    selectors::SelectorList,
    structure,
    values::{self, Value},
    walker,
};

/// Marks a rule without a parent.
pub(crate) const NO_PARENT: u32 = u32::MAX;
/// Marks a declaration range that is still accepting declarations.
pub(crate) const OPEN: u32 = u32::MAX;

/// What a rule on the tape represents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum RuleKind {
    /// A rule with a selector prelude.
    Style = 0,
    /// An at-rule, with or without a block.
    At = 1,
    /// A rule inside `@keyframes`, such as `from` or `50%`.
    Keyframe = 2,
    /// Declarations following a nested rule, as CSS nesting groups them.
    NestedDeclarations = 3,
}

impl RuleKind {
    const fn from_u8(kind: u8) -> Self {
        match kind {
            0 => Self::Style,
            1 => Self::At,
            2 => Self::Keyframe,
            _ => Self::NestedDeclarations,
        }
    }
}

/// Rule and declaration columns written by the walker.
#[derive(Debug, Clone, Default)]
pub(crate) struct Tape {
    pub(crate) rule_kinds: Column<u8>,
    pub(crate) rule_atoms: Column<u16>,
    pub(crate) rule_names: Column<Span>,
    pub(crate) preludes: Column<Span>,
    pub(crate) rule_parents: Column<u32>,
    pub(crate) rule_ends: Column<u32>,
    pub(crate) declaration_starts: Column<u32>,
    pub(crate) declaration_ends: Column<u32>,
    pub(crate) properties: Column<u16>,
    pub(crate) property_names: Column<Span>,
    pub(crate) values: Column<Span>,
    pub(crate) important: Column<bool>,
    pub(crate) property_interner: Interner,
    pub(crate) at_rule_interner: Interner,
}

impl Tape {
    fn clear(&mut self) {
        self.rule_kinds.clear();
        self.rule_atoms.clear();
        self.rule_names.clear();
        self.preludes.clear();
        self.rule_parents.clear();
        self.rule_ends.clear();
        self.declaration_starts.clear();
        self.declaration_ends.clear();
        self.properties.clear();
        self.property_names.clear();
        self.values.clear();
        self.important.clear();
        self.property_interner.clear();
        self.at_rule_interner.clear();
    }
}

/// A parsed stylesheet.
///
/// Rule `i` owns the rules `[i + 1, end(i))` nested inside it and the declarations
/// `declarations(i)`. Values and selectors stay spans until first read.
///
/// ```ignore
/// let sheet = Sheet::parse("a{color:red;margin:0 4px}@media(x){b{top:0}}")?;
/// assert_eq!(sheet.rule(0).declarations().count(), 2);
/// assert_eq!(sheet.declaration(0).value().color(), Some(Rgba::opaque(255, 0, 0)));
/// ```
#[derive(Debug, Default)]
pub struct Sheet {
    source: Source,
    tape: Tape,
    values: Vec<OnceLock<Value>>,
    selectors: Vec<OnceLock<Option<SelectorList>>>,
}

impl Sheet {
    /// Parses `text` into a new stylesheet.
    ///
    /// # Errors
    ///
    /// Fails only when the input exceeds [`engine::MAX_LEN`].
    pub fn parse(text: &str) -> Result<Self> {
        let mut sheet = Self::default();
        Workspace::with_shared(|workspace| sheet.parse_with(workspace, text))?;
        Ok(sheet)
    }

    /// Parses `text` into this stylesheet, reusing its columns and the workspace buffers.
    ///
    /// # Errors
    ///
    /// Fails only when the input exceeds [`engine::MAX_LEN`].
    pub fn parse_with(&mut self, workspace: &mut Workspace, text: &str) -> Result<()> {
        self.source.refill(text)?;
        self.tape.clear();
        structure::scan(&self.source, Kernel::detect(), &mut workspace.offsets);
        walker::run(
            &self.source,
            &workspace.offsets,
            &mut self.tape,
            &mut workspace.stack,
        );
        self.values.clear();
        self.values
            .resize_with(self.tape.properties.len() as usize, OnceLock::new);
        self.selectors.clear();
        self.selectors
            .resize_with(self.tape.rule_kinds.len() as usize, OnceLock::new);
        Ok(())
    }

    pub fn source(&self) -> &Source {
        &self.source
    }

    pub fn rule_count(&self) -> u32 {
        self.tape.rule_kinds.len()
    }

    pub fn declaration_count(&self) -> u32 {
        self.tape.properties.len()
    }

    pub fn rule(&self, index: u32) -> Rule<'_> {
        Rule { sheet: self, index }
    }

    pub fn declaration(&self, index: u32) -> Declaration<'_> {
        Declaration { sheet: self, index }
    }

    /// Iterates every rule in tape order.
    pub fn rules(&self) -> impl Iterator<Item = Rule<'_>> {
        (0..self.rule_count()).map(|index| self.rule(index))
    }

    /// Iterates the top-level rules.
    pub fn top_level(&self) -> impl Iterator<Item = Rule<'_>> {
        Siblings::new(&self.tape.rule_ends, 0, self.rule_count()).map(|index| self.rule(index))
    }

    /// Decodes escapes in a span of the source.
    pub fn text(&self, span: Span) -> Cow<'_, str> {
        escape::unescape(self.source.text(span))
    }

    /// Resolves a property name to the atom used in this stylesheet.
    pub fn property_atom(&self, name: &str) -> Option<Atom> {
        let custom = name.starts_with("--");
        let key = Key::from_bytes(name.as_bytes(), !custom);
        let fixed = if custom {
            None
        } else {
            PROPERTIES.lookup(&key, name.as_bytes())
        };
        fixed.or_else(|| {
            self.tape
                .property_interner
                .find(&self.source, key, name.as_bytes(), !custom)
        })
    }

    /// Column of declaration property atoms.
    pub fn properties(&self) -> &[u16] {
        &self.tape.properties
    }

    fn selectors(&self, index: u32) -> Option<&SelectorList> {
        self.selectors[index as usize]
            .get_or_init(|| {
                if self.rule(index).kind() != RuleKind::Style {
                    return None;
                }
                let prelude = self.rule(index).prelude();
                let parent = self
                    .rule(index)
                    .ancestors()
                    .find(|rule| rule.kind() == RuleKind::Style);
                match parent {
                    None => SelectorList::parse(&prelude).ok(),
                    Some(parent) => {
                        let parent = self.selectors(parent.index)?;
                        SelectorList::parse_relative(&prelude)
                            .ok()
                            .map(|list| list.nest(parent))
                    }
                }
            })
            .as_ref()
    }
}

/// A rule of a [`Sheet`].
#[derive(Clone, Copy)]
pub struct Rule<'s> {
    sheet: &'s Sheet,
    index: u32,
}

impl<'s> Rule<'s> {
    pub fn index(self) -> u32 {
        self.index
    }

    pub fn kind(self) -> RuleKind {
        RuleKind::from_u8(self.sheet.tape.rule_kinds[self.index])
    }

    /// The at-rule name atom from [`AT_RULES`], a dynamic atom, or [`Atom::NONE`].
    pub fn atom(self) -> Atom {
        Atom(self.sheet.tape.rule_atoms[self.index])
    }

    /// The at-rule name without `@`: canonical for known at-rules, as written otherwise.
    pub fn name(self) -> Option<&'s str> {
        if self.kind() != RuleKind::At {
            return None;
        }
        AT_RULES.name(self.atom()).or_else(|| {
            Some(
                self.sheet
                    .source
                    .text(self.sheet.tape.rule_names[self.index]),
            )
        })
    }

    pub fn prelude_span(self) -> Span {
        self.sheet.tape.preludes[self.index]
    }

    /// The prelude with escapes decoded: the selector text or the at-rule condition.
    pub fn prelude(self) -> Cow<'s, str> {
        self.sheet.text(self.prelude_span())
    }

    pub fn parent(self) -> Option<Rule<'s>> {
        let parent = self.sheet.tape.rule_parents[self.index];
        (parent != NO_PARENT).then(|| self.sheet.rule(parent))
    }

    /// Iterates the enclosing rules from the innermost outwards.
    pub fn ancestors(self) -> impl Iterator<Item = Rule<'s>> {
        std::iter::successors(self.parent(), |rule| rule.parent())
    }

    /// Index one past the rule's nested rules.
    pub fn end(self) -> u32 {
        self.sheet.tape.rule_ends[self.index]
    }

    /// Iterates the rules directly inside this one.
    pub fn children(self) -> impl Iterator<Item = Rule<'s>> {
        let sheet = self.sheet;
        Siblings::new(&sheet.tape.rule_ends, self.index + 1, self.end())
            .map(|index| sheet.rule(index))
    }

    pub fn declaration_range(self) -> Range<u32> {
        let start = self.sheet.tape.declaration_starts[self.index];
        start..self.sheet.tape.declaration_ends[self.index]
    }

    pub fn declarations(self) -> impl ExactSizeIterator<Item = Declaration<'s>> {
        let sheet = self.sheet;
        self.declaration_range()
            .map(|index| sheet.declaration(index))
    }

    /// Returns the selectors of a style rule, parsed on first use with nesting resolved.
    pub fn selectors(self) -> Option<&'s SelectorList> {
        self.sheet.selectors(self.index)
    }
}

/// A declaration of a [`Sheet`].
#[derive(Clone, Copy)]
pub struct Declaration<'s> {
    sheet: &'s Sheet,
    index: u32,
}

impl<'s> Declaration<'s> {
    pub fn index(self) -> u32 {
        self.index
    }

    /// Property atom from [`PROPERTIES`], or a dynamic atom for custom and unknown properties.
    pub fn property(self) -> Atom {
        Atom(self.sheet.tape.properties[self.index])
    }

    /// Property name: canonical for known properties, as written otherwise.
    pub fn name(self) -> &'s str {
        PROPERTIES.name(self.property()).unwrap_or_else(|| {
            self.sheet
                .source
                .text(self.sheet.tape.property_names[self.index])
        })
    }

    pub fn value_span(self) -> Span {
        self.sheet.tape.values[self.index]
    }

    /// The value text as written, without `!important`.
    pub fn value_text(self) -> &'s str {
        self.sheet.source.text(self.value_span())
    }

    pub fn important(self) -> bool {
        self.sheet.tape.important[self.index]
    }

    /// Returns the value, parsed by the property's value parser on first read.
    pub fn value(self) -> &'s Value {
        self.sheet.values[self.index as usize]
            .get_or_init(|| values::parse(&self.sheet.source, self.value_span(), self.property()))
    }
}

/// Iterates indices of siblings on a tape, jumping from each to its end.
struct Siblings<'c> {
    ends: &'c [u32],
    next: u32,
    end: u32,
}

impl<'c> Siblings<'c> {
    fn new(ends: &'c [u32], next: u32, end: u32) -> Self {
        Self { ends, next, end }
    }
}

impl Iterator for Siblings<'_> {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        let index = self.next;
        if index >= self.end {
            return None;
        }
        self.next = self.ends[index as usize];
        Some(index)
    }
}
