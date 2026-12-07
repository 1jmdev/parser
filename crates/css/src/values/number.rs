//! Numbers parsed with SWAR: eight digits are validated and converted per 64-bit word.

use engine::Source;

const ZEROS: u64 = 0x3030_3030_3030_3030;
const HIGH_NIBBLES: u64 = 0xf0f0_f0f0_f0f0_f0f0;
const LOW_NIBBLES: u64 = 0x0f0f_0f0f_0f0f_0f0f;

/// A parsed number and the offset after it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Number {
    pub(crate) value: f64,
    pub(crate) end: u32,
}

/// Parses a CSS number at `at`, reading no further than `end`.
pub(crate) fn parse(source: &Source, at: u32, end: u32) -> Option<Number> {
    let sign = byte(source, at, end);
    let mut position = at + u32::from(matches!(sign, Some(b'+' | b'-')));
    let (integer, integer_digits) = digits(source, position, end);
    position += integer_digits;
    let mut fraction = 0.0;
    let mut fraction_digits = 0;
    if byte(source, position, end) == Some(b'.') {
        let (value, count) = digits(source, position + 1, end);
        if count > 0 {
            fraction = value / 10f64.powi(count as i32);
            fraction_digits = count;
            position += 1 + count;
        }
    }
    if integer_digits == 0 && fraction_digits == 0 {
        return None;
    }
    let mut value = integer + fraction;
    if let Some(b'e' | b'E') = byte(source, position, end) {
        let exponent_sign = byte(source, position + 1, end);
        let digits_at = position + 1 + u32::from(matches!(exponent_sign, Some(b'+' | b'-')));
        let (exponent, count) = digits(source, digits_at, end);
        if count > 0 {
            let exponent = exponent.min(400.0) as i32;
            let exponent = if exponent_sign == Some(b'-') {
                -exponent
            } else {
                exponent
            };
            value *= 10f64.powi(exponent);
            position = digits_at + count;
        }
    }
    Some(Number {
        value: if sign == Some(b'-') { -value } else { value },
        end: position,
    })
}

/// Reports whether a number starts at `at`.
pub(crate) fn starts(source: &Source, at: u32, end: u32) -> bool {
    let digit = |offset: u32| byte(source, at + offset, end).is_some_and(|b| b.is_ascii_digit());
    match byte(source, at, end) {
        Some(b'0'..=b'9') => true,
        Some(b'.') => digit(1),
        Some(b'+' | b'-') => digit(1) || (byte(source, at + 1, end) == Some(b'.') && digit(2)),
        _ => false,
    }
}

/// Parses the digit run at `at`, eight digits per word, returning its value and length.
fn digits(source: &Source, at: u32, end: u32) -> (f64, u32) {
    let mut value = 0.0;
    let mut position = at;
    while position < end {
        let word = source.load_u64(position);
        let run = digit_run(word).min(end - position);
        if run == 0 {
            break;
        }
        value = value * 10f64.powi(run as i32) + f64::from(convert(word, run));
        position += run;
        if run < 8 {
            break;
        }
    }
    (value, position - at)
}

/// Counts leading ASCII digits in a little-endian word.
#[inline]
fn digit_run(word: u64) -> u32 {
    let shifted = word ^ ZEROS;
    let above_nine = ((shifted & LOW_NIBBLES) + 0x0606_0606_0606_0606) & 0x1010_1010_1010_1010;
    let invalid = (shifted & HIGH_NIBBLES) | above_nine;
    invalid.trailing_zeros() / 8
}

/// Converts the first `count` digits of a word. Leading zero digits pad short runs so one
/// SWAR reduction (pairs, quads, then the full eight) handles every length.
#[inline]
fn convert(word: u64, count: u32) -> u32 {
    let aligned =
        word.checked_shl(8 * (8 - count)).unwrap_or(0) | ZEROS.checked_shr(8 * count).unwrap_or(0);
    let pairs = ((aligned & LOW_NIBBLES).wrapping_mul(10 * 256 + 1) >> 8) & 0x00ff_00ff_00ff_00ff;
    let quads = (pairs.wrapping_mul(100 * 65_536 + 1) >> 16) & 0x0000_ffff_0000_ffff;
    (quads.wrapping_mul(10_000 * (1 << 32) + 1) >> 32) as u32
}

#[inline]
fn byte(source: &Source, at: u32, end: u32) -> Option<u8> {
    (at < end).then(|| source.byte(at))
}
