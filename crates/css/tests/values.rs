use css::{Component, Rgba, Sheet, Unit, keyword};

fn value(property: &str, text: &str) -> Vec<Component> {
    let sheet = Sheet::parse(&format!("a{{{property}:{text}}}")).unwrap();
    sheet.declaration(0).value().components().to_vec()
}

fn color(text: &str) -> Option<Rgba> {
    let sheet = Sheet::parse(&format!("a{{color:{text}}}")).unwrap();
    sheet.declaration(0).value().color()
}

#[test]
fn numbers_parse_with_every_syntax() {
    let cases: [(&str, f32); 12] = [
        ("0", 0.0),
        ("7", 7.0),
        ("12345678", 12_345_678.0),
        ("1234567890123", 1_234_567_890_123.0),
        ("-3.25", -3.25),
        ("+.5", 0.5),
        ("1e3", 1000.0),
        ("2.5E-2", 0.025),
        ("10e+1", 100.0),
        ("0.000001", 0.000_001),
        ("00042", 42.0),
        ("3.14159265", 3.141_592_7),
    ];
    for (text, expected) in cases {
        assert_eq!(
            value("opacity", text),
            [Component::Number(expected)],
            "{text}"
        );
    }
}

#[test]
fn dimensions_and_percentages_carry_units() {
    assert_eq!(
        value("transform", "1em 2REM 3e2px -4.5% 90deg 1.5s 2x 1fr 3foo"),
        [
            Component::Dimension(1.0, Unit::Em),
            Component::Dimension(2.0, Unit::Rem),
            Component::Dimension(300.0, Unit::Px),
            Component::Percentage(-4.5),
            Component::Dimension(90.0, Unit::Deg),
            Component::Dimension(1.5, Unit::S),
            Component::Dimension(2.0, Unit::X),
            Component::Dimension(1.0, Unit::Fr),
            Component::Dimension(3.0, Unit::Unknown),
        ]
    );
}

#[test]
fn length_properties_read_unitless_zero_as_pixels() {
    assert_eq!(value("width", "0"), [Component::Dimension(0.0, Unit::Px)]);
    assert_eq!(value("opacity", "0"), [Component::Number(0.0)]);
}

#[test]
fn hex_colors_decode_every_length() {
    assert_eq!(color("#f00"), Some(Rgba::opaque(255, 0, 0)));
    assert_eq!(color("#F00A"), Some(Rgba::new(255, 0, 0, 0xaa)));
    assert_eq!(color("#1a2B3c"), Some(Rgba::opaque(0x1a, 0x2b, 0x3c)));
    assert_eq!(color("#1a2b3c80"), Some(Rgba::new(0x1a, 0x2b, 0x3c, 0x80)));
    assert_eq!(color("#12345"), None);
    assert_eq!(color("#ggg"), None);
}

#[test]
fn color_functions_convert_to_rgba() {
    assert_eq!(color("rgb(255, 128, 0)"), Some(Rgba::opaque(255, 128, 0)));
    assert_eq!(color("rgba(255,0,0,0.5)"), Some(Rgba::new(255, 0, 0, 128)));
    assert_eq!(
        color("rgb(100% 0% 0% / 25%)"),
        Some(Rgba::new(255, 0, 0, 64))
    );
    assert_eq!(color("RGB(0 0 255)"), Some(Rgba::opaque(0, 0, 255)));
    assert_eq!(color("hsl(120, 100%, 50%)"), Some(Rgba::opaque(0, 255, 0)));
    assert_eq!(
        color("hsl(0.5turn 100% 25% / 0.5)"),
        Some(Rgba::new(0, 128, 128, 128))
    );
    assert_eq!(color("hwb(0 0% 0%)"), Some(Rgba::opaque(255, 0, 0)));
    assert_eq!(color("hwb(0 60% 60%)"), Some(Rgba::opaque(128, 128, 128)));
    assert_eq!(color("rgb(1, 2)"), None);
}

#[test]
fn named_colors_resolve_except_in_raw_grammars() {
    assert_eq!(color("RebeccaPurple"), Some(Rgba::opaque(0x66, 0x33, 0x99)));
    assert_eq!(color("transparent"), Some(Rgba::TRANSPARENT));
    assert_eq!(
        value("border", "1px solid red"),
        [
            Component::Dimension(1.0, Unit::Px),
            Component::Keyword(keyword::SOLID),
            Component::Color(Rgba::opaque(255, 0, 0)),
        ]
    );
    assert!(matches!(
        value("font-family", "red")[..],
        [Component::Ident(_)]
    ));
}

#[test]
fn functions_strings_and_urls_nest() {
    let sheet = Sheet::parse(
        r#"a{background:url( "a b.png" ) url(c.png) var(--x, calc(1px + 2%)) "q\"s" #main}"#,
    )
    .unwrap();
    let value = sheet.declaration(0).value();
    let components = value.components();
    let text = |component: &Component| match component {
        Component::Url(span) | Component::String(span) | Component::Hash(span) => {
            sheet.text(*span).into_owned()
        }
        _ => String::new(),
    };
    assert_eq!(text(&components[0]), "a b.png");
    assert_eq!(text(&components[1]), "c.png");
    let Component::Function(var) = &components[2] else {
        panic!("expected a function, found {:?}", components[2]);
    };
    assert_eq!(var.name, css::function::VAR);
    assert_eq!(value.arguments(var).len(), 3);
    let Component::Function(calc) = &value.arguments(var)[2] else {
        panic!("expected calc");
    };
    assert_eq!(
        value.arguments(calc),
        [
            Component::Dimension(1.0, Unit::Px),
            Component::Delimiter('+'),
            Component::Percentage(2.0),
        ]
    );
    assert_eq!(text(&components[3]), "q\"s");
    assert_eq!(text(&components[4]), "main");
}

#[test]
fn identifiers_keywords_and_comments() {
    let components = value("display", "/* c */ Inline-Flex /* d */ my-ident -moz-x");
    assert_eq!(components[0], Component::Keyword(keyword::INLINE_FLEX));
    assert!(matches!(components[1], Component::Ident(_)));
    assert!(matches!(components[2], Component::Ident(_)));
    assert_eq!(components.len(), 3);
}

#[test]
fn unescape_decodes_css_escapes() {
    assert_eq!(css::unescape(r"\31 0px"), "10px");
    assert_eq!(css::unescape(r"a\:b\\c"), "a:b\\c");
    assert_eq!(css::unescape(r"\0"), "\u{fffd}");
    assert_eq!(css::unescape(r"\1F600x"), "\u{1f600}x");
}
