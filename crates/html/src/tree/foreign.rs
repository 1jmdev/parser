//! The rules for parsing tokens in foreign content: SVG and MathML.

use crate::{
    node::Namespace,
    tags::{attr, tag},
    tree::{
        builder::{Builder, Flow, StartTag, is_mathml_text_point},
        modes::Token,
    },
};

impl Builder<'_> {
    pub(crate) fn foreign(&mut self, token: Token<'_>) -> Flow {
        match token {
            Token::Comment(span) => self.insert_comment(span, None),
            Token::Doctype(..) | Token::Eof => {}
            Token::Start(start) if self.breaks_out(start) => {
                self.pop_to_html_content();
                return self.step(self.mode, token);
            }
            Token::Start(start) => {
                let (namespace, ..) = self
                    .adjusted_current()
                    .expect("foreign content has an adjusted current node");
                self.insert_element(start, namespace);
                if start.self_closing {
                    self.pop();
                }
            }
            Token::End(tag::BR | tag::P) => {
                self.pop_to_html_content();
                return self.step(self.mode, token);
            }
            Token::End(atom) => {
                for depth in (0..self.stack.len()).rev() {
                    let node = self.stack[depth];
                    if depth == 0 {
                        return Flow::Done;
                    }
                    if self.atom(node) == atom {
                        self.pop_until_node(node);
                        return Flow::Done;
                    }
                    if self.namespace(self.stack[depth - 1]) == Namespace::Html {
                        return self.step(self.mode, token);
                    }
                }
            }
        }
        Flow::Done
    }

    /// Start tags that leave foreign content.
    fn breaks_out(&self, start: &StartTag) -> bool {
        match start.atom {
            tag::B
            | tag::BIG
            | tag::BLOCKQUOTE
            | tag::BODY
            | tag::BR
            | tag::CENTER
            | tag::CODE
            | tag::DD
            | tag::DIV
            | tag::DL
            | tag::DT
            | tag::EM
            | tag::EMBED
            | tag::H1
            | tag::H2
            | tag::H3
            | tag::H4
            | tag::H5
            | tag::H6
            | tag::HEAD
            | tag::HR
            | tag::I
            | tag::IMG
            | tag::LI
            | tag::LISTING
            | tag::MENU
            | tag::META
            | tag::NOBR
            | tag::OL
            | tag::P
            | tag::PRE
            | tag::RUBY
            | tag::S
            | tag::SMALL
            | tag::SPAN
            | tag::STRONG
            | tag::STRIKE
            | tag::SUB
            | tag::SUP
            | tag::TABLE
            | tag::TT
            | tag::U
            | tag::UL
            | tag::VAR => true,
            tag::FONT => [attr::COLOR, attr::FACE, attr::SIZE]
                .iter()
                .any(|&name| self.attribute(start.attributes.clone(), name).is_some()),
            _ => false,
        }
    }

    /// Pops until the current node is HTML, a MathML text integration point, or an HTML
    /// integration point.
    fn pop_to_html_content(&mut self) {
        while let Some(node) = self.current() {
            let (namespace, atom) = (self.namespace(node), self.atom(node));
            if namespace == Namespace::Html
                || (namespace == Namespace::MathMl && is_mathml_text_point(atom))
                || self.is_html_integration_point(namespace, atom, Some(node))
            {
                return;
            }
            self.pop();
        }
    }
}
