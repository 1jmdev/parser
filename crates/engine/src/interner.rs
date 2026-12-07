//! Per-document ids for names missing from the static atom tables.

use crate::{
    atoms::{Atom, Key},
    source::Source,
    span::Span,
};

const SEED: u64 = 0xd6e8_feb8_6659_fd93;
const LIMIT: usize = (Atom::OVERFLOW.0 - Atom::FIRST_DYNAMIC) as usize;
const EMPTY: Entry = Entry {
    key: Key::from_bytes(&[], false),
    id: Atom::NONE.0,
};

/// Open-addressing table assigning ids from [`Atom::FIRST_DYNAMIC`] to unknown names.
///
/// Names are stored as spans into the source they were first seen in, so interning never
/// copies text. Clearing keeps capacity.
///
/// ```ignore
/// let atom = interner.intern(&source, span, Key::at(&source, start, end, true), true);
/// ```
#[derive(Debug, Clone, Default)]
pub struct Interner {
    slots: Vec<Entry>,
    spans: Vec<Span>,
}

impl Interner {
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets every name while keeping the allocations.
    pub fn clear(&mut self) {
        if !self.spans.is_empty() {
            self.slots.fill(EMPTY);
            self.spans.clear();
        }
    }

    /// Number of names interned.
    pub fn len(&self) -> usize {
        self.spans.len()
    }

    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    /// Returns the id of the name at `span`, assigning the next free id to a new name, or
    /// [`Atom::OVERFLOW`] once all ids are taken. `fold` selects ASCII case-insensitive names
    /// and must match how `key` was built.
    pub fn intern(&mut self, source: &Source, span: Span, key: Key, fold: bool) -> Atom {
        if self.spans.len() * 2 >= self.slots.len() {
            if self.spans.len() >= LIMIT {
                return self
                    .find(source, key, source.slice(span.start(), span.end()), fold)
                    .unwrap_or(Atom::OVERFLOW);
            }
            self.grow();
        }
        let mask = self.slots.len() - 1;
        let mut at = position(&key, mask);
        loop {
            let entry = self.slots[at];
            if entry.id == Atom::NONE.0 {
                let id = Atom::FIRST_DYNAMIC + self.spans.len() as u16;
                self.slots[at] = Entry { key, id };
                self.spans.push(span);
                return Atom(id);
            }
            if entry.key == key
                && (key.len() <= Key::EXACT_LEN
                    || same(
                        source.slice(span.start(), span.end()),
                        self.text(source, entry.id),
                        fold,
                    ))
            {
                return Atom(entry.id);
            }
            at = (at + 1) & mask;
        }
    }

    /// Looks up a name without inserting it.
    pub fn find(&self, source: &Source, key: Key, name: &[u8], fold: bool) -> Option<Atom> {
        if self.slots.is_empty() {
            return None;
        }
        let mask = self.slots.len() - 1;
        let mut at = position(&key, mask);
        loop {
            let entry = self.slots[at];
            if entry.id == Atom::NONE.0 {
                return None;
            }
            if entry.key == key
                && (key.len() <= Key::EXACT_LEN || same(name, self.text(source, entry.id), fold))
            {
                return Some(Atom(entry.id));
            }
            at = (at + 1) & mask;
        }
    }

    /// Returns where a dynamic atom's name first appeared.
    pub fn span(&self, atom: Atom) -> Option<Span> {
        let index = atom.0.checked_sub(Atom::FIRST_DYNAMIC)?;
        self.spans.get(index as usize).copied()
    }

    fn text<'s>(&self, source: &'s Source, id: u16) -> &'s [u8] {
        let span = self.spans[(id - Atom::FIRST_DYNAMIC) as usize];
        source.slice(span.start(), span.end())
    }

    fn grow(&mut self) {
        let capacity = (self.slots.len() * 2).max(64);
        let old = std::mem::replace(&mut self.slots, vec![EMPTY; capacity]);
        let mask = capacity - 1;
        for entry in old.into_iter().filter(|entry| entry.id != Atom::NONE.0) {
            let mut at = position(&entry.key, mask);
            while self.slots[at].id != Atom::NONE.0 {
                at = (at + 1) & mask;
            }
            self.slots[at] = entry;
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    key: Key,
    id: u16,
}

fn position(key: &Key, mask: usize) -> usize {
    (key.mix().wrapping_mul(SEED) >> 32) as usize & mask
}

fn same(left: &[u8], right: &[u8], fold: bool) -> bool {
    if fold {
        left.eq_ignore_ascii_case(right)
    } else {
        left == right
    }
}
