//! A 3,000-chapter book: import, detection, editing and selection stay responsive and correct.
#![allow(clippy::expect_used)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use n2a_app::dto::{ChapterEditDto, SelectionOpDto};
use n2a_app::events::NullSink;
use n2a_app::service::AppService;
use n2a_store::{AppDirs, Store};
use n2a_testkit::epub::{NavPoint, NavSpec, chapter_xhtml, paragraphs};
use n2a_testkit::{EpubBuilder, EpubVersion};

const N: usize = 3000;

fn big_book(path: &std::path::Path) {
    let mut b = EpubBuilder::new(EpubVersion::V3)
        .title("Endless Saga")
        .author("Ada Example");
    let mut nav = Vec::new();
    for i in 1..=N {
        let title = format!("Chapter {i}: Part {i}");
        b = b.chapter(
            &format!("c{i}.xhtml"),
            chapter_xhtml(Some(&title), &paragraphs(i, 3)),
        );
        nav.push(NavPoint::new(title, format!("c{i}.xhtml")));
    }
    b.nav(NavSpec::Nav(nav)).write_to(path).expect("epub");
}

#[test]
fn three_thousand_chapters_import_edit_and_select_quickly() {
    let t = tempfile::tempdir().expect("dir");
    let epub = t.path().join("big.epub");
    big_book(&epub);
    let s = AppService::new(
        Store::open(AppDirs::at(t.path().join("data"))).expect("store"),
        Arc::new(NullSink),
    );

    let t0 = Instant::now();
    let r = s.import_epub(&epub, false).expect("import");
    let import = t0.elapsed();
    let m = s.get_chapter_map(&r.book.id).expect("map");
    assert_eq!(m.sections.len(), N);
    // Numbers come from the titles, in order, with no gaps.
    assert_eq!(m.sections[0].number.as_deref(), Some("1"));
    assert_eq!(m.sections[N - 1].number.as_deref(), Some("3000"));
    assert!(
        m.sections.iter().all(|s| s.warnings.is_empty()),
        "no spurious warnings"
    );
    assert!(import < Duration::from_secs(60), "import took {import:?}");

    let t1 = Instant::now();
    let m = s
        .apply_selection(
            &r.book.id,
            SelectionOpDto::Range {
                from_order: 350,
                to_order: 499,
            },
        )
        .expect("range");
    assert_eq!(m.sections.iter().filter(|s| s.selected).count(), 150);
    let id = m.sections[1000].id.clone();
    s.edit_chapter_map(
        &r.book.id,
        ChapterEditDto::SetTitle {
            section_id: id,
            title: "Renamed".into(),
        },
    )
    .expect("rename");
    let edits = t1.elapsed();
    assert!(
        edits < Duration::from_secs(30),
        "a selection and an edit took {edits:?}"
    );
    eprintln!("3000 chapters: import {import:?}, select + edit {edits:?}");
}
