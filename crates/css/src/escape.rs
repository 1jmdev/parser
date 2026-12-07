//! Decoding of CSS escape sequences.

use std::borrow::Cow;

/// Replaces CSS escapes (`\` followed by up to six hex digits and an optional space, or by
/// any other character) in `text`, borrowing when there are none.
///
/// ```ignore
/// assert_eq!(unescape(r"\31 0px"), "10px");
/// ```
pub fn unescape(text: &str) -> Cow<'_, str> {
    let Some(first) = text.find('\\') else {
        return Cow::Borrowed(text);
    };
    let mut decoded = String::with_capacity(text.len());
    decoded.push_str(&text[..first]);
    let mut rest = &text[first..];
    while let Some(after) = rest.strip_prefix('\\') {
        let hex = after
            .bytes()
            .take(6)
            .take_while(u8::is_ascii_hexdigit)
            .count();
        if hex > 0 {
            let value = u32::from_str_radix(&after[..hex], 16).unwrap_or_default();
            decoded.push(code_point(value));
            rest = &after[hex..];
            rest = rest
                .strip_prefix("\r\n")
                .or_else(|| rest.strip_prefix([' ', '\t', '\n', '\r', '\x0c']))
                .unwrap_or(rest);
        } else if let Some(character) = after.chars().next().filter(|&c| c != '\n') {
            decoded.push(character);
            rest = &after[character.len_utf8()..];
        } else {
            rest = after.strip_prefix('\n').unwrap_or(after);
        }
        let next = rest.find('\\').unwrap_or(rest.len());
        decoded.push_str(&rest[..next]);
        rest = &rest[next..];
    }
    Cow::Owned(decoded)
}

fn code_point(value: u32) -> char {
    if value == 0 {
        return char::REPLACEMENT_CHARACTER;
    }
    char::from_u32(value).unwrap_or(char::REPLACEMENT_CHARACTER)
}
