//! Selector syntax tree.

use crate::{error::Result, selectors::parse::Parser};

/// A comma-separated list of complex selectors.
///
/// ```ignore
/// let list = SelectorList::parse("ul > li.active, a[href^='http']")?;
/// assert_eq!(list.selectors().len(), 2);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectorList(pub(crate) Box<[Selector]>);

impl SelectorList {
    /// Parses a selector list.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Selector`](crate::Error::Selector) with the offset of the first
    /// invalid token.
    pub fn parse(text: &str) -> Result<Self> {
        Parser::new(text).complete(false)
    }

    /// Parses a nested rule's selector list, in which a leading combinator is allowed.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Selector`](crate::Error::Selector) on invalid syntax.
    pub fn parse_relative(text: &str) -> Result<Self> {
        Parser::new(text).complete(true)
    }

    pub fn selectors(&self) -> &[Selector] {
        &self.0
    }

    /// Returns the highest specificity in the list.
    pub fn specificity(&self) -> Specificity {
        self.0
            .iter()
            .map(Selector::specificity)
            .max()
            .unwrap_or_default()
    }

    /// Resolves CSS nesting against the parent rule's selectors: `&` becomes `:is(parent)`,
    /// and a selector without `&` becomes a descendant (or the given combinator) of it.
    #[must_use]
    pub fn nest(&self, parent: &SelectorList) -> SelectorList {
        SelectorList(
            self.0
                .iter()
                .map(|selector| selector.nest(parent))
                .collect(),
        )
    }
}

/// A complex selector: compounds joined by combinators, left to right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selector {
    pub(crate) compounds: Box<[Compound]>,
    pub(crate) combinators: Box<[Combinator]>,
    pub(crate) leading: Option<Combinator>,
    pub(crate) pseudo_element: Option<Box<str>>,
    pub(crate) specificity: Specificity,
}

impl Selector {
    pub(crate) fn new(
        compounds: Vec<Compound>,
        combinators: Vec<Combinator>,
        leading: Option<Combinator>,
        pseudo_element: Option<Box<str>>,
    ) -> Self {
        let mut specificity = compounds
            .iter()
            .flat_map(|compound| compound.0.iter())
            .map(Simple::specificity)
            .fold(Specificity::default(), Specificity::add);
        if pseudo_element.is_some() {
            specificity = specificity.add(Specificity::new(0, 0, 1));
        }
        Self {
            compounds: compounds.into_boxed_slice(),
            combinators: combinators.into_boxed_slice(),
            leading,
            pseudo_element,
            specificity,
        }
    }

    /// Compounds from left to right.
    pub fn compounds(&self) -> &[Compound] {
        &self.compounds
    }

    /// `combinators()[i]` joins `compounds()[i]` and `compounds()[i + 1]`.
    pub fn combinators(&self) -> &[Combinator] {
        &self.combinators
    }

    /// The combinator before the first compound of a relative selector.
    pub fn leading(&self) -> Option<Combinator> {
        self.leading
    }

    /// The pseudo-element, such as `before`; selectors with one match no element.
    pub fn pseudo_element(&self) -> Option<&str> {
        self.pseudo_element.as_deref()
    }

    pub fn specificity(&self) -> Specificity {
        self.specificity
    }

    fn nest(&self, parent: &SelectorList) -> Selector {
        let substitute = |simple: &Simple| match simple {
            Simple::Nesting => Simple::Pseudo(PseudoClass::Is(parent.clone())),
            other => other.clone(),
        };
        let mut compounds: Vec<Compound> = self
            .compounds
            .iter()
            .map(|compound| Compound(compound.0.iter().map(substitute).collect()))
            .collect();
        let mut combinators = self.combinators.to_vec();
        if self.leading.is_some() || !self.contains_nesting() {
            compounds.insert(
                0,
                Compound(Box::new([Simple::Pseudo(PseudoClass::Is(parent.clone()))])),
            );
            combinators.insert(0, self.leading.unwrap_or(Combinator::Descendant));
        }
        Selector::new(compounds, combinators, None, self.pseudo_element.clone())
    }

    fn contains_nesting(&self) -> bool {
        self.compounds
            .iter()
            .any(|compound| compound.0.iter().any(|simple| *simple == Simple::Nesting))
    }
}

