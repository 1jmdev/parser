//! The rule table that replaces insertion modes: one `u64` of rule bits per tag.
//!
//! Layout: flags in bits 0..8, the tag's group index in bits 8..13, the groups its start tag
//! closes in bits 16..48, and the scan boundaries for start and end tags in bits 48..51 and
//! 51..54. A start tag scans the open stack from the top, popping through the nearest element
//! whose group it closes, until it meets an element whose group is a boundary.

use engine::Atom;

use crate::tags::tag;

/// Content of the element is raw text up to its end tag.
pub(crate) const RAWTEXT: u64 = 1 << 0;
/// Raw text in which character references are decoded.
pub(crate) const RCDATA: u64 = 1 << 1;
/// Everything after the start tag is text.
pub(crate) const PLAINTEXT: u64 = 1 << 2;
/// The element never has children.
pub(crate) const VOID: u64 = 1 << 3;
/// A start tag is ignored while an element of the same tag is open.
pub(crate) const UNIQUE: u64 = 1 << 4;
/// The end tag is ignored.
pub(crate) const KEEP_OPEN: u64 = 1 << 5;
/// The end tag closes any open element of the same group, as headings do.
pub(crate) const CLOSE_GROUP: u64 = 1 << 6;
/// Self-closing syntax is honored, as in SVG and MathML.
pub(crate) const FOREIGN: u64 = 1 << 7;

pub(crate) const P: u32 = 1 << 0;
pub(crate) const LI: u32 = 1 << 1;
pub(crate) const DD: u32 = 1 << 2;
pub(crate) const CELL: u32 = 1 << 3;
pub(crate) const ROW: u32 = 1 << 4;
pub(crate) const SECTION: u32 = 1 << 5;
pub(crate) const CAPTION: u32 = 1 << 6;
pub(crate) const TABLE: u32 = 1 << 7;
pub(crate) const OPTION: u32 = 1 << 8;
pub(crate) const OPTGROUP: u32 = 1 << 9;
pub(crate) const SELECT: u32 = 1 << 10;
pub(crate) const RUBY_TEXT: u32 = 1 << 11;
pub(crate) const RUBY_BASE: u32 = 1 << 12;
pub(crate) const HEADING: u32 = 1 << 13;
pub(crate) const BLOCK: u32 = 1 << 14;
pub(crate) const DIV: u32 = 1 << 15;
pub(crate) const INLINE: u32 = 1 << 16;
pub(crate) const FORMAT: u32 = 1 << 17;
pub(crate) const ANCHOR: u32 = 1 << 18;
pub(crate) const BUTTON: u32 = 1 << 19;
pub(crate) const SCOPE: u32 = 1 << 20;
pub(crate) const FOREIGN_ROOT: u32 = 1 << 21;
pub(crate) const HEAD: u32 = 1 << 22;
pub(crate) const BODY: u32 = 1 << 23;
pub(crate) const NOBR: u32 = 1 << 24;
pub(crate) const LIST: u32 = 1 << 25;
pub(crate) const METADATA: u32 = 1 << 26;

/// Groups that end a scan for the default scope.
const SCOPE_BOUNDARY: u32 = BUTTON | TABLE | CELL | CAPTION | SCOPE | FOREIGN_ROOT;
/// Groups the HTML standard calls special.
const SPECIAL: u32 = !(INLINE | FORMAT | ANCHOR | NOBR | OPTION | OPTGROUP | RUBY_TEXT | RUBY_BASE);

/// Scan boundaries, indexed by the three-bit boundary fields.
const BOUNDARIES: [u32; 6] = [
    u32::MAX,
    SCOPE_BOUNDARY,
    SPECIAL & !(DIV | P | LI | DD),
    TABLE | SCOPE,
    SPECIAL,
    SCOPE_BOUNDARY | LIST,
];
const TOP: u64 = 0;
const IN_SCOPE: u64 = 1;
const IN_LIST: u64 = 2;
const IN_TABLE: u64 = 3;
const UNTIL_SPECIAL: u64 = 4;
const IN_LIST_ITEM_SCOPE: u64 = 5;

/// Rule bits of tags missing from the static table, such as custom elements.
pub(crate) const DEFAULT: Rule = Rule::new(INLINE, HEAD, TOP, UNTIL_SPECIAL, 0);

