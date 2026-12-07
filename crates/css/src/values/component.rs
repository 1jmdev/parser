//! Parsed value components.

use std::ops::Index;

use engine::{Atom, Span};

use super::{color::Rgba, unit::Unit};

/// One component of a declaration value.
#[derive(Clone, Copy, Debug, PartialEq)]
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

/// A function call such as `calc(1px + 2em)`; [`Value::arguments`] returns its arguments.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Function {
    /// Atom from [`FUNCTIONS`](crate::FUNCTIONS), or [`Atom::NONE`] for unknown names.
    pub name: Atom,
    /// Source text of the name.
    pub span: Span,
    /// Range of the arguments among the value's nested components.
    pub(crate) start: u32,
    pub(crate) len: u32,
}

/// A parsed declaration value.
///
/// ```ignore
/// let value = sheet.value(declaration);
/// assert_eq!(value[0], Component::Dimension(0.0, Unit::Px));
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Value(Storage);

#[derive(Clone, Debug, PartialEq)]
enum Storage {
    /// A single component without arguments, stored without allocating.
    One(Component),
    /// The top-level components followed by the arguments of every function.
    Many {
        components: Box<[Component]>,
        count: u32,
    },
}

impl Default for Value {
    fn default() -> Self {
        Self::new(&[], &[])
    }
}

impl Value {
    pub(crate) fn new(top: &[Component], nested: &[Component]) -> Self {
        Self(match (top, nested) {
            ([component], []) => Storage::One(*component),
            _ => Storage::Many {
                components: [top, nested].concat().into_boxed_slice(),
                count: top.len() as u32,
            },
        })
    }

    pub fn components(&self) -> &[Component] {
        match &self.0 {
            Storage::One(component) => std::slice::from_ref(component),
            Storage::Many { components, count } => &components[..*count as usize],
        }
    }

    /// Returns the arguments of a function component of this value.
    pub fn arguments(&self, function: &Function) -> &[Component] {
        match &self.0 {
            Storage::One(_) => &[],
            Storage::Many { components, count } => {
                &components[(count + function.start) as usize..][..function.len as usize]
            }
        }
    }

    pub fn len(&self) -> usize {
        self.components().len()
    }

    pub fn is_empty(&self) -> bool {
        self.components().is_empty()
    }

    /// Returns the only component of a single-component value.
    pub fn single(&self) -> Option<&Component> {
        match self.components() {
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
        &self.components()[index]
    }
}
