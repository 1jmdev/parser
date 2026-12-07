//! Element categories of the HTML standard, one byte of flags per HTML tag atom.

use engine::Atom;

use crate::tags::tag;

/// Elements the standard calls special.
pub(crate) const SPECIAL: u16 = 1 << 0;
/// Elements that bound the default scope.
pub(crate) const SCOPE: u16 = 1 << 1;
/// Elements tracked in the list of active formatting elements.
pub(crate) const FORMATTING: u16 = 1 << 2;
/// Elements closed by "generate implied end tags".
pub(crate) const IMPLIED_END: u16 = 1 << 3;
/// Elements closed by "generate all implied end tags thoroughly".
pub(crate) const THOROUGH_END: u16 = 1 << 4;
/// Elements that never have children.
pub(crate) const VOID: u16 = 1 << 5;
/// `h1` through `h6`.
pub(crate) const HEADING: u16 = 1 << 6;
/// Elements whose start tag in the body closes an open `p` element.
pub(crate) const CLOSES_P: u16 = 1 << 7;
/// Elements the body inserts after reconstructing formatting elements, with no other step.
pub(crate) const ORDINARY: u16 = 1 << 8;
static FLAGS: [u16; tag::COUNT] = build();

/// Returns the category flags of an HTML element.
#[inline]
pub(crate) fn of(atom: Atom) -> u16 {
    FLAGS.get(atom.0 as usize).copied().unwrap_or(ORDINARY)
}

const fn build() -> [u16; tag::COUNT] {
    let mut flags = [0; tag::COUNT];
    let mut index = 0;
    while index < tag::COUNT {
        flags[index] = flags_of(Atom(index as u16));
        index += 1;
    }
    flags
}

const fn flags_of(atom: Atom) -> u16 {
    let mut flags = 0;
    if matches!(
        atom,
        tag::ADDRESS
            | tag::APPLET
            | tag::AREA
            | tag::ARTICLE
            | tag::ASIDE
            | tag::BASE
            | tag::BASEFONT
            | tag::BGSOUND
            | tag::BLOCKQUOTE
            | tag::BODY
            | tag::BR
            | tag::BUTTON
            | tag::CAPTION
            | tag::CENTER
            | tag::COL
            | tag::COLGROUP
            | tag::DD
            | tag::DETAILS
            | tag::DIR
            | tag::DIV
            | tag::DL
            | tag::DT
            | tag::EMBED
            | tag::FIELDSET
            | tag::FIGCAPTION
            | tag::FIGURE
            | tag::FOOTER
            | tag::FORM
            | tag::FRAME
            | tag::FRAMESET
            | tag::H1
            | tag::H2
            | tag::H3
            | tag::H4
            | tag::H5
            | tag::H6
            | tag::HEAD
            | tag::HEADER
            | tag::HGROUP
            | tag::HR
            | tag::HTML
            | tag::IFRAME
            | tag::IMG
            | tag::INPUT
            | tag::KEYGEN
            | tag::LI
            | tag::LINK
            | tag::LISTING
            | tag::MAIN
            | tag::MARQUEE
            | tag::MENU
            | tag::META
            | tag::NAV
            | tag::NOEMBED
            | tag::NOFRAMES
            | tag::NOSCRIPT
            | tag::OBJECT
            | tag::OL
            | tag::P
            | tag::PARAM
            | tag::PLAINTEXT
            | tag::PRE
            | tag::SCRIPT
            | tag::SEARCH
            | tag::SECTION
            | tag::SELECT
            | tag::SOURCE
            | tag::STYLE
            | tag::SUMMARY
            | tag::TABLE
            | tag::TBODY
            | tag::TD
            | tag::TEMPLATE
            | tag::TEXTAREA
            | tag::TFOOT
            | tag::TH
            | tag::THEAD
            | tag::TITLE
            | tag::TR
            | tag::TRACK
            | tag::UL
            | tag::WBR
            | tag::XMP
    ) {
        flags |= SPECIAL;
    }
    if matches!(
        atom,
        tag::APPLET
            | tag::CAPTION
            | tag::HTML
            | tag::TABLE
            | tag::TD
            | tag::TH
            | tag::MARQUEE
            | tag::OBJECT
            | tag::SELECT
            | tag::TEMPLATE
    ) {
        flags |= SCOPE;
    }
    if matches!(
        atom,
        tag::A
            | tag::B
            | tag::BIG
            | tag::CODE
            | tag::EM
            | tag::FONT
            | tag::I
            | tag::NOBR
            | tag::S
            | tag::SMALL
            | tag::STRIKE
            | tag::STRONG
            | tag::TT
            | tag::U
    ) {
        flags |= FORMATTING;
    }
    if matches!(
        atom,
        tag::DD
            | tag::DT
            | tag::LI
            | tag::OPTGROUP
            | tag::OPTION
            | tag::P
            | tag::RB
            | tag::RP
            | tag::RT
            | tag::RTC
    ) {
        flags |= IMPLIED_END | THOROUGH_END;
    }
    if matches!(
        atom,
        tag::CAPTION
            | tag::COLGROUP
            | tag::TBODY
            | tag::TD
            | tag::TFOOT
            | tag::TH
            | tag::THEAD
            | tag::TR
    ) {
        flags |= THOROUGH_END;
    }
    if matches!(
        atom,
        tag::AREA
            | tag::BASE
            | tag::BASEFONT
            | tag::BGSOUND
            | tag::BR
            | tag::COL
            | tag::EMBED
            | tag::FRAME
            | tag::HR
            | tag::IMG
            | tag::INPUT
            | tag::KEYGEN
            | tag::LINK
            | tag::META
            | tag::PARAM
            | tag::SOURCE
            | tag::TRACK
            | tag::WBR
    ) {
        flags |= VOID;
    }
    if matches!(
        atom,
        tag::H1 | tag::H2 | tag::H3 | tag::H4 | tag::H5 | tag::H6
    ) {
        flags |= HEADING;
    }
    if matches!(
        atom,
        tag::ADDRESS
            | tag::ARTICLE
            | tag::ASIDE
            | tag::BLOCKQUOTE
            | tag::CENTER
            | tag::DETAILS
            | tag::DIALOG
            | tag::DIR
            | tag::DIV
            | tag::DL
            | tag::FIELDSET
            | tag::FIGCAPTION
            | tag::FIGURE
            | tag::FOOTER
            | tag::HEADER
            | tag::HGROUP
            | tag::MAIN
            | tag::MENU
            | tag::NAV
            | tag::OL
            | tag::P
            | tag::SEARCH
            | tag::SECTION
            | tag::SUMMARY
            | tag::UL
    ) {
        flags |= CLOSES_P;
    }
    if flags & (SPECIAL | FORMATTING | CLOSES_P | HEADING) == 0
        && !matches!(
            atom,
            tag::OPTGROUP
                | tag::OPTION
                | tag::RB
                | tag::RTC
                | tag::RP
                | tag::RT
                | tag::MATH
                | tag::SVG
                | tag::IMAGE
                | tag::KEYGEN
                | tag::NOSCRIPT
                | tag::SELECTEDCONTENT
        )
    {
        flags |= ORDINARY;
    }
    flags
}
