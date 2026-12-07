//! Struct-of-arrays output columns indexed by `u32`.

use std::ops::{Deref, Index, IndexMut};

/// One column of a tape: appending a node pushes one value to each of its columns.
///
/// ```ignore
/// let mut kinds = Column::new();
/// let node = kinds.push(ELEMENT);
/// assert_eq!(kinds[node], ELEMENT);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column<T>(Vec<T>);

impl<T> Column<T> {
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    /// Appends a value and returns its index.
    #[inline]
    pub fn push(&mut self, value: T) -> u32 {
        let index = self.0.len() as u32;
        self.0.push(value);
        index
    }

    #[inline]
    pub fn len(&self) -> u32 {
        self.0.len() as u32
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Removes every value while keeping the allocation.
    #[inline]
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Keeps the first `len` values.
    #[inline]
    pub fn truncate(&mut self, len: u32) {
        self.0.truncate(len as usize);
    }

    #[inline]
    pub fn reserve(&mut self, additional: usize) {
        self.0.reserve(additional);
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.0.capacity()
    }

    /// Appends a value without checking capacity.
    ///
    /// # Safety
    ///
    /// The column must have spare capacity.
    #[inline]
    pub unsafe fn push_unchecked(&mut self, value: T) {
        let len = self.0.len();
        // SAFETY: the caller guarantees `len < capacity`, so the slot is allocated, and it is
        // initialized before the length covers it.
        unsafe {
            self.0.as_mut_ptr().add(len).write(value);
            self.0.set_len(len + 1);
        }
    }

    #[inline]
    pub fn as_slice(&self) -> &[T] {
        &self.0
    }

    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        &mut self.0
    }
}

impl<T: Clone> Column<T> {
    /// Resizes to `len` values, filling new positions with `value`.
    pub fn resize(&mut self, len: u32, value: T) {
        self.0.resize(len as usize, value);
    }
}

impl<T> Default for Column<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Deref for Column<T> {
    type Target = [T];

    #[inline]
    fn deref(&self) -> &[T] {
        &self.0
    }
}

impl<T> Index<u32> for Column<T> {
    type Output = T;

    #[inline]
    fn index(&self, index: u32) -> &T {
        &self.0[index as usize]
    }
}

impl<T> IndexMut<u32> for Column<T> {
    #[inline]
    fn index_mut(&mut self, index: u32) -> &mut T {
        &mut self.0[index as usize]
    }
}
