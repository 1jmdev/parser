use html::Document;
use proptest::prelude::*;
use select::{Matcher, query, query_first};

const PAGE: &str = r#"<!doctype html>
<html lang="en-US"><body>
<ul id="menu" class="nav main">
  <li class="item active"><a href="/a">A</a></li>
  <li class="item"><a>B</a></li>
  <li class="item disabled" data-kind="x-y"><span>C</span></li>
</ul>
<ol><li>one</li><li>two</li><li>three</li><li>four</li></ol>
<p>first</p><div></div><p>second</p><!-- note --><p lang="fr">third</p>
<form><input type="checkbox" checked><input required disabled><textarea></textarea>
<select><option selected>x</option><option>y</option></select></form>
</body></html>"#;

fn texts(document: &Document, selector: &str) -> Vec<String> {
    query(document, selector)
        .unwrap()
        .into_iter()
        .map(|node| document.text_content(node).trim().to_owned())
        .collect()
}

fn names(document: &Document, selector: &str) -> Vec<String> {
    query(document, selector)
        .unwrap()
        .into_iter()
        .map(|node| document.name(node).to_owned())
        .collect()
}

#[test]
fn compound_and_combinators() {
    let document = Document::parse(PAGE).unwrap();
    assert_eq!(texts(&document, "ul > li.active"), ["A"]);
    assert_eq!(texts(&document, "#menu .item"), ["A", "B", "C"]);
    assert_eq!(texts(&document, "body li a"), ["A", "B"]);
    assert_eq!(texts(&document, "li.item + li"), ["B", "C"]);
    assert_eq!(texts(&document, "li.active ~ li"), ["B", "C"]);
    assert_eq!(texts(&document, "div + p"), ["second"]);
    assert_eq!(texts(&document, "p ~ p"), ["second", "third"]);
    assert_eq!(texts(&document, ".nav.main > .item.disabled span"), ["C"]);
    assert!(texts(&document, "ol > .item").is_empty());
}

#[test]
fn lists_are_merged_in_document_order() {
    let document = Document::parse(PAGE).unwrap();
    assert_eq!(
        names(&document, "p, ul, ol, ul"),
        ["ul", "ol", "p", "p", "p"]
    );
    assert_eq!(
        query_first(&document, "p, ol").unwrap(),
        query_first(&document, "ol").unwrap()
    );
}

#[test]
fn attribute_operators() {
    let document = Document::parse(PAGE).unwrap();
    assert_eq!(texts(&document, "[href]"), ["A"]);
    assert_eq!(texts(&document, "a[href='/a']"), ["A"]);
    assert_eq!(texts(&document, "[class~=disabled]"), ["C"]);
    assert_eq!(texts(&document, "[data-kind|=x]"), ["C"]);
    assert_eq!(texts(&document, "[data-kind^=x-]"), ["C"]);
    assert_eq!(texts(&document, "[data-kind$='-y']"), ["C"]);
    assert_eq!(texts(&document, "[data-kind*='-']"), ["C"]);
    assert_eq!(texts(&document, "[data-kind='X-Y' i]"), ["C"]);
    assert!(texts(&document, "[data-kind='X-Y']").is_empty());
    assert!(texts(&document, "[class~='']").is_empty());
}

#[test]
fn structural_pseudo_classes() {
    let document = Document::parse(PAGE).unwrap();
    assert_eq!(texts(&document, "ol > li:first-child"), ["one"]);
    assert_eq!(texts(&document, "ol > li:last-child"), ["four"]);
    assert_eq!(texts(&document, "ol > li:nth-child(2n)"), ["two", "four"]);
    assert_eq!(texts(&document, "ol > li:nth-child(odd)"), ["one", "three"]);
    assert_eq!(
        texts(&document, "ol > li:nth-last-child(-n+2)"),
        ["three", "four"]
    );
    assert_eq!(texts(&document, "li:nth-child(2 of .item)"), ["B"]);
    assert_eq!(texts(&document, "li:nth-last-child(1 of .item)"), ["C"]);
    assert_eq!(texts(&document, "body > p:first-of-type"), ["first"]);
    assert_eq!(texts(&document, "body > p:last-of-type"), ["third"]);
    assert_eq!(texts(&document, "body > p:nth-of-type(2)"), ["second"]);
    assert_eq!(texts(&document, "body > p:nth-last-of-type(2)"), ["second"]);
    assert_eq!(
        names(&document, "body > :only-of-type"),
        ["ul", "ol", "div", "form"]
    );
    assert_eq!(names(&document, "li > :only-child"), ["a", "a", "span"]);
    assert_eq!(names(&document, "div:empty, ul:empty"), ["div"]);
    assert_eq!(names(&document, ":root"), ["html"]);
}

