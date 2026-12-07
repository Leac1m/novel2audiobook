//! Chapter maps and their sections (SET-06).

use n2a_core::{
    BookId, ChapterMap, ChapterNumber, ContentPos, ContentRange, Detected, Overrides, Section,
    SectionId, SectionKind, SectionWarning,
};
use rusqlite::{OptionalExtension, Row, params};

use crate::db::Store;
use crate::error::{Result, StoreError};
use crate::now_unix;

fn bad(what: &str, e: impl std::fmt::Display) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        0,
        rusqlite::types::Type::Text,
        format!("{what}: {e}").into(),
    )
}

fn json_opt<T: serde::de::DeserializeOwned>(
    what: &str,
    v: Option<String>,
) -> rusqlite::Result<Option<T>> {
    v.map(|s| serde_json::from_str(&s))
        .transpose()
        .map_err(|e| bad(what, e))
}

fn row_to_section(r: &Row<'_>) -> rusqlite::Result<Section> {
    let id: String = r.get(0)?;
    let detected: String = r.get(7)?;
    let warnings: String = r.get(12)?;
    Ok(Section {
        id: SectionId::parse(&id).ok_or_else(|| bad("section id", &id))?,
        order: r.get(1)?,
        range: ContentRange::new(
            ContentPos::new(r.get(2)?, r.get(3)?),
            ContentPos::new(r.get(4)?, r.get(5)?),
        ),
        start_fingerprint: r.get(6)?,
        detected: serde_json::from_str::<Detected>(&detected).map_err(|e| bad("detected", e))?,
        overrides: Overrides {
            title: r.get(8)?,
            number: json_opt::<ChapterNumber>("number_override", r.get(9)?)?,
            kind: json_opt::<SectionKind>("kind_override", r.get(10)?)?,
        },
        selected: r.get::<_, i64>(11)? != 0,
        warnings: serde_json::from_str::<Vec<SectionWarning>>(&warnings)
            .map_err(|e| bad("warnings", e))?,
    })
}

