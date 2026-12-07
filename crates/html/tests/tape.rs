use html::{Atom, Document, NodeKind, Workspace, tag};
use proptest::prelude::*;

#[test]
fn design_example_produces_documented_tape() {
    let document = Document::parse("<ul><li>a<li>b</ul><p>x").unwrap();
    let rows: Vec<_> = (0..document.len())
        .map(|node| {
            (
                document.kind(node),
                document.atom(node),
                document.parent(node),
                document.end(node),
            )
        })
        .collect();
    let none = Atom::NONE;
    assert_eq!(
        rows,
        [
            (NodeKind::Element, tag::UL, None, 5),
            (NodeKind::Element, tag::LI, Some(0), 3),
            (NodeKind::Text, none, Some(1), 3),
            (NodeKind::Element, tag::LI, Some(0), 5),
            (NodeKind::Text, none, Some(3), 5),
            (NodeKind::Element, tag::P, None, 7),
            (NodeKind::Text, none, Some(5), 7),
        ]
    );
    assert_eq!(document.text(2), "a");
    assert_eq!(document.text(6), "x");
}

#[test]
fn navigation_follows_subtree_ranges() {
    let document = Document::parse("<div><a></a><b><i></i></b>t</div><hr>").unwrap();
    assert_eq!(document.roots().collect::<Vec<_>>(), [0, 5]);
    assert_eq!(document.children(0).collect::<Vec<_>>(), [1, 2, 4]);
    assert_eq!(document.first_child(2), Some(3));
    assert_eq!(document.first_child(1), None);
    assert_eq!(document.next_sibling(1), Some(2));
    assert_eq!(document.next_sibling(4), None);
    assert_eq!(document.subtree(2), 2..4);
    assert_eq!(document.text_content(0), "t");
}

#[test]
fn reparsing_with_a_workspace_matches_a_fresh_parse() {
    let mut workspace = Workspace::new();
    let mut document = Document::default();
    for text in [
        "<my-widget a=1><p>x<my-widget>y</my-widget></p>",
        "<table><tr><td>1<td>2</table>",
        "<other-tag class='a b'><my-widget></my-widget>",
    ] {
        document.parse_with(&mut workspace, text).unwrap();
        let fresh = Document::parse(text).unwrap();
        assert_eq!(document.to_string(), fresh.to_string());
        assert_eq!(document.atoms(), fresh.atoms());
        assert_eq!(document.blooms(), fresh.blooms());
    }
}

#[test]
fn custom_elements_get_dynamic_atoms_shared_by_name() {
    let document = Document::parse("<my-el></my-el><MY-EL></my-el><x-other>").unwrap();
    assert!(!document.atom(0).is_static());
    assert_eq!(document.atom(0), document.atom(1));
    assert_ne!(document.atom(0), document.atom(2));
    assert_eq!(document.tag_atom("My-El"), Some(document.atom(0)));
    assert_eq!(document.name(1), "MY-EL");
    assert_eq!(document.end(0), 1);
}

fn check_invariants(document: &Document) {
    for node in 0..document.len() {
        let end = document.end(node);
        assert!(node < end && end <= document.len());
        if let Some(parent) = document.parent(node) {
            assert!(parent < node && end <= document.end(parent));
            assert!(document.is_element(parent));
        }
        if !document.is_element(node) {
            assert_eq!(end, node + 1);
        }
        for child in document.children(node) {
            assert_eq!(document.parent(child), Some(node));
        }
    }
    let mut covered = 0;
    for root in document.roots() {
        assert_eq!(root, covered);
        assert_eq!(document.parent(root), None);
        covered = document.end(root);
    }
    assert_eq!(covered, document.len());
}

proptest! {
    #[test]
    fn arbitrary_markup_yields_a_well_formed_tape(
        text in "(<(/)?(p|li|ul|td|tr|table|div|b|i|a|span|svg|script|title|x-y|h1|h2|select|option)( [a-z]{1,3}(=('[^']*'|\"[^\"]*\"|[a-z&;]*))?)*( /)?>|[a-z &;<>]{0,6}|<!--[a-z-]{0,5}-->|<!doctype html>){0,40}"
    ) {
        let document = Document::parse(&text).unwrap();
        check_invariants(&document);
        let reparsed = Document::parse(&document.to_string()).unwrap();
        prop_assert_eq!(reparsed.len() <= document.len() + 1, true);
    }

    #[test]
    fn any_text_parses_without_panicking(text in "\\PC{0,200}") {
        let document = Document::parse(&text).unwrap();
        check_invariants(&document);
        for node in 0..document.len() {
            let _ = document.text(node);
            for attribute in document.attributes(node) {
                let _ = attribute.value();
            }
        }
    }
}
