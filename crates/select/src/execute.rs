//! Running programs over the document tape.
//!
//! Candidates for the rightmost compound come from SIMD scans: the atom column sixteen nodes
//! per compare when a tag is named, otherwise the class bloom column eight nodes per compare.

use std::{cell::OnceCell, ops::Range};

use css::{AttributeOperator, SelectorList, Specificity};
use engine::Kernel;
use html::{Document, NodeKind, attr, tag};

use crate::{
    error::Result,
    program::{self, AttributeTest, Op, Program, Pseudo, Reach, Test},
    structure::Structure,
};

/// A selector list compiled against one document.
///
/// ```ignore
/// let matcher = Matcher::parse(&document, "ul > li.active")?;
/// for node in matcher.select_all() {
///     println!("{}", document.text_content(node));
/// }
/// ```
pub struct Matcher<'d> {
    document: &'d Document,
    programs: Box<[Program]>,
    kernel: Kernel,
    scope: Option<u32>,
    structure: OnceCell<Structure>,
}

impl<'d> Matcher<'d> {
    /// Compiles a parsed selector list for `document`.
    pub fn new(document: &'d Document, list: &SelectorList) -> Self {
        Self {
            document,
            programs: program::compile_list(list, document),
            kernel: Kernel::detect(),
            scope: None,
            structure: OnceCell::new(),
        }
    }

    /// Parses and compiles a selector list for `document`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Css`](crate::Error::Css) when the selector is invalid.
    pub fn parse(document: &'d Document, selector: &str) -> Result<Self> {
        Ok(Self::new(document, &SelectorList::parse(selector)?))
    }

    /// Sets the element `:scope` and `&` refer to; by default they match root elements.
    #[must_use]
    pub fn with_scope(mut self, scope: u32) -> Self {
        self.scope = Some(scope);
        self
    }

    /// Reports whether the node is an element matched by any selector of the list.
    pub fn matches(&self, node: u32) -> bool {
        self.document.is_element(node)
            && self
                .programs
                .iter()
                .any(|program| self.run(&program.ops, node, None))
    }

    /// Returns the highest specificity among the selectors matching the node.
    pub fn specificity(&self, node: u32) -> Option<Specificity> {
        if !self.document.is_element(node) {
            return None;
        }
        self.programs
            .iter()
            .filter(|program| self.run(&program.ops, node, None))
            .map(|program| program.specificity)
            .max()
    }

    /// Returns every matching element in document order.
    pub fn select_all(&self) -> Vec<u32> {
        self.collect(0..self.document.len(), usize::MAX)
    }

    /// Returns the first matching element in document order.
    pub fn select_first(&self) -> Option<u32> {
        self.collect(0..self.document.len(), 1).first().copied()
    }

    /// Returns the matching descendants of `root` in document order.
    pub fn select_within(&self, root: u32) -> Vec<u32> {
        self.collect(root + 1..self.document.end(root), usize::MAX)
    }

    fn collect(&self, range: Range<u32>, limit: usize) -> Vec<u32> {
        let mut found = Vec::new();
        if let [program] = &*self.programs {
            self.scan(program, range, |node| {
                found.push(node);
                found.len() < limit
            });
            return found;
        }
        let mut marked = vec![0u64; (range.len()).div_ceil(64)];
        for program in &self.programs {
            self.scan(program, range.clone(), |node| {
                let offset = (node - range.start) as usize;
                marked[offset / 64] |= 1 << (offset % 64);
                true
            });
        }
        for (word_index, &word) in marked.iter().enumerate() {
            let mut bits = word;
            while bits != 0 && found.len() < limit {
                found.push(range.start + (word_index * 64) as u32 + bits.trailing_zeros());
                bits &= bits - 1;
            }
        }
        found
    }

