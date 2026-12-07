//! Compile-time perfect hash tables mapping names to `u16` atoms.
//!
//! A name is read as a 16-byte head plus, for names longer than 16 bytes, its last eight
//! bytes, both ASCII-lowercased with SWAR. Lookup is one multiply, a pilot fetch, and one
//! compare of the stored key; only names longer than 24 bytes need a full comparison.

use crate::source::Source;

const LOW_SEVEN: u64 = 0x7f7f_7f7f_7f7f_7f7f;
const HIGH_BITS: u64 = 0x8080_8080_8080_8080;
const BLOOM_SEED: u64 = 0x9e37_79b9_7f4a_7c15;

/// An interned name. Ids below [`Atom::FIRST_DYNAMIC`] come from a static [`AtomTable`];
/// higher ids are assigned per document by an [`Interner`](crate::Interner).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Atom(pub u16);

impl Atom {
    /// First id handed out for names missing from the static table.
    pub const FIRST_DYNAMIC: u16 = 1024;
    /// Marks nodes that carry no name, such as text.
    pub const NONE: Atom = Atom(u16::MAX);
    /// Assigned once an interner runs out of ids; such names compare by text.
    pub const OVERFLOW: Atom = Atom(u16::MAX - 1);

    #[inline]
    pub const fn is_static(self) -> bool {
        self.0 < Self::FIRST_DYNAMIC
    }
}

/// The hashed form of a name: folded head, folded tail, and length.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Key {
    head: u128,
    tail: u64,
    len: u32,
}

impl Key {
    /// Names up to this length are identified by their key alone.
    pub const EXACT_LEN: u32 = 24;

    /// Reads the name at `start..end` of a padded source with two loads.
    ///
    /// # Panics
    ///
    /// Panics when `end` lies beyond the input.
    #[inline(always)]
    pub fn at(source: &Source, start: u32, end: u32, fold: bool) -> Self {
        let len = end - start;
        if len <= 8 {
            let word = source.load_u64(start) & u64::MAX.checked_shr(64 - 8 * len).unwrap_or(0);
            let head = if fold { fold64(word) } else { word };
            return Self {
                head: u128::from(head),
                tail: 0,
                len,
            };
        }
        let block = source.block(start);
        let mut head = u128::from_le_bytes(*block.first_chunk().expect("a block holds 16 bytes"));
        if len < 16 {
            head &= (1u128 << (len * 8)) - 1;
        }
        let tail = if len > 16 {
            source.load_u64(end - 8)
        } else {
            0
        };
        Self::finish(head, tail, len, fold)
    }

    /// Reads a name from an unpadded slice.
    pub const fn from_bytes(bytes: &[u8], fold: bool) -> Self {
        let len = bytes.len();
        let mut head = [0u8; 16];
        let mut index = 0;
        while index < len && index < 16 {
            head[index] = bytes[index];
            index += 1;
        }
        let mut tail = [0u8; 8];
        if len > 16 {
            let mut index = 0;
            while index < 8 {
                tail[index] = bytes[len - 8 + index];
                index += 1;
            }
        }
        let len = if len > u32::MAX as usize {
            u32::MAX
        } else {
            len as u32
        };
        Self::finish(
            u128::from_le_bytes(head),
            u64::from_le_bytes(tail),
            len,
            fold,
        )
    }

