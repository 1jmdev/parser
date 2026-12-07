//! SSSE3, AVX2 and AVX-512 kernels.

use std::arch::x86_64::{
    __m128i, __m256i, _mm_add_epi8, _mm_and_si128, _mm_clmulepi64_si128, _mm_cvtsi128_si64,
    _mm_loadu_si128, _mm_movemask_epi8, _mm_set_epi64x, _mm_set1_epi8, _mm_shuffle_epi8,
    _mm_srli_epi16, _mm256_add_epi8, _mm256_and_si256, _mm256_broadcastsi128_si256,
    _mm256_loadu_si256, _mm256_movemask_epi8, _mm256_set1_epi8, _mm256_shuffle_epi8,
    _mm256_srli_epi16, _mm512_and_si512, _mm512_broadcast_i32x4, _mm512_loadu_si512,
    _mm512_set1_epi8, _mm512_shuffle_epi8, _mm512_srli_epi16, _mm512_test_epi8_mask,
};

use super::portable;
use crate::classes::ClassTable;

/// # Safety
///
/// The CPU must support ssse3.
#[target_feature(enable = "ssse3")]
pub(super) unsafe fn classify_ssse3(block: &[u8; 64], table: &ClassTable) -> [u64; 8] {
    // SAFETY: the tables are 16 bytes and the four lanes lie inside the 64-byte block.
    let (lo, hi, mut lanes) = unsafe {
        let at = block.as_ptr();
        (
            _mm_loadu_si128(table.lo.as_ptr().cast()),
            _mm_loadu_si128(table.hi.as_ptr().cast()),
            [
                _mm_loadu_si128(at.cast()),
                _mm_loadu_si128(at.add(16).cast()),
                _mm_loadu_si128(at.add(32).cast()),
                _mm_loadu_si128(at.add(48).cast()),
            ],
        )
    };
    let nibble = _mm_set1_epi8(0x0f);
    for lane in &mut lanes {
        *lane = lookup_ssse3(*lane, lo, hi, nibble);
    }
    let mut planes = [0u64; 8];
    for plane in planes.iter_mut().rev() {
        *plane = lanes.iter().enumerate().fold(0, |bits, (index, &lane)| {
            bits | u64::from(_mm_movemask_epi8(lane).cast_unsigned()) << (16 * index)
        });
        for lane in &mut lanes {
            *lane = _mm_add_epi8(*lane, *lane);
        }
    }
    planes
}

/// # Safety
///
/// The CPU must support avx2.
#[target_feature(enable = "avx2")]
pub(super) unsafe fn classify_avx2(block: &[u8; 64], table: &ClassTable) -> [u64; 8] {
    // SAFETY: the tables are 16 bytes and both lanes lie inside the 64-byte block.
    let (lo, hi, low, high) = unsafe {
        let at = block.as_ptr();
        (
            _mm256_broadcastsi128_si256(_mm_loadu_si128(table.lo.as_ptr().cast())),
            _mm256_broadcastsi128_si256(_mm_loadu_si128(table.hi.as_ptr().cast())),
            _mm256_loadu_si256(at.cast()),
            _mm256_loadu_si256(at.add(32).cast()),
        )
    };
    let nibble = _mm256_set1_epi8(0x0f);
    let mut low = lookup_avx2(low, lo, hi, nibble);
    let mut high = lookup_avx2(high, lo, hi, nibble);
    let mut planes = [0u64; 8];
    // Doubling a byte moves table bit k into the sign bit that movemask extracts.
    for plane in planes.iter_mut().rev() {
        *plane = u64::from(_mm256_movemask_epi8(low).cast_unsigned())
            | u64::from(_mm256_movemask_epi8(high).cast_unsigned()) << 32;
        low = _mm256_add_epi8(low, low);
        high = _mm256_add_epi8(high, high);
    }
    planes
}

/// # Safety
///
/// The CPU must support avx512f and avx512bw.
#[target_feature(enable = "avx512f,avx512bw")]
pub(super) unsafe fn classify_avx512(block: &[u8; 64], table: &ClassTable) -> [u64; 8] {
    // SAFETY: the tables are 16 bytes and the block is exactly 64 bytes.
    let (lo, hi, bytes) = unsafe {
        (
            _mm512_broadcast_i32x4(_mm_loadu_si128(table.lo.as_ptr().cast())),
            _mm512_broadcast_i32x4(_mm_loadu_si128(table.hi.as_ptr().cast())),
            _mm512_loadu_si512(block.as_ptr().cast()),
        )
    };
    let nibble = _mm512_set1_epi8(0x0f);
    let classes = _mm512_and_si512(
        _mm512_shuffle_epi8(lo, _mm512_and_si512(bytes, nibble)),
        _mm512_shuffle_epi8(hi, _mm512_and_si512(_mm512_srli_epi16::<4>(bytes), nibble)),
    );
    let mut planes = [0u64; 8];
    for (bit, plane) in planes.iter_mut().enumerate() {
        *plane = _mm512_test_epi8_mask(classes, _mm512_set1_epi8(1 << bit));
    }
    planes
}

/// # Safety
///
/// The CPU must support pclmulqdq.
#[target_feature(enable = "pclmulqdq")]
pub(super) unsafe fn prefix_xor(bits: u64) -> u64 {
    let product =
        _mm_clmulepi64_si128::<0>(_mm_set_epi64x(0, bits.cast_signed()), _mm_set1_epi8(-1));
    _mm_cvtsi128_si64(product).cast_unsigned()
}

/// Runs the portable scan compiled for avx2, which widens its compares to 32 bytes.
///
/// # Safety
///
/// The CPU must support avx2.
#[target_feature(enable = "avx2")]
pub(super) unsafe fn scan_avx2<A: Copy, B: Copy>(
    first: &[A],
    second: &[B],
    test: impl Fn(A, B) -> bool,
    visit: impl FnMut(usize) -> bool,
) -> bool {
    portable::scan(first, second, test, visit)
}

#[target_feature(enable = "ssse3")]
fn lookup_ssse3(bytes: __m128i, lo: __m128i, hi: __m128i, nibble: __m128i) -> __m128i {
    _mm_and_si128(
        _mm_shuffle_epi8(lo, _mm_and_si128(bytes, nibble)),
        _mm_shuffle_epi8(hi, _mm_and_si128(_mm_srli_epi16::<4>(bytes), nibble)),
    )
}

#[target_feature(enable = "avx2")]
fn lookup_avx2(bytes: __m256i, lo: __m256i, hi: __m256i, nibble: __m256i) -> __m256i {
    _mm256_and_si256(
        _mm256_shuffle_epi8(lo, _mm256_and_si256(bytes, nibble)),
        _mm256_shuffle_epi8(hi, _mm256_and_si256(_mm256_srli_epi16::<4>(bytes), nibble)),
    )
}
