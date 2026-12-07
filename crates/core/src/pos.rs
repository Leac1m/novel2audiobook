//! Content positions (ADR-004): block-level coordinates into the linearized book.

use serde::{Deserialize, Serialize};

/// A paragraph-level position. Ordered by spine item, then block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ContentPos {
    pub spine_index: u32,
    pub block_index: u32,
}

impl ContentPos {
    pub const fn new(spine_index: u32, block_index: u32) -> Self {
        Self {
            spine_index,
            block_index,
        }
    }
}

/// Half-open range `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ContentRange {
    pub start: ContentPos,
    pub end: ContentPos,
}

impl ContentRange {
    pub const fn new(start: ContentPos, end: ContentPos) -> Self {
        Self { start, end }
    }

    pub fn is_empty(&self) -> bool {
        self.start >= self.end
    }

    pub fn contains(&self, pos: ContentPos) -> bool {
        self.start <= pos && pos < self.end
    }

    /// True if the two non-empty ranges share at least one position.
    pub fn overlaps(&self, other: &ContentRange) -> bool {
        self.start < other.end && other.start < self.end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: u32, b: u32) -> ContentPos {
        ContentPos::new(s, b)
    }

    #[test]
    fn positions_order_by_spine_then_block() {
        assert!(p(0, 9) < p(1, 0));
        assert!(p(2, 1) < p(2, 2));
        assert_eq!(p(3, 4), p(3, 4));
    }

    #[test]
    fn range_is_half_open() {
        let r = ContentRange::new(p(0, 2), p(0, 5));
        assert!(r.contains(p(0, 2)) && r.contains(p(0, 4)));
        assert!(!r.contains(p(0, 5)) && !r.contains(p(0, 1)));
    }

    #[test]
    fn empty_and_reversed_ranges_are_empty() {
        assert!(ContentRange::new(p(1, 0), p(1, 0)).is_empty());
        assert!(ContentRange::new(p(2, 0), p(1, 9)).is_empty());
        assert!(!ContentRange::new(p(0, 0), p(0, 1)).is_empty());
    }

    #[test]
    fn touching_ranges_do_not_overlap_but_crossing_ones_do() {
        let a = ContentRange::new(p(0, 0), p(0, 5));
        let b = ContentRange::new(p(0, 5), p(0, 9));
        let c = ContentRange::new(p(0, 4), p(0, 6));
        assert!(!a.overlaps(&b) && !b.overlaps(&a));
        assert!(a.overlaps(&c) && c.overlaps(&b));
    }
}
