//! CSS parser: a context-free SIMD stage resolves strings, escapes and comments into
//! structural offsets, then a walk over those offsets builds a [`Sheet`] of rules with lazily
//! parsed declarations and selectors.

mod error;
mod escape;
mod names;
mod selectors;
mod sheet;
pub mod structure;
mod values;
mod walker;

pub use engine::{Atom, Span, Workspace};
pub use error::{Error, Result};
pub use escape::unescape;
pub use names::{AT_RULES, FUNCTIONS, KEYWORDS, PROPERTIES, at_rule, function, keyword, property};
pub use selectors::{
    AttributeOperator, AttributeSelector, Combinator, Compound, Nth, PseudoClass, Selector,
    SelectorList, Simple, Specificity,
};
pub use sheet::{Declaration, Rule, RuleKind, Sheet};
pub use values::{COLOR_NAMES, Component, Function, Rgba, Unit, Value, color_name};
