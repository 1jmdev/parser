//! How each property's value is interpreted.

use engine::Atom;

use crate::names::property;

/// Interpretation applied to a property's components.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Grammar {
    /// Identifiers naming colors become colors.
    Color,
    /// Unitless zero becomes `0px`; identifiers naming colors become colors.
    Length,
    /// Identifiers naming colors become colors.
    Generic,
    /// Identifiers stay identifiers, as in font families and custom properties.
    Raw,
}

/// Returns the grammar of a property atom.
pub(crate) fn of(atom: Atom) -> Grammar {
    match atom {
        property::COLOR
        | property::BACKGROUND_COLOR
        | property::BORDER_COLOR
        | property::BORDER_TOP_COLOR
        | property::BORDER_RIGHT_COLOR
        | property::BORDER_BOTTOM_COLOR
        | property::BORDER_LEFT_COLOR
        | property::OUTLINE_COLOR
        | property::TEXT_DECORATION_COLOR
        | property::COLUMN_RULE_COLOR
        | property::CARET_COLOR
        | property::ACCENT_COLOR
        | property::FILL
        | property::STROKE => Grammar::Color,
        property::MARGIN
        | property::MARGIN_TOP
        | property::MARGIN_RIGHT
        | property::MARGIN_BOTTOM
        | property::MARGIN_LEFT
        | property::MARGIN_BLOCK
        | property::MARGIN_BLOCK_START
        | property::MARGIN_BLOCK_END
        | property::MARGIN_INLINE
        | property::MARGIN_INLINE_START
        | property::MARGIN_INLINE_END
        | property::PADDING
        | property::PADDING_TOP
        | property::PADDING_RIGHT
        | property::PADDING_BOTTOM
        | property::PADDING_LEFT
        | property::PADDING_BLOCK
        | property::PADDING_BLOCK_START
        | property::PADDING_BLOCK_END
        | property::PADDING_INLINE
        | property::PADDING_INLINE_START
        | property::PADDING_INLINE_END
        | property::TOP
        | property::RIGHT
        | property::BOTTOM
        | property::LEFT
        | property::INSET
        | property::INSET_BLOCK
        | property::INSET_INLINE
        | property::WIDTH
        | property::HEIGHT
        | property::MIN_WIDTH
        | property::MIN_HEIGHT
        | property::MAX_WIDTH
        | property::MAX_HEIGHT
        | property::BLOCK_SIZE
        | property::INLINE_SIZE
        | property::MIN_BLOCK_SIZE
        | property::MIN_INLINE_SIZE
        | property::MAX_BLOCK_SIZE
        | property::MAX_INLINE_SIZE
        | property::GAP
        | property::ROW_GAP
        | property::COLUMN_GAP
        | property::BORDER_WIDTH
        | property::BORDER_TOP_WIDTH
        | property::BORDER_RIGHT_WIDTH
        | property::BORDER_BOTTOM_WIDTH
        | property::BORDER_LEFT_WIDTH
        | property::BORDER_RADIUS
        | property::BORDER_TOP_LEFT_RADIUS
        | property::BORDER_TOP_RIGHT_RADIUS
        | property::BORDER_BOTTOM_LEFT_RADIUS
        | property::BORDER_BOTTOM_RIGHT_RADIUS
        | property::BORDER_SPACING
        | property::OUTLINE_WIDTH
        | property::OUTLINE_OFFSET
        | property::FONT_SIZE
        | property::LETTER_SPACING
        | property::WORD_SPACING
        | property::TEXT_INDENT
        | property::FLEX_BASIS
        | property::SCROLL_MARGIN
        | property::SCROLL_PADDING
        | property::PERSPECTIVE
        | property::COLUMN_WIDTH
        | property::TEXT_UNDERLINE_OFFSET
        | property::TEXT_DECORATION_THICKNESS => Grammar::Length,
        property::FONT_FAMILY
        | property::FONT
        | property::ANIMATION_NAME
        | property::TRANSITION_PROPERTY
        | property::WILL_CHANGE
        | property::GRID_AREA
        | property::GRID_TEMPLATE_AREAS
        | property::GRID_ROW
        | property::GRID_COLUMN
        | property::GRID_ROW_START
        | property::GRID_ROW_END
        | property::GRID_COLUMN_START
        | property::GRID_COLUMN_END
        | property::COUNTER_RESET
        | property::COUNTER_INCREMENT
        | property::CONTAINER_NAME
        | property::CONTAINER
        | property::LIST_STYLE_TYPE
        | property::CONTENT
        | property::QUOTES
        | property::SRC => Grammar::Raw,
        atom if atom.is_static() => Grammar::Generic,
        _ => Grammar::Raw,
    }
}