    #[inline]
    pub const fn len(&self) -> u32 {
        self.len
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Mixes the key into 64 bits; tables multiply the result by their own constant.
    #[inline]
    pub const fn mix(&self) -> u64 {
        (self.head as u64)
            ^ ((self.head >> 64) as u64).rotate_left(29)
            ^ self.tail.rotate_left(47)
            ^ (self.len as u64).rotate_left(56)
    }

    /// Returns the two bits a class name sets in a 32-bit bloom filter.
    #[inline]
    pub const fn class_bloom(&self) -> u32 {
        bloom(self.mix())
    }

    /// Returns the two bits an id sets in the same filter, hashed apart from class names.
    #[inline]
    pub const fn id_bloom(&self) -> u32 {
        bloom(!self.mix())
    }

    #[inline]
    const fn finish(head: u128, tail: u64, len: u32, fold: bool) -> Self {
        if !fold {
            return Self { head, tail, len };
        }
        Self {
            head: fold64(head as u64) as u128 | (fold64((head >> 64) as u64) as u128) << 64,
            tail: fold64(tail),
            len,
        }
    }
}

/// A perfect hash table over `N` static names with `S` slots and `P` pilots.
///
/// Built at compile time by [`atoms!`](crate::atoms).
///
/// ```ignore
/// let atom = TAGS.lookup(&Key::at(&source, start, end, true), source.slice(start, end));
/// ```
#[derive(Debug)]
pub struct AtomTable<const N: usize, const S: usize, const P: usize> {
    multiplier: u64,
    pilots: [u16; P],
    slots: [Slot; S],
    names: [&'static str; N],
}

impl<const N: usize, const S: usize, const P: usize> AtomTable<N, S, P> {
    /// Builds the table, searching multipliers until every name lands in its own slot.
    ///
    /// # Panics
    ///
    /// Panics at compile time on duplicate names or when no perfect hash is found.
    pub const fn build(names: [&'static str; N]) -> Self {
        assert!(N < Atom::FIRST_DYNAMIC as usize, "too many static atoms");
        assert!(S.is_power_of_two() && S >= N && P.is_power_of_two() && P >= 2);
        let mut keys = [Key {
            head: 0,
            tail: 0,
            len: 0,
        }; N];
        let mut index = 0;
        while index < N {
            assert!(!names[index].is_empty(), "atom names must not be empty");
            keys[index] = Key::from_bytes(names[index].as_bytes(), true);
            let mut other = 0;
            while other < index {
                assert!(
                    !keys_equal(&keys[other], &keys[index]),
                    "atom names collide"
                );
                other += 1;
            }
            index += 1;
        }
        let mut seed = 0u64;
        loop {
            seed += 1;
            assert!(seed < 4096, "no perfect hash found for the atom names");
            let multiplier = splitmix(seed) | 1;
            if let Some((pilots, slots)) = place::<N, S, P>(&keys, multiplier) {
                return Self {
                    multiplier,
                    pilots,
                    slots,
                    names,
                };
            }
        }
    }

    /// Resolves a name given its key and bytes; `name` is only read for names longer than
    /// [`Key::EXACT_LEN`].
    #[inline(always)]
    pub fn lookup(&self, key: &Key, name: &[u8]) -> Option<Atom> {
        if key.len == 0 {
            return None;
        }
        let hash = key.mix().wrapping_mul(self.multiplier);
        let pilot = self.pilots[(hash >> (64 - P.trailing_zeros())) as usize & (P - 1)];
        let slot = &self.slots[((hash >> 32) as usize ^ pilot as usize) & (S - 1)];
        let found = slot.head == key.head
            && slot.tail == key.tail
            && slot.len == key.len
            && (key.len <= Key::EXACT_LEN
                || self.names[slot.id as usize]
                    .as_bytes()
                    .eq_ignore_ascii_case(name));
        found.then_some(Atom(slot.id))
    }

    /// Resolves a name from text, ignoring ASCII case.
    pub fn get(&self, name: &str) -> Option<Atom> {
        self.lookup(&Key::from_bytes(name.as_bytes(), true), name.as_bytes())
    }

    /// Returns the canonical name of a static atom.
    #[inline]
    pub fn name(&self, atom: Atom) -> Option<&'static str> {
        self.names.get(atom.0 as usize).copied()
    }

