//! Scalar kernels written so the compiler can vectorize them on any target.

use crate::classes::ClassTable;

pub(super) fn classify(block: &[u8; 64], table: &ClassTable) -> [u64; 8] {
    let mut planes = [0u64; 8];
    for (index, &byte) in block.iter().enumerate() {
        let mut bits = table.classify(byte);
        while bits != 0 {
            planes[(bits.trailing_zeros() & 7) as usize] |= 1 << index;
            bits &= bits - 1;
        }
    }
    planes
}

pub(super) fn prefix_xor(mut bits: u64) -> u64 {
    bits ^= bits << 1;
    bits ^= bits << 2;
    bits ^= bits << 4;
    bits ^= bits << 8;
    bits ^= bits << 16;
    bits ^= bits << 32;
    bits
}

pub(super) fn find_u16(haystack: &[u16], needle: u16) -> Option<usize> {
    find_by(haystack, |value| value == needle)
}

pub(super) fn find_superset_u32(haystack: &[u32], mask: u32) -> Option<usize> {
    find_by(haystack, |value| value & mask == mask)
}

/// Tests sixteen elements per step without early exit inside the step, which lets the
/// compiler turn each step into vector compares.
fn find_by<T: Copy>(haystack: &[T], test: impl Fn(T) -> bool) -> Option<usize> {
    let mut chunks = haystack.chunks_exact(16);
    let mut offset = 0;
    for chunk in &mut chunks {
        let hits = chunk
            .iter()
            .enumerate()
            .fold(0u32, |hits, (index, &value)| {
                hits | (u32::from(test(value)) << index)
            });
        if hits != 0 {
            return Some(offset + hits.trailing_zeros() as usize);
        }
        offset += 16;
    }
    chunks
        .remainder()
        .iter()
        .position(|&value| test(value))
        .map(|index| offset + index)
}
