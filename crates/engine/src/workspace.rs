//! Scratch buffers that survive between parses.

use std::cell::Cell;

/// Reusable scratch storage for parsers, so steady-state parsing allocates nothing.
///
/// Every buffer is cleared, never freed, by the parser that uses it.
///
/// ```ignore
/// let mut workspace = Workspace::new();
/// for text in pages {
///     document.parse_with(&mut workspace, text)?;
/// }
/// ```
#[derive(Debug, Default)]
pub struct Workspace {
    /// Stack of open node indices.
    pub stack: Vec<u32>,
    /// Per-atom counters, such as the number of open elements of each tag.
    pub counts: Vec<u32>,
    /// Flattened structural offsets.
    pub offsets: Vec<u32>,
}

thread_local! {
    static SHARED: Cell<Workspace> = Cell::new(Workspace::new());
}

impl Workspace {
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs `parse` with this thread's shared workspace, so one-off parses reuse warm
    /// buffers instead of mapping fresh ones.
    pub fn with_shared<R>(parse: impl FnOnce(&mut Self) -> R) -> R {
        let mut workspace = SHARED.take();
        let result = parse(&mut workspace);
        SHARED.set(workspace);
        result
    }
}
