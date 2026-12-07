//! Compilation of selector syntax into right-to-left programs bound to one document.
//!
//! `ul > li.active` becomes `MATCH li.active · PARENT · MATCH ul · ACCEPT`. Names resolve to
//! the document's atoms at compile time; a name the document never uses compiles to a test
//! that cannot pass.

use css::{
    AttributeOperator, Combinator, Compound, Nth, PseudoClass, Selector, SelectorList, Simple,
    Specificity,
};
use engine::{Atom, Key};
use html::Document;

/// One step of a program.
#[derive(Debug, Clone)]
pub(crate) enum Op {
    /// Tests the current element against a compound.
    Match(Box<Test>),
    /// Moves to the parent element.
    Parent,
    /// Tries every ancestor element.
    Ancestor,
    /// Moves to the previous element sibling.
    Previous,
    /// Tries every previous element sibling.
    PreviousAny,
    /// Requires the current element to be the scope element.
    Scope,
    /// Succeeds.
    Accept,
}

/// A compiled complex selector.
#[derive(Debug, Clone)]
pub(crate) struct Program {
    pub(crate) ops: Box<[Op]>,
    pub(crate) specificity: Specificity,
    /// Whether the program is compounds joined only by descendant combinators.
    pub(crate) chain: bool,
    /// Where `:has()` candidates lie relative to the subject.
    pub(crate) reach: Reach,
}

/// Candidate region for a relative selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    Children,
    Next,
    Descendants,
    FollowingSiblings,
}

/// A compiled compound selector.
#[derive(Debug, Clone, Default)]
pub(crate) struct Test {
    pub(crate) tag: Option<Atom>,
    pub(crate) never: bool,
    /// Whether classes, an id, attributes or pseudo-classes remain to check after the tag
    /// and bloom.
    pub(crate) detailed: bool,
    pub(crate) id: Option<Box<str>>,
    pub(crate) classes: Box<[Box<str>]>,
    /// Union of the class bloom bits; elements lacking any of them cannot match.
    pub(crate) bloom: u32,
    pub(crate) attributes: Box<[AttributeTest]>,
    pub(crate) pseudos: Box<[Pseudo]>,
}

#[derive(Debug, Clone)]
pub(crate) struct AttributeTest {
    pub(crate) atom: Atom,
    pub(crate) operator: Option<AttributeOperator>,
    pub(crate) value: Box<str>,
    pub(crate) case_insensitive: bool,
}

#[derive(Debug, Clone)]
pub(crate) enum Pseudo {
    Root,
    Empty,
    FirstChild,
    LastChild,
    OnlyChild,
    FirstOfType,
    LastOfType,
    OnlyOfType,
    NthChild(Nth, Option<Box<[Program]>>),
    NthLastChild(Nth, Option<Box<[Program]>>),
    NthOfType(Nth),
    NthLastOfType(Nth),
    Not(Box<[Program]>),
    Is(Box<[Program]>),
    Has(Box<[Program]>),
    Lang(Box<str>),
    Link,
    Checked,
    Disabled,
    Enabled,
    Required,
    Optional,
    ReadOnly,
    ReadWrite,
    PlaceholderShown,
    Defined,
    Scope,
    Never,
}

/// Compiles every selector of a list.
pub(crate) fn compile_list(list: &SelectorList, document: &Document) -> Box<[Program]> {
    list.selectors()
        .iter()
        .map(|selector| compile(selector, document))
        .collect()
}

/// Compiles one complex selector into right-to-left ops.
pub(crate) fn compile(selector: &Selector, document: &Document) -> Program {
    let compounds = selector.compounds();
    let combinators = selector.combinators();
    let mut ops = Vec::with_capacity(compounds.len() * 2 + 2);
    for (index, compound) in compounds.iter().enumerate().rev() {
        let mut test = compile_compound(compound, document);
        test.never |= selector.pseudo_element().is_some();
        ops.push(Op::Match(Box::new(test)));
        let combinator = match index {
            0 => selector.leading(),
            _ => Some(combinators[index - 1]),
        };
        if let Some(combinator) = combinator {
            ops.push(step(combinator));
        }
    }
    if selector.leading().is_some() {
        ops.push(Op::Scope);
    }
    ops.push(Op::Accept);
    let reach = match (selector.leading(), compounds.len()) {
        (Some(Combinator::Child), 1) => Reach::Children,
        (Some(Combinator::NextSibling), 1) => Reach::Next,
        (Some(Combinator::NextSibling | Combinator::SubsequentSibling), _) => {
            Reach::FollowingSiblings
        }
        _ => Reach::Descendants,
    };
    let chain = ops.len() >= 4
        && ops.len() % 2 == 0
        && ops[1..ops.len() - 1]
            .iter()
            .step_by(2)
            .all(|op| matches!(op, Op::Ancestor));
    Program {
        ops: ops.into_boxed_slice(),
        specificity: selector.specificity(),
        chain,
        reach,
    }
}

