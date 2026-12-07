//! Byte ranges into a [`Source`](crate::Source) with a flag marking text that needs decoding.

use std::ops::Range;

const DIRTY: u32 = 1 << 31;

/// A range of source bytes: `start: u32`, `len: u31`, `dirty: 1`.
///
/// A clean span reads directly as `&str`; a dirty span contains escapes or entities that the
/// owning grammar decodes on read.
///
/// ```ignore
/// let span = Span::new(4, 9).with_dirty(true);
/// assert_eq!(span.range(), 4..9);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Span {
    start: u32,
    packed: u32,
}

impl Span {
    /// The empty span at offset zero.
    pub const EMPTY: Span = Span::new(0, 0);

    /// Creates a clean span covering `start..end`.
    ///
    /// # Panics
    ///
    /// Panics in debug builds when `end < start` or the length does not fit in 31 bits.
    #[inline]
    pub const fn new(start: u32, end: u32) -> Self {
        debug_assert!(end >= start && end - start < DIRTY);
        Self {
            start,
            packed: end - start,
        }
    }

    /// Returns the span with its dirty flag set to `dirty`.
    #[inline]
    #[must_use]
    pub const fn with_dirty(self, dirty: bool) -> Self {
        Self {
            start: self.start,
            packed: (self.packed & !DIRTY) | if dirty { DIRTY } else { 0 },
        }
    }

    #[inline]
    pub const fn start(self) -> u32 {
        self.start
    }

    #[inline]
    pub const fn end(self) -> u32 {
        self.start + self.len()
    }

    #[inline]
    pub const fn len(self) -> u32 {
        self.packed & !DIRTY
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.len() == 0
    }

    /// Reports whether the text must be decoded before use.
    #[inline]
    pub const fn is_dirty(self) -> bool {
        self.packed & DIRTY != 0
    }

    #[inline]
    pub const fn range(self) -> Range<usize> {
        self.start as usize..self.end() as usize
    }
}
