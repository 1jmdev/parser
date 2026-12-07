//! Sibling positions, built once per matcher when a program needs them.

use html::Document;

const NONE: u32 = u32::MAX;

/// Previous element sibling, 1-based position among element siblings, and the element
/// child count of every parent, so structural pseudo-classes run in constant time.
#[derive(Debug, Clone)]
pub(crate) struct Structure {
    previous: Vec<u32>,
    positions: Vec<u32>,
    counts: Vec<u32>,
}

impl Structure {
    /// Builds the columns in one pass over the tape; top-level elements share the parent
    /// slot at index `len`.
    pub(crate) fn build(document: &Document) -> Self {
        let len = document.len() as usize;
        let mut previous = vec![NONE; len];
        let mut positions = vec![0; len];
        let mut last = vec![NONE; len + 1];
        let mut counts = vec![0; len + 1];
        for node in 0..document.len() {
            if !document.is_element(node) {
                continue;
            }
            let slot = document.parent(node).map_or(len, |parent| parent as usize);
            let index = node as usize;
            previous[index] = last[slot];
            counts[slot] += 1;
            positions[index] = counts[slot];
            last[slot] = node;
        }
        Self {
            previous,
            positions,
            counts,
        }
    }

    #[inline]
    pub(crate) fn previous(&self, node: u32) -> Option<u32> {
        Some(self.previous[node as usize]).filter(|&previous| previous != NONE)
    }

    /// 1-based position among element siblings.
    #[inline]
    pub(crate) fn position(&self, node: u32) -> u32 {
        self.positions[node as usize]
    }

    /// Number of element siblings including the node itself.
    #[inline]
    pub(crate) fn siblings(&self, document: &Document, node: u32) -> u32 {
        let slot = document
            .parent(node)
            .map_or(self.counts.len() - 1, |parent| parent as usize);
        self.counts[slot]
    }
}