/// A sequence of simple selectors that all apply to one element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compound(pub(crate) Box<[Simple]>);

impl Compound {
    pub fn simples(&self) -> &[Simple] {
        &self.0
    }
}

/// How two compounds relate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Combinator {
    /// Whitespace.
    Descendant,
    /// `>`.
    Child,
    /// `+`.
    NextSibling,
    /// `~`.
    SubsequentSibling,
}

/// One simple selector.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Simple {
    Universal,
    /// Lowercased tag name.
    Type(Box<str>),
    Id(Box<str>),
    Class(Box<str>),
    Attribute(Box<AttributeSelector>),
    Pseudo(PseudoClass),
    /// `&`.
    Nesting,
}

impl Simple {
    fn specificity(&self) -> Specificity {
        match self {
            Simple::Universal | Simple::Nesting => Specificity::default(),
            Simple::Type(_) => Specificity::new(0, 0, 1),
            Simple::Id(_) => Specificity::new(1, 0, 0),
            Simple::Class(_) | Simple::Attribute(_) => Specificity::new(0, 1, 0),
            Simple::Pseudo(pseudo) => pseudo.specificity(),
        }
    }
}

/// `[name]` or `[name op value flag]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttributeSelector {
    /// Lowercased attribute name.
    pub name: Box<str>,
    pub operator: Option<AttributeOperator>,
    pub value: Box<str>,
    /// Set by the `i` flag.
    pub case_insensitive: bool,
}

/// Attribute value comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AttributeOperator {
    /// `=`.
    Equals,
    /// `~=`: whitespace-separated list contains the value.
    Includes,
    /// `|=`: equals the value or starts with it followed by `-`.
    DashMatch,
    /// `^=`.
    Prefix,
    /// `$=`.
    Suffix,
    /// `*=`.
    Substring,
}

/// The `An+B` argument of `:nth-*` pseudo-classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Nth {
    pub step: i32,
    pub offset: i32,
}

impl Nth {
    /// Reports whether the 1-based `position` is `step * n + offset` for some `n >= 0`.
    pub fn matches(self, position: i32) -> bool {
        let distance = position - self.offset;
        if self.step == 0 {
            return distance == 0;
        }
        distance % self.step == 0 && distance / self.step >= 0
    }
}

/// A pseudo-class.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PseudoClass {
    Root,
    Empty,
    FirstChild,
    LastChild,
    OnlyChild,
    FirstOfType,
    LastOfType,
    OnlyOfType,
    NthChild(Nth, Option<SelectorList>),
    NthLastChild(Nth, Option<SelectorList>),
    NthOfType(Nth),
    NthLastOfType(Nth),
    Not(SelectorList),
    Is(SelectorList),
    Where(SelectorList),
    /// Holds relative selectors.
    Has(SelectorList),
    Lang(Box<str>),
    Link,
    AnyLink,
    Checked,
    Disabled,
    Enabled,
    Required,
    Optional,
    ReadOnly,
    ReadWrite,
    PlaceholderShown,
    Defined,
    Scope,
    /// User-interaction states such as `:hover`, which no static document is in.
    State(Box<str>),
}

impl PseudoClass {
    fn specificity(&self) -> Specificity {
        match self {
            PseudoClass::Where(_) => Specificity::default(),
            PseudoClass::Not(list) | PseudoClass::Is(list) | PseudoClass::Has(list) => {
                list.specificity()
            }
            PseudoClass::NthChild(_, Some(list)) | PseudoClass::NthLastChild(_, Some(list)) => {
                Specificity::new(0, 1, 0).add(list.specificity())
            }
            _ => Specificity::new(0, 1, 0),
        }
    }
}

/// Selector specificity, ordered by ids, then classes, then types.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Specificity {
    pub ids: u16,
    pub classes: u16,
    pub types: u16,
}

impl Specificity {
    pub const fn new(ids: u16, classes: u16, types: u16) -> Self {
        Self {
            ids,
            classes,
            types,
        }
    }

    #[must_use]
    pub const fn add(self, other: Self) -> Self {
        Self::new(
            self.ids.saturating_add(other.ids),
            self.classes.saturating_add(other.classes),
            self.types.saturating_add(other.types),
        )
    }
}
