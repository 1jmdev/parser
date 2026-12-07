//! Real-world documents and stylesheets, downloaded by `fetch_fixtures.sh`.

use std::{fs, path::Path};

/// HTML inputs, smallest first.
pub const HTML: &[Fixture] = &[
    Fixture::new("wikipedia", "wikipedia.html"),
    Fixture::new("whatwg-parsing", "whatwg_parsing.html"),
    Fixture::new("whatwg-full", "whatwg_full.html"),
];

/// CSS inputs, smallest first.
pub const CSS: &[Fixture] = &[
    Fixture::new("normalize", "normalize.css"),
    Fixture::new("bootstrap", "bootstrap.css"),
    Fixture::new("bulma", "bulma.css"),
    Fixture::new("tailwind", "tailwind.css"),
];

/// A named input file in the `fixtures` directory.
#[derive(Debug, Clone, Copy)]
pub struct Fixture {
    pub name: &'static str,
    file: &'static str,
}

impl Fixture {
    const fn new(name: &'static str, file: &'static str) -> Self {
        Self { name, file }
    }

    /// Reads the fixture.
    ///
    /// # Panics
    ///
    /// Panics when the file is missing; run `fetch_fixtures.sh` first.
    pub fn load(&self) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures")
            .join(self.file);
        fs::read_to_string(&path)
            .unwrap_or_else(|_| panic!("missing {}, run fetch_fixtures.sh", path.display()))
    }
}