static RULES: [Rule; tag::COUNT] = build();

/// Rule bits for one tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rule(u64);

impl Rule {
    const fn new(group: u32, closes: u32, open: u64, close: u64, flags: u64) -> Self {
        Self(
            flags
                | (group.trailing_zeros() as u64) << 8
                | (closes as u64) << 16
                | open << 48
                | close << 51,
        )
    }

    #[inline]
    pub(crate) const fn has(self, flag: u64) -> bool {
        self.0 & flag != 0
    }

    #[inline]
    pub(crate) const fn group(self) -> u32 {
        1 << ((self.0 >> 8) & 31)
    }

    #[inline]
    pub(crate) const fn closes(self) -> u32 {
        (self.0 >> 16) as u32
    }

    #[inline]
    pub(crate) const fn open_boundary(self) -> u32 {
        BOUNDARIES[((self.0 >> 48) & 7) as usize]
    }

    #[inline]
    pub(crate) const fn close_boundary(self) -> u32 {
        BOUNDARIES[((self.0 >> 51) & 7) as usize]
    }
}

/// Returns the rule bits of a tag atom.
#[inline]
pub(crate) fn of(atom: Atom) -> Rule {
    RULES.get(atom.0 as usize).copied().unwrap_or(DEFAULT)
}

const fn build() -> [Rule; tag::COUNT] {
    let mut rules = [DEFAULT; tag::COUNT];
    let mut index = 0;
    while index < tag::COUNT {
        rules[index] = rule(Atom(index as u16));
        index += 1;
    }
    rules
}

