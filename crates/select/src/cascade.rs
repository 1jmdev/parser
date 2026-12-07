//! Applying a stylesheet to a document: every matching declaration per element, ordered by
//! importance, specificity and source order.

use css::{Declaration, RuleKind, Sheet};
use engine::Atom;
use html::Document;

use crate::execute::Matcher;

/// The declarations of a sheet that apply to each element of a document.
///
/// Conditional at-rules such as `@media` are not evaluated: their rules apply as written.
///
/// ```ignore
/// let cascade = Cascade::new(&document, &sheet);
/// let color = cascade.value(node, property::COLOR).map(|declaration| declaration.value());
/// ```
pub struct Cascade<'s> {
    sheet: &'s Sheet,
    offsets: Vec<u32>,
    declarations: Vec<u32>,
}

impl<'s> Cascade<'s> {
    /// Matches every style rule of `sheet` against `document`.
    pub fn new(document: &Document, sheet: &'s Sheet) -> Self {
        let mut matched = Vec::new();
        for rule in sheet.rules() {
            let owner = match rule.kind() {
                RuleKind::Style => rule,
                RuleKind::NestedDeclarations => match rule.parent() {
                    Some(parent) => parent,
                    None => continue,
                },
                _ => continue,
            };
            let range = rule.declaration_range();
            let Some(list) = owner.selectors().filter(|_| !range.is_empty()) else {
                continue;
            };
            let matcher = Matcher::new(document, list);
            for node in matcher.select_all() {
                let specificity = matcher.specificity(node).unwrap_or_default();
                for index in range.clone() {
                    let important = sheet.declaration(index).important();
                    matched.push((node, important, specificity, index));
                }
            }
        }
        matched.sort_unstable();
        let mut offsets = vec![0u32; document.len() as usize + 1];
        for &(node, ..) in &matched {
            offsets[node as usize + 1] += 1;
        }
        for index in 1..offsets.len() {
            offsets[index] += offsets[index - 1];
        }
        Self {
            sheet,
            offsets,
            declarations: matched.into_iter().map(|(.., index)| index).collect(),
        }
    }

    /// Iterates the declarations applying to `node`, lowest precedence first.
    pub fn declarations(&self, node: u32) -> impl DoubleEndedIterator<Item = Declaration<'s>> {
        let range = self.offsets[node as usize] as usize..self.offsets[node as usize + 1] as usize;
        let sheet = self.sheet;
        self.declarations[range]
            .iter()
            .map(move |&index| sheet.declaration(index))
    }

    /// Returns the winning declaration of `property` for `node`.
    pub fn value(&self, node: u32, property: Atom) -> Option<Declaration<'s>> {
        self.declarations(node)
            .rev()
            .find(|declaration| declaration.property() == property)
    }
}
