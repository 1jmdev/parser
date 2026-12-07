//! WebAssembly SIMD128 kernel.

use std::arch::wasm32::{
    u8x16_add, u8x16_bitmask, u8x16_shr, u8x16_splat, u8x16_swizzle, v128, v128_and, v128_load,
};

use crate::classes::ClassTable;

pub(super) fn classify(block: &[u8; 64], table: &ClassTable) -> [u64; 8] {
    // SAFETY: the tables are 16 bytes and the four lanes lie inside the 64-byte block.
    let (lo, hi, lanes): (v128, v128, [v128; 4]) = unsafe {
        let at = block.as_ptr();
        (
            v128_load(table.lo.as_ptr().cast()),
            v128_load(table.hi.as_ptr().cast()),
            [
                v128_load(at.cast()),
                v128_load(at.add(16).cast()),
                v128_load(at.add(32).cast()),
                v128_load(at.add(48).cast()),
            ],
        )
    };
    let nibble = u8x16_splat(0x0f);
    let mut classes = lanes.map(|lane| {
        v128_and(
            u8x16_swizzle(lo, v128_and(lane, nibble)),
            u8x16_swizzle(hi, u8x16_shr(lane, 4)),
        )
    });
    let mut planes = [0u64; 8];
    // Doubling a byte moves table bit k into the sign bit that bitmask extracts.
    for plane in planes.iter_mut().rev() {
        *plane = classes.iter().enumerate().fold(0, |bits, (index, &lane)| {
            bits | u64::from(u8x16_bitmask(lane)) << (16 * index)
        });
        classes = classes.map(|lane| u8x16_add(lane, lane));
    }
    planes
}
