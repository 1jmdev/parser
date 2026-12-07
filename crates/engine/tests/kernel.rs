use engine::Kernel;
use proptest::prelude::*;

fn naive_prefix_xor(bits: u64) -> u64 {
    (0..64).fold(0, |result, index| {
        let parity = (bits & ((2u128 << index) - 1) as u64).count_ones() as u64 & 1;
        result | parity << index
    })
}

#[test]
fn prefix_xor_marks_quoted_regions() {
    for kernel in Kernel::available() {
        assert_eq!(
            kernel.prefix_xor(0b1001_0010),
            !0b0111_0001,
            "{}",
            kernel.name()
        );
        assert_eq!(kernel.prefix_xor(1 << 63), 1 << 63);
        assert_eq!(kernel.prefix_xor(1), u64::MAX);
    }
}

fn hits(
    kernel: Kernel,
    scan: impl Fn(Kernel, &mut dyn FnMut(usize) -> bool) -> bool,
) -> Vec<usize> {
    let mut found = Vec::new();
    assert!(scan(kernel, &mut |index| {
        found.push(index);
        true
    }));
    found
}

#[test]
fn scan_u16_reports_every_match_in_order() {
    for kernel in Kernel::available() {
        for len in 0..100 {
            for target in 0..len {
                let mut values = vec![7u16; len];
                values[target] = 9;
                values[len - 1] = 9;
                let expected: Vec<usize> = (0..len).filter(|&index| values[index] == 9).collect();
                let found = hits(kernel, |kernel, visit| kernel.scan_u16(&values, 9, visit));
                assert_eq!(found, expected, "{}", kernel.name());
            }
        }
    }
}

#[test]
fn scan_stops_when_visit_declines() {
    for kernel in Kernel::available() {
        let values = vec![9u16; 70];
        let mut count = 0;
        assert!(!kernel.scan_u16(&values, 9, |_| {
            count += 1;
            count < 40
        }));
        assert_eq!(count, 40);
    }
}

#[test]
fn scan_superset_u32_requires_every_bit() {
    for kernel in Kernel::available() {
        let values = [0b011, 0b101, 0b100, 0b111, 0b110, 0, 0, 0, 0, 0b1111];
        let found = |mask| {
            hits(kernel, |kernel, visit| {
                kernel.scan_superset_u32(&values, mask, visit)
            })
        };
        assert_eq!(found(0b110), [3, 4, 9], "{}", kernel.name());
        assert_eq!(found(0b1000), [9]);
        assert_eq!(found(0b10000), []);
    }
}

#[test]
fn scan_tagged_requires_tag_and_bits() {
    for kernel in Kernel::available() {
        let tags: Vec<u16> = (0..70).map(|index| index % 3).collect();
        let blooms: Vec<u32> = (0..70).map(|index| index % 5).collect();
        let found = hits(kernel, |kernel, visit| {
            kernel.scan_tagged(&tags, 1, &blooms, 0b10, visit)
        });
        let expected: Vec<usize> = (0..70)
            .filter(|&index| tags[index] == 1 && blooms[index] & 0b10 != 0)
            .collect();
        assert_eq!(found, expected, "{}", kernel.name());
    }
}

proptest! {
    #[test]
    fn prefix_xor_matches_parity(bits in any::<u64>()) {
        for kernel in Kernel::available() {
            prop_assert_eq!(kernel.prefix_xor(bits), naive_prefix_xor(bits));
        }
    }

    #[test]
    fn scan_u16_matches_filter(values in proptest::collection::vec(0u16..4, 0..100), needle in 0u16..4) {
        for kernel in Kernel::available() {
            prop_assert_eq!(
                hits(kernel, |kernel, visit| kernel.scan_u16(&values, needle, visit)),
                (0..values.len()).filter(|&index| values[index] == needle).collect::<Vec<_>>(),
            );
        }
    }
}
