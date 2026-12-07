use html::{Document, Namespace, NodeKind, attr};

#[test]
fn attributes_cover_every_value_syntax() {
    let document = body(r#"<input type="text" value='a "b"' size=10 disabled data-x = y>"#);
    let pairs: Vec<_> = document
        .attributes(0)
        .map(|attribute| (attribute.name().to_owned(), attribute.value().into_owned()))
        .collect();
    assert_eq!(
        pairs,
        [
            ("type".to_owned(), "text".to_owned()),
            ("value".to_owned(), "a \"b\"".to_owned()),
            ("size".to_owned(), "10".to_owned()),
            ("disabled".to_owned(), String::new()),
            ("data-x".to_owned(), "y".to_owned()),
        ]
    );
}

#[test]
fn duplicate_attributes_keep_the_first() {
    let document = body("<a ID=one id=two href=x>");
    assert_eq!(document.attributes(0).len(), 2);
    assert_eq!(document.attribute(0, attr::ID).as_deref(), Some("one"));
}

#[test]
fn attribute_values_decode_references_on_read() {
    let document = body("<a href=\"?a=1&amp;b=2&copy=3\" title=x&lt;y>");
    assert_eq!(
        document.attribute(0, attr::HREF).as_deref(),
        Some("?a=1&b=2&copy=3")
    );
    assert_eq!(document.attribute(0, attr::TITLE).as_deref(), Some("x<y"));
    assert_eq!(
        document.attributes(0).next().unwrap().raw_value(),
        "?a=1&amp;b=2&copy=3"
    );
}

#[test]
fn text_is_decoded_only_when_dirty() {
    let document = body("<p>a &amp; b &lt;3</p><p>plain</p>");
    assert_eq!(document.text(1), "a & b <3");
    assert!(document.span(1).is_dirty());
    assert!(!document.span(3).is_dirty());
}

#[test]
fn class_bloom_and_lookup_agree() {
    let document = body("<div class=' a  b&#x63;'></div><div></div>");
    assert!(document.has_class(0, "a"));
    assert!(document.has_class(0, "bc"));
    assert!(!document.has_class(0, "b"));
    assert_ne!(document.class_bloom(0), 0);
    assert_eq!(document.class_bloom(1), 0);
}

#[test]
fn comments_follow_tokenizer_rules() {
    let cases = [
        ("<!-- x -->", " x "),
        ("<!---->", ""),
        ("<!-->", ""),
        ("<!--->", ""),
        ("<!-- a --!>", " a "),
        ("<!-- a -- b -->", " a -- b "),
        ("<!-- open", " open"),
        ("<?xml version?>", "?xml version?"),
        ("<!foo>", "foo"),
        ("</ x>", " x"),
    ];
    for (input, content) in cases {
        let document = body(input);
        assert_eq!(document.len(), 1, "{input}");
        assert_eq!(document.kind(0), NodeKind::Comment, "{input}");
        assert_eq!(document.text(0), content, "{input}");
    }
}

#[test]
fn doctype_keeps_its_content() {
    let document = Document::parse("<!DOCTYPE html >\n<html>").unwrap();
    assert_eq!(document.kind(0), NodeKind::Doctype);
    assert_eq!(document.text(0), "html");
}

#[test]
fn raw_text_ends_only_at_its_own_end_tag() {
    let cases = [
        ("<script>a<b>&amp;</div></script >x", "a<b>&amp;</div>"),
        ("<SCRIPT>if (a</scrip) {}</ScRiPt>x", "if (a</scrip) {}"),
        ("<style>p{}</stylex></style>x", "p{}</stylex>"),
        ("<xmp><b></xmp>x", "<b>"),
        ("<title>a &amp; <b></title>x", "a & <b>"),
        ("<textarea>a&lt;</textarea>x", "a<"),
    ];
    for (input, content) in cases {
        let document = body(input);
        assert_eq!(document.len(), 3, "{input}");
        assert_eq!(document.text(1), content, "{input}");
        assert_eq!(document.text(2), "x", "{input}");
    }
}

#[test]
fn raw_text_runs_to_end_of_input_when_unclosed() {
    let document = body("<script>a</scr");
    assert_eq!(document.text(1), "a</scr");
    let document = body("<plaintext><b>a</plaintext>");
    assert_eq!(document.text(1), "<b>a</plaintext>");
}

#[test]
fn stray_less_than_signs_stay_text() {
    let document = body("a < b <3 </ c <");
    assert_eq!(document.len(), 2);
    assert_eq!(document.text(0), "a < b <3 ");
    assert_eq!(document.kind(1), NodeKind::Comment);
    assert_eq!(body("x</>y<").text(0), "xy<");
}

#[test]
fn tags_cut_off_by_end_of_input_are_dropped() {
    let document = body("<p>a<div class=\"x");
    assert_eq!(document.to_string(), "<p>a</p>");
}

#[test]
fn cdata_is_text_only_in_foreign_content() {
    let document = body("<svg><![CDATA[a<b]]></svg><![CDATA[x]]>");
    assert_eq!(document.kind(1), NodeKind::Text);
    assert_eq!(document.text(1), "a<b");
    assert_eq!(document.kind(2), NodeKind::Comment);
}

#[test]
fn foreign_style_is_parsed_as_markup() {
    let document = body("<svg><style><b>x</b></style></svg>");
    assert_eq!(document.name(2), "b");
}

#[test]
fn long_documents_cross_many_blocks() {
    let text = "<div class=item><span>&amp;</span>text</div>".repeat(500);
    let document = body(&text);
    assert_eq!(document.len(), 2000);
    assert_eq!(document.roots().count(), 500);
    assert!(document.has_class(1996, "item"));
    assert_eq!(document.text(1998), "&");
}

fn body(text: &str) -> Document {
    Document::parse_fragment(text, Namespace::Html, "body").unwrap()
}
