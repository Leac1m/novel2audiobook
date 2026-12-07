//! Selection operations and the summary line shown above the chapter table.

use std::fmt;

use crate::chapter_map::{ChapterMap, EditError};
use crate::ids::SectionId;
use crate::kind::SectionKind;
use crate::section::Section;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionOp {
    All,
    None,
    Invert,
    /// Select exactly the sections whose output order lies in `from_order..=to_order`
    /// (the arguments may be given in either order) and deselect the rest.
    Range {
        from_order: u32,
        to_order: u32,
    },
    /// Flip each listed section.
    Toggle(Vec<SectionId>),
    /// Set the selection of every section whose effective kind matches.
    ByKind(SectionKind, bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionSummary {
    pub count: usize,
    /// Label of the first and last selected section in output order.
    pub first: Option<String>,
    pub last: Option<String>,
    /// Places where consecutive selected numbers skip a value (for example 3 then 5).
    pub numbering_gaps: usize,
}

impl fmt::Display for SelectionSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Some(first), Some(last)) = (&self.first, &self.last) else {
            return f.write_str("No sections selected");
        };
        let noun = if self.count == 1 {
            "section"
        } else {
            "sections"
        };
        let span = if self.count == 1 {
            first.clone()
        } else {
            format!("{first} → {last}")
        };
        write!(f, "{span} ({} {noun}", self.count)?;
        if self.numbering_gaps > 0 {
            write!(f, ", numbering gaps: {}", self.numbering_gaps)?;
        }
        f.write_str(")")
    }
}

/// "Chapter 12" for numbered chapters, otherwise the effective title.
fn label(s: &Section) -> String {
    match (s.kind(), s.number()) {
        (SectionKind::Chapter, Some(n)) => format!("Chapter {}", n.label),
        _ => s.title().to_string(),
    }
}

impl ChapterMap {
    pub fn apply_selection(&self, op: &SelectionOp) -> Result<ChapterMap, EditError> {
        let all: Vec<SectionId> = self.sections.iter().map(|s| s.id).collect();
        let n = self.sections.len() as u32;
        let mut next = self.clone();
        match op {
            SelectionOp::All => next.sections.iter_mut().for_each(|s| s.selected = true),
            SelectionOp::None => next.sections.iter_mut().for_each(|s| s.selected = false),
            SelectionOp::Invert => next
                .sections
                .iter_mut()
                .for_each(|s| s.selected = !s.selected),
            SelectionOp::Range {
                from_order,
                to_order,
            } => {
                let (lo, hi) = (*from_order.min(to_order), *from_order.max(to_order));
                if hi >= n {
                    return Err(EditError::RangeOutOfBounds);
                }
                next.sections
                    .iter_mut()
                    .for_each(|s| s.selected = (lo..=hi).contains(&s.order));
            }
            SelectionOp::Toggle(ids) => {
                if let Some(&ghost) = ids.iter().find(|id| !all.contains(id)) {
                    return Err(EditError::SectionNotFound(ghost));
                }
                next.sections
                    .iter_mut()
                    .filter(|s| ids.contains(&s.id))
                    .for_each(|s| s.selected = !s.selected);
            }
            SelectionOp::ByKind(kind, value) => {
                next.sections
                    .iter_mut()
                    .filter(|s| s.kind() == *kind)
                    .for_each(|s| s.selected = *value);
            }
        }
        Ok(next)
    }

