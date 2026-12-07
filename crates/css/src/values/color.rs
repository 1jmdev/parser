//! Colors: SWAR hex decoding and the `rgb()`, `hsl()` and `hwb()` functions.

use std::fmt;

use engine::Source;

use super::component::Component;

/// An sRGB color with 8-bit channels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const TRANSPARENT: Rgba = Rgba::new(0, 0, 0, 0);

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn opaque(r: u8, g: u8, b: u8) -> Self {
        Self::new(r, g, b, 255)
    }
}

impl fmt::Display for Rgba {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "#{:02x}{:02x}{:02x}{:02x}",
            self.r, self.g, self.b, self.a
        )
    }
}

/// Decodes the hex digits of `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa` at `at`, converting
/// all eight possible digits to nibbles in one word.
pub(crate) fn hex(source: &Source, at: u32, len: u32) -> Option<Rgba> {
    let word = source.load_u64(at);
    let letters = (word >> 6) & 0x0101_0101_0101_0101;
    let nibbles = ((word & 0x0f0f_0f0f_0f0f_0f0f) + letters * 9).to_le_bytes();
    let pair = |index: usize| nibbles[index] << 4 | nibbles[index + 1];
    let single = |index: usize| nibbles[index] * 17;
    match len {
        3 => Some(Rgba::opaque(single(0), single(1), single(2))),
        4 => Some(Rgba::new(single(0), single(1), single(2), single(3))),
        6 => Some(Rgba::opaque(pair(0), pair(2), pair(4))),
        8 => Some(Rgba::new(pair(0), pair(2), pair(4), pair(6))),
        _ => None,
    }
}

/// Converts the arguments of a color function, accepting legacy comma-separated and modern
/// space-separated syntax with an optional alpha.
pub(crate) fn function(name: &[u8], arguments: &[Component]) -> Option<Rgba> {
    let mut channels: [Option<&Component>; 4] = [None; 4];
    let mut count = 0;
    for argument in arguments {
        if matches!(argument, Component::Delimiter(',' | '/')) {
            continue;
        }
        *channels.get_mut(count)? = Some(argument);
        count += 1;
    }
    let [Some(first), Some(second), Some(third), alpha] = channels else {
        return None;
    };
    let alpha = match alpha {
        None => 255,
        Some(component) => to_byte(fraction(component, 1.0)?),
    };
    let (r, g, b) = match name {
        b"rgb" | b"rgba" => (channel(first)?, channel(second)?, channel(third)?),
        b"hsl" | b"hsla" => hsl(
            hue(first)?,
            fraction(second, 100.0)?,
            fraction(third, 100.0)?,
        ),
        b"hwb" => hwb(
            hue(first)?,
            fraction(second, 100.0)?,
            fraction(third, 100.0)?,
        ),
        _ => return None,
    };
    Some(Rgba::new(r, g, b, alpha))
}

fn channel(component: &Component) -> Option<u8> {
    match *component {
        Component::Number(value) => Some(clamp_byte(value)),
        Component::Percentage(value) => Some(clamp_byte(value * 2.55)),
        _ => None,
    }
}

/// Returns a fraction in `0..=1`; plain numbers are divided by `scale`.
fn fraction(component: &Component, scale: f32) -> Option<f32> {
    let value = match *component {
        Component::Number(value) => value / scale,
        Component::Percentage(value) => value / 100.0,
        _ => return None,
    };
    Some(value.clamp(0.0, 1.0))
}

fn hue(component: &Component) -> Option<f32> {
    match *component {
        Component::Number(value) => Some(value),
        Component::Dimension(value, unit) => unit.to_degrees(value),
        _ => None,
    }
}

fn hsl(hue: f32, saturation: f32, lightness: f32) -> (u8, u8, u8) {
    let convert = |offset: f32| {
        let k = (offset + hue / 30.0).rem_euclid(12.0);
        let a = saturation * lightness.min(1.0 - lightness);
        to_byte(lightness - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0))
    };
    (convert(0.0), convert(8.0), convert(4.0))
}

fn hwb(hue: f32, whiteness: f32, blackness: f32) -> (u8, u8, u8) {
    if whiteness + blackness >= 1.0 {
        let gray = to_byte(whiteness / (whiteness + blackness));
        return (gray, gray, gray);
    }
    let (r, g, b) = hsl(hue, 1.0, 0.5);
    let scale = |channel: u8| {
        to_byte(f32::from(channel) / 255.0 * (1.0 - whiteness - blackness) + whiteness)
    };
    (scale(r), scale(g), scale(b))
}

fn to_byte(fraction: f32) -> u8 {
    clamp_byte(fraction * 255.0)
}

fn clamp_byte(value: f32) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}
