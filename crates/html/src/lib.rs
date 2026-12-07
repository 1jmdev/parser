//! HTML parser: a stop-set tokenizer driving a WHATWG tree builder. The output is a
//! [`Document`], a pre-order node tape whose subtrees are contiguous index ranges.

mod doctype;
mod document;
mod entities;
mod error;
mod lexer;
mod names;
mod node;
mod rules;
mod serialize;
mod tags;
mod tree;

pub use doctype::{Doctype, QuirksMode};
pub use document::{Document, Options};
pub use engine::{Atom, Span, Workspace};
pub use entities::{Context, decode};
pub use error::{Error, Result};
pub use names::attribute_namespace;
pub use node::{Attribute, Attributes, Children, Namespace, Node, NodeKind};
pub use tags::{ATTRS, TAGS, attr, tag};
