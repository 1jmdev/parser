use css::{Sheet, property};
use html::Document;
use select::{Cascade, query_first};

#[test]
fn winner_follows_importance_specificity_and_order() {
    let document =
        Document::parse(r#"<div id="main" class="box"><p class="note">x</p><p>y</p></div>"#)
            .unwrap();
    let sheet = Sheet::parse(
        "p { color: red; margin: 0 }
         .note { color: blue }
         div p { color: green }
         p { color: black !important; margin: 1px }
         #main .note { color: white }
         .box { & > p { padding: 2px } top: 3px }",
    )
    .unwrap();
    let cascade = Cascade::new(&document, &sheet);
    let note = query_first(&document, ".note").unwrap().unwrap();
    let plain = query_first(&document, "p:not(.note)").unwrap().unwrap();
    let div = query_first(&document, "div").unwrap().unwrap();
    let value = |node, property| {
        cascade
            .value(node, property)
            .map(|declaration| declaration.value_text().to_owned())
    };
    assert_eq!(value(note, property::COLOR).as_deref(), Some("black"));
    assert_eq!(value(note, property::MARGIN).as_deref(), Some("1px"));
    assert_eq!(value(plain, property::PADDING).as_deref(), Some("2px"));
    assert_eq!(value(div, property::TOP).as_deref(), Some("3px"));
    assert_eq!(value(div, property::COLOR), None);
    let colors: Vec<_> = cascade
        .declarations(note)
        .filter(|declaration| declaration.property() == property::COLOR)
        .map(|declaration| declaration.value_text().to_owned())
        .collect();
    assert_eq!(colors, ["red", "green", "blue", "white", "black"]);
}