impl Store {
    /// Replace the book's chapter map (header and every section) in one transaction.
    pub fn save_chapter_map(&self, map: &ChapterMap) -> Result<()> {
        map.validate()
            .map_err(|e| StoreError::InvalidData(e.to_string()))?;
        let book = map.book_id.to_string();
        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO chapter_maps (book_id, detector_version, linearizer_version, user_modified, updated_at) \
                 VALUES (?1,?2,?3,?4,?5) ON CONFLICT(book_id) DO UPDATE SET \
                 detector_version = excluded.detector_version, linearizer_version = excluded.linearizer_version, \
                 user_modified = excluded.user_modified, updated_at = excluded.updated_at",
                params![book, map.detector_version, map.linearizer_version, map.user_modified as i64, now_unix()],
            )?;
            tx.execute("DELETE FROM sections WHERE book_id = ?1", params![book])?;
            let mut ins = tx.prepare(
                "INSERT INTO sections (id, book_id, ord, start_spine, start_block, end_spine, end_block, \
                 start_fingerprint, detected, title_override, number_override, kind_override, selected, warnings) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            )?;
            for s in &map.sections {
                ins.execute(params![
                    s.id.to_string(),
                    book,
                    s.order,
                    s.range.start.spine_index,
                    s.range.start.block_index,
                    s.range.end.spine_index,
                    s.range.end.block_index,
                    s.start_fingerprint,
                    serde_json::to_string(&s.detected)?,
                    s.overrides.title,
                    s.overrides.number.as_ref().map(serde_json::to_string).transpose()?,
                    s.overrides.kind.as_ref().map(serde_json::to_string).transpose()?,
                    s.selected as i64,
                    serde_json::to_string(&s.warnings)?,
                ])?;
            }
            Ok(())
        })
    }

    pub fn load_chapter_map(&self, book: BookId) -> Result<Option<ChapterMap>> {
        self.with_conn(|c| {
            let header = c
                .query_row(
                    "SELECT detector_version, linearizer_version, user_modified FROM chapter_maps WHERE book_id = ?1",
                    params![book.to_string()],
                    |r| Ok((r.get::<_, u32>(0)?, r.get::<_, u32>(1)?, r.get::<_, i64>(2)? != 0)),
                )
                .optional()?;
            let Some((detector_version, linearizer_version, user_modified)) = header else {
                return Ok(None);
            };
            let mut st = c.prepare(
                "SELECT id, ord, start_spine, start_block, end_spine, end_block, start_fingerprint, detected, \
                 title_override, number_override, kind_override, selected, warnings \
                 FROM sections WHERE book_id = ?1 ORDER BY ord",
            )?;
            let sections = st.query_map(params![book.to_string()], row_to_section)?.collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(Some(ChapterMap { book_id: book, sections, detector_version, linearizer_version, user_modified }))
        })
    }

    /// Persist only the selection flags (cheap, used when the user ticks chapters).
    pub fn save_selection(&self, book: BookId, selected: &[(SectionId, bool)]) -> Result<()> {
        self.with_tx(|tx| {
            let mut up =
                tx.prepare("UPDATE sections SET selected = ?1 WHERE id = ?2 AND book_id = ?3")?;
            for (id, sel) in selected {
                let n = up.execute(params![*sel as i64, id.to_string(), book.to_string()])?;
                if n == 0 {
                    return Err(StoreError::NotFound(format!("section {id}")));
                }
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::books::test_support::{sample_book, temp_store};
    use n2a_core::{Confidence, Evidence};

    fn map_for(book: BookId) -> ChapterMap {
        let mut sections = Vec::new();
        for i in 0..4u32 {
            let mut d = Detected::new(format!("Chapter {}", i + 1), SectionKind::Chapter);
            d.number = ChapterNumber::parse(&(i + 1).to_string());
            d.confidence = Confidence::High;
            d.evidence = vec![Evidence::TocEntry, Evidence::Pattern("chapter-n".into())];
            d.toc_label = Some(format!("Ch {}", i + 1));
            let mut s = Section::new(
                i,
                ContentRange::new(ContentPos::new(i, 0), ContentPos::new(i + 1, 0)),
                d,
            );
            s.start_fingerprint = format!("fp{i}");
            s.warnings = vec![SectionWarning::NumberGap {
                after: "2".into(),
                before: "4".into(),
            }];
            sections.push(s);
        }
        ChapterMap::new(book, sections, 3, 2).expect("map")
    }

    #[test]
    fn missing_map_is_none() {
        let (_t, s) = temp_store();
        assert_eq!(s.load_chapter_map(BookId::new()).expect("load"), None);
    }

    #[test]
    fn full_round_trip_including_overrides_and_edits() {
        let (_t, s) = temp_store();
        let b = sample_book("m");
        s.insert_book(&b).expect("book");
        let map = map_for(b.id);
        let ids: Vec<_> = map.sections.iter().map(|x| x.id).collect();
        let map = map
            .set_title(ids[1], "Renamed")
            .expect("title")
            .set_number(ids[1], "XII")
            .expect("number")
            .set_kind(ids[2], SectionKind::Bonus)
            .expect("kind")
            .set_selected(&[ids[3]], false)
            .expect("sel")
            .reorder(&[ids[3], ids[0], ids[1], ids[2]])
            .expect("reorder");
        s.save_chapter_map(&map).expect("save");
        let loaded = s.load_chapter_map(b.id).expect("load").expect("some");
        assert_eq!(loaded.sections, {
            let mut v = map.sections.clone();
            v.sort_by_key(|x| x.order);
            v
        });
        assert_eq!(
            (
                loaded.detector_version,
                loaded.linearizer_version,
                loaded.user_modified
            ),
            (3, 2, true)
        );
        assert_eq!(loaded.validate(), Ok(()));
    }

    #[test]
    fn saving_again_replaces_the_sections() {
        let (_t, s) = temp_store();
        let b = sample_book("m2");
        s.insert_book(&b).expect("book");
        let map = map_for(b.id);
        s.save_chapter_map(&map).expect("save");
        let ids: Vec<_> = map.sections.iter().map(|x| x.id).collect();
        let merged = map.merge(ids[0], ids[1]).expect("merge");
        s.save_chapter_map(&merged).expect("save again");
        let loaded = s.load_chapter_map(b.id).expect("load").expect("some");
        assert_eq!(loaded.sections.len(), 3);
        assert!(loaded.section(ids[1]).is_none());
    }

    #[test]
    fn an_invalid_map_is_rejected_before_writing() {
        let (_t, s) = temp_store();
        let b = sample_book("m3");
        s.insert_book(&b).expect("book");
        let mut map = map_for(b.id);
        map.sections[1].range = ContentRange::new(ContentPos::new(0, 0), ContentPos::new(9, 0));
        assert!(matches!(
            s.save_chapter_map(&map),
            Err(StoreError::InvalidData(_))
        ));
        assert_eq!(s.load_chapter_map(b.id).expect("load"), None);
    }

    #[test]
    fn map_requires_an_existing_book() {
        let (_t, s) = temp_store();
        assert!(
            s.save_chapter_map(&map_for(BookId::new())).is_err(),
            "foreign key"
        );
    }

    #[test]
    fn selection_updates_only_the_flags() {
        let (_t, s) = temp_store();
        let b = sample_book("m4");
        s.insert_book(&b).expect("book");
        let map = map_for(b.id);
        s.save_chapter_map(&map).expect("save");
        let id = map.sections[2].id;
        s.save_selection(b.id, &[(id, false)]).expect("selection");
        let loaded = s.load_chapter_map(b.id).expect("load").expect("some");
        assert!(!loaded.section(id).expect("section").selected);
        assert!(
            loaded
                .sections
                .iter()
                .filter(|x| x.id != id)
                .all(|x| x.selected)
        );
        assert!(matches!(
            s.save_selection(b.id, &[(SectionId::new(), true)]),
            Err(StoreError::NotFound(_))
        ));
    }

    #[test]
    fn deleting_the_book_cascades_to_the_map() {
        let (_t, s) = temp_store();
        let b = sample_book("m5");
        s.insert_book(&b).expect("book");
        s.save_chapter_map(&map_for(b.id)).expect("save");
        s.delete_book(b.id).expect("delete");
        assert_eq!(s.load_chapter_map(b.id).expect("load"), None);
        let n: i64 = s
            .with_conn(|c| Ok(c.query_row("SELECT count(*) FROM sections", [], |r| r.get(0))?))
            .expect("count");
        assert_eq!(n, 0);
    }
}
