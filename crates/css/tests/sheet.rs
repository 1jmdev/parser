use css::{Component, Rgba, RuleKind, Sheet, Unit, at_rule, property};

fn summary(sheet: &Sheet) -> Vec<(RuleKind, String, Vec<(String, String)>, u32)> {
    sheet
        .rules()
        .map(|rule| {
            let declarations = rule
                .declarations()
                .map(|declaration| {
                    (
                        declaration.name().to_owned(),
                        declaration.value_text().to_owned(),
                    )
                })
                .collect();
            (
                rule.kind(),
                rule.prelude().into_owned(),
                declarations,
                rule.end(),
            )
        })
        .collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn design_example_produces_documented_tapes() {
    let sheet = Sheet::parse("a{color:red;margin:0 4px}@media(x){b{top:0}}").unwrap();
    assert_eq!(
        summary(&sheet),
        [
            (
                RuleKind::Style,
                "a".into(),
                pairs(&[("color", "red"), ("margin", "0 4px")]),
                1
            ),
            (RuleKind::At, "(x)".into(), vec![], 3),
            (RuleKind::Style, "b".into(), pairs(&[("top", "0")]), 3),
        ]
    );
    assert_eq!(sheet.rule(1).atom(), at_rule::MEDIA);
    assert_eq!(sheet.rule(2).parent().map(|rule| rule.index()), Some(1));
    assert_eq!(sheet.declaration(0).property(), property::COLOR);
    assert_eq!(
        sheet.declaration(0).value().color(),
        Some(Rgba::new(255, 0, 0, 255))
    );
    assert_eq!(
        sheet.declaration(1).value().components(),
        [
            Component::Dimension(0.0, Unit::Px),
            Component::Dimension(4.0, Unit::Px)
        ]
    );
    assert_eq!(
        sheet.declaration(2).value().components(),
        [Component::Dimension(0.0, Unit::Px)]
    );
}

#[test]
fn whitespace_comments_and_important_are_trimmed() {
    let sheet = Sheet::parse(
        "/* header */ a , b /* trailing */ {\n  /* lead */ Color /* x */ : red /* y */ ;\n  margin: 0 ! IMPORTANT;\n  top: 1px/* z */}",
    )
    .unwrap();
    assert_eq!(sheet.rule(0).prelude(), "a , b");
    assert_eq!(
        sheet
            .rule(0)
            .declarations()
            .map(|declaration| (
                declaration.name(),
                declaration.value_text(),
                declaration.important()
            ))
            .collect::<Vec<_>>(),
        [
            ("color", "red", false),
            ("margin", "0", true),
            ("top", "1px", false)
        ]
    );
}

#[test]
fn strings_and_urls_hide_structural_bytes() {
    let sheet = Sheet::parse(
        r#"a{content:"}{;:";background:url(data:image/png;base64,AA==)}b[title="a{b}"]{x:y}"#,
    )
    .unwrap();
    assert_eq!(
        summary(&sheet),
        [
            (
                RuleKind::Style,
                "a".into(),
                pairs(&[
                    ("content", "\"}{;:\""),
                    ("background", "url(data:image/png;base64,AA==)")
                ]),
                1
            ),
            (
                RuleKind::Style,
                r#"b[title="a{b}"]"#.into(),
                pairs(&[("x", "y")]),
                2
            ),
        ]
    );
}

#[test]
fn statement_at_rules_have_no_block() {
    let sheet =
        Sheet::parse("@charset \"utf-8\";@import url(x.css) screen;a{b:c}@layer base;").unwrap();
    let rules: Vec<_> = sheet
        .rules()
        .map(|rule| {
            (
                rule.name().unwrap_or("-").to_owned(),
                rule.prelude().into_owned(),
                rule.end(),
            )
        })
        .collect();
    assert_eq!(
        rules,
        [
            ("charset".to_owned(), "\"utf-8\"".to_owned(), 1),
            ("import".to_owned(), "url(x.css) screen".to_owned(), 2),
            ("-".to_owned(), "a".to_owned(), 3),
            ("layer".to_owned(), "base".to_owned(), 4),
        ]
    );
}

#[test]
fn nesting_groups_trailing_declarations() {
    let sheet = Sheet::parse(".card{color:red;&:hover{color:blue}> p{margin:0}top:1px}").unwrap();
    assert_eq!(
        summary(&sheet),
        [
            (
                RuleKind::Style,
                ".card".into(),
                pairs(&[("color", "red")]),
                4
            ),
            (
                RuleKind::Style,
                "&:hover".into(),
                pairs(&[("color", "blue")]),
                2
            ),
            (RuleKind::Style, "> p".into(), pairs(&[("margin", "0")]), 3),
            (
                RuleKind::NestedDeclarations,
                String::new(),
                pairs(&[("top", "1px")]),
                4
            ),
        ]
    );
    let nested = |index: u32| sheet.rule(index).selectors().unwrap().to_string();
    assert_eq!(nested(1), ":is(.card):hover");
    assert_eq!(nested(2), ":is(.card) > p");
}

#[test]
fn keyframe_rules_are_marked() {
    let sheet = Sheet::parse("@keyframes spin{from{rotate:0deg}50%{rotate:180deg}}").unwrap();
    let kinds: Vec<_> = sheet.rules().map(|rule| rule.kind()).collect();
    assert_eq!(
        kinds,
        [RuleKind::At, RuleKind::Keyframe, RuleKind::Keyframe]
    );
    assert_eq!(sheet.rule(2).prelude(), "50%");
    assert!(sheet.rule(1).selectors().is_none());
}

#[test]
fn malformed_input_recovers() {
    let sheet = Sheet::parse("}a{b:c;;;d}e{f:g").unwrap();
    assert_eq!(
        summary(&sheet),
        [
            (RuleKind::Style, "a".into(), pairs(&[("b", "c")]), 1),
            (RuleKind::Style, "e".into(), pairs(&[("f", "g")]), 2),
        ]
    );
}

#[test]
fn custom_properties_are_case_sensitive() {
    let sheet = Sheet::parse("a{--Main:1;--main:2;COLOR:red;-webkit-thing:x}").unwrap();
    let atoms: Vec<_> = sheet
        .rule(0)
        .declarations()
        .map(|declaration| declaration.property())
        .collect();
    assert_ne!(atoms[0], atoms[1]);
    assert_eq!(atoms[2], property::COLOR);
    assert_eq!(sheet.property_atom("--Main"), Some(atoms[0]));
    assert_eq!(sheet.property_atom("-WEBKIT-thing"), Some(atoms[3]));
    assert_eq!(sheet.declaration(3).name(), "-webkit-thing");
}

#[test]
fn reparsing_with_a_workspace_resets_lazy_caches() {
    let mut workspace = css::Workspace::new();
    let mut sheet = Sheet::default();
    sheet.parse_with(&mut workspace, "a{color:red}").unwrap();
    assert_eq!(
        sheet.declaration(0).value().color(),
        Some(Rgba::opaque(255, 0, 0))
    );
    sheet.parse_with(&mut workspace, "b{color:blue}").unwrap();
    assert_eq!(
        sheet.declaration(0).value().color(),
        Some(Rgba::opaque(0, 0, 255))
    );
    assert_eq!(sheet.rule(0).selectors().unwrap().to_string(), "b");
}

#[test]
fn large_sheets_parse_identically_in_parallel_chunks() {
    let rule = "a.b > c[d=\"};\"] { color: #fff; margin: 0 auto; /* ; } */ }\n";
    let text = rule.repeat(3 << 15);
    assert!(text.len() as u32 >= 2 * css::structure::PARALLEL_CHUNK);
    let sheet = Sheet::parse(&text).unwrap();
    assert_eq!(sheet.rule_count(), 3 << 15);
    assert_eq!(sheet.declaration_count(), 3 << 16);
    let last = sheet.rule(sheet.rule_count() - 1);
    assert_eq!(last.prelude(), "a.b > c[d=\"};\"]");
    assert_eq!(last.declarations().last().unwrap().value_text(), "0 auto");
}
