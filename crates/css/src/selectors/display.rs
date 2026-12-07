//! Serialization of selectors back to CSS text.

use std::fmt;

use crate::selectors::ast::{
    AttributeOperator, Combinator, Compound, Nth, PseudoClass, Selector, SelectorList, Simple,
};

impl fmt::Display for SelectorList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, selector) in self.0.iter().enumerate() {
            if index > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{selector}")?;
        }
        Ok(())
    }
}

impl fmt::Display for Selector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(leading) = self.leading {
            write!(f, "{leading} ")?;
        }
        for (index, compound) in self.compounds.iter().enumerate() {
            if index > 0 {
                match self.combinators[index - 1] {
                    Combinator::Descendant => f.write_str(" ")?,
                    combinator => write!(f, " {combinator} ")?,
                }
            }
            write!(f, "{compound}")?;
        }
        if let Some(element) = &self.pseudo_element {
            write!(f, "::{element}")?;
        }
        Ok(())
    }
}

impl fmt::Display for Combinator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Combinator::Descendant => " ",
            Combinator::Child => ">",
            Combinator::NextSibling => "+",
            Combinator::SubsequentSibling => "~",
        })
    }
}

impl fmt::Display for Compound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|simple| write!(f, "{simple}"))
    }
}

impl fmt::Display for Simple {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Simple::Universal => f.write_str("*"),
            Simple::Type(name) => f.write_str(name),
            Simple::Id(id) => write!(f, "#{id}"),
            Simple::Class(class) => write!(f, ".{class}"),
            Simple::Nesting => f.write_str("&"),
            Simple::Pseudo(pseudo) => write!(f, ":{pseudo}"),
            Simple::Attribute(attribute) => {
                write!(f, "[{}", attribute.name)?;
                if let Some(operator) = attribute.operator {
                    let symbol = match operator {
                        AttributeOperator::Equals => "=",
                        AttributeOperator::Includes => "~=",
                        AttributeOperator::DashMatch => "|=",
                        AttributeOperator::Prefix => "^=",
                        AttributeOperator::Suffix => "$=",
                        AttributeOperator::Substring => "*=",
                    };
                    write!(f, "{symbol}{:?}", attribute.value)?;
                    if attribute.case_insensitive {
                        f.write_str(" i")?;
                    }
                }
                f.write_str("]")
            }
        }
    }
}

impl fmt::Display for Nth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.step, self.offset) {
            (0, offset) => write!(f, "{offset}"),
            (step, 0) => write!(f, "{step}n"),
            (step, offset) => write!(f, "{step}n{offset:+}"),
        }
    }
}

impl fmt::Display for PseudoClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let of = |list: &Option<SelectorList>| {
            list.as_ref()
                .map(|list| format!(" of {list}"))
                .unwrap_or_default()
        };
        match self {
            PseudoClass::Root => f.write_str("root"),
            PseudoClass::Empty => f.write_str("empty"),
            PseudoClass::FirstChild => f.write_str("first-child"),
            PseudoClass::LastChild => f.write_str("last-child"),
            PseudoClass::OnlyChild => f.write_str("only-child"),
            PseudoClass::FirstOfType => f.write_str("first-of-type"),
            PseudoClass::LastOfType => f.write_str("last-of-type"),
            PseudoClass::OnlyOfType => f.write_str("only-of-type"),
            PseudoClass::NthChild(nth, list) => write!(f, "nth-child({nth}{})", of(list)),
            PseudoClass::NthLastChild(nth, list) => write!(f, "nth-last-child({nth}{})", of(list)),
            PseudoClass::NthOfType(nth) => write!(f, "nth-of-type({nth})"),
            PseudoClass::NthLastOfType(nth) => write!(f, "nth-last-of-type({nth})"),
            PseudoClass::Not(list) => write!(f, "not({list})"),
            PseudoClass::Is(list) => write!(f, "is({list})"),
            PseudoClass::Where(list) => write!(f, "where({list})"),
            PseudoClass::Has(list) => write!(f, "has({list})"),
            PseudoClass::Lang(language) => write!(f, "lang({language})"),
            PseudoClass::Link => f.write_str("link"),
            PseudoClass::AnyLink => f.write_str("any-link"),
            PseudoClass::Checked => f.write_str("checked"),
            PseudoClass::Disabled => f.write_str("disabled"),
            PseudoClass::Enabled => f.write_str("enabled"),
            PseudoClass::Required => f.write_str("required"),
            PseudoClass::Optional => f.write_str("optional"),
            PseudoClass::ReadOnly => f.write_str("read-only"),
            PseudoClass::ReadWrite => f.write_str("read-write"),
            PseudoClass::PlaceholderShown => f.write_str("placeholder-shown"),
            PseudoClass::Defined => f.write_str("defined"),
            PseudoClass::Scope => f.write_str("scope"),
            PseudoClass::State(name) => f.write_str(name),
        }
    }
}