const fn rule(atom: Atom) -> Rule {
    let closes_p = P | HEAD;
    match atom {
        tag::P => Rule::new(P, closes_p, IN_SCOPE, IN_SCOPE, 0),
        tag::LI => Rule::new(LI, LI | closes_p, IN_LIST, IN_LIST_ITEM_SCOPE, 0),
        tag::DD | tag::DT => Rule::new(DD, DD | closes_p, IN_LIST, IN_SCOPE, 0),
        tag::TD | tag::TH => Rule::new(CELL, CELL | HEAD, IN_TABLE, IN_TABLE, 0),
        tag::TR => Rule::new(ROW, CELL | ROW | HEAD, IN_TABLE, IN_TABLE, 0),
        tag::TBODY | tag::THEAD | tag::TFOOT => Rule::new(
            SECTION,
            CELL | ROW | SECTION | CAPTION | HEAD,
            IN_TABLE,
            IN_TABLE,
            0,
        ),
        tag::CAPTION | tag::COLGROUP => Rule::new(
            CAPTION,
            CELL | ROW | SECTION | CAPTION | HEAD,
            IN_TABLE,
            IN_TABLE,
            0,
        ),
        tag::TABLE => Rule::new(TABLE, closes_p, IN_SCOPE, IN_TABLE, 0),
        tag::OPTION => Rule::new(OPTION, OPTION | HEAD, TOP, UNTIL_SPECIAL, 0),
        tag::OPTGROUP => Rule::new(OPTGROUP, OPTION | OPTGROUP | HEAD, TOP, UNTIL_SPECIAL, 0),
        tag::SELECT => Rule::new(SELECT, OPTION | OPTGROUP | SELECT | HEAD, TOP, IN_SCOPE, 0),
        tag::RT | tag::RP => Rule::new(RUBY_TEXT, RUBY_TEXT | RUBY_BASE, TOP, UNTIL_SPECIAL, 0),
        tag::RB | tag::RTC => Rule::new(RUBY_BASE, RUBY_TEXT | RUBY_BASE, TOP, UNTIL_SPECIAL, 0),
        tag::H1 | tag::H2 | tag::H3 | tag::H4 | tag::H5 | tag::H6 => {
            Rule::new(HEADING, HEADING | closes_p, IN_SCOPE, IN_SCOPE, CLOSE_GROUP)
        }
        tag::DIV | tag::ADDRESS => Rule::new(DIV, closes_p, IN_SCOPE, IN_SCOPE, 0),
        tag::UL | tag::OL | tag::MENU | tag::DIR => {
            Rule::new(LIST, closes_p, IN_SCOPE, IN_SCOPE, 0)
        }
        tag::ARTICLE
        | tag::ASIDE
        | tag::BLOCKQUOTE
        | tag::CENTER
        | tag::DETAILS
        | tag::DIALOG
        | tag::DL
        | tag::FIELDSET
        | tag::FIGCAPTION
        | tag::FIGURE
        | tag::FOOTER
        | tag::HEADER
        | tag::HGROUP
        | tag::MAIN
        | tag::NAV
        | tag::SEARCH
        | tag::SECTION
        | tag::SUMMARY
        | tag::PRE
        | tag::LISTING => Rule::new(BLOCK, closes_p, IN_SCOPE, IN_SCOPE, 0),
        tag::FORM => Rule::new(BLOCK, closes_p, IN_SCOPE, IN_SCOPE, UNIQUE),
        tag::PLAINTEXT => Rule::new(BLOCK, closes_p, IN_SCOPE, IN_SCOPE, PLAINTEXT),
        tag::XMP => Rule::new(BLOCK, closes_p, IN_SCOPE, IN_SCOPE, RAWTEXT),
        tag::HR => Rule::new(BLOCK, closes_p, IN_SCOPE, IN_SCOPE, VOID),
        tag::A => Rule::new(ANCHOR, ANCHOR | HEAD, IN_SCOPE, IN_SCOPE, 0),
        tag::B
        | tag::BIG
        | tag::CODE
        | tag::EM
        | tag::FONT
        | tag::I
        | tag::S
        | tag::SMALL
        | tag::STRIKE
        | tag::STRONG
        | tag::TT
        | tag::U => Rule::new(FORMAT, HEAD, TOP, IN_SCOPE, 0),
        tag::NOBR => Rule::new(NOBR, NOBR | HEAD, IN_SCOPE, IN_SCOPE, 0),
        tag::BUTTON => Rule::new(BUTTON, BUTTON | closes_p, IN_SCOPE, IN_SCOPE, 0),
        tag::APPLET | tag::MARQUEE | tag::OBJECT => Rule::new(SCOPE, HEAD, TOP, IN_SCOPE, 0),
        tag::TEMPLATE => Rule::new(SCOPE, 0, TOP, IN_SCOPE, 0),
        tag::HTML => Rule::new(SCOPE, 0, TOP, IN_SCOPE, KEEP_OPEN),
        tag::HEAD => Rule::new(HEAD, 0, TOP, IN_SCOPE, 0),
        tag::BODY | tag::FRAMESET => Rule::new(BODY, HEAD, TOP, IN_SCOPE, KEEP_OPEN),
        tag::SVG | tag::MATH => Rule::new(FOREIGN_ROOT, HEAD, TOP, IN_SCOPE, FOREIGN),
        tag::TITLE => Rule::new(METADATA, 0, TOP, IN_SCOPE, RCDATA),
        tag::TEXTAREA => Rule::new(INLINE, HEAD, TOP, IN_SCOPE, RCDATA),
        tag::SCRIPT | tag::STYLE | tag::NOFRAMES => Rule::new(METADATA, 0, TOP, IN_SCOPE, RAWTEXT),
        tag::IFRAME | tag::NOEMBED => Rule::new(INLINE, HEAD, TOP, IN_SCOPE, RAWTEXT),
        tag::NOSCRIPT => Rule::new(METADATA, 0, TOP, IN_SCOPE, 0),
        tag::BASE | tag::BASEFONT | tag::BGSOUND | tag::LINK | tag::META => {
            Rule::new(METADATA, 0, TOP, IN_SCOPE, VOID)
        }
        tag::AREA
        | tag::BR
        | tag::EMBED
        | tag::IMG
        | tag::IMAGE
        | tag::INPUT
        | tag::KEYGEN
        | tag::WBR
        | tag::ISINDEX => Rule::new(INLINE, HEAD, TOP, IN_SCOPE, VOID),
        tag::COL | tag::PARAM | tag::SOURCE | tag::TRACK | tag::FRAME => {
            Rule::new(INLINE, 0, TOP, IN_SCOPE, VOID)
        }
        _ => DEFAULT,
    }
}
