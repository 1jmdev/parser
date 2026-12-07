//! Tree construction following the WHATWG HTML standard.

mod body;
mod builder;
mod foreign;
mod formatting;
mod layout;
mod modes;
mod table;

pub(crate) use builder::{Builder, Content, FragmentContext, OWNED, StartTag};
