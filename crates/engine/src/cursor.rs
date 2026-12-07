//! Jumps between bytes of chosen classes using per-block bitmasks.

use std::marker::PhantomData;

use crate::{
    classes::{ByteClasses, ClassSet, ClassTable},
    kernel::Kernel,
    source::Source,
};

/// Moves through a [`Source`] one class set at a time.
///
/// The cursor caches the class planes of one 64-byte block; `seek` ORs the planes of the
/// requested classes and jumps with `tzcnt`, so scalar code never sees the bytes in between.
/// Offset `len` matches every set, so a seek always terminates there at the latest.
///
/// ```ignore
/// let mut cursor = Cursor::<HtmlByte>::new(&source);
/// let at = cursor.seek(0, HtmlByte::Lt | HtmlByte::Amp);
/// ```
pub struct Cursor<'s, C> {
    source: &'s Source,
    kernel: Kernel,
    table: ClassTable,
    base: u32,
    sentinel: u64,
    planes: [u64; 8],
    grammar: PhantomData<fn() -> C>,
}

impl<'s, C: ByteClasses> Cursor<'s, C> {
    /// Creates a cursor using the fastest kernel of the running CPU.
    pub fn new(source: &'s Source) -> Self {
        Self::with_kernel(source, Kernel::detect())
    }

    /// Creates a cursor using a specific kernel.
    pub fn with_kernel(source: &'s Source, kernel: Kernel) -> Self {
        let mut cursor = Self {
            source,
            kernel,
            table: C::TABLE,
            base: 0,
            sentinel: 0,
            planes: [0; 8],
            grammar: PhantomData,
        };
        cursor.load(0);
        cursor
    }

    #[inline]
    pub fn source(&self) -> &'s Source {
        self.source
    }

    #[inline]
    pub fn kernel(&self) -> Kernel {
        self.kernel
    }

    /// Returns the first offset at or after `from` holding a byte of `set`, or `len` when none
    /// remains. Offsets past `len` are treated as `len`.
    #[inline]
    pub fn seek(&mut self, from: u32, set: ClassSet<C>) -> u32 {
        let from = from.min(self.source.len());
        let block = from & !63;
        if block != self.base {
            self.load(block);
        }
        let mut want = self.select(set) & (u64::MAX << (from & 63));
        while want == 0 {
            self.load(self.base + 64);
            want = self.select(set);
        }
        self.base + want.trailing_zeros()
    }

    /// Returns the mask of bytes in `set` within the 64-byte block starting at `base`, which
    /// must be a multiple of 64 no greater than `len`. Bit `len - base` is set in the last block.
    #[inline]
    pub fn block_mask(&mut self, base: u32, set: ClassSet<C>) -> u64 {
        debug_assert_eq!(base % 64, 0);
        if base != self.base {
            self.load(base);
        }
        self.select(set)
    }

    #[inline]
    fn select(&self, set: ClassSet<C>) -> u64 {
        let mut bits = set.bits();
        let mut want = self.sentinel;
        while bits != 0 {
            want |= self.planes[(bits.trailing_zeros() & 7) as usize];
            bits &= bits - 1;
        }
        want
    }

    /// Loads the planes of the block at `base`; `seek` never passes the block holding `len`
    /// because the sentinel bit stops it there.
    #[inline]
    fn load(&mut self, base: u32) {
        self.base = base;
        self.planes = self.kernel.classify(self.source.block(base), &self.table);
        let remaining = self.source.len() - base;
        self.sentinel = if remaining < 64 { 1 << remaining } else { 0 };
    }
}
