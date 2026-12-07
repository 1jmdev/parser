//! Parsed value components.

use std::ops::Index;

use engine::{Atom, Span};

use super::{color::Rgba, unit::Unit};

/// One component of a declaration value.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Component {
    Number(f32),
    Percentage(f32),
    Dimension(f32, Unit),
    Color(Rgba),
    /// A keyword from [`KEYWORDS`](crate::KEYWORDS).
    Keyword(Atom),
    /// An identifier missing from the keyword table; the span covers its source text.
    Ident(Span),
    /// String contents without quotes; escapes are decoded by [`Sheet::text`](crate::Sheet::text).
    String(Span),
    /// The address inside `url()`.
    Url(Span),
    /// A `#` token that is not a color.
    Hash(Span),
    Function(Function),
    Delimiter(char),
}

/// A function call such as `calc(1px + 2em)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    /// Atom from [`FUNCTIONS`](crate::FUNCTIONS), or [`Atom::NONE`] for unknown names.
    pub name: Atom,
    /// Source text of the name.
    pub span: Span,
    pub arguments: Box<[Component]>,
}

/// A parsed declaration value.
///
/// ```ignore
/// let value = sheet.value(declaration);
/// assert_eq!(value[0], Component::Dimension(0.0, Unit::Px));
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Value {
    components: Box<[Component]>,
}

impl Value {
    pub(crate) fn new(components: Vec<Component>) -> Self {
        Self {
            components: components.into_boxed_slice(),
        }
    }

    pub fn components(&self) -> &[Component] {
        &self.components
    }

    pub fn len(&self) -> usize {
        self.components.len()
    }

    pub fn is_empty(&self) -> bool {
        self.components.is_empty()
    }

    /// Returns the only component of a single-component value.
    pub fn single(&self) -> Option<&Component> {
        match &*self.components {
            [component] => Some(component),
            _ => None,
        }
    }

    /// Returns the color of a single-color value.
    pub fn color(&self) -> Option<Rgba> {
        match self.single() {
            Some(Component::Color(color)) => Some(*color),
            _ => None,
        }
    }
}

impl Index<usize> for Value {
    type Output = Component;

    fn index(&self, index: usize) -> &Component {
        &self.components[index]
    }
}