    /// Visits candidates for the rightmost compound that the whole program accepts, until
    /// `visit` returns false.
    fn scan(&self, program: &Program, range: Range<u32>, mut visit: impl FnMut(u32) -> bool) {
        match &*program.ops {
            [Op::Match(test), Op::Accept] => {
                self.candidates(test, range, visit);
            }
            ops if range.start == 0 && program.chain => self.chain(ops, range, &mut visit),
            [Op::Match(test), rest @ ..] => {
                self.candidates(test, range, |node| {
                    !self.run(rest, node, None) || visit(node)
                });
            }
            _ => {}
        }
    }

    /// Runs a descendant-only chain top-down: each compound narrows the region to the
    /// subtrees of its outermost matches, scanned with the same column kernels.
    fn chain(&self, ops: &[Op], range: Range<u32>, visit: &mut impl FnMut(u32) -> bool) {
        let mut regions = vec![range];
        let mut next = Vec::new();
        for op in ops[2..].iter().rev().skip(1).step_by(2) {
            let Op::Match(test) = op else {
                return;
            };
            for region in &regions {
                let mut at = region.start;
                while at < region.end {
                    let mut found = None;
                    self.candidates(test, at..region.end, |node| {
                        found = Some(node);
                        false
                    });
                    let Some(node) = found else {
                        break;
                    };
                    at = self.document.end(node);
                    next.push(node + 1..at);
                }
            }
            std::mem::swap(&mut regions, &mut next);
            next.clear();
        }
        let Op::Match(test) = &ops[0] else {
            return;
        };
        for region in regions {
            if !self.candidates(test, region, &mut *visit) {
                return;
            }
        }
    }

    /// Visits elements in `range` that pass `test`, until `visit` returns false; returns
    /// false when stopped early.
    fn candidates(
        &self,
        test: &Test,
        range: Range<u32>,
        mut visit: impl FnMut(u32) -> bool,
    ) -> bool {
        if test.never {
            return true;
        }
        let start = range.start as usize;
        let range = start..range.end as usize;
        let document = self.document;
        // Callers of `visit` have checked the tag and the bloom already.
        let mut visit = |offset: usize| {
            let node = (start + offset) as u32;
            (test.detailed && !self.verify(test, node)) || visit(node)
        };
        if range.len() < 32 {
            let atoms = &document.atoms()[range.clone()];
            let blooms = &document.blooms()[range.clone()];
            let kinds = &document.kinds()[range];
            let bloom = |offset: usize| blooms[offset] & test.bloom == test.bloom;
            return match test.tag {
                Some(tag) => (0..atoms.len())
                    .all(|offset| !(atoms[offset] == tag.0 && bloom(offset)) || visit(offset)),
                None => (0..kinds.len()).all(|offset| {
                    !(kinds[offset] == NodeKind::Element as u8 && bloom(offset)) || visit(offset)
                }),
            };
        }
        let atoms = &document.atoms()[range.clone()];
        match test.tag {
            Some(tag) if test.bloom != 0 => {
                let blooms = &document.blooms()[range];
                self.kernel
                    .scan_tagged(atoms, tag.0, blooms, test.bloom, visit)
            }
            Some(tag) => self.kernel.scan_u16(atoms, tag.0, visit),
            None if test.bloom != 0 => {
                self.kernel
                    .scan_superset_u32(&document.blooms()[range], test.bloom, visit)
            }
            None => document.kinds()[range]
                .iter()
                .enumerate()
                .all(|(offset, &kind)| kind != NodeKind::Element as u8 || visit(offset)),
        }
    }

