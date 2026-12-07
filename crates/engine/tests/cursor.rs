use engine::{ByteClasses, ClassSet, Cursor, Kernel, Source, classes};
use proptest::prelude::*;

classes! {
    Sample {
        Lt = b'<',
        Amp = b'&',
        Quote = b'"' | b'\'',
        Space = b' ' | b'\t' | b'\n' | b'\r' | 0x0c,
        Nul = 0,
    }
}

fn naive(source: &Source, from: u32, set: ClassSet<Sample>) -> u32 {
    let bytes = source.as_bytes();
    (from.min(source.len())..source.len())
        .find(|&at| Sample::TABLE.classify(bytes[at as usize]) & set.bits() != 0)
        .unwrap_or(source.len())
}

fn sets() -> [ClassSet<Sample>; 5] {
    [
        Sample::Lt,
        Sample::Lt | Sample::Amp,
        Sample::Space,
        Sample::Quote | Sample::Nul,
        ClassSet::EMPTY,
    ]
}

fn check_every_offset(text: &str) {
    let source = Source::padded(text).unwrap();
    for kernel in Kernel::available() {
        for set in sets() {
            let mut cursor = Cursor::<Sample>::with_kernel(&source, kernel);
            for from in 0..=source.len() + 2 {
                assert_eq!(
                    cursor.seek(from, set),
                    naive(&source, from, set),
                    "kernel {} from {from} set {set:?}",
                    kernel.name(),
                );
            }
        }
    }
}

#[test]
fn seek_stops_at_len_on_empty_input() {
    check_every_offset("");
}

#[test]
fn seek_crosses_block_boundaries() {
    let mut text = "x".repeat(200);
    text.replace_range(63..64, "<");
    text.replace_range(64..65, "&");
    text.replace_range(127..128, " ");
    text.replace_range(190..191, "\"");
    check_every_offset(&text);
}

#[test]
fn seek_handles_input_ending_on_block_boundary() {
    check_every_offset(&"a<b ".repeat(32));
}

#[test]
fn seek_treats_embedded_nul_as_a_class_member() {
    check_every_offset("ab\0cd\0");
}

#[test]
fn seek_ignores_multibyte_characters() {
    check_every_offset(&"žluťoučký kůň <úpěl> ďábelské ódy & ".repeat(5));
}

#[test]
fn block_mask_marks_the_end_of_input() {
    let source = Source::padded("<<").unwrap();
    let mut cursor = Cursor::<Sample>::new(&source);
    assert_eq!(cursor.block_mask(0, Sample::Lt), 0b111);
    assert_eq!(cursor.block_mask(0, Sample::Amp), 0b100);
}

proptest! {
    #[test]
    fn seek_matches_naive_scan(
        text in "[<&\"' \\ta-z\\x00é]{0,300}",
        offsets in proptest::collection::vec(0u32..320, 1..20),
    ) {
        let source = Source::padded(&text).unwrap();
        for kernel in Kernel::available() {
            for set in sets() {
                let mut cursor = Cursor::<Sample>::with_kernel(&source, kernel);
                for &from in &offsets {
                    prop_assert_eq!(cursor.seek(from, set), naive(&source, from, set));
                }
            }
        }
    }
}
