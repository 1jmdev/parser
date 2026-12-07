use css::Sheet;
use html::{Atom, Document, NodeKind, tag};
use select::Cascade;

const EMAIL: &str = r#"<div class="container">
  <h1>Your order has shipped</h1>
  <p>Order <span id="order">#4821</span> is on its way.</p>
  <p><a class="button" href="https://example.com/track">Track package</a></p>
  <p class="footer">You received this because you placed an order.</p>
</div>"#;

const STYLESHEET: &str = r#"
.container { max-width: 600px; margin: 0 auto; font-family: Arial, sans-serif }
h1 { font-size: 24px; color: #111 }
p { line-height: 1.5; color: #333 }
.button { background: #0066ff; color: white; padding: 12px 20px }
.footer { font-size: 12px; color: #999 }
#order { font-weight: bold }
"#;

fn inline_style(cascade: &Cascade, node: u32) -> String {
    cascade
        .declarations(node)
        .filter(|declaration| declaration.property() != Atom::NONE)
        .filter(|declaration| {
            cascade
                .value(node, declaration.property())
                .is_some_and(|winner| winner.index() == declaration.index())
        })
        .map(|declaration| {
            format!(
                "{}: {}",
                declaration.name(),
                declaration.value_text().trim()
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn main() {
    let document = Document::parse(EMAIL).unwrap();
    let sheet = Sheet::parse(STYLESHEET).unwrap();
    let cascade = Cascade::new(&document, &sheet);

    let mut output = String::new();
    let mut open = Vec::new();

    for node in 0..document.len() {
        while open.last().is_some_and(|&top| document.end(top) <= node) {
            output += &format!("</{}>", document.name(open.pop().unwrap()));
        }

        match document.kind(node) {
            NodeKind::Element => {
                output += &format!("<{}", document.name(node));
                for attribute in document.attributes(node) {
                    output += &format!(" {}=\"{}\"", attribute.name(), attribute.raw_value());
                }

                let style = inline_style(&cascade, node);
                if !style.is_empty() {
                    output += &format!(" style=\"{style}\"");
                }
                output += ">";

                if ![tag::BR, tag::IMG, tag::HR].contains(&document.atom(node)) {
                    open.push(node);
                }
            }
            NodeKind::Text => output += document.source().text(document.span(node)),
            _ => {}
        }
    }

    while let Some(top) = open.pop() {
        output += &format!("</{}>", document.name(top));
    }

    println!("{output}");
}
