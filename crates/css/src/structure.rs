//! Stage 1: resolves escapes, strings and comments with bitmasks and flattens the remaining
//! structural bytes into an offset array.
//!
//! Escaped characters come from the odd-backslash-run trick. While a block holds a single
//! kind of quote and no comment opener, string regions are one carry-less prefix XOR; blocks
//! mixing both quote kinds or comments walk only their special bits. Comment openers and
//! closers are emitted as `/` offsets so stage 2 can trim them.

use std::mem::MaybeUninit;

#[cfg(feature = "parallel")]
use rayon::prelude::*;

use engine::{ByteClasses, ClassSet, Kernel, Source, classes};

classes! {
    /// Bytes stage 1 classifies.
    pub CssByte {
        DoubleQuote = b'"',
        SingleQuote = b'\'',
        Backslash = b'\\',
        Slash = b'/',
        Star = b'*',
        Structural = b'{' | b'}' | b';' | b':' | b'(' | b')',
    }
}

const EVEN_BITS: u64 = 0x5555_5555_5555_5555;
/// Inputs at least twice this long are scanned in parallel chunks.
pub const PARALLEL_CHUNK: u32 = 1 << 20;

/// Lexical context at a block boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Normal,
    Double,
    Single,
    Comment,
}

/// Everything stage 1 carries from one block to the next, apart from the escape carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct State {
    mode: Mode,
    /// Special bytes before this offset were consumed by a two-byte comment delimiter.
    resume: u32,
    /// The next block's first byte closes a comment and is emitted as a mark.
    mark: bool,
}

impl State {
    const fn entering(mode: Mode, at: u32) -> Self {
        Self {
            mode,
            resume: at,
            mark: false,
        }
    }
}

/// Class masks of one block after escapes are removed.
struct Masks {
    double: u64,
    single: u64,
    opens: u64,
    closes: u64,
    structural: u64,
}

/// Writes the offsets of every structural byte outside strings and comments, plus comment
/// delimiters, into `offsets`. Large inputs are split into chunks scanned in parallel.
///
/// ```ignore
/// let mut offsets = Vec::new();
/// structure::scan(&source, Kernel::detect(), &mut offsets);
/// ```
pub fn scan(source: &Source, kernel: Kernel, offsets: &mut Vec<u32>) {
    if source.len() >= 2 * PARALLEL_CHUNK {
        scan_chunked(source, kernel, PARALLEL_CHUNK, offsets);
    } else {
        offsets.clear();
        offsets.reserve(source.len() as usize / 8);
        scan_range(
            source,
            kernel,
            0,
            source.len(),
            State::entering(Mode::Normal, 0),
            offsets,
        );
    }
}

/// Scans in chunks of `chunk` bytes, rounded up to a multiple of 64: chunk exit states are
/// simulated for every entry mode, stitched sequentially, then each chunk is scanned with
/// its exact entry state.
pub fn scan_chunked(source: &Source, kernel: Kernel, chunk: u32, offsets: &mut Vec<u32>) {
    let chunk = chunk.next_multiple_of(64).max(64);
    let len = source.len();
    let starts: Vec<u32> = (0..len.div_ceil(chunk))
        .map(|index| index * chunk)
        .collect();
    let bounds = |start: u32| (start, (start + chunk).min(len));
    let transitions: Vec<[State; 4]> = parallel_map(&starts, |&start| {
        let (start, end) = bounds(start);
        simulate(source, kernel, start, end)
    });
    let mut entries = Vec::with_capacity(starts.len());
    let mut state = State::entering(Mode::Normal, 0);
    for (&start, transition) in starts.iter().zip(&transitions) {
        entries.push(state);
        state = if state.resume <= start && !state.mark {
            transition[state.mode as usize]
        } else {
            let (start, end) = bounds(start);
            scan_range(source, kernel, start, end, state, &mut Vec::new())
        };
    }
    let parts: Vec<Vec<u32>> = parallel_map(
        &starts.iter().zip(entries).collect::<Vec<_>>(),
        |&(&start, entry)| {
            let (start, end) = bounds(start);
            let mut part = Vec::with_capacity((end - start) as usize / 8);
            scan_range(source, kernel, start, end, entry, &mut part);
            part
        },
    );
    offsets.clear();
    offsets.reserve(parts.iter().map(Vec::len).sum());
    for part in parts {
        offsets.extend_from_slice(&part);
    }
}

/// Scans `start..end` from `state`, appending offsets, and returns the exit state.
fn scan_range(
    source: &Source,
    kernel: Kernel,
    start: u32,
    end: u32,
    mut state: State,
    offsets: &mut Vec<u32>,
) -> State {
    let mut escape = escape_carry(source, start);
    let mut base = start;
    while base < end {
        let masks = classify(source, kernel, base, &mut escape);
        let (hidden, marks) = resolve(&masks, base, &mut state, kernel);
        flatten((masks.structural & !hidden) | marks, base, offsets);
        base += 64;
    }
    state
}

/// Returns the exit state of `start..end` for each entry mode, classifying every block once.
fn simulate(source: &Source, kernel: Kernel, start: u32, end: u32) -> [State; 4] {
    let mut states = [Mode::Normal, Mode::Double, Mode::Single, Mode::Comment]
        .map(|mode| State::entering(mode, start));
    let mut escape = escape_carry(source, start);
    let mut base = start;
    while base < end {
        let masks = classify(source, kernel, base, &mut escape);
        for state in &mut states {
            resolve(&masks, base, state, kernel);
        }
        base += 64;
    }
    states
}

#[cfg(feature = "parallel")]
fn parallel_map<T: Sync, R: Send>(items: &[T], map: impl Fn(&T) -> R + Sync + Send) -> Vec<R> {
    items.par_iter().map(map).collect()
}

