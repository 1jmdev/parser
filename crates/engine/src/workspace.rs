//! Scratch buffers that survive between parses.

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

impl Workspace {
    pub fn new() -> Self {
        Self::default()
    }
}