/// Compiles the relative selectors of `:has()`, defaulting to the descendant combinator.
fn compile_relative(list: &SelectorList, document: &Document) -> Box<[Program]> {
    list.selectors()
        .iter()
        .map(|selector| {
            let mut program = compile(selector, document);
            if selector.leading().is_none() {
                let mut ops = program.ops.into_vec();
                ops.insert(ops.len() - 1, Op::Ancestor);
                ops.insert(ops.len() - 1, Op::Scope);
                program.ops = ops.into_boxed_slice();
            }
            program
        })
        .collect()
}

fn step(combinator: Combinator) -> Op {
    match combinator {
        Combinator::Descendant => Op::Ancestor,
        Combinator::Child => Op::Parent,
        Combinator::NextSibling => Op::Previous,
        Combinator::SubsequentSibling => Op::PreviousAny,
    }
}

fn compile_compound(compound: &Compound, document: &Document) -> Test {
    let mut test = Test::default();
    let mut classes = Vec::new();
    let mut attributes = Vec::new();
    let mut pseudos = Vec::new();
    for simple in compound.simples() {
        match simple {
            Simple::Universal => {}
            Simple::Type(name) => match document.tag_atom(name) {
                Some(atom) if test.tag.is_none_or(|tag| tag == atom) => test.tag = Some(atom),
                _ => test.never = true,
            },
            Simple::Id(id) => {
                if test.id.as_ref().is_some_and(|existing| existing != id) {
                    test.never = true;
                }
                test.bloom |= Key::from_bytes(id.as_bytes(), false).id_bloom();
                test.id = Some(id.clone());
            }
            Simple::Class(class) => {
                test.bloom |= Key::from_bytes(class.as_bytes(), false).class_bloom();
                classes.push(class.clone());
            }
            Simple::Attribute(attribute) => match document.attribute_atom(&attribute.name) {
                Some(atom) => attributes.push(AttributeTest {
                    atom,
                    operator: attribute.operator,
                    value: attribute.value.clone(),
                    case_insensitive: attribute.case_insensitive,
                }),
                None => test.never = true,
            },
            Simple::Pseudo(pseudo) => pseudos.push(compile_pseudo(pseudo, document)),
            Simple::Nesting => pseudos.push(Pseudo::Scope),
            _ => test.never = true,
        }
    }
    test.classes = classes.into_boxed_slice();
    test.detailed = !test.classes.is_empty()
        || test.id.is_some()
        || !attributes.is_empty()
        || !pseudos.is_empty();
    test.attributes = attributes.into_boxed_slice();
    test.pseudos = pseudos.into_boxed_slice();
    test
}

fn compile_pseudo(pseudo: &PseudoClass, document: &Document) -> Pseudo {
    let list = |list: &SelectorList| compile_list(list, document);
    match pseudo {
        PseudoClass::Root => Pseudo::Root,
        PseudoClass::Empty => Pseudo::Empty,
        PseudoClass::FirstChild => Pseudo::FirstChild,
        PseudoClass::LastChild => Pseudo::LastChild,
        PseudoClass::OnlyChild => Pseudo::OnlyChild,
        PseudoClass::FirstOfType => Pseudo::FirstOfType,
        PseudoClass::LastOfType => Pseudo::LastOfType,
        PseudoClass::OnlyOfType => Pseudo::OnlyOfType,
        PseudoClass::NthChild(nth, of) => Pseudo::NthChild(*nth, of.as_ref().map(list)),
        PseudoClass::NthLastChild(nth, of) => Pseudo::NthLastChild(*nth, of.as_ref().map(list)),
        PseudoClass::NthOfType(nth) => Pseudo::NthOfType(*nth),
        PseudoClass::NthLastOfType(nth) => Pseudo::NthLastOfType(*nth),
        PseudoClass::Not(inner) => Pseudo::Not(list(inner)),
        PseudoClass::Is(inner) | PseudoClass::Where(inner) => Pseudo::Is(list(inner)),
        PseudoClass::Has(inner) => Pseudo::Has(compile_relative(inner, document)),
        PseudoClass::Lang(language) => Pseudo::Lang(language.clone()),
        PseudoClass::Link | PseudoClass::AnyLink => Pseudo::Link,
        PseudoClass::Checked => Pseudo::Checked,
        PseudoClass::Disabled => Pseudo::Disabled,
        PseudoClass::Enabled => Pseudo::Enabled,
        PseudoClass::Required => Pseudo::Required,
        PseudoClass::Optional => Pseudo::Optional,
        PseudoClass::ReadOnly => Pseudo::ReadOnly,
        PseudoClass::ReadWrite => Pseudo::ReadWrite,
        PseudoClass::PlaceholderShown => Pseudo::PlaceholderShown,
        PseudoClass::Defined => Pseudo::Defined,
        PseudoClass::Scope => Pseudo::Scope,
        _ => Pseudo::Never,
    }
}
