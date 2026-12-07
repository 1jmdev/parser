//! Input text followed by a zero tail so every SIMD load is full width.

use crate::{
    error::{Error, Result},
    span::Span,
};

/// Number of zero bytes appended after the input.
pub const PADDING: usize = 64;

/// Largest accepted input, so every offset fits in `u32` and every length in 31 bits.
pub const MAX_LEN: usize = (1 << 31) - 1 - PADDING;

/// Parser input: `[ input bytes ... ][ 0 × 64 ]`.
///
/// ```ignore
/// let source = Source::padded("<p>hi")?;
/// assert_eq!(source.text(Span::new(3, 5)), "hi");
/// ```
#[derive(Debug, Clone, Default)]
pub struct Source {
    buf: Vec<u8>,
    len: u32,
}

impl Source {
    /// Copies `text` into a new padded buffer.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InputTooLarge`] when `text` is longer than [`MAX_LEN`].
    pub fn padded(text: &str) -> Result<Self> {
        let mut source = Self::default();
        source.refill(text)?;
        Ok(source)
    }

    /// Replaces the contents with `text`, reusing the existing allocation.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InputTooLarge`] when `text` is longer than [`MAX_LEN`].
    pub fn refill(&mut self, text: &str) -> Result<()> {
        if text.len() > MAX_LEN {
            return Err(Error::InputTooLarge {
                len: text.len(),
                max: MAX_LEN,
            });
        }
        self.buf.clear();
        self.buf.reserve(text.len() + PADDING);
        self.buf.extend_from_slice(text.as_bytes());
        self.buf.resize(text.len() + PADDING, 0);
        self.len = text.len() as u32;
        Ok(())
    }

    #[inline]
    pub fn len(&self) -> u32 {
        self.len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the input without padding.
    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len as usize]
    }

    /// Returns the input followed by the zero tail.
    #[inline]
    pub fn padded_bytes(&self) -> &[u8] {
        &self.buf
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        // SAFETY: the first `len` bytes were copied from a `&str` in `refill`.
        unsafe { std::str::from_utf8_unchecked(self.as_bytes()) }
    }

    /// Returns the byte at `at`, or zero inside the padding.
    ///
    /// # Panics
    ///
    /// Panics when `at` lies beyond the padding.
    #[inline]
    pub fn byte(&self, at: u32) -> u8 {
        self.buf[at as usize]
    }

    /// Returns the bytes of `start..end`.
    ///
    /// # Panics
    ///
    /// Panics when the range lies beyond the padding.
    #[inline]
    pub fn slice(&self, start: u32, end: u32) -> &[u8] {
        &self.buf[start as usize..end as usize]
    }

    /// Returns the text of a span.
    ///
    /// # Panics
    ///
    /// Panics when the span is out of range or does not fall on character boundaries.
    #[inline]
    pub fn text(&self, span: Span) -> &str {
        &self.as_str()[span.range()]
    }

    /// Returns the 64 bytes starting at `at`.
    ///
    /// # Panics
    ///
    /// Panics when `at > len`.
    #[inline]
    pub fn block(&self, at: u32) -> &[u8; 64] {
        assert!(at <= self.len, "block start lies beyond the input");
        self.buf[at as usize..]
            .first_chunk()
            .expect("the zero tail covers a full block after any offset up to len")
    }

    /// Loads eight little-endian bytes starting at `at`; bytes past the input read as zero.
    ///
    /// # Panics
    ///
    /// Panics when `at > len`.
    #[inline]
    pub fn load_u64(&self, at: u32) -> u64 {
        let bytes = self.block(at);
        u64::from_le_bytes(*bytes.first_chunk().expect("a block holds eight bytes"))
    }
}
