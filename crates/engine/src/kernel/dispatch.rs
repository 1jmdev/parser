//! Selection of the fastest kernel the running CPU supports.

#[cfg(target_arch = "aarch64")]
use std::arch::is_aarch64_feature_detected;
#[cfg(target_arch = "x86_64")]
use std::arch::is_x86_feature_detected;

#[cfg(target_arch = "aarch64")]
use super::aarch64;
use super::portable;
#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
use super::wasm32;
#[cfg(target_arch = "x86_64")]
use super::x86_64;
use crate::classes::ClassTable;

/// Instruction-set level. Only constructed after the features it names were detected, which
/// is what makes calling the matching `target_feature` functions sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Portable,
    #[cfg(target_arch = "x86_64")]
    Ssse3,
    #[cfg(target_arch = "x86_64")]
    Avx2,
    #[cfg(target_arch = "x86_64")]
    Avx512,
    #[cfg(target_arch = "aarch64")]
    Neon,
    #[cfg(target_arch = "aarch64")]
    NeonPmull,
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    Simd128,
}

/// Every level compiled for this target, slowest first.
const LEVELS: &[Level] = &[
    Level::Portable,
    #[cfg(target_arch = "x86_64")]
    Level::Ssse3,
    #[cfg(target_arch = "x86_64")]
    Level::Avx2,
    #[cfg(target_arch = "x86_64")]
    Level::Avx512,
    #[cfg(target_arch = "aarch64")]
    Level::Neon,
    #[cfg(target_arch = "aarch64")]
    Level::NeonPmull,
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    Level::Simd128,
];

/// A set of SIMD kernels for byte classification, carry-less prefix XOR, and column scans.
///
/// ```ignore
/// let kernel = Kernel::detect();
/// let planes = kernel.classify(source.block(0), &HtmlByte::TABLE);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kernel(Level);

impl Kernel {
    /// Returns the fastest kernel supported by the running CPU.
    pub fn detect() -> Self {
        Self(
            LEVELS
                .iter()
                .copied()
                .rev()
                .find(|&level| supported(level))
                .unwrap_or(Level::Portable),
        )
    }

    /// Returns the scalar kernel, which runs everywhere.
    pub const fn portable() -> Self {
        Self(Level::Portable)
    }

    /// Returns every kernel the running CPU supports, slowest first.
    pub fn available() -> Vec<Self> {
        LEVELS
            .iter()
            .copied()
            .filter(|&level| supported(level))
            .map(Self)
            .collect()
    }

