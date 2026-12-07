//! Serialization of the tape back to HTML.

use std::fmt;

use crate::{
    document::Document,
    node::NodeKind,
    rules::{self, VOID},
    tags::tag,
};

/// Writes the tree as HTML with every implied end tag made explicit. Text and attribute
/// values are written as they appear in the source; text the parser joined or rewrote is
/// escaped.
///
/// ```ignore
/// let document = Document::parse("<ul><li>a<li>b</ul>")?;
/// assert_eq!(document.to_string(), "<ul><li>a</li><li>b</li></ul>");
/// ```
impl fmt::Display for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut open: Vec<u32> = Vec::new();
        for node in 0..self.len() {
            close_ended(self, &mut open, node, f)?;
            match self.kind(node) {
                NodeKind::Element => {
                    write!(f, "<{}", self.name(node))?;
                    for attribute in self.attributes(node) {
                        write!(f, " {}", attribute.name())?;
                        let value = attribute.raw_value();
                        if !value.is_empty() {
                            write!(f, "=\"{}\"", value.replace('"', "&quot;"))?;
                        }
                    }
                    f.write_str(">")?;
                    if rules::of(self.atom(node)) & VOID == 0 {
                        open.push(node);
                    }
                }
                NodeKind::Text if self.is_owned(node) && !in_raw_text(self, node) => f.write_str(
                    &self
                        .text(node)
                        .replace('&', "&amp;")
                        .replace('<', "&lt;")
                        .replace('>', "&gt;"),
                )?,
                NodeKind::Text if self.is_owned(node) => f.write_str(&self.text(node))?,
                NodeKind::Text => f.write_str(self.source().text(self.span(node)))?,
                NodeKind::Comment => write!(f, "<!--{}-->", self.text(node))?,
                NodeKind::Doctype => {
                    write!(f, "<!DOCTYPE {}>", self.source().text(self.span(node)))?
                }
            }
        }
        close_ended(self, &mut open, self.len(), f)
    }
}

fn close_ended(
    document: &Document,
    open: &mut Vec<u32>,
    node: u32,
    f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    while let Some(&top) = open.last() {
        if document.end(top) > node {
            break;
        }
        open.pop();
        write!(f, "</{}>", document.name(top))?;
    }
    Ok(())
}

/// Reports whether a text node's parent writes its content unescaped.
fn in_raw_text(document: &Document, node: u32) -> bool {
    document.parent(node).is_some_and(|parent| {
        matches!(
            document.atom(parent),
            tag::SCRIPT
                | tag::STYLE
                | tag::XMP
                | tag::IFRAME
                | tag::NOEMBED
                | tag::NOFRAMES
                | tag::NOSCRIPT
                | tag::PLAINTEXT
        )
    })
}
