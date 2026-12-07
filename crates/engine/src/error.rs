//! Errors raised by the engine.

use thiserror::Error;

/// Failure to prepare input for parsing.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum Error {
    #[error("input of {len} bytes exceeds the limit of {max} bytes")]
    InputTooLarge { len: usize, max: usize },
}

/// Result alias for engine operations.
pub type Result<T, E = Error> = std::result::Result<T, E>;
