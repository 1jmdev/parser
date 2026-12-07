//! DOCTYPE tokens and the document compatibility mode they select.

/// A parsed `<!DOCTYPE>`: name lowercased, identifiers as written.
///
/// ```ignore
/// let document = Document::parse("<!DOCTYPE html><p>x")?;
/// assert_eq!(document.doctype().map(|doctype| doctype.name.as_str()), Some("html"));
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Doctype {
    pub name: Option<String>,
    pub public_id: Option<String>,
    pub system_id: Option<String>,
    pub(crate) force_quirks: bool,
}

/// The compatibility mode a DOCTYPE selects.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum QuirksMode {
    #[default]
    NoQuirks,
    LimitedQuirks,
    Quirks,
}

const QUIRKS_PREFIXES: [&str; 55] = [
    "+//silmaril//dtd html pro v0r11 19970101//",
    "-//as//dtd html 3.0 aswedit + extensions//",
    "-//advasoft ltd//dtd html 3.0 aswedit + extensions//",
    "-//ietf//dtd html 2.0 level 1//",
    "-//ietf//dtd html 2.0 level 2//",
    "-//ietf//dtd html 2.0 strict level 1//",
    "-//ietf//dtd html 2.0 strict level 2//",
    "-//ietf//dtd html 2.0 strict//",
    "-//ietf//dtd html 2.0//",
    "-//ietf//dtd html 2.1e//",
    "-//ietf//dtd html 3.0//",
    "-//ietf//dtd html 3.2 final//",
    "-//ietf//dtd html 3.2//",
    "-//ietf//dtd html 3//",
    "-//ietf//dtd html level 0//",
    "-//ietf//dtd html level 1//",
    "-//ietf//dtd html level 2//",
    "-//ietf//dtd html level 3//",
    "-//ietf//dtd html strict level 0//",
    "-//ietf//dtd html strict level 1//",
    "-//ietf//dtd html strict level 2//",
    "-//ietf//dtd html strict level 3//",
    "-//ietf//dtd html strict//",
    "-//ietf//dtd html//",
    "-//metrius//dtd metrius presentational//",
    "-//microsoft//dtd internet explorer 2.0 html strict//",
    "-//microsoft//dtd internet explorer 2.0 html//",
    "-//microsoft//dtd internet explorer 2.0 tables//",
    "-//microsoft//dtd internet explorer 3.0 html strict//",
    "-//microsoft//dtd internet explorer 3.0 html//",
    "-//microsoft//dtd internet explorer 3.0 tables//",
    "-//netscape comm. corp.//dtd html//",
    "-//netscape comm. corp.//dtd strict html//",
    "-//o'reilly and associates//dtd html 2.0//",
    "-//o'reilly and associates//dtd html extended 1.0//",
    "-//o'reilly and associates//dtd html extended relaxed 1.0//",
    "-//sq//dtd html 2.0 hotmetal + extensions//",
    "-//softquad software//dtd hotmetal pro 6.0::19990601::extensions to html 4.0//",
    "-//softquad//dtd hotmetal pro 4.0::19971010::extensions to html 4.0//",
    "-//spyglass//dtd html 2.0 extended//",
    "-//sun microsystems corp.//dtd hotjava html//",
    "-//sun microsystems corp.//dtd hotjava strict html//",
    "-//w3c//dtd html 3 1995-03-24//",
    "-//w3c//dtd html 3.2 draft//",
    "-//w3c//dtd html 3.2 final//",
    "-//w3c//dtd html 3.2//",
    "-//w3c//dtd html 3.2s draft//",
    "-//w3c//dtd html 4.0 frameset//",
    "-//w3c//dtd html 4.0 transitional//",
    "-//w3c//dtd html experimental 19960712//",
    "-//w3c//dtd html experimental 970421//",
    "-//w3c//dtd w3 html//",
    "-//w3o//dtd w3 html 3.0//",
    "-//webtechs//dtd mozilla html 2.0//",
    "-//webtechs//dtd mozilla html//",
];
const QUIRKS_EXACT: [&str; 3] = [
    "-//w3o//dtd w3 html strict 3.0//en//",
    "-/w3c/dtd html 4.0 transitional/en",
    "html",
];
const HTML_401: [&str; 2] = [
    "-//w3c//dtd html 4.01 frameset//",
    "-//w3c//dtd html 4.01 transitional//",
];
const XHTML_10: [&str; 2] = [
    "-//w3c//dtd xhtml 1.0 frameset//",
    "-//w3c//dtd xhtml 1.0 transitional//",
];
const IBM_SYSTEM: &str = "http://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd";