    pub fn selection_summary(&self) -> SelectionSummary {
        let chosen = self.selected_sections();
        let mut gaps = 0;
        let mut prev: Option<f64> = None;
        for s in &chosen {
            if let Some(v) = s.number().and_then(|n| n.value) {
                if prev.is_some_and(|p| v > p + 1.0 + 1e-9) {
                    gaps += 1;
                }
                prev = Some(v);
            }
        }
        SelectionSummary {
            count: chosen.len(),
            first: chosen.first().map(|s| label(s)),
            last: chosen.last().map(|s| label(s)),
            numbering_gaps: gaps,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chapter_map::test_support::{ids, map};

    fn selected(m: &ChapterMap) -> Vec<bool> {
        m.in_output_order().iter().map(|s| s.selected).collect()
    }

    #[test]
    fn all_none_and_invert() {
        let m = map(4);
        let none = m.apply_selection(&SelectionOp::None).expect("none");
        assert_eq!(selected(&none), vec![false; 4]);
        let inv = none
            .set_selected(&[ids(&m)[1]], true)
            .expect("one")
            .apply_selection(&SelectionOp::Invert)
            .expect("invert");
        assert_eq!(selected(&inv), vec![true, false, true, true]);
        assert_eq!(
            selected(&none.apply_selection(&SelectionOp::All).expect("all")),
            vec![true; 4]
        );
    }

    #[test]
    fn range_replaces_the_selection_and_accepts_either_order() {
        let m = map(6);
        let a = m
            .apply_selection(&SelectionOp::Range {
                from_order: 1,
                to_order: 3,
            })
            .expect("range");
        let b = m
            .apply_selection(&SelectionOp::Range {
                from_order: 3,
                to_order: 1,
            })
            .expect("range");
        assert_eq!(selected(&a), vec![false, true, true, true, false, false]);
        assert_eq!(a, b);
        assert_eq!(
            m.apply_selection(&SelectionOp::Range {
                from_order: 2,
                to_order: 6
            }),
            Err(EditError::RangeOutOfBounds)
        );
    }

    #[test]
    fn toggle_flips_only_the_listed_sections() {
        let m = map(3);
        let v = ids(&m);
        let t = m
            .apply_selection(&SelectionOp::Toggle(vec![v[0], v[2]]))
            .expect("toggle");
        assert_eq!(selected(&t), vec![false, true, false]);
        let ghost = SectionId::new();
        assert_eq!(
            m.apply_selection(&SelectionOp::Toggle(vec![ghost])),
            Err(EditError::SectionNotFound(ghost))
        );
    }

    #[test]
    fn by_kind_uses_effective_kinds() {
        let m = map(3);
        let v = ids(&m);
        let m = m.set_kind(v[1], SectionKind::Bonus).expect("kind");
        let n = m
            .apply_selection(&SelectionOp::ByKind(SectionKind::Bonus, false))
            .expect("by kind");
        assert_eq!(selected(&n), vec![true, false, true]);
    }

    #[test]
    fn selection_ops_do_not_mark_the_map_user_modified() {
        assert!(
            !map(3)
                .apply_selection(&SelectionOp::None)
                .expect("none")
                .user_modified
        );
    }

    #[test]
    fn summary_for_a_contiguous_range() {
        let m = map(10)
            .apply_selection(&SelectionOp::Range {
                from_order: 2,
                to_order: 6,
            })
            .expect("range");
        let s = m.selection_summary();
        assert_eq!(s.to_string(), "Chapter 3 → Chapter 7 (5 sections)");
        assert_eq!(s.numbering_gaps, 0);
    }

    #[test]
    fn summary_reports_numbering_gaps() {
        let m = map(10);
        let v = ids(&m);
        // Select chapters 1, 2, 3, 5, 6, 10 -> gaps at 3->5 and 6->10.
        let m = m
            .apply_selection(&SelectionOp::None)
            .expect("none")
            .set_selected(&[v[0], v[1], v[2], v[4], v[5], v[9]], true)
            .expect("select");
        let s = m.selection_summary();
        assert_eq!(s.numbering_gaps, 2);
        assert_eq!(
            s.to_string(),
            "Chapter 1 → Chapter 10 (6 sections, numbering gaps: 2)"
        );
    }

    #[test]
    fn decimal_and_repeated_numbers_are_not_gaps() {
        let m = map(3);
        let v = ids(&m);
        let m = m
            .set_number(v[1], "1.5")
            .expect("n")
            .set_number(v[2], "2")
            .expect("n");
        assert_eq!(m.selection_summary().numbering_gaps, 0);
    }

    #[test]
    fn summary_for_one_or_no_sections() {
        let m = map(3);
        let none = m.apply_selection(&SelectionOp::None).expect("none");
        assert_eq!(none.selection_summary().to_string(), "No sections selected");
        let one = none.set_selected(&[ids(&m)[1]], true).expect("select");
        assert_eq!(one.selection_summary().to_string(), "Chapter 2 (1 section)");
    }

    #[test]
    fn unnumbered_sections_use_their_title() {
        let m = map(2);
        let v = ids(&m);
        let m = m
            .set_kind(v[0], SectionKind::Prologue)
            .expect("kind")
            .set_title(v[0], "Prologue")
            .expect("title");
        assert_eq!(m.selection_summary().first.as_deref(), Some("Prologue"));
    }
}
