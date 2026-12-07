use css::structure;
use engine::{Kernel, Source};
use proptest::prelude::*;

/// Byte-at-a-time model of the CSS tokenizer's string, escape and comment rules.
fn reference(text: &str) -> Vec<u32> {
    let bytes = text.as_bytes();
    let mut offsets = Vec::new();
    let mut quote = None;
    let mut comment = false;
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        let next = bytes.get(index + 1).copied();
        if comment {
            if byte == b'*' && next == Some(b'/') {
                offsets.push(index as u32 + 1);
                comment = false;
                index += 2;
                continue;
            }
        } else if byte == b'\\' {
            index += 2;
            continue;
        } else if let Some(open) = quote {
            if byte == open {
                quote = None;
            }
        } else if byte == b'"' || byte == b'\'' {
            quote = Some(byte);
        } else if byte == b'/' && next == Some(b'*') {
            offsets.push(index as u32);
            comment = true;
            index += 2;
            continue;
        } else if b"{};:()".contains(&byte) {
            offsets.push(index as u32);
        }
        index += 1;
    }
    offsets
}

fn scanned(text: &str, kernel: Kernel) -> Vec<u32> {
    let source = Source::padded(text).unwrap();
    let mut offsets = Vec::new();
    structure::scan(&source, kernel, &mut offsets);
    offsets
}

#[test]
fn design_example_masks_structure_inside_strings() {
    let text = r#"a{content:"};"}b{x:1}"#;
    for kernel in Kernel::available() {
        assert_eq!(
            scanned(text, kernel),
            [1, 9, 14, 16, 18, 20],
            "{}",
            kernel.name()
        );
    }
}

#[test]
fn edge_cases_match_the_reference() {
    let cases = [
        r#"a{b:"x\"};"}c{d:'it"s;'}"#,
        r"a\{b{c:\\}",
        "/* a { */ b { c: d } /* } */",
        "/*/ { */ a{}",
        "a{b:url(data:x;y)}",
        "a{/**/b:c}/**//*x*/",
        r#"a{b:"/* not a comment */"}"#,
        "/* unterminated { ",
        "a{b:\"unterminated ;}",
        r"\/* not a comment */ {}",
    ];
    for text in cases {
        for kernel in Kernel::available() {
            assert_eq!(
                scanned(text, kernel),
                reference(text),
                "{text:?} {}",
                kernel.name()
            );
        }
    }
}

#[test]
fn delimiters_split_across_blocks_match_the_reference() {
    for offset in 55..70 {
        for filler in ["/* } */", "\"};\"", "'\"}'", "\\\\\\\"}", "a{b:c}"] {
            let text = format!("{}{filler}x{{y:z}}", " ".repeat(offset));
            for kernel in Kernel::available() {
                assert_eq!(scanned(&text, kernel), reference(&text), "{text:?}");
            }
        }
    }
}

#[test]
fn chunked_scan_matches_sequential_scan() {
    let text = r#"a{b:"}"}/* ; */c{d:'x\'y'}e\:f{g:h}"#.repeat(40);
    let source = Source::padded(&text).unwrap();
    let expected = reference(&text);
    for chunk in [64, 128, 192, 1024] {
        let mut offsets = Vec::new();
        structure::scan_chunked(&source, Kernel::detect(), chunk, &mut offsets);
        assert_eq!(offsets, expected, "chunk {chunk}");
    }
}

proptest! {
    #[test]
    fn scan_matches_reference(text in r#"([a-z{};:()"'/*\\ ]|/\*|\*/){0,400}"#) {
        for kernel in Kernel::available() {
            prop_assert_eq!(scanned(&text, kernel), reference(&text));
        }
        let source = Source::padded(&text).unwrap();
        let mut offsets = Vec::new();
        structure::scan_chunked(&source, Kernel::detect(), 64, &mut offsets);
        prop_assert_eq!(offsets, reference(&text));
    }
}