    fn run(&self, ops: &[Op], node: u32, scope: Option<u32>) -> bool {
        let Some((op, rest)) = ops.split_first() else {
            return true;
        };
        match op {
            Op::Match(test) => self.test(test, node) && self.run(rest, node, scope),
            Op::Parent => self
                .document
                .parent(node)
                .is_some_and(|parent| self.run(rest, parent, scope)),
            Op::Ancestor => {
                // A nearer matching ancestor accepts whatever a farther one would when only
                // descendant steps follow, so the first hit decides without backtracking.
                if let [Op::Match(test), Op::Ancestor | Op::Accept, ..] = rest {
                    let mut current = node;
                    while let Some(parent) = self.document.parent(current) {
                        if self.test(test, parent) {
                            return self.run(&rest[1..], parent, scope);
                        }
                        current = parent;
                    }
                    return false;
                }
                let mut current = node;
                while let Some(parent) = self.document.parent(current) {
                    if self.run(rest, parent, scope) {
                        return true;
                    }
                    current = parent;
                }
                false
            }
            Op::Previous => self
                .structure()
                .previous(node)
                .is_some_and(|previous| self.run(rest, previous, scope)),
            Op::PreviousAny => {
                let structure = self.structure();
                let mut current = node;
                while let Some(previous) = structure.previous(current) {
                    if self.run(rest, previous, scope) {
                        return true;
                    }
                    current = previous;
                }
                false
            }
            Op::Scope => scope == Some(node) && self.run(rest, node, scope),
            Op::Accept => true,
        }
    }

    fn test(&self, test: &Test, node: u32) -> bool {
        let document = self.document;
        if test.never
            || test.tag.is_some_and(|tag| document.atom(node) != tag)
            || document.class_bloom(node) & test.bloom != test.bloom
        {
            return false;
        }
        !test.detailed || self.verify(test, node)
    }

    /// Checks everything of `test` beyond the tag and the bloom.
    fn verify(&self, test: &Test, node: u32) -> bool {
        let document = self.document;
        if !test.classes.is_empty() {
            let Some(classes) = document.attribute(node, attr::CLASS) else {
                return false;
            };
            let present = |class: &str| classes.split_ascii_whitespace().any(|name| name == class);
            if !test.classes.iter().all(|class| present(class)) {
                return false;
            }
        }
        if let Some(id) = &test.id
            && document.attribute(node, attr::ID).as_deref() != Some(id)
        {
            return false;
        }
        test.attributes
            .iter()
            .all(|attribute| self.attribute(attribute, node))
            && test.pseudos.iter().all(|pseudo| self.pseudo(pseudo, node))
    }

    fn attribute(&self, test: &AttributeTest, node: u32) -> bool {
        let Some(span) = self.document.attribute_value(node, test.atom) else {
            return false;
        };
        let Some(operator) = test.operator else {
            return true;
        };
        let expected = &*test.value;
        let raw = self.document.source().text(span);
        // Escapes past the compared prefix cannot change the result.
        let value = match span.is_dirty()
            && !(operator == AttributeOperator::Prefix
                && !raw.as_bytes()[..expected.len().min(raw.len())].contains(&b'&'))
        {
            true => html::decode(raw, html::Context::Attribute),
            false => raw.into(),
        };
        let same = |left: &str, right: &str| match test.case_insensitive {
            true => left.eq_ignore_ascii_case(right),
            false => left == right,
        };
        let len = expected.len();
        match operator {
            AttributeOperator::Equals => same(&value, expected),
            AttributeOperator::Includes => {
                !expected.is_empty()
                    && !expected.contains(|c: char| c.is_ascii_whitespace())
                    && value
                        .split_ascii_whitespace()
                        .any(|word| same(word, expected))
            }
            AttributeOperator::DashMatch => {
                same(&value, expected)
                    || (value.as_bytes().get(len) == Some(&b'-')
                        && value.get(..len).is_some_and(|head| same(head, expected)))
            }
            AttributeOperator::Prefix => {
                len > 0 && value.get(..len).is_some_and(|head| same(head, expected))
            }
            AttributeOperator::Suffix => {
                len > 0
                    && value.len() >= len
                    && value
                        .get(value.len() - len..)
                        .is_some_and(|tail| same(tail, expected))
            }
            AttributeOperator::Substring => {
                len > 0
                    && value
                        .as_bytes()
                        .windows(len)
                        .any(|window| match test.case_insensitive {
                            true => window.eq_ignore_ascii_case(expected.as_bytes()),
                            false => window == expected.as_bytes(),
                        })
            }
        }
    }

