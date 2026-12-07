use engine::{ByteClasses, ClassTable, classes};

classes! {
    Sample {
        Lt = b'<',
        Quote = b'"' | b'\'',
        Space = b' ' | b'\t' | b'\n' | b'\r' | 0x0c,
        High = 0x80 | 0xff | 0x9f,
        Brace = b'{' | b'}' | b'(' | b')',
    }
}

fn members(mask: u8) -> Vec<u8> {
    (0..=255u8)
        .filter(|&byte| Sample::TABLE.classify(byte) & mask != 0)
        .collect()
}

#[test]
fn classes_match_exactly_their_declared_bytes() {
    let cases: [(u8, &[u8]); 5] = [
        (Sample::Lt.bits(), b"<"),
        (Sample::Quote.bits(), b"\"'"),
        (Sample::Space.bits(), b"\t\n\x0c\r "),
        (Sample::High.bits(), &[0x80, 0x9f, 0xff]),
        (Sample::Brace.bits(), b"(){}"),
    ];
    for (mask, expected) in cases {
        assert_eq!(members(mask), expected);
    }
}

#[test]
fn classes_use_disjoint_table_bits() {
    let masks = [
        Sample::Lt,
        Sample::Quote,
        Sample::Space,
        Sample::High,
        Sample::Brace,
    ]
    .map(|set| set.bits());
    for (index, mask) in masks.iter().enumerate() {
        assert!(masks[index + 1..].iter().all(|other| other & mask == 0));
    }
}

#[test]
fn union_combines_members() {
    let set = Sample::Lt | Sample::Quote;
    assert_eq!(members(set.bits()), b"\"'<");
}

#[test]
fn tables_compile_in_constant_context() {
    const TABLE: ClassTable = ClassTable::build(&[b"ab", b"\0"]);
    assert_eq!(TABLE.classify(b'a') & TABLE.classify(0), 0);
    assert_ne!(TABLE.classify(0), 0);
    assert_eq!(TABLE.classify(b'c'), 0);
}
