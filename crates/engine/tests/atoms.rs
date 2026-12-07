use engine::{Atom, Interner, Key, Source, Span, atoms};

atoms! {
    mod sample => SAMPLE {
        A = "a",
        DIV = "div",
        SPAN = "span",
        ARIA_DESCRIBEDBY = "aria-describedby",
        DECORATION_COLOR = "text-decoration-color",
        DECORATION_STYLE = "text-decoration-style",
        TIMING = "animation-timing-function",
        TRANSITION_TIMING = "transition-timing-function",
    }
}

fn lookup_in(text: &str, start: u32, end: u32) -> Option<Atom> {
    let source = Source::padded(text).unwrap();
    SAMPLE.lookup(
        &Key::at(&source, start, end, true),
        source.slice(start, end),
    )
}

#[test]
fn lookup_finds_every_name_case_insensitively() {
    for (index, name) in sample::NAMES.iter().enumerate() {
        let expected = Some(Atom(index as u16));
        assert_eq!(SAMPLE.get(name), expected);
        assert_eq!(SAMPLE.get(&name.to_ascii_uppercase()), expected);
        let text = format!("<{}>", name.to_ascii_uppercase());
        assert_eq!(lookup_in(&text, 1, name.len() as u32 + 1), expected);
    }
}

#[test]
fn lookup_rejects_near_misses() {
    for name in [
        "",
        "di",
        "divv",
        "dív",
        "aria-describedb",
        "text-decoration-colour",
        "animation-timing-functiom",
        "animation-xxxxxx-function",
        "a\0",
    ] {
        assert_eq!(SAMPLE.get(name), None, "{name}");
    }
}

#[test]
fn key_from_padded_source_matches_key_from_slice() {
    let text = "xx Text-Decoration-Color yy";
    let source = Source::padded(text).unwrap();
    assert_eq!(
        Key::at(&source, 3, 24, true),
        Key::from_bytes(b"text-decoration-color", true)
    );
    assert_ne!(
        Key::at(&source, 3, 24, false),
        Key::from_bytes(b"text-decoration-color", false)
    );
}

#[test]
fn fold_leaves_non_letters_unchanged() {
    assert_ne!(
        Key::from_bytes(b"a_b", true),
        Key::from_bytes(b"a\x7fb", true)
    );
    assert_ne!(Key::from_bytes(b"@", true), Key::from_bytes(b"`", true));
    assert_ne!(Key::from_bytes(b"[", true), Key::from_bytes(b"{", true));
}

#[test]
fn constants_name_their_table_entries() {
    assert_eq!(
        SAMPLE.name(sample::TIMING),
        Some("animation-timing-function")
    );
    assert_eq!(SAMPLE.get("SPAN"), Some(sample::SPAN));
}

#[test]
fn interner_assigns_stable_dynamic_ids() {
    let text = "my-element MY-ELEMENT other-element my-element-with-a-very-long-name-a my-element-with-a-very-long-name-b";
    let source = Source::padded(text).unwrap();
    let mut interner = Interner::new();
    let mut intern = |start: u32, end: u32| {
        interner.intern(
            &source,
            Span::new(start, end),
            Key::at(&source, start, end, true),
            true,
        )
    };
    let first = intern(0, 10);
    assert_eq!(first, Atom(Atom::FIRST_DYNAMIC));
    assert_eq!(intern(11, 21), first);
    let other = intern(22, 35);
    assert_ne!(other, first);
    let long_a = intern(36, 70);
    let long_b = intern(71, 105);
    assert_ne!(long_a, long_b);
    assert_eq!(intern(36, 70), long_a);
    assert_eq!(
        interner.find(
            &source,
            Key::from_bytes(b"other-element", true),
            b"other-element",
            true
        ),
        Some(other)
    );
    assert_eq!(interner.span(other), Some(Span::new(22, 35)));
    interner.clear();
    assert!(interner.is_empty());
    assert_eq!(
        interner.find(
            &source,
            Key::from_bytes(b"other-element", true),
            b"other-element",
            true
        ),
        None
    );
}

#[test]
fn interner_grows_past_its_initial_capacity() {
    let text: String = (0..5000).map(|index| format!("n{index} ")).collect();
    let source = Source::padded(&text).unwrap();
    let mut interner = Interner::new();
    let mut atoms = Vec::new();
    let mut start = 0;
    for word in text.split_whitespace() {
        let end = start + word.len() as u32;
        atoms.push(interner.intern(
            &source,
            Span::new(start, end),
            Key::at(&source, start, end, false),
            false,
        ));
        start = end + 1;
    }
    assert_eq!(interner.len(), 5000);
    let mut start = 0;
    for (word, atom) in text.split_whitespace().zip(&atoms) {
        let end = start + word.len() as u32;
        assert_eq!(
            interner.find(
                &source,
                Key::at(&source, start, end, false),
                word.as_bytes(),
                false
            ),
            Some(*atom)
        );
        start = end + 1;
    }
}
