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

#[test]
fn find_u16_reports_first_match_in_every_position() {
    for kernel in Kernel::available() {
        for len in 0..70 {
            for target in 0..len {
                let mut values = vec![7u16; len];
                values[target] = 9;
                if target + 1 < len {
                    values[target + 1] = 9;
                }
                assert_eq!(
                    kernel.find_u16(&values, 9),
                    Some(target),
                    "{}",
                    kernel.name()
                );
            }
            assert_eq!(kernel.find_u16(&vec![7u16; len], 9), None);
        }
    }
}

#[test]
fn find_superset_u32_requires_every_bit() {
    for kernel in Kernel::available() {
        let values = [0b011, 0b101, 0b100, 0b111, 0b110, 0, 0, 0, 0, 0b1111];
        assert_eq!(
            kernel.find_superset_u32(&values, 0b110),
            Some(3),
            "{}",
            kernel.name()
        );
        assert_eq!(kernel.find_superset_u32(&values, 0b1000), Some(9));
        assert_eq!(kernel.find_superset_u32(&values, 0b10000), None);
        assert_eq!(kernel.find_superset_u32(&values[4..], 0), Some(0));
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
    fn find_u16_matches_position(values in proptest::collection::vec(0u16..4, 0..100), needle in 0u16..4) {
        for kernel in Kernel::available() {
            prop_assert_eq!(
                kernel.find_u16(&values, needle),
                values.iter().position(|&value| value == needle),
            );
        }
    }
}