#[test]
fn logical_pseudo_classes() {
    let document = Document::parse(PAGE).unwrap();
    assert_eq!(texts(&document, "ul li:not(.active)"), ["B", "C"]);
    assert_eq!(
        texts(&document, ":is(ol, ul) > :where(.active, :last-child)"),
        ["A", "C", "four"]
    );
    assert_eq!(texts(&document, "li:has(> a[href])"), ["A"]);
    assert_eq!(texts(&document, "li:has(span)"), ["C"]);
    assert_eq!(texts(&document, "li:has(+ .disabled)"), ["B"]);
    assert_eq!(texts(&document, "li:has(~ .disabled)"), ["A", "B"]);
    assert_eq!(names(&document, "body > :has(.active)"), ["ul"]);
    assert!(texts(&document, ":is(:unknown-thing, nav)").is_empty());
}

#[test]
fn state_pseudo_classes() {
    let document = Document::parse(PAGE).unwrap();
    assert_eq!(names(&document, ":checked"), ["input", "option"]);
    assert_eq!(names(&document, ":disabled"), ["input"]);
    assert_eq!(names(&document, "input:enabled"), ["input"]);
    assert_eq!(names(&document, ":required"), ["input"]);
    assert_eq!(names(&document, ":read-write"), ["input", "textarea"]);
    assert_eq!(texts(&document, ":link"), ["A"]);
    assert_eq!(texts(&document, "p:lang(en)"), ["first", "second"]);
    assert_eq!(texts(&document, "p:lang(fr)"), ["third"]);
}

#[test]
fn scope_and_specificity() {
    let document = Document::parse(PAGE).unwrap();
    let menu = query_first(&document, "#menu").unwrap().unwrap();
    let matcher = Matcher::parse(&document, ":scope > li")
        .unwrap()
        .with_scope(menu);
    assert_eq!(matcher.select_within(menu).len(), 3);
    assert!(
        Matcher::parse(&document, ":scope > li")
            .unwrap()
            .select_all()
            .is_empty()
    );
    let active = query_first(&document, ".active").unwrap().unwrap();
    let matcher = Matcher::parse(&document, "li, #menu > .active, .item").unwrap();
    let specificity = matcher.specificity(active).unwrap();
    assert_eq!(
        (specificity.ids, specificity.classes, specificity.types),
        (1, 1, 0)
    );
    assert!(matcher.specificity(menu).is_none());
}

#[test]
fn invalid_selector_is_an_error() {
    let document = Document::parse(PAGE).unwrap();
    assert!(query(&document, "li >").is_err());
    assert!(query(&document, "[").is_err());
}

fn reference(document: &Document, matcher: &Matcher) -> Vec<u32> {
    (0..document.len())
        .filter(|&node| matcher.matches(node))
        .collect()
}

proptest! {
    #[test]
    fn scans_agree_with_per_node_matching(
        tags in prop::collection::vec((0..4usize, 0..4usize, any::<bool>()), 1..120),
        selector in 0..8usize,
    ) {
        let html: String = tags
            .iter()
            .map(|&(name, class, close)| {
                let name = ["div", "span", "p", "li"][name];
                let class = ["", " class=a", " class='a b'", " class=b"][class];
                let close = if close { format!("</{name}>") } else { String::new() };
                format!("<{name}{class}>{close}")
            })
            .collect();
        let document = Document::parse(&html).unwrap();
        let selector = ["span", ".a", ".a.b", "*", "div > .b", "p ~ span", "div span, .a", "li + *"][selector];
        let matcher = Matcher::parse(&document, selector).unwrap();
        prop_assert_eq!(matcher.select_all(), reference(&document, &matcher));
        prop_assert_eq!(matcher.select_first(), reference(&document, &matcher).first().copied());
    }
}
