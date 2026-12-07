//! Decoding of numeric and named character references, following the HTML tokenizer rules.

use std::borrow::Cow;

use super::table::ENTITIES;

/// Longest named reference, including its semicolon.
const LONGEST_NAME: usize = 32;

/// Replacements for numeric references to the C1 range, interpreted as windows-1252.
const WINDOWS_1252: [char; 32] = [
    '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{2c6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}', '\u{8f}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}', '\u{9d}', '\u{17e}', '\u{178}',
];

/// Where decoded text appears.
///
/// In attribute values, a named reference without its semicolon followed by `=` or an
/// alphanumeric character stays literal, so query strings such as `?a=1&copy=2` survive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    Text,
    Attribute,
}

/// Replaces character references in `text`, borrowing when there are none.
///
/// ```ignore
/// assert_eq!(decode("a &lt; b &#x41;", Context::Text), "a < b A");
/// ```
pub fn decode(text: &str, context: Context) -> Cow<'_, str> {
    let special =
        |byte: u8| byte == b'&' || byte == b'\r' || (byte == 0 && context == Context::Attribute);
    let Some(first) = text.bytes().position(special) else {
        return Cow::Borrowed(text);
    };
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    let mut at = first;
    loop {
        decoded.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        rest = match rest.as_bytes()[at] {
            b'\r' => {
                decoded.push('\n');
                after.strip_prefix('\n').unwrap_or(after)
            }
            0 => {
                decoded.push(char::REPLACEMENT_CHARACTER);
                after
            }
            _ => match reference(after.as_bytes(), context) {
                Some((consumed, replacement)) => {
                    match replacement {
                        Replacement::Char(character) => decoded.push(character),
                        Replacement::Text(text) => decoded.push_str(text),
                    }
                    &after[consumed..]
                }
                None => {
                    decoded.push('&');
                    after
                }
            },
        };
        match rest.bytes().position(special) {
            Some(next) => at = next,
            None => {
                decoded.push_str(rest);
                return Cow::Owned(decoded);
            }
        }
    }
}

enum Replacement {
    Char(char),
    Text(&'static str),
}

/// Returns the bytes consumed after `&` and the replacement, or `None` to keep `&` literal.
fn reference(after: &[u8], context: Context) -> Option<(usize, Replacement)> {
    if after.first() == Some(&b'#') {
        numeric(after)
    } else {
        named(after, context)
    }
}

fn numeric(after: &[u8]) -> Option<(usize, Replacement)> {
    let hex = matches!(after.get(1), Some(b'x' | b'X'));
    let start = if hex { 2 } else { 1 };
    let radix = if hex { 16 } else { 10 };
    let digits = after[start..]
        .iter()
        .take_while(|&&byte| char::from(byte).is_digit(radix))
        .count();
    if digits == 0 {
        return None;
    }
    let value = after[start..start + digits]
        .iter()
        .fold(0u32, |value, &byte| {
            let digit = char::from(byte).to_digit(radix).unwrap_or_default();
            value.saturating_mul(radix).saturating_add(digit)
        });
    let end = start + digits;
    let consumed = end + usize::from(after.get(end) == Some(&b';'));
    Some((consumed, Replacement::Char(code_point(value))))
}

fn code_point(value: u32) -> char {
    match value {
        0 | 0xd800..=0xdfff | 0x11_0000.. => char::REPLACEMENT_CHARACTER,
        0x80..=0x9f => WINDOWS_1252[(value - 0x80) as usize],
        _ => char::from_u32(value).unwrap_or(char::REPLACEMENT_CHARACTER),
    }
}

/// Finds the longest table entry that prefixes the input, as the tokenizer does.
fn named(after: &[u8], context: Context) -> Option<(usize, Replacement)> {
    let run = after
        .iter()
        .take(LONGEST_NAME)
        .take_while(|byte| byte.is_ascii_alphanumeric())
        .count();
    if run == 0 {
        return None;
    }
    let longest = run + usize::from(after.get(run) == Some(&b';'));
    let (len, value) = (1..=longest).rev().find_map(|len| {
        ENTITIES
            .binary_search_by(|(name, _)| name.as_bytes().cmp(&after[..len]))
            .ok()
            .map(|index| (len, ENTITIES[index].1))
    })?;
    let terminated = after[len - 1] == b';';
    let continues =
        matches!(after.get(len), Some(&byte) if byte == b'=' || byte.is_ascii_alphanumeric());
    if !terminated && context == Context::Attribute && continues {
        return None;
    }
    Some((len, Replacement::Text(value)))
}