impl Doctype {
    /// Tokenizes the text between `<!DOCTYPE` and `>`; `closed` is false when the input
    /// ended before `>`.
    pub(crate) fn parse(text: &str, closed: bool) -> Self {
        let text = text.replace("\r\n", "\n").replace(['\r'], "\n");
        let text = text.replace('\0', "\u{fffd}");
        let mut doctype = Self {
            force_quirks: !closed,
            ..Self::default()
        };
        let mut rest = text.trim_start_matches(is_space);
        if rest.is_empty() {
            doctype.force_quirks = true;
            return doctype;
        }
        let name_end = rest.find(is_space).unwrap_or(rest.len());
        doctype.name = Some(rest[..name_end].to_ascii_lowercase());
        rest = rest[name_end..].trim_start_matches(is_space);
        if rest.is_empty() {
            return doctype;
        }
        let keyword = rest.get(..6).map(str::to_ascii_lowercase);
        let public = match keyword.as_deref() {
            Some("public") => true,
            Some("system") => false,
            _ => {
                doctype.force_quirks = true;
                return doctype;
            }
        };
        rest = &rest[6..];
        let Some((id, after)) = doctype.identifier(rest) else {
            return doctype;
        };
        rest = after;
        if !public {
            doctype.system_id = Some(id);
            return doctype;
        }
        doctype.public_id = Some(id);
        rest = rest.trim_start_matches(is_space);
        if rest.is_empty() {
            return doctype;
        }
        if let Some((id, _)) = doctype.identifier_quoted(rest) {
            doctype.system_id = Some(id);
        } else {
            doctype.force_quirks = true;
        }
        doctype
    }

    /// Returns the compatibility mode this DOCTYPE selects.
    pub(crate) fn quirks_mode(&self) -> QuirksMode {
        let public = self.public_id.as_deref().map(str::to_ascii_lowercase);
        let system = self.system_id.as_deref().map(str::to_ascii_lowercase);
        let public_starts = |prefixes: &[&str]| {
            public
                .as_deref()
                .is_some_and(|id| prefixes.iter().any(|prefix| id.starts_with(prefix)))
        };
        let quirks = self.force_quirks
            || self.name.as_deref() != Some("html")
            || public
                .as_deref()
                .is_some_and(|id| QUIRKS_EXACT.contains(&id))
            || system.as_deref() == Some(IBM_SYSTEM)
            || public_starts(&QUIRKS_PREFIXES)
            || (system.is_none() && public_starts(&HTML_401));
        if quirks {
            QuirksMode::Quirks
        } else if public_starts(&XHTML_10) || (system.is_some() && public_starts(&HTML_401)) {
            QuirksMode::LimitedQuirks
        } else {
            QuirksMode::NoQuirks
        }
    }

    /// Reads the identifier after a keyword, tolerating missing whitespace before the quote.
    fn identifier<'t>(&mut self, rest: &'t str) -> Option<(String, &'t str)> {
        let rest = rest.trim_start_matches(is_space);
        let found = self.identifier_quoted(rest);
        if found.is_none() {
            self.force_quirks = true;
        }
        found
    }

    fn identifier_quoted<'t>(&mut self, rest: &'t str) -> Option<(String, &'t str)> {
        let quote = rest
            .chars()
            .next()
            .filter(|&quote| quote == '"' || quote == '\'')?;
        let body = &rest[1..];
        match body.find(quote) {
            Some(end) => Some((body[..end].to_owned(), &body[end + 1..])),
            None => {
                self.force_quirks = true;
                Some((body.to_owned(), ""))
            }
        }
    }
}

fn is_space(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\x0c' | ' ')
}
