//! Dimension units, recognized by comparing the case-folded unit packed into one integer.

/// A dimension unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Unit {
    Px,
    Cm,
    Mm,
    Q,
    In,
    Pt,
    Pc,
    Em,
    Rem,
    Ex,
    Ch,
    Cap,
    Ic,
    Lh,
    Rlh,
    Vw,
    Vh,
    Vi,
    Vb,
    Vmin,
    Vmax,
    Svw,
    Svh,
    Lvw,
    Lvh,
    Dvw,
    Dvh,
    Cqw,
    Cqh,
    Cqi,
    Cqb,
    Cqmin,
    Cqmax,
    Deg,
    Grad,
    Rad,
    Turn,
    S,
    Ms,
    Hz,
    Khz,
    Dpi,
    Dpcm,
    Dppx,
    X,
    Fr,
    /// Any unit not listed; the source text keeps its name.
    Unknown,
}

impl Unit {
    /// Resolves a unit name, ignoring ASCII case.
    pub fn parse(name: &[u8]) -> Self {
        if name.len() > 8 {
            return Self::Unknown;
        }
        let packed = name.iter().rev().fold(0u64, |packed, byte| {
            packed << 8 | u64::from(byte.to_ascii_lowercase())
        });
        UNITS
            .iter()
            .find(|(candidate, _)| *candidate == packed)
            .map_or(Self::Unknown, |&(_, unit)| unit)
    }

    /// Reports whether the unit measures length.
    pub const fn is_length(self) -> bool {
        !matches!(
            self,
            Self::Deg
                | Self::Grad
                | Self::Rad
                | Self::Turn
                | Self::S
                | Self::Ms
                | Self::Hz
                | Self::Khz
                | Self::Dpi
                | Self::Dpcm
                | Self::Dppx
                | Self::X
                | Self::Fr
                | Self::Unknown
        )
    }

    /// Converts an angle to degrees.
    pub fn to_degrees(self, value: f32) -> Option<f32> {
        match self {
            Self::Deg => Some(value),
            Self::Grad => Some(value * 0.9),
            Self::Rad => Some(value.to_degrees()),
            Self::Turn => Some(value * 360.0),
            _ => None,
        }
    }
}

const UNITS: [(u64, Unit); 46] = [
    (pack(b"px"), Unit::Px),
    (pack(b"em"), Unit::Em),
    (pack(b"rem"), Unit::Rem),
    (pack(b"x"), Unit::X),
    (pack(b"vw"), Unit::Vw),
    (pack(b"vh"), Unit::Vh),
    (pack(b"s"), Unit::S),
    (pack(b"ms"), Unit::Ms),
    (pack(b"deg"), Unit::Deg),
    (pack(b"fr"), Unit::Fr),
    (pack(b"cm"), Unit::Cm),
    (pack(b"mm"), Unit::Mm),
    (pack(b"q"), Unit::Q),
    (pack(b"in"), Unit::In),
    (pack(b"pt"), Unit::Pt),
    (pack(b"pc"), Unit::Pc),
    (pack(b"ex"), Unit::Ex),
    (pack(b"ch"), Unit::Ch),
    (pack(b"cap"), Unit::Cap),
    (pack(b"ic"), Unit::Ic),
    (pack(b"lh"), Unit::Lh),
    (pack(b"rlh"), Unit::Rlh),
    (pack(b"vi"), Unit::Vi),
    (pack(b"vb"), Unit::Vb),
    (pack(b"vmin"), Unit::Vmin),
    (pack(b"vmax"), Unit::Vmax),
    (pack(b"svw"), Unit::Svw),
    (pack(b"svh"), Unit::Svh),
    (pack(b"lvw"), Unit::Lvw),
    (pack(b"lvh"), Unit::Lvh),
    (pack(b"dvw"), Unit::Dvw),
    (pack(b"dvh"), Unit::Dvh),
    (pack(b"cqw"), Unit::Cqw),
    (pack(b"cqh"), Unit::Cqh),
    (pack(b"cqi"), Unit::Cqi),
    (pack(b"cqb"), Unit::Cqb),
    (pack(b"cqmin"), Unit::Cqmin),
    (pack(b"cqmax"), Unit::Cqmax),
    (pack(b"grad"), Unit::Grad),
    (pack(b"rad"), Unit::Rad),
    (pack(b"turn"), Unit::Turn),
    (pack(b"hz"), Unit::Hz),
    (pack(b"khz"), Unit::Khz),
    (pack(b"dpi"), Unit::Dpi),
    (pack(b"dpcm"), Unit::Dpcm),
    (pack(b"dppx"), Unit::Dppx),
];

const fn pack(name: &[u8]) -> u64 {
    let mut packed = 0u64;
    let mut index = name.len();
    while index > 0 {
        index -= 1;
        packed = packed << 8 | name[index] as u64;
    }
    packed
}
