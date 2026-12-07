//! The chapter map: the user-correctable division of a book into sections, and the pure
//! edit operations on it. Every operation returns a new map and re-validates it.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::error::ErrorCode;
use crate::ids::{BookId, SectionId};
use crate::kind::SectionKind;
use crate::number::ChapterNumber;
use crate::pos::{ContentPos, ContentRange};
use crate::section::{Confidence, Detected, Evidence, Section};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChapterMap {
    pub book_id: BookId,
    pub sections: Vec<Section>,
    pub detector_version: u32,
    pub linearizer_version: u32,
    /// True once the user has changed structure or values (selection alone does not count).
    pub user_modified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ValidationError {
    #[error("section {0} has an empty range")]
    EmptyRange(SectionId),
    #[error("sections {0} and {1} overlap")]
    Overlap(SectionId, SectionId),
    #[error("section order values are not a permutation of 0..n")]
    OrderNotPermutation,
    #[error("section id {0} appears more than once")]
    DuplicateId(SectionId),
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EditError {
    #[error("section {0} was not found")]
    SectionNotFound(SectionId),
    #[error("the title cannot be empty")]
    EmptyTitle,
    #[error("the chapter number cannot be empty")]
    EmptyNumber,
    #[error("the split position must fall inside the section, after its first block")]
    SplitOutsideSection,
    #[error("a section cannot be merged with itself")]
    MergeSameSection,
    #[error("only neighbouring sections can be merged")]
    NotAdjacent,
    #[error("the new order must list every section exactly once")]
    NotAPermutation,
    #[error("the selection range is outside the book")]
    RangeOutOfBounds,
    #[error("the change would make the chapter map invalid: {0}")]
    Invalid(#[from] ValidationError),
}

impl EditError {
    pub fn code(&self) -> ErrorCode {
        match self {
            EditError::SectionNotFound(_) => ErrorCode::SectionNotFound,
            _ => ErrorCode::ChapterEditInvalid,
        }
    }
}

/// Which user correction `clear_override` removes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverrideField {
    Title,
    Number,
    Kind,
    All,
}

impl ChapterMap {
    /// Build a map from detector output. Sections are renumbered into the given order.
    pub fn new(
        book_id: BookId,
        mut sections: Vec<Section>,
        detector_version: u32,
        linearizer_version: u32,
    ) -> Result<Self, ValidationError> {
        for (i, s) in sections.iter_mut().enumerate() {
            s.order = i as u32;
        }
        let map = Self {
            book_id,
            sections,
            detector_version,
            linearizer_version,
            user_modified: false,
        };
        map.validate()?;
        Ok(map)
    }

    pub fn section(&self, id: SectionId) -> Option<&Section> {
        self.sections.iter().find(|s| s.id == id)
    }

    /// Sections in output order.
    pub fn in_output_order(&self) -> Vec<&Section> {
        let mut v: Vec<&Section> = self.sections.iter().collect();
        v.sort_by_key(|s| s.order);
        v
    }

    /// Sections in reading order (by position in the book).
    pub fn in_reading_order(&self) -> Vec<&Section> {
        let mut v: Vec<&Section> = self.sections.iter().collect();
        v.sort_by_key(|s| s.range.start);
        v
    }

    /// Selected sections in output order. This is the only source of work for a job (CH-05).
    pub fn selected_sections(&self) -> Vec<&Section> {
        self.in_output_order()
            .into_iter()
            .filter(|s| s.selected)
            .collect()
    }

    /// Ranges between neighbouring sections that no section covers (for example a skipped
    /// contents page). Reported as information, not an error.
    pub fn uncovered_gaps(&self) -> Vec<ContentRange> {
        self.in_reading_order()
            .windows(2)
            .filter(|w| w[0].range.end < w[1].range.start)
            .map(|w| ContentRange::new(w[0].range.end, w[1].range.start))
            .collect()
    }

    pub fn validate(&self) -> Result<(), ValidationError> {
        let mut ids = HashSet::new();
        for s in &self.sections {
            if !ids.insert(s.id) {
                return Err(ValidationError::DuplicateId(s.id));
            }
            if s.range.is_empty() {
                return Err(ValidationError::EmptyRange(s.id));
            }
        }
        let n = self.sections.len() as u32;
        let mut orders: Vec<u32> = self.sections.iter().map(|s| s.order).collect();
        orders.sort_unstable();
        if orders.iter().enumerate().any(|(i, &o)| o != i as u32) || orders.len() as u32 != n {
            return Err(ValidationError::OrderNotPermutation);
        }
        for w in self.in_reading_order().windows(2) {
            if w[0].range.end > w[1].range.start {
                return Err(ValidationError::Overlap(w[0].id, w[1].id));
            }
        }
        Ok(())
    }

    /// Apply the default selection for each section's effective kind.
    pub fn with_default_selection(&self) -> ChapterMap {
        let mut next = self.clone();
        for s in &mut next.sections {
            s.selected = s.kind().default_included();
        }
        next
    }

    fn index_of(&self, id: SectionId) -> Result<usize, EditError> {
        self.sections
            .iter()
            .position(|s| s.id == id)
            .ok_or(EditError::SectionNotFound(id))
    }

    /// Clone, mutate, normalise order values, validate. `structural` marks `user_modified`.
    fn edit(
        &self,
        structural: bool,
        f: impl FnOnce(&mut Vec<Section>) -> Result<(), EditError>,
    ) -> Result<ChapterMap, EditError> {
        let mut next = self.clone();
        f(&mut next.sections)?;
        next.sections.sort_by_key(|s| s.order);
        for (i, s) in next.sections.iter_mut().enumerate() {
            s.order = i as u32;
        }
        if structural {
            next.user_modified = true;
        }
        next.validate()?;
        Ok(next)
    }

    pub fn set_title(&self, id: SectionId, title: &str) -> Result<ChapterMap, EditError> {
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        if title.is_empty() {
            return Err(EditError::EmptyTitle);
        }
        let i = self.index_of(id)?;
        self.edit(true, |s| {
            s[i].overrides.title = Some(title);
            Ok(())
        })
    }

    /// Set the chapter number from text such as `12`, `IV` or `Twelve`. Text that is not
    /// recognisably a number is kept as a label without a value.
    pub fn set_number(&self, id: SectionId, text: &str) -> Result<ChapterMap, EditError> {
        let number = ChapterNumber::parse_or_label(text).ok_or(EditError::EmptyNumber)?;
        let i = self.index_of(id)?;
        self.edit(true, |s| {
            s[i].overrides.number = Some(number);
            Ok(())
        })
    }

    pub fn set_kind(&self, id: SectionId, kind: SectionKind) -> Result<ChapterMap, EditError> {
        let i = self.index_of(id)?;
        self.edit(true, |s| {
            s[i].overrides.kind = Some(kind);
            Ok(())
        })
    }

    pub fn clear_override(
        &self,
        id: SectionId,
        field: OverrideField,
    ) -> Result<ChapterMap, EditError> {
        let i = self.index_of(id)?;
        self.edit(true, |s| {
            let o = &mut s[i].overrides;
            match field {
                OverrideField::Title => o.title = None,
                OverrideField::Number => o.number = None,
                OverrideField::Kind => o.kind = None,
                OverrideField::All => *o = Default::default(),
            }
            Ok(())
        })
    }

    /// Split a section at `pos`. The first part keeps the id; the second part gets `new_id`,
    /// `new_fingerprint` and a placeholder title the user is expected to edit, and sits right
    /// after the first in output order. `pos` must lie strictly inside the section.
    pub fn split_at(
        &self,
        id: SectionId,
        pos: ContentPos,
        new_id: SectionId,
        new_fingerprint: &str,
    ) -> Result<ChapterMap, EditError> {
        let i = self.index_of(id)?;
        let orig = &self.sections[i];
        if !(orig.range.start < pos && pos < orig.range.end) {
            return Err(EditError::SplitOutsideSection);
        }
        let mut detected = Detected::new(format!("{} (part 2)", orig.title()), orig.kind());
        detected.confidence = Confidence::Low;
        detected.evidence = vec![Evidence::UserSplit];
        let second = Section {
            id: new_id,
            order: orig.order + 1,
            range: ContentRange::new(pos, orig.range.end),
            start_fingerprint: new_fingerprint.to_string(),
            detected,
            overrides: Default::default(),
            selected: orig.selected,
            warnings: vec![],
        };
        self.edit(true, |s| {
            let after = s[i].order;
            for other in s.iter_mut().filter(|o| o.order > after) {
                other.order += 1;
            }
            s[i].range.end = pos;
            s.push(second);
            Ok(())
        })
    }

    /// Merge two neighbouring sections (neighbours in reading order). The earlier one keeps
    /// its id, values and place in the output order.
    pub fn merge(&self, a: SectionId, b: SectionId) -> Result<ChapterMap, EditError> {
        if a == b {
            return Err(EditError::MergeSameSection);
        }
        let (ia, ib) = (self.index_of(a)?, self.index_of(b)?);
        let reading: Vec<SectionId> = self.in_reading_order().iter().map(|s| s.id).collect();
        let (pa, pb) = (
            reading.iter().position(|&x| x == a).unwrap_or(0),
            reading.iter().position(|&x| x == b).unwrap_or(0),
        );
        if pa.abs_diff(pb) != 1 {
            return Err(EditError::NotAdjacent);
        }
        let (first, second) = if pa < pb { (ia, ib) } else { (ib, ia) };
        let new_end = self.sections[second].range.end;
        let second_id = self.sections[second].id;
        self.edit(true, |s| {
            let f = s
                .iter()
                .position(|x| x.id == self.sections[first].id)
                .unwrap_or(first);
            s[f].range.end = new_end;
            s.retain(|x| x.id != second_id);
            Ok(())
        })
    }

    /// Move the start of section `id` to `new_start`. If the previous section touched the old
    /// start, its end moves with it.
    pub fn move_boundary(
        &self,
        id: SectionId,
        new_start: ContentPos,
        new_fingerprint: &str,
    ) -> Result<ChapterMap, EditError> {
        let i = self.index_of(id)?;
        let old_start = self.sections[i].range.start;
        let prev_id = self
            .in_reading_order()
            .iter()
            .take_while(|s| s.id != id)
            .last()
            .filter(|p| p.range.end == old_start)
            .map(|p| p.id);
        self.edit(true, |s| {
            if let Some(pid) = prev_id
                && let Some(p) = s.iter_mut().find(|x| x.id == pid)
            {
                p.range.end = new_start;
            }
            if let Some(cur) = s.iter_mut().find(|x| x.id == id) {
                cur.range.start = new_start;
                cur.start_fingerprint = new_fingerprint.to_string();
            }
            Ok(())
        })
    }

    /// Set the output order. `ids` must list every section exactly once.
    pub fn reorder(&self, ids: &[SectionId]) -> Result<ChapterMap, EditError> {
        let unique: HashSet<_> = ids.iter().collect();
        let known: HashSet<_> = self.sections.iter().map(|s| &s.id).collect();
        if ids.len() != self.sections.len() || unique.len() != ids.len() || unique != known {
            return Err(EditError::NotAPermutation);
        }
        self.edit(true, |s| {
            for sec in s.iter_mut() {
                sec.order = ids.iter().position(|x| *x == sec.id).unwrap_or(0) as u32;
            }
            Ok(())
        })
    }

    /// Select or deselect the given sections. Does not count as a structural edit.
    pub fn set_selected(&self, ids: &[SectionId], selected: bool) -> Result<ChapterMap, EditError> {
        for &id in ids {
            self.index_of(id)?;
        }
        self.edit(false, |s| {
            for sec in s.iter_mut().filter(|x| ids.contains(&x.id)) {
                sec.selected = selected;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    pub fn pos(spine: u32, block: u32) -> ContentPos {
        ContentPos::new(spine, block)
    }

    /// `n` chapters in spine 0, each 10 blocks long, titled "Chapter i", numbered i.
    pub fn map(n: usize) -> ChapterMap {
        let sections = (0..n)
            .map(|i| {
                let mut d = Detected::new(format!("Chapter {}", i + 1), SectionKind::Chapter);
                d.number = ChapterNumber::parse(&(i + 1).to_string());
                Section::new(
                    i as u32,
                    ContentRange::new(pos(0, i as u32 * 10), pos(0, i as u32 * 10 + 10)),
                    d,
                )
            })
            .collect();
        ChapterMap::new(BookId::new(), sections, 1, 1).expect("valid map")
    }

    pub fn ids(m: &ChapterMap) -> Vec<SectionId> {
        m.in_output_order().iter().map(|s| s.id).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;

    #[test]
    fn a_new_map_is_valid_and_not_user_modified() {
        let m = map(3);
        assert!(m.validate().is_ok());
        assert!(!m.user_modified);
        assert_eq!(
            m.sections.iter().map(|s| s.order).collect::<Vec<_>>(),
            vec![0, 1, 2]
        );
    }

    #[test]
    fn validation_rejects_empty_overlapping_duplicate_and_misordered() {
        let mut m = map(3);
        m.sections[1].range.end = m.sections[1].range.start;
        assert!(matches!(m.validate(), Err(ValidationError::EmptyRange(_))));

        let mut m = map(3);
        m.sections[0].range.end = pos(0, 15);
        assert!(matches!(m.validate(), Err(ValidationError::Overlap(_, _))));

        let mut m = map(3);
        m.sections[2].id = m.sections[0].id;
        assert!(matches!(m.validate(), Err(ValidationError::DuplicateId(_))));

        let mut m = map(3);
        m.sections[1].order = 7;
        assert_eq!(m.validate(), Err(ValidationError::OrderNotPermutation));
    }

    #[test]
    fn gaps_between_sections_are_allowed_and_reported() {
        let mut m = map(3);
        m.sections[1].range = ContentRange::new(pos(0, 12), pos(0, 20));
        assert!(m.validate().is_ok());
        assert_eq!(
            m.uncovered_gaps(),
            vec![ContentRange::new(pos(0, 10), pos(0, 12))]
        );
        assert!(map(3).uncovered_gaps().is_empty());
    }

    #[test]
    fn set_title_normalises_whitespace_and_keeps_detection() {
        let m = map(2);
        let id = ids(&m)[0];
        let n = m.set_title(id, "  A   new\ttitle ").expect("edit");
        let s = n.section(id).expect("section");
        assert_eq!(s.title(), "A new title");
        assert_eq!(s.detected.title, "Chapter 1");
        assert!(
            n.user_modified && !m.user_modified,
            "the original is untouched"
        );
        assert_eq!(m.set_title(id, "   "), Err(EditError::EmptyTitle));
    }

    #[test]
    fn set_number_parses_or_keeps_the_label() {
        let m = map(2);
        let id = ids(&m)[1];
        let n = m.set_number(id, "XII").expect("edit");
        assert_eq!(
            n.section(id).and_then(|s| s.number()).and_then(|x| x.value),
            Some(12.0)
        );
        let n = m.set_number(id, "Final").expect("edit");
        let num = n.section(id).and_then(|s| s.number()).expect("number");
        assert_eq!((num.label.as_str(), num.value), ("Final", None));
        assert_eq!(m.set_number(id, " "), Err(EditError::EmptyNumber));
    }

    #[test]
    fn set_kind_and_clear_override() {
        let m = map(2);
        let id = ids(&m)[0];
        let n = m
            .set_kind(id, SectionKind::Bonus)
            .expect("edit")
            .set_title(id, "Extra")
            .expect("edit");
        assert_eq!(n.section(id).map(|s| s.kind()), Some(SectionKind::Bonus));
        let n = n.clear_override(id, OverrideField::Kind).expect("clear");
        assert_eq!(n.section(id).map(|s| s.kind()), Some(SectionKind::Chapter));
        assert_eq!(n.section(id).map(|s| s.title()), Some("Extra"));
        let n = n.clear_override(id, OverrideField::All).expect("clear");
        assert!(!n.section(id).expect("section").is_edited());
    }

    #[test]
    fn unknown_ids_are_reported() {
        let m = map(1);
        let ghost = SectionId::new();
        assert_eq!(
            m.set_title(ghost, "x"),
            Err(EditError::SectionNotFound(ghost))
        );
        assert_eq!(
            m.set_selected(&[ghost], true),
            Err(EditError::SectionNotFound(ghost))
        );
        assert_eq!(
            EditError::SectionNotFound(ghost).code(),
            ErrorCode::SectionNotFound
        );
    }

    #[test]
    fn split_creates_a_second_section_right_after_the_first() {
        let m = map(3);
        let id = ids(&m)[1];
        let new_id = SectionId::new();
        let n = m.split_at(id, pos(0, 14), new_id, "fp-14").expect("split");
        assert_eq!(n.sections.len(), 4);
        let first = n.section(id).expect("first");
        let second = n.section(new_id).expect("second");
        assert_eq!(first.range, ContentRange::new(pos(0, 10), pos(0, 14)));
        assert_eq!(second.range, ContentRange::new(pos(0, 14), pos(0, 20)));
        assert_eq!((first.order, second.order), (1, 2));
        assert_eq!(
            n.section(ids(&m)[2]).map(|s| s.order),
            Some(3),
            "later sections shift down"
        );
        assert_eq!(second.start_fingerprint, "fp-14");
        assert_eq!(second.title(), "Chapter 2 (part 2)");
        assert_eq!(second.detected.evidence, vec![Evidence::UserSplit]);
        assert!(n.user_modified);
    }

    #[test]
    fn split_must_fall_strictly_inside() {
        let m = map(2);
        let id = ids(&m)[0];
        for p in [pos(0, 0), pos(0, 10), pos(0, 99), pos(1, 0)] {
            assert_eq!(
                m.split_at(id, p, SectionId::new(), ""),
                Err(EditError::SplitOutsideSection),
                "{p:?}"
            );
        }
    }

    #[test]
    fn split_can_cross_spine_items() {
        let mut m = map(1);
        m.sections[0].range = ContentRange::new(pos(0, 0), pos(2, 4));
        let n = m
            .split_at(m.sections[0].id, pos(1, 3), SectionId::new(), "f")
            .expect("split");
        assert_eq!(n.sections.len(), 2);
    }

    #[test]
    fn merge_joins_neighbours_in_either_argument_order() {
        let m = map(4);
        let v = ids(&m);
        for (a, b) in [(v[1], v[2]), (v[2], v[1])] {
            let n = m.merge(a, b).expect("merge");
            assert_eq!(n.sections.len(), 3);
            let kept = n.section(v[1]).expect("earlier section keeps its id");
            assert_eq!(kept.range, ContentRange::new(pos(0, 10), pos(0, 30)));
            assert!(n.section(v[2]).is_none());
            assert_eq!(
                n.sections.iter().map(|s| s.order).max(),
                Some(2),
                "orders are compacted"
            );
        }
    }

    #[test]
    fn merge_rejects_non_neighbours_and_self() {
        let m = map(4);
        let v = ids(&m);
        assert_eq!(m.merge(v[0], v[2]), Err(EditError::NotAdjacent));
        assert_eq!(m.merge(v[1], v[1]), Err(EditError::MergeSameSection));
    }

    #[test]
    fn merge_uses_reading_order_not_output_order() {
        let m = map(3);
        let v = ids(&m);
        // Output order: c3, c1, c2. c1 and c2 are still neighbours in the book.
        let m = m.reorder(&[v[2], v[0], v[1]]).expect("reorder");
        assert!(m.merge(v[0], v[1]).is_ok());
        assert_eq!(m.merge(v[0], v[2]), Err(EditError::NotAdjacent));
    }

    #[test]
    fn move_boundary_adjusts_the_touching_previous_section() {
        let m = map(3);
        let v = ids(&m);
        let n = m.move_boundary(v[1], pos(0, 13), "fp").expect("move");
        assert_eq!(n.section(v[0]).map(|s| s.range.end), Some(pos(0, 13)));
        assert_eq!(n.section(v[1]).map(|s| s.range.start), Some(pos(0, 13)));
        assert_eq!(
            n.section(v[1]).map(|s| s.start_fingerprint.as_str()),
            Some("fp")
        );
        let n = m
            .move_boundary(v[1], pos(0, 4), "fp")
            .expect("move earlier");
        assert_eq!(n.section(v[0]).map(|s| s.range.end), Some(pos(0, 4)));
    }

    #[test]
    fn move_boundary_rejects_results_that_break_the_map() {
        let m = map(3);
        let v = ids(&m);
        assert!(matches!(
            m.move_boundary(v[1], pos(0, 20), ""),
            Err(EditError::Invalid(ValidationError::EmptyRange(_)))
        ));
        assert!(matches!(
            m.move_boundary(v[1], pos(0, 0), ""),
            Err(EditError::Invalid(_))
        ));
        assert!(matches!(
            m.move_boundary(v[1], pos(0, 25), ""),
            Err(EditError::Invalid(_))
        ));
    }

    #[test]
    fn move_boundary_leaves_a_gap_when_the_previous_section_did_not_touch() {
        let mut m = map(2);
        m.sections[1].range.start = pos(0, 12);
        let n = m
            .move_boundary(m.sections[1].id, pos(0, 15), "")
            .expect("move");
        assert_eq!(
            n.sections[0].range.end,
            pos(0, 10),
            "an untouched neighbour stays put"
        );
    }

    #[test]
    fn first_section_can_move_its_start_forward() {
        let m = map(2);
        let n = m.move_boundary(ids(&m)[0], pos(0, 3), "").expect("move");
        assert_eq!(n.uncovered_gaps(), vec![]);
        assert_eq!(n.sections[0].range.start, pos(0, 3));
    }

    #[test]
    fn reorder_requires_an_exact_permutation() {
        let m = map(3);
        let v = ids(&m);
        let n = m.reorder(&[v[2], v[0], v[1]]).expect("reorder");
        assert_eq!(ids(&n), vec![v[2], v[0], v[1]]);
        assert_eq!(m.reorder(&[v[0], v[1]]), Err(EditError::NotAPermutation));
        assert_eq!(
            m.reorder(&[v[0], v[0], v[1]]),
            Err(EditError::NotAPermutation)
        );
        assert_eq!(
            m.reorder(&[v[0], v[1], SectionId::new()]),
            Err(EditError::NotAPermutation)
        );
    }

    #[test]
    fn selection_changes_are_not_structural() {
        let m = map(3);
        let v = ids(&m);
        let n = m.set_selected(&[v[0], v[2]], false).expect("select");
        assert_eq!(n.selected_sections().len(), 1);
        assert!(!n.user_modified);
    }

    #[test]
    fn default_selection_uses_effective_kinds() {
        let m = map(2);
        let id = ids(&m)[0];
        let m = m
            .set_kind(id, SectionKind::Copyright)
            .expect("edit")
            .with_default_selection();
        assert_eq!(m.selected_sections().len(), 1);
    }

    #[test]
    fn selected_sections_follow_output_order() {
        let m = map(3);
        let v = ids(&m);
        let m = m.reorder(&[v[2], v[0], v[1]]).expect("reorder");
        let got: Vec<_> = m.selected_sections().iter().map(|s| s.id).collect();
        assert_eq!(got, vec![v[2], v[0], v[1]]);
    }
}
