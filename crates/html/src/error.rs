//! Errors raised by the HTML parser.

use thiserror::Error;

/// Failure to parse a document.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum Error {
    #[error(transparent)]
    Input(#[from] engine::Error),
}

/// Result alias for HTML parsing.
pub type Result<T, E = Error> = std::result::Result<T, E>;