#[cfg(not(feature = "parallel"))]
fn parallel_map<T, R>(items: &[T], map: impl Fn(&T) -> R) -> Vec<R> {
    items.iter().map(map).collect()
}

/// Returns 1 when an odd run of backslashes ends right before `start`.
fn escape_carry(source: &Source, start: u32) -> u64 {
    let run = source.as_bytes()[..start as usize]
        .iter()
        .rev()
        .take_while(|&&byte| byte == b'\\')
        .count();
    (run % 2) as u64
}

fn classify(source: &Source, kernel: Kernel, base: u32, escape: &mut u64) -> Masks {
    let planes = kernel.classify(source.block(base), &CssByte::TABLE);
    let select = |set: ClassSet<CssByte>| set.select(&planes);
    let escaped = escaped(select(CssByte::Backslash), escape);
    let slash = select(CssByte::Slash);
    let star = select(CssByte::Star);
    let next = source.byte(base + 64);
    let star_next = star >> 1 | u64::from(next == b'*') << 63;
    let slash_next = slash >> 1 | u64::from(next == b'/') << 63;
    Masks {
        double: select(CssByte::DoubleQuote) & !escaped,
        single: select(CssByte::SingleQuote) & !escaped,
        opens: slash & star_next & !escaped,
        closes: star & slash_next,
        structural: select(CssByte::Structural) & !escaped,
    }
}

/// Returns the mask of characters escaped by a preceding odd run of backslashes.
fn escaped(backslash: u64, carry: &mut u64) -> u64 {
    let backslash = backslash & !*carry;
    let follows_escape = backslash << 1 | *carry;
    let odd_starts = backslash & !EVEN_BITS & !follows_escape;
    let (even_starts, overflow) = odd_starts.overflowing_add(backslash);
    *carry = u64::from(overflow);
    (EVEN_BITS ^ (even_starts << 1)) & follows_escape
}

/// Returns the bits hidden inside strings or comments and the comment delimiter marks.
fn resolve(masks: &Masks, base: u32, state: &mut State, kernel: Kernel) -> (u64, u64) {
    let marks = u64::from(std::mem::take(&mut state.mark));
    if state.resume <= base {
        let quotes = match state.mode {
            Mode::Normal | Mode::Double if masks.single | masks.opens == 0 => Some(masks.double),
            Mode::Single if masks.double | masks.opens == 0 => Some(masks.single),
            Mode::Comment if masks.closes == 0 => return (u64::MAX, marks),
            _ => None,
        };
        if let Some(quotes) = quotes {
            let entering = if state.mode == Mode::Normal {
                0
            } else {
                u64::MAX
            };
            let inside = kernel.prefix_xor(quotes) ^ entering;
            if inside >> 63 == 0 {
                state.mode = Mode::Normal;
            } else if state.mode == Mode::Normal {
                state.mode = Mode::Double;
            }
            return (inside, marks);
        }
    }
    walk(masks, base, state, marks)
}

/// Runs the lexical state machine over the special bits of a block only.
fn walk(masks: &Masks, base: u32, state: &mut State, mut marks: u64) -> (u64, u64) {
    let mut hidden = 0;
    let mut region = 0;
    let mut bits = masks.double | masks.single | masks.opens | masks.closes;
    bits &= u64::MAX
        .checked_shl(state.resume.saturating_sub(base))
        .unwrap_or(0);
    while bits != 0 {
        let index = bits.trailing_zeros();
        let bit = 1u64 << index;
        bits &= bits - 1;
        match state.mode {
            Mode::Normal if masks.double & bit != 0 => (state.mode, region) = (Mode::Double, index),
            Mode::Normal if masks.single & bit != 0 => (state.mode, region) = (Mode::Single, index),
            Mode::Normal if masks.opens & bit != 0 => {
                (state.mode, region) = (Mode::Comment, index);
                marks |= bit;
                bits &= !(bit << 1);
                state.resume = base + index + 2;
            }
            Mode::Double if masks.double & bit != 0 => {
                hidden |= between(region, index);
                state.mode = Mode::Normal;
            }
            Mode::Single if masks.single & bit != 0 => {
                hidden |= between(region, index);
                state.mode = Mode::Normal;
            }
            Mode::Comment if masks.closes & bit != 0 => {
                hidden |= between(region, index + 1);
                state.mode = Mode::Normal;
                state.resume = base + index + 2;
                if index == 63 {
                    state.mark = true;
                } else {
                    marks |= bit << 1;
                    bits &= !(bit << 1);
                }
            }
            _ => {}
        }
    }
    if state.mode != Mode::Normal {
        hidden |= u64::MAX << region;
    }
    (hidden, marks)
}

/// Returns the bits `start..end`, with `end` at most 64.
#[inline]
fn between(start: u32, end: u32) -> u64 {
    (u64::MAX << start) & !u64::MAX.checked_shl(end).unwrap_or(0)
}

/// Appends the offset of every set bit, eight unconditional writes at a time.
#[inline]
fn flatten(mut bits: u64, base: u32, offsets: &mut Vec<u32>) {
    let count = bits.count_ones() as usize;
    if count == 0 {
        return;
    }
    offsets.reserve(64);
    let len = offsets.len();
    let spare: &mut [MaybeUninit<u32>] = &mut offsets.spare_capacity_mut()[..64];
    let mut written = 0;
    while written < count {
        for slot in &mut spare[written..written + 8] {
            slot.write(base.wrapping_add(bits.trailing_zeros()));
            bits &= bits.wrapping_sub(1);
        }
        written += 8;
    }
    // SAFETY: the loop initialized at least the first `count` spare slots, and `reserve`
    // guaranteed capacity for them.
    unsafe { offsets.set_len(len + count) };
}
