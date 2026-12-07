//! Selector syntax: parsing into an AST with specificity, and CSS nesting resolution.

mod ast;
mod display;
mod parse;

pub use ast::{
    AttributeOperator, AttributeSelector, Combinator, Compound, Nth, PseudoClass, Selector,
    SelectorList, Simple, Specificity,
};
