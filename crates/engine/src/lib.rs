//! Format-agnostic parsing engine: classifies bytes into bitmasks, jumps between them, and
//! stores results in struct-of-arrays columns.

mod atoms;
mod classes;
mod cursor;
mod error;
mod interner;
mod kernel;
mod source;
mod span;
mod tape;
mod workspace;

pub use atoms::{Atom, AtomTable, Key, pilot_count, slot_count};
pub use classes::{ByteClasses, ClassSet, ClassTable};
pub use cursor::Cursor;
pub use error::{Error, Result};
pub use interner::Interner;
pub use kernel::Kernel;
pub use source::{MAX_LEN, PADDING, Source};
pub use span::Span;
pub use tape::Column;
pub use workspace::Workspace;
