//! Errors raised while compiling selectors.

use thiserror::Error;

/// Failure to compile a selector.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum Error {
    #[error(transparent)]
    Css(#[from] css::Error),
}

/// Result alias for selector matching.
pub type Result<T, E = Error> = std::result::Result<T, E>;
