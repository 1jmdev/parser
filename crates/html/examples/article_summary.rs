use html::{Document, attr, tag};

const PAGE: &str = r##"<!doctype html>
<html>
<head>
  <title>Getting started with Rust</title>
  <meta name="description" content="A short introduction to the Rust language.">
</head>
<body>
  <h1>Getting started with Rust</h1>
  <p>Install the toolchain with <a href="https://rustup.rs">rustup</a>.</p>
  <h2>Ownership</h2>
  <p>Every value has one owner. See <a href="#borrowing">borrowing</a>.</p>
  <img src="/images/ownership.png">
  <h2 id="borrowing">Borrowing</h2>
  <p>References let code use a value without owning it.</p>
  <img src="/images/borrow.png" alt="Borrow diagram">
  <p>Continue with the <a href="/book/traits">traits chapter</a>.</p>
  <script>console.log("tracking")</script>
</body>
</html>"##;

fn main() {
    let document = &Document::parse(PAGE).unwrap();
    let elements = |atom| (0..document.len()).filter(move |&node| document.atom(node) == atom);

    let title = elements(tag::TITLE).next().unwrap();
    println!("title: {}", document.text_content(title));

    let description = elements(tag::META)
        .find(|&node| document.attribute(node, attr::NAME).as_deref() == Some("description"))
        .and_then(|node| document.attribute(node, attr::CONTENT));
    println!("description: {}", description.unwrap_or_default());

    println!("\noutline:");
    for node in
        (0..document.len()).filter(|&node| [tag::H1, tag::H2].contains(&document.atom(node)))
    {
        let indent = if document.atom(node) == tag::H1 {
            ""
        } else {
            "  "
        };
        println!("{indent}{}", document.text_content(node));
    }

    println!("\nlinks:");
    for node in elements(tag::A) {
        let href = document.attribute(node, attr::HREF).unwrap_or_default();
        let kind = match href.chars().next() {
            Some('#') => "in-page",
            Some('/') => "internal",
            _ => "external",
        };
        println!("  {kind:<9} {href:<20} {}", document.text_content(node));
    }

    println!("\nimages without alt text:");
    for node in elements(tag::IMG).filter(|&node| document.attribute(node, attr::ALT).is_none()) {
        println!("  {}", document.attribute(node, attr::SRC).unwrap());
    }

    let words: usize = elements(tag::P)
        .map(|node| document.text_content(node).split_whitespace().count())
        .sum();
    println!("\nwords in paragraphs: {words}");
}