    fn pseudo(&self, pseudo: &Pseudo, node: u32) -> bool {
        let document = self.document;
        let has = |name| document.attribute(node, name).is_some();
        let atom = document.atom(node);
        match pseudo {
            Pseudo::Root => document.parent(node).is_none(),
            Pseudo::Empty => document
                .children(node)
                .all(|child| document.kind(child) == NodeKind::Comment),
            Pseudo::FirstChild => self.structure().previous(node).is_none(),
            Pseudo::LastChild => {
                let structure = self.structure();
                structure.position(node) == structure.siblings(document, node)
            }
            Pseudo::OnlyChild => self.structure().siblings(document, node) == 1,
            Pseudo::FirstOfType => self.before(node, |other| document.atom(other) == atom) == 0,
            Pseudo::LastOfType => self.after(node, |other| document.atom(other) == atom) == 0,
            Pseudo::OnlyOfType => {
                self.before(node, |other| document.atom(other) == atom) == 0
                    && self.after(node, |other| document.atom(other) == atom) == 0
            }
            Pseudo::NthChild(nth, None) => nth.matches(self.structure().position(node) as i32),
            Pseudo::NthLastChild(nth, None) => {
                let structure = self.structure();
                let position = structure.siblings(document, node) - structure.position(node) + 1;
                nth.matches(position as i32)
            }
            Pseudo::NthChild(nth, Some(of)) => {
                self.any(of, node)
                    && nth.matches(1 + self.before(node, |other| self.any(of, other)) as i32)
            }
            Pseudo::NthLastChild(nth, Some(of)) => {
                self.any(of, node)
                    && nth.matches(1 + self.after(node, |other| self.any(of, other)) as i32)
            }
            Pseudo::NthOfType(nth) => {
                nth.matches(1 + self.before(node, |other| document.atom(other) == atom) as i32)
            }
            Pseudo::NthLastOfType(nth) => {
                nth.matches(1 + self.after(node, |other| document.atom(other) == atom) as i32)
            }
            Pseudo::Not(list) => !self.any(list, node),
            Pseudo::Is(list) => self.any(list, node),
            Pseudo::Has(list) => list.iter().any(|program| self.has(program, node)),
            Pseudo::Lang(language) => self.language(node, language),
            Pseudo::Link => matches!(atom, tag::A | tag::AREA | tag::LINK) && has(attr::HREF),
            Pseudo::Checked => {
                let checkable = document.attribute(node, attr::TYPE).is_some_and(|kind| {
                    kind.eq_ignore_ascii_case("checkbox") || kind.eq_ignore_ascii_case("radio")
                });
                (atom == tag::INPUT && checkable && has(attr::CHECKED))
                    || (atom == tag::OPTION && has(attr::SELECTED))
            }
            Pseudo::Disabled => is_form_control(atom) && has(attr::DISABLED),
            Pseudo::Enabled => is_form_control(atom) && !has(attr::DISABLED),
            Pseudo::Required => is_input(atom) && has(attr::REQUIRED),
            Pseudo::Optional => is_input(atom) && !has(attr::REQUIRED),
            Pseudo::ReadWrite => self.writable(node),
            Pseudo::ReadOnly => !self.writable(node),
            Pseudo::PlaceholderShown => {
                matches!(atom, tag::INPUT | tag::TEXTAREA)
                    && has(attr::PLACEHOLDER)
                    && document
                        .attribute(node, attr::VALUE)
                        .is_none_or(|value| value.is_empty())
                    && document.first_child(node).is_none()
            }
            Pseudo::Defined => atom.is_static(),
            Pseudo::Scope => match self.scope {
                Some(scope) => node == scope,
                None => document.parent(node).is_none(),
            },
            Pseudo::Never => false,
        }
    }

    fn any(&self, programs: &[Program], node: u32) -> bool {
        programs.iter().any(|program| match &*program.ops {
            [Op::Match(test), Op::Accept] => self.test(test, node),
            ops => self.run(ops, node, None),
        })
    }