    pub const fn names(&self) -> &[&'static str; N] {
        &self.names
    }
}

#[derive(Clone, Copy, Debug)]
struct Slot {
    head: u128,
    tail: u64,
    len: u32,
    id: u16,
}

/// Slot count for a table of `count` names: a power of two at load factor one half or less.
pub const fn slot_count(count: usize) -> usize {
    let slots = (count * 2).next_power_of_two();
    if slots < 16 { 16 } else { slots }
}

/// Pilot count for a table of `count` names: about one bucket per two names.
pub const fn pilot_count(count: usize) -> usize {
    let pilots = (count / 2).next_power_of_two();
    if pilots < 2 { 2 } else { pilots }
}

/// Declares a module of atom constants and a static perfect hash table resolving them.
///
/// ```ignore
/// atoms! {
///     pub mod tag => TAGS {
///         DIV = "div",
///         SPAN = "span",
///     }
/// }
/// assert_eq!(TAGS.get("DIV"), Some(tag::DIV));
/// ```
#[macro_export]
macro_rules! atoms {
    (
        $(#[$meta:meta])*
        $vis:vis mod $module:ident => $table:ident {
            $($atom:ident = $text:literal),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        $vis mod $module {
            use $crate::Atom;

            #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
            #[repr(u16)]
            enum Index {
                $($atom),+
            }

            /// Number of static atoms.
            pub const COUNT: usize = NAMES.len();

            /// Static names in id order.
            pub const NAMES: [&str; [$($text),+].len()] = [$($text),+];

            $(pub const $atom: Atom = Atom(Index::$atom as u16);)+
        }

        $vis static $table: $crate::AtomTable<
            { $module::COUNT },
            { $crate::slot_count($module::COUNT) },
            { $crate::pilot_count($module::COUNT) },
        > = $crate::AtomTable::build($module::NAMES);
    };
}

/// Lowercases ASCII letters in eight bytes at once, leaving every other byte unchanged.
#[inline]
const fn fold64(bytes: u64) -> u64 {
    let low = bytes & LOW_SEVEN;
    let at_least_a = low + 0x3f3f_3f3f_3f3f_3f3f;
    let beyond_z = low + 0x2525_2525_2525_2525;
    let upper = at_least_a & !beyond_z & !bytes & HIGH_BITS;
    bytes | (upper >> 2)
}

const fn keys_equal(left: &Key, right: &Key) -> bool {
    left.head == right.head && left.tail == right.tail && left.len == right.len
}

const fn splitmix(seed: u64) -> u64 {
    let mut value = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

/// Places buckets largest first, choosing for each the first pilot that sends all its keys to
/// free slots.
const fn place<const N: usize, const S: usize, const P: usize>(
    keys: &[Key; N],
    multiplier: u64,
) -> Option<([u16; P], [Slot; S])> {
    let shift = 64 - P.trailing_zeros();
    let mut bases = [0usize; N];
    let mut buckets = [0usize; N];
    let mut sizes = [0usize; P];
    let mut index = 0;
    while index < N {
        let hash = keys[index].mix().wrapping_mul(multiplier);
        bases[index] = (hash >> 32) as usize & (S - 1);
        buckets[index] = (hash >> shift) as usize & (P - 1);
        sizes[buckets[index]] += 1;
        index += 1;
    }
    let mut starts = [0usize; P];
    let mut bucket = 1;
    while bucket < P {
        starts[bucket] = starts[bucket - 1] + sizes[bucket - 1];
        bucket += 1;
    }
    let mut order = [0usize; N];
    let mut filled = [0usize; P];
    let mut index = 0;
    let mut largest = 0;
    while index < N {
        let bucket = buckets[index];
        order[starts[bucket] + filled[bucket]] = index;
        filled[bucket] += 1;
        if filled[bucket] > largest {
            largest = filled[bucket];
        }
        index += 1;
    }
    let mut pilots = [0u16; P];
    let mut slots = [Slot {
        head: 0,
        tail: 0,
        len: 0,
        id: u16::MAX,
    }; S];
    let mut size = largest;
    while size > 0 {
        let mut bucket = 0;
        while bucket < P {
            if sizes[bucket] == size {
                let members = starts[bucket];
                let mut first = members;
                while first < members + size {
                    let mut second = first + 1;
                    while second < members + size {
                        if bases[order[first]] == bases[order[second]] {
                            return None;
                        }
                        second += 1;
                    }
                    first += 1;
                }
                let mut pilot = 0;
                loop {
                    if pilot == S || pilot > u16::MAX as usize {
                        return None;
                    }
                    let mut free = true;
                    let mut member = members;
                    while free && member < members + size {
                        free = slots[(bases[order[member]] ^ pilot) & (S - 1)].len == 0;
                        member += 1;
                    }
                    if free {
                        break;
                    }
                    pilot += 1;
                }
                pilots[bucket] = pilot as u16;
                let mut member = members;
                while member < members + size {
                    let key = keys[order[member]];
                    slots[(bases[order[member]] ^ pilot) & (S - 1)] = Slot {
                        head: key.head,
                        tail: key.tail,
                        len: key.len,
                        id: order[member] as u16,
                    };
                    member += 1;
                }
            }
            bucket += 1;
        }
        size -= 1;
    }
    Some((pilots, slots))
}

const fn bloom(mix: u64) -> u32 {
    let hash = mix.wrapping_mul(BLOOM_SEED);
    1 << (hash >> 59) | 1 << ((hash >> 54) & 31)
}
