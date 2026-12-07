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

/// Visits every index whose pair of elements passes `test`, in order, until `visit` returns
/// false; returns whether the scan finished. Both columns must have the same length. Each
/// step tests 32 pairs without early exit, which lets the compiler turn it into vector
/// compares and a mask.
#[inline(always)]
pub(super) fn scan<A: Copy, B: Copy>(
    first: &[A],
    second: &[B],
    test: impl Fn(A, B) -> bool,
    mut visit: impl FnMut(usize) -> bool,
) -> bool {
    let second = &second[..first.len()];
    let chunks = first
        .as_chunks::<32>()
        .0
        .iter()
        .zip(second.as_chunks::<32>().0);
    for (number, (left, right)) in chunks.enumerate() {
        let mut hits = left
            .iter()
            .zip(right)
            .enumerate()
            .fold(0u32, |hits, (index, (&a, &b))| {
                hits | (u32::from(test(a, b)) << index)
            });
        while hits != 0 {
            if !visit(number * 32 + hits.trailing_zeros() as usize) {
                return false;
            }
            hits &= hits - 1;
        }
    }
    let offset = first.len() / 32 * 32;
    (offset..first.len()).all(|index| !test(first[index], second[index]) || visit(index))
}
