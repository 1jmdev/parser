use html::{Context, decode};

#[test]
fn decodes_named_and_numeric_references() {
    let cases = [
        ("&amp;&lt;&gt;&quot;&apos;", "&<>\"'"),
        ("&#65;&#x42;&#X43;", "ABC"),
        ("&#0;&#xD800;&#x110000;", "\u{fffd}\u{fffd}\u{fffd}"),
        ("&#128;&#x9F;", "\u{20ac}\u{178}"),
        ("&#99999999999;", "\u{fffd}"),
        ("&notit;", "\u{ac}it;"),
        ("&notin;", "\u{2209}"),
        ("&amp", "&"),
        ("&ampx", "&x"),
        ("&nosuch;", "&nosuch;"),
        ("& &# &#x; &;", "& &# &#x; &;"),
        ("&CounterClockwiseContourIntegral;", "\u{2233}"),
        ("&NotEqualTilde;", "\u{2242}\u{338}"),
        ("a&b", "a&b"),
    ];
    for (input, expected) in cases {
        assert_eq!(decode(input, Context::Text), expected, "{input}");
    }
}

#[test]
fn attribute_context_keeps_legacy_references_before_alphanumerics() {
    assert_eq!(decode("?a=1&copy=2", Context::Attribute), "?a=1&copy=2");
    assert_eq!(decode("&copyx", Context::Attribute), "&copyx");
    assert_eq!(decode("&copy;x", Context::Attribute), "\u{a9}x");
    assert_eq!(decode("&copy x", Context::Attribute), "\u{a9} x");
    assert_eq!(decode("&copyx", Context::Text), "\u{a9}x");
}

#[test]
fn borrows_text_without_references() {
    assert!(matches!(
        decode("plain", Context::Text),
        std::borrow::Cow::Borrowed(_)
    ));
}
