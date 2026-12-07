//! NEON kernels, with PMULL for the carry-less prefix XOR.

use std::arch::aarch64::{
    uint8x16_t, vandq_u8, vdupq_n_u8, vgetq_lane_u64, vld1q_u8, vmull_p64, vpaddq_u8, vqtbl1q_u8,
    vreinterpretq_u64_u8, vshrq_n_u8, vtstq_u8,
};

use crate::classes::ClassTable;

/// Weight of each byte position within an eight-byte group, used to emulate movemask.
const WEIGHTS: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128];

/// # Safety
///
/// The CPU must support neon.
#[target_feature(enable = "neon")]
pub(super) unsafe fn classify(block: &[u8; 64], table: &ClassTable) -> [u64; 8] {
    // SAFETY: the tables and weights are 16 bytes and the four lanes lie inside the block.
    let (lo, hi, weights, lanes) = unsafe {
        let at = block.as_ptr();
        (
            vld1q_u8(table.lo.as_ptr()),
            vld1q_u8(table.hi.as_ptr()),
            vld1q_u8(WEIGHTS.as_ptr()),
            [
                vld1q_u8(at),
                vld1q_u8(at.add(16)),
                vld1q_u8(at.add(32)),
                vld1q_u8(at.add(48)),
            ],
        )
    };
    let nibble = vdupq_n_u8(0x0f);
    let classes = lanes.map(|lane| {
        vandq_u8(
            vqtbl1q_u8(lo, vandq_u8(lane, nibble)),
            vqtbl1q_u8(hi, vshrq_n_u8::<4>(lane)),
        )
    });
    let mut planes = [0u64; 8];
    for (bit, plane) in planes.iter_mut().enumerate() {
        let wanted = vdupq_n_u8(1 << bit);
        let hits = classes.map(|lane| vandq_u8(vtstq_u8(lane, wanted), weights));
        *plane = movemask(hits);
    }
    planes
}

/// # Safety
///
/// The CPU must support neon and aes, which provides pmull.
#[target_feature(enable = "neon,aes")]
pub(super) unsafe fn prefix_xor(bits: u64) -> u64 {
    vmull_p64(bits, u64::MAX) as u64
}

/// Folds four weighted lanes into 64 bits with three rounds of pairwise addition.
#[target_feature(enable = "neon")]
fn movemask(lanes: [uint8x16_t; 4]) -> u64 {
    let low = vpaddq_u8(lanes[0], lanes[1]);
    let high = vpaddq_u8(lanes[2], lanes[3]);
    let sum = vpaddq_u8(low, high);
    vgetq_lane_u64::<0>(vreinterpretq_u64_u8(vpaddq_u8(sum, sum)))
}
