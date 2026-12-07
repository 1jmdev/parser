//! Selector matching: CSS selectors compile to small programs that run right to left over an
//! HTML [`Document`](html::Document) tape, and a cascade that applies a
//! [`Sheet`](css::Sheet) to a document.

mod cascade;
mod error;
mod execute;
mod program;
mod structure;

pub use cascade::Cascade;
pub use error::{Error, Result};
pub use execute::{Matcher, query, query_first};
