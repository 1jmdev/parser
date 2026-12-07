//! Byte classes compiled at build time into two nibble lookup tables.
//!
//! A byte `b` belongs to table bit `k` when `lo[b & 15] & hi[b >> 4]` has bit `k` set. Each bit
//! therefore covers a product of low-nibble and high-nibble sets, and a class is the union of
//! the bits assigned to it, so any class of bytes is represented exactly while all classes
//! together fit in eight bits.

use std::{
    fmt,
    marker::PhantomData,
    ops::{BitOr, BitOrAssign},
};

/// Two nibble lookup tables: classifying a byte is two shuffles and an AND.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClassTable {
    pub lo: [u8; 16],
    pub hi: [u8; 16],
}

impl ClassTable {
    /// Compiles disjoint byte classes into tables.
    ///
    /// # Panics
    ///
    /// Panics at compile time when classes overlap or need more than eight table bits.
    pub const fn build(classes: &[&[u8]]) -> Self {
        compile(classes).0
    }

    /// Returns the table bits of the class containing `member`.
    pub const fn mask(classes: &[&[u8]], member: u8) -> u8 {
        let masks = compile(classes).1;
        let mut class = 0;
        while class < classes.len() {
            let mut index = 0;
            while index < classes[class].len() {
                if classes[class][index] == member {
                    return masks[class];
                }
                index += 1;
            }
            class += 1;
        }
        panic!("byte belongs to no class");
    }

    /// Returns the table bits set for `byte`.
    #[inline]
    pub const fn classify(&self, byte: u8) -> u8 {
        self.lo[(byte & 15) as usize] & self.hi[(byte >> 4) as usize]
    }
}

/// A grammar's set of byte classes, declared with [`classes!`](crate::classes).
pub trait ByteClasses {
    const TABLE: ClassTable;
}

/// A union of byte classes of grammar `C`, used as a stop set for [`Cursor::seek`](crate::Cursor::seek).
pub struct ClassSet<C> {
    bits: u8,
    grammar: PhantomData<fn() -> C>,
}

impl<C> ClassSet<C> {
    /// The set matching no byte.
    pub const EMPTY: Self = Self::from_bits(0);

    /// Wraps raw table bits; used by [`classes!`](crate::classes).
    #[inline]
    pub const fn from_bits(bits: u8) -> Self {
        Self {
            bits,
            grammar: PhantomData,
        }
    }

    #[inline]
    pub const fn bits(self) -> u8 {
        self.bits
    }

    /// Combines the class planes of one block into the mask of bytes in this set.
    #[inline]
    pub fn select(self, planes: &[u64; 8]) -> u64 {
        let mut bits = self.bits;
        let mut mask = 0;
        while bits != 0 {
            mask |= planes[(bits.trailing_zeros() & 7) as usize];
            bits &= bits - 1;
        }
        mask
    }

    /// Returns the union of both sets, usable in constant expressions.
    #[inline]
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self::from_bits(self.bits | other.bits)
    }
}

impl<C> Clone for ClassSet<C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<C> Copy for ClassSet<C> {}

impl<C> PartialEq for ClassSet<C> {
    fn eq(&self, other: &Self) -> bool {
        self.bits == other.bits
    }
}

impl<C> Eq for ClassSet<C> {}

impl<C> fmt::Debug for ClassSet<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ClassSet({:#010b})", self.bits)
    }
}

impl<C> BitOr for ClassSet<C> {
    type Output = Self;

    #[inline]
    fn bitor(self, other: Self) -> Self {
        self.union(other)
    }
}

impl<C> BitOrAssign for ClassSet<C> {
    #[inline]
    fn bitor_assign(&mut self, other: Self) {
        *self = self.union(other);
    }
}

/// Declares up to eight byte classes for a grammar.
///
/// Each class becomes an associated [`ClassSet`] constant; sets combine with `|`.
///
/// ```ignore
/// classes! {
///     pub HtmlByte {
///         Lt = b'<',
///         Space = b' ' | b'\t' | b'\n' | b'\r' | 0x0c,
///     }
/// }
/// let at = cursor.seek(from, HtmlByte::Lt | HtmlByte::Space);
/// ```
#[macro_export]
macro_rules! classes {
    (
        $(#[$meta:meta])*
        $vis:vis $name:ident {
            $($class:ident = $first:literal $(| $byte:literal)*),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        $vis struct $name;

        #[allow(non_upper_case_globals)]
        impl $name {
            const CLASSES: &'static [&'static [u8]] = &[$(&[$first $(, $byte)*]),+];

            $(
                pub const $class: $crate::ClassSet<$name> =
                    $crate::ClassSet::from_bits($crate::ClassTable::mask(Self::CLASSES, $first));
            )+
        }

        impl $crate::ByteClasses for $name {
            const TABLE: $crate::ClassTable = $crate::ClassTable::build(Self::CLASSES);
        }
    };
}

/// Assigns table bits: within one class, high nibbles sharing the same set of low nibbles
/// share a bit, so each bit covers an exact product set.
const fn compile(classes: &[&[u8]]) -> (ClassTable, [u8; 8]) {
    let mut table = ClassTable {
        lo: [0; 16],
        hi: [0; 16],
    };
    let mut masks = [0u8; 8];
    let mut seen = [false; 256];
    let mut next_bit = 0;
    assert!(
        classes.len() <= 8,
        "a grammar declares at most eight classes"
    );
    let mut class = 0;
    while class < classes.len() {
        let mut lows = [0u16; 16];
        let mut index = 0;
        while index < classes[class].len() {
            let byte = classes[class][index];
            assert!(!seen[byte as usize], "byte classes must be disjoint");
            seen[byte as usize] = true;
            lows[(byte >> 4) as usize] |= 1 << (byte & 15);
            index += 1;
        }
        let mut high = 0;
        while high < 16 {
            let set = lows[high];
            if set != 0 && !assigned_earlier(&lows, high) {
                assert!(next_bit < 8, "byte classes need more than eight table bits");
                let bit = 1u8 << next_bit;
                next_bit += 1;
                masks[class] |= bit;
                let mut nibble = 0;
                while nibble < 16 {
                    if set & (1 << nibble) != 0 {
                        table.lo[nibble] |= bit;
                    }
                    if lows[nibble] == set {
                        table.hi[nibble] |= bit;
                    }
                    nibble += 1;
                }
            }
            high += 1;
        }
        class += 1;
    }
    (table, masks)
}

const fn assigned_earlier(lows: &[u16; 16], high: usize) -> bool {
    let mut earlier = 0;
    while earlier < high {
        if lows[earlier] == lows[high] {
            return true;
        }
        earlier += 1;
    }
    false
}
