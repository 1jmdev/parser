//! HTML parser: a stop-set lexer fused with a rule-table tree builder. The output is a
//! [`Document`], a pre-order node tape whose subtrees are contiguous index ranges.

mod builder;
mod document;
mod entities;
mod error;
mod lexer;
mod node;
mod rules;
mod serialize;
mod tags;

pub use document::Document;
pub use engine::{Atom, Span, Workspace};
pub use entities::{Context, decode};
pub use error::{Error, Result};
pub use node::{Attribute, Attributes, Children, Node, NodeKind};
pub use tags::{ATTRS, TAGS, attr, tag};
