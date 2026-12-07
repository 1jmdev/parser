//! Lazy declaration values: each property's value stays a span until it is first read.

pub(crate) mod color;
mod component;
mod grammar;
pub(crate) mod named;
mod number;
mod parse;
mod unit;

pub use color::Rgba;
pub use component::{Component, Function, Value};
pub use named::{COLOR_NAMES, color_name};
pub use unit::Unit;

pub(crate) use parse::parse;
