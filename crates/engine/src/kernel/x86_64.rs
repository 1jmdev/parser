//! SSSE3, AVX2 and AVX-512 kernels.

use std::arch::x86_64::{
    __m128i, __m256i, _mm_add_epi8, _mm_and_si128, _mm_castsi128_ps, _mm_clmulepi64_si128,
    _mm_cmpeq_epi16, _mm_cmpeq_epi32, _mm_cvtsi128_si64, _mm_loadu_si128, _mm_movemask_epi8,
    _mm_movemask_ps, _mm_set_epi64x, _mm_set1_epi8, _mm_set1_epi16, _mm_set1_epi32,
    _mm_shuffle_epi8, _mm_srli_epi16, _mm256_add_epi8, _mm256_and_si256,
    _mm256_broadcastsi128_si256, _mm256_castsi256_ps, _mm256_cmpeq_epi16, _mm256_cmpeq_epi32,
    _mm256_loadu_si256, _mm256_movemask_epi8, _mm256_movemask_ps, _mm256_set1_epi8,
    _mm256_set1_epi16, _mm256_set1_epi32, _mm256_shuffle_epi8, _mm256_srli_epi16, _mm512_and_si512,
    _mm512_broadcast_i32x4, _mm512_loadu_si512, _mm512_set1_epi8, _mm512_shuffle_epi8,
    _mm512_srli_epi16, _mm512_test_epi8_mask,
};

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

/// # Safety
///
/// The CPU must support sse2.
#[target_feature(enable = "sse2")]
pub(super) unsafe fn find_u16_sse2(haystack: &[u16], needle: u16) -> Option<usize> {
    let wanted = _mm_set1_epi16(needle.cast_signed());
    let mut chunks = haystack.chunks_exact(8);
    let mut offset = 0;
    for chunk in &mut chunks {
        // SAFETY: the chunk holds exactly eight `u16`, which is 16 bytes.
        let values = unsafe { _mm_loadu_si128(chunk.as_ptr().cast()) };
        let hits = _mm_movemask_epi8(_mm_cmpeq_epi16(values, wanted)).cast_unsigned();
        if hits != 0 {
            return Some(offset + hits.trailing_zeros() as usize / 2);
        }
        offset += 8;
    }
    tail(chunks.remainder(), offset, |value| value == needle)
}

/// # Safety
///
/// The CPU must support avx2.
#[target_feature(enable = "avx2")]
pub(super) unsafe fn find_u16_avx2(haystack: &[u16], needle: u16) -> Option<usize> {
    let wanted = _mm256_set1_epi16(needle.cast_signed());
    let mut chunks = haystack.chunks_exact(16);
    let mut offset = 0;
    for chunk in &mut chunks {
        // SAFETY: the chunk holds exactly sixteen `u16`, which is 32 bytes.
        let values = unsafe { _mm256_loadu_si256(chunk.as_ptr().cast()) };
        let hits = _mm256_movemask_epi8(_mm256_cmpeq_epi16(values, wanted)).cast_unsigned();
        if hits != 0 {
            return Some(offset + hits.trailing_zeros() as usize / 2);
        }
        offset += 16;
    }
    tail(chunks.remainder(), offset, |value| value == needle)
}

/// # Safety
///
/// The CPU must support sse2.
#[target_feature(enable = "sse2")]
pub(super) unsafe fn find_superset_u32_sse2(haystack: &[u32], mask: u32) -> Option<usize> {
    let wanted = _mm_set1_epi32(mask.cast_signed());
    let mut chunks = haystack.chunks_exact(4);
    let mut offset = 0;
    for chunk in &mut chunks {
        // SAFETY: the chunk holds exactly four `u32`, which is 16 bytes.
        let values = unsafe { _mm_loadu_si128(chunk.as_ptr().cast()) };
        let equal = _mm_cmpeq_epi32(_mm_and_si128(values, wanted), wanted);
        let hits = _mm_movemask_ps(_mm_castsi128_ps(equal)).cast_unsigned();
        if hits != 0 {
            return Some(offset + hits.trailing_zeros() as usize);
        }
        offset += 4;
    }
    tail(chunks.remainder(), offset, |value| value & mask == mask)
}

/// # Safety
///
/// The CPU must support avx2.
#[target_feature(enable = "avx2")]
pub(super) unsafe fn find_superset_u32_avx2(haystack: &[u32], mask: u32) -> Option<usize> {
    let wanted = _mm256_set1_epi32(mask.cast_signed());
    let mut chunks = haystack.chunks_exact(8);
    let mut offset = 0;
    for chunk in &mut chunks {
        // SAFETY: the chunk holds exactly eight `u32`, which is 32 bytes.
        let values = unsafe { _mm256_loadu_si256(chunk.as_ptr().cast()) };
        let equal = _mm256_cmpeq_epi32(_mm256_and_si256(values, wanted), wanted);
        let hits = _mm256_movemask_ps(_mm256_castsi256_ps(equal)).cast_unsigned();
        if hits != 0 {
            return Some(offset + hits.trailing_zeros() as usize);
        }
        offset += 8;
    }
    tail(chunks.remainder(), offset, |value| value & mask == mask)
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

fn tail<T: Copy>(rest: &[T], offset: usize, test: impl Fn(T) -> bool) -> Option<usize> {
    rest.iter()
        .position(|&value| test(value))
        .map(|index| offset + index)
}
