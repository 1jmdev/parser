//! Errors raised by the CSS parser.

use thiserror::Error;

/// Failure to parse a stylesheet or selector.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum Error {
    #[error(transparent)]
    Input(#[from] engine::Error),
    #[error("invalid selector at offset {offset}: {reason}")]
    Selector { offset: usize, reason: &'static str },
}

/// Result alias for CSS parsing.
pub type Result<T, E = Error> = std::result::Result<T, E>;