    /// Names the instruction set, for diagnostics.
    pub const fn name(self) -> &'static str {
        match self.0 {
            Level::Portable => "portable",
            #[cfg(target_arch = "x86_64")]
            Level::Ssse3 => "ssse3",
            #[cfg(target_arch = "x86_64")]
            Level::Avx2 => "avx2",
            #[cfg(target_arch = "x86_64")]
            Level::Avx512 => "avx512",
            #[cfg(target_arch = "aarch64")]
            Level::Neon => "neon",
            #[cfg(target_arch = "aarch64")]
            Level::NeonPmull => "neon+pmull",
            #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
            Level::Simd128 => "simd128",
        }
    }

    /// Classifies 64 bytes: bit `i` of plane `k` is set when byte `i` has table bit `k`.
    #[inline]
    pub fn classify(self, block: &[u8; 64], table: &ClassTable) -> [u64; 8] {
        match self.0 {
            Level::Portable => portable::classify(block, table),
            // SAFETY: `Level::Ssse3` is only built after ssse3 was detected.
            #[cfg(target_arch = "x86_64")]
            Level::Ssse3 => unsafe { x86_64::classify_ssse3(block, table) },
            // SAFETY: `Level::Avx2` is only built after avx2 was detected.
            #[cfg(target_arch = "x86_64")]
            Level::Avx2 => unsafe { x86_64::classify_avx2(block, table) },
            // SAFETY: `Level::Avx512` is only built after avx512f and avx512bw were detected.
            #[cfg(target_arch = "x86_64")]
            Level::Avx512 => unsafe { x86_64::classify_avx512(block, table) },
            // SAFETY: the neon levels are only built after neon was detected.
            #[cfg(target_arch = "aarch64")]
            Level::Neon | Level::NeonPmull => unsafe { aarch64::classify(block, table) },
            #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
            Level::Simd128 => wasm32::classify(block, table),
        }
    }

    /// Returns the running XOR of `bits` from the lowest bit up, via carry-less multiplication.
    ///
    /// Bit `i` of the result is the parity of bits `0..=i`, which turns quote positions into
    /// the mask of bytes inside quotes.
    #[inline]
    pub fn prefix_xor(self, bits: u64) -> u64 {
        match self.0 {
            // SAFETY: the x86 levels are only built after pclmulqdq was detected.
            #[cfg(target_arch = "x86_64")]
            Level::Ssse3 | Level::Avx2 | Level::Avx512 => unsafe { x86_64::prefix_xor(bits) },
            // SAFETY: `Level::NeonPmull` is only built after aes, which provides pmull, was detected.
            #[cfg(target_arch = "aarch64")]
            Level::NeonPmull => unsafe { aarch64::prefix_xor(bits) },
            _ => portable::prefix_xor(bits),
        }
    }

    /// Visits the index of every element equal to `needle`, in order, until `visit` returns
    /// false; returns whether the scan finished.
    #[inline]
    pub fn scan_u16(self, haystack: &[u16], needle: u16, visit: impl FnMut(usize) -> bool) -> bool {
        self.scan(haystack, haystack, |value, _| value == needle, visit)
    }

    /// Visits the index of every element containing every bit of `mask`, in order, until
    /// `visit` returns false; returns whether the scan finished.
    #[inline]
    pub fn scan_superset_u32(
        self,
        haystack: &[u32],
        mask: u32,
        visit: impl FnMut(usize) -> bool,
    ) -> bool {
        self.scan(haystack, haystack, |value, _| value & mask == mask, visit)
    }

    /// Visits every index where `tags` holds `tag` and `blooms` holds every bit of `mask`, in
    /// order, until `visit` returns false; returns whether the scan finished.
    #[inline]
    pub fn scan_tagged(
        self,
        tags: &[u16],
        tag: u16,
        blooms: &[u32],
        mask: u32,
        visit: impl FnMut(usize) -> bool,
    ) -> bool {
        self.scan(
            tags,
            blooms,
            |value, bloom| value == tag && bloom & mask == mask,
            visit,
        )
    }

    #[inline]
    fn scan<A: Copy, B: Copy>(
        self,
        first: &[A],
        second: &[B],
        test: impl Fn(A, B) -> bool,
        visit: impl FnMut(usize) -> bool,
    ) -> bool {
        match self.0 {
            // SAFETY: both levels are only built after avx2 was detected.
            #[cfg(target_arch = "x86_64")]
            Level::Avx2 | Level::Avx512 => unsafe { x86_64::scan_avx2(first, second, test, visit) },
            _ => portable::scan(first, second, test, visit),
        }
    }
}

impl Default for Kernel {
    fn default() -> Self {
        Self::detect()
    }
}

fn supported(level: Level) -> bool {
    match level {
        Level::Portable => true,
        #[cfg(target_arch = "x86_64")]
        Level::Ssse3 => is_x86_feature_detected!("ssse3") && is_x86_feature_detected!("pclmulqdq"),
        #[cfg(target_arch = "x86_64")]
        Level::Avx2 => is_x86_feature_detected!("avx2") && is_x86_feature_detected!("pclmulqdq"),
        #[cfg(target_arch = "x86_64")]
        Level::Avx512 => {
            is_x86_feature_detected!("avx512f")
                && is_x86_feature_detected!("avx512bw")
                && is_x86_feature_detected!("pclmulqdq")
        }
        #[cfg(target_arch = "aarch64")]
        Level::Neon => is_aarch64_feature_detected!("neon"),
        #[cfg(target_arch = "aarch64")]
        Level::NeonPmull => {
            is_aarch64_feature_detected!("neon") && is_aarch64_feature_detected!("aes")
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        Level::Simd128 => true,
    }
}
