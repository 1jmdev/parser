use css::{Combinator, Error, Nth, PseudoClass, SelectorList, Simple, Specificity};

fn round_trip(text: &str) -> String {
    SelectorList::parse(text)
        .unwrap_or_else(|error| panic!("{text}: {error}"))
        .to_string()
}

#[test]
fn parses_and_serializes_every_construct() {
    let cases = [
        ("ul > li.active", "ul > li.active"),
        ("A  B+C ~ d", "a b + c ~ d"),
        ("*.x#y[z]", "*.x#y[z]"),
        ("[href^='http' i]", "[href^=\"http\" i]"),
        (
            "[a~=b][c|=d][e$=f][g*=\"h\"]",
            "[a~=\"b\"][c|=\"d\"][e$=\"f\"][g*=\"h\"]",
        ),
        ("li:nth-child( 2n + 1 )", "li:nth-child(2n+1)"),
        (":nth-child(odd of .x, .y)", ":nth-child(2n+1 of .x, .y)"),
        (":nth-last-of-type(-n+3)", ":nth-last-of-type(-1n+3)"),
        ("a:not(.b, [c]):is(p, q)", "a:not(.b, [c]):is(p, q)"),
        (":where(:invalid-thing, p)", ":where(p)"),
        ("div:has(> img, + p)", "div:has(> img, + p)"),
        ("p::before", "p::before"),
        ("p:after", "p::after"),
        ("svg|rect, *|*", "rect, *"),
        (".a\\:b", ".a:b"),
        ("a:hover:lang(en)", "a:hover:lang(en)"),
        ("/* x */ a /* y */ > b", "a > b"),
    ];
    for (input, expected) in cases {
        assert_eq!(round_trip(input), expected, "{input}");
    }
}

#[test]
fn specificity_follows_selectors_level_4() {
    let cases = [
        ("*", Specificity::new(0, 0, 0)),
        ("li", Specificity::new(0, 0, 1)),
        ("ul li.red", Specificity::new(0, 1, 2)),
        ("#a.b[c]:first-child", Specificity::new(1, 3, 0)),
        (":is(#a, p) b", Specificity::new(1, 0, 1)),
        (":where(#a) b", Specificity::new(0, 0, 1)),
        (":not(.a, #b)", Specificity::new(1, 0, 0)),
        (":nth-child(2 of #a)", Specificity::new(1, 1, 0)),
        ("p::before", Specificity::new(0, 0, 2)),
    ];
    for (input, expected) in cases {
        assert_eq!(
            SelectorList::parse(input).unwrap().specificity(),
            expected,
            "{input}"
        );
    }
}

#[test]
fn structure_is_exposed() {
    let list = SelectorList::parse("ul > li.active").unwrap();
    let selector = &list.selectors()[0];
    assert_eq!(selector.combinators(), [Combinator::Child]);
    assert_eq!(
        selector.compounds()[1].simples(),
        [Simple::Type("li".into()), Simple::Class("active".into())]
    );
    let list = SelectorList::parse(":nth-child(-2n+5)").unwrap();
    assert_eq!(
        list.selectors()[0].compounds()[0].simples(),
        [Simple::Pseudo(PseudoClass::NthChild(
            Nth {
                step: -2,
                offset: 5
            },
            None
        ))]
    );
}

#[test]
fn nth_matches_positions() {
    let positions = |nth: Nth| {
        (1..=10)
            .filter(|&position| nth.matches(position))
            .collect::<Vec<_>>()
    };
    assert_eq!(positions(Nth { step: 2, offset: 1 }), [1, 3, 5, 7, 9]);
    assert_eq!(
        positions(Nth {
            step: -1,
            offset: 3
        }),
        [1, 2, 3]
    );
    assert_eq!(positions(Nth { step: 0, offset: 4 }), [4]);
    assert_eq!(
        positions(Nth {
            step: 3,
            offset: -1
        }),
        [2, 5, 8]
    );
}

#[test]
fn invalid_selectors_report_offsets() {
    let cases = [
        ("", 0),
        ("a >", 3),
        ("a,,b", 2),
        ("a:unknown", 9),
        ("[a=]", 3),
        ("a[b", 3),
        ("a)", 1),
        (":nth-child(x)", 11),
    ];
    for (input, offset) in cases {
        match SelectorList::parse(input) {
            Err(Error::Selector { offset: found, .. }) => assert_eq!(found, offset, "{input}"),
            other => panic!("{input}: expected an error, got {other:?}"),
        }
    }
}

#[test]
fn nesting_substitutes_the_parent() {
    let parent = SelectorList::parse(".a, #b").unwrap();
    let nested = SelectorList::parse_relative("&.c, > d, e &")
        .unwrap()
        .nest(&parent);
    assert_eq!(
        nested.to_string(),
        ":is(.a, #b).c, :is(.a, #b) > d, e :is(.a, #b)"
    );
    assert_eq!(
        nested.selectors()[0].specificity(),
        Specificity::new(1, 1, 0)
    );
}