    /// Evaluates one relative selector of `:has()` with the subject as its scope.
    fn has(&self, program: &Program, subject: u32) -> bool {
        let document = self.document;
        let accept = |node| self.run(&program.ops, node, Some(subject));
        let candidates = match program.reach {
            Reach::Children => {
                return document
                    .children(subject)
                    .any(|child| document.is_element(child) && accept(child));
            }
            Reach::Next => {
                return std::iter::successors(document.next_sibling(subject), |&sibling| {
                    document.next_sibling(sibling)
                })
                .find(|&sibling| document.is_element(sibling))
                .is_some_and(accept);
            }
            Reach::Descendants => subject + 1..document.end(subject),
            Reach::FollowingSiblings => {
                let end = document
                    .parent(subject)
                    .map_or(document.len(), |parent| document.end(parent));
                document.end(subject)..end
            }
        };
        let Some((Op::Match(test), rest)) = program.ops.split_first() else {
            return false;
        };
        !self.candidates(test, candidates, |node| {
            !self.run(rest, node, Some(subject))
        })
    }

    /// Counts previous element siblings satisfying `test`.
    fn before(&self, node: u32, test: impl Fn(u32) -> bool) -> u32 {
        let structure = self.structure();
        std::iter::successors(structure.previous(node), |&current| {
            structure.previous(current)
        })
        .filter(|&sibling| test(sibling))
        .count() as u32
    }

    /// Counts following element siblings satisfying `test`.
    fn after(&self, node: u32, test: impl Fn(u32) -> bool) -> u32 {
        let document = self.document;
        std::iter::successors(document.next_sibling(node), |&current| {
            document.next_sibling(current)
        })
        .filter(|&sibling| document.is_element(sibling) && test(sibling))
        .count() as u32
    }

    fn language(&self, node: u32, language: &str) -> bool {
        let document = self.document;
        let declared = std::iter::successors(Some(node), |&current| document.parent(current))
            .find_map(|current| document.attribute(current, attr::LANG));
        declared.is_some_and(|value| {
            let len = language.len();
            value.eq_ignore_ascii_case(language)
                || (value.as_bytes().get(len) == Some(&b'-')
                    && value
                        .get(..len)
                        .is_some_and(|head| head.eq_ignore_ascii_case(language)))
        })
    }

    fn writable(&self, node: u32) -> bool {
        let document = self.document;
        let has = |name| document.attribute(node, name).is_some();
        let editable = document
            .attribute(node, attr::CONTENTEDITABLE)
            .is_some_and(|value| !value.eq_ignore_ascii_case("false"));
        let field = matches!(document.atom(node), tag::INPUT | tag::TEXTAREA)
            && !has(attr::READONLY)
            && !has(attr::DISABLED);
        field || editable
    }

    fn structure(&self) -> &Structure {
        self.structure
            .get_or_init(|| Structure::build(self.document))
    }
}

/// Returns every element matching `selector`, in document order.
///
/// # Errors
///
/// Returns [`Error::Css`](crate::Error::Css) when the selector is invalid.
pub fn query(document: &Document, selector: &str) -> Result<Vec<u32>> {
    Ok(Matcher::parse(document, selector)?.select_all())
}

/// Returns the first element matching `selector`.
///
/// # Errors
///
/// Returns [`Error::Css`](crate::Error::Css) when the selector is invalid.
pub fn query_first(document: &Document, selector: &str) -> Result<Option<u32>> {
    Ok(Matcher::parse(document, selector)?.select_first())
}

fn is_form_control(atom: engine::Atom) -> bool {
    matches!(
        atom,
        tag::BUTTON
            | tag::INPUT
            | tag::SELECT
            | tag::TEXTAREA
            | tag::OPTGROUP
            | tag::OPTION
            | tag::FIELDSET
    )
}

fn is_input(atom: engine::Atom) -> bool {
    matches!(atom, tag::INPUT | tag::SELECT | tag::TEXTAREA)
}
