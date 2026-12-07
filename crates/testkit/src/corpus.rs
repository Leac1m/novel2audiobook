//! Named EPUB fixtures covering roadmap §5.1 / M2. Generated in code, so they are
//! copyright-free and reviewable. Build one lazily with [`Fixture::bytes`].

use crate::epub::{
    EpubBuilder, EpubVersion, NavPoint, NavSpec, chapter_xhtml, paragraphs, wrap_xhtml, xml_escape,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixtureKind {
    /// A valid EPUB that readers (and `epubcheck`) accept.
    Valid,
    /// Deliberately broken; the importer must reject it or degrade gracefully.
    Broken,
}

#[derive(Clone, Copy)]
pub struct Fixture {
    pub name: &'static str,
    pub description: &'static str,
    pub kind: FixtureKind,
    build: fn() -> Vec<u8>,
}

impl Fixture {
    pub fn bytes(&self) -> Vec<u8> {
        (self.build)()
    }
}

impl std::fmt::Debug for Fixture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Fixture({})", self.name)
    }
}

const fn valid(name: &'static str, description: &'static str, build: fn() -> Vec<u8>) -> Fixture {
    Fixture {
        name,
        description,
        kind: FixtureKind::Valid,
        build,
    }
}
const fn broken(name: &'static str, description: &'static str, build: fn() -> Vec<u8>) -> Fixture {
    Fixture {
        name,
        description,
        kind: FixtureKind::Broken,
        build,
    }
}

/// Every fixture, in a stable order.
pub fn corpus() -> Vec<Fixture> {
    vec![
        valid(
            "epub3_basic",
            "EPUB 3, nav document, cover, three chapters",
            epub3_basic,
        ),
        valid("epub2_ncx", "EPUB 2 with toc.ncx and cover", epub2_ncx),
        valid(
            "mismatched_filenames",
            "files ch001..ch341 hold Chapter 1 and Chapters 11..350; numbering must come from titles",
            mismatched_filenames,
        ),
        valid(
            "fragment_toc",
            "one XHTML file, TOC entries point at #fragments",
            fragment_toc,
        ),
        valid(
            "multi_chapters_per_file",
            "three files holding two chapters each, no fragments",
            multi_chapters_per_file,
        ),
        valid(
            "chapter_spanning_files",
            "Chapter 2 continues over three spine documents",
            chapter_spanning_files,
        ),
        valid(
            "missing_toc",
            "no nav and no NCX; headings are the only signal",
            missing_toc,
        ),
        valid(
            "incomplete_toc",
            "nav lists only some of the chapters in the spine",
            incomplete_toc,
        ),
        valid(
            "front_back_matter",
            "cover page, copyright, dedication, prologue, chapters, epilogue, author note, bonus",
            front_back_matter,
        ),
        valid(
            "noncontiguous_numbering",
            "chapters 1, 2, 3, 5, 6, 10, 10.5, 11 with a gap and a decimal",
            noncontiguous_numbering,
        ),
        valid(
            "duplicate_titles",
            "several chapters share the same title",
            duplicate_titles,
        ),
        valid(
            "nav_non_chapter_entries",
            "nav includes Cover, Contents, Copyright and a landmarks list",
            nav_non_chapter_entries,
        ),
        valid(
            "cjk_numbering",
            "chapter headings numbered 第一章, 第二章, 第十章 with a CJK language",
            cjk_numbering,
        ),
        valid(
            "very_long_chapter",
            "one chapter with 4,000 paragraphs",
            very_long_chapter,
        ),
        valid(
            "linear_no",
            "a spine document marked linear=\"no\"",
            linear_no,
        ),
        valid(
            "empty_document",
            "a valid EPUB with an empty XHTML body among the chapters",
            empty_document,
        ),
        valid(
            "unusual_paragraphs",
            "br-separated lines, nested divs, inline markup, entities, hr scene breaks",
            unusual_paragraphs,
        ),
        broken(
            "malformed_xhtml",
            "a chapter whose XHTML is not well-formed",
            malformed_xhtml,
        ),
        broken(
            "missing_nav_targets",
            "nav points at documents and fragments that do not exist",
            missing_nav_targets,
        ),
        broken(
            "bad_manifest_paths",
            "the manifest lists a file absent from the archive",
            bad_manifest_paths,
        ),
        broken(
            "path_traversal",
            "an archive entry named ../../evil.txt",
            path_traversal,
        ),
        broken(
            "zip_bomb",
            "a 256 MiB entry that deflates to about 256 KiB",
            zip_bomb,
        ),
        broken("not_a_zip", "plain text with an .epub extension", not_a_zip),
    ]
}

fn ch(n: usize, title: &str) -> String {
    chapter_xhtml(Some(title), &paragraphs(n, 4))
}

fn epub3_basic() -> Vec<u8> {
    let nav = vec![
        NavPoint::new("Chapter 1: The Beginning", "c1.xhtml"),
        NavPoint::new("Chapter 2: The Middle", "c2.xhtml"),
        NavPoint::new("Chapter 3: The End", "c3.xhtml"),
    ];
    EpubBuilder::new(EpubVersion::V3)
        .title("Basic Book")
        .author("Ada Example")
        .with_cover()
        .chapter("c1.xhtml", ch(1, "Chapter 1: The Beginning"))
        .chapter("c2.xhtml", ch(2, "Chapter 2: The Middle"))
        .chapter("c3.xhtml", ch(3, "Chapter 3: The End"))
        .nav(NavSpec::Nav(nav))
        .build()
}

fn epub2_ncx() -> Vec<u8> {
    let nav = vec![
        NavPoint::new("Chapter 1", "c1.xhtml"),
        NavPoint::new("Chapter 2", "c2.xhtml"),
    ];
    EpubBuilder::new(EpubVersion::V2)
        .title("NCX Book")
        .with_cover()
        .chapter("c1.xhtml", ch(1, "Chapter 1"))
        .chapter("c2.xhtml", ch(2, "Chapter 2"))
        .nav(NavSpec::Ncx(nav))
        .build()
}

fn mismatched_filenames() -> Vec<u8> {
    // 341 files: ch001 holds Chapter 1, ch002..ch341 hold Chapters 11..350.
    let mut b = EpubBuilder::new(EpubVersion::V3).title("Mismatched Names");
    let mut nav = Vec::new();
    for i in 1..=341usize {
        let number = if i == 1 { 1 } else { i + 9 };
        let title = format!("Chapter {number}: Part {number}");
        let href = format!("ch{i:03}.xhtml");
        b = b.chapter(&href, chapter_xhtml(Some(&title), &paragraphs(number, 2)));
        nav.push(NavPoint::new(title, href));
    }
    b.nav(NavSpec::Nav(nav)).build()
}

fn fragment_toc() -> Vec<u8> {
    let mut body = String::new();
    let mut nav = Vec::new();
    for n in 1..=5usize {
        body.push_str(&format!("<h2 id=\"c{n}\">Chapter {n}</h2>\n"));
        for p in paragraphs(n, 3) {
            body.push_str(&format!("<p>{}</p>\n", xml_escape(&p)));
        }
        nav.push(NavPoint::new(
            format!("Chapter {n}"),
            format!("book.xhtml#c{n}"),
        ));
    }
    EpubBuilder::new(EpubVersion::V3)
        .title("Fragments")
        .chapter("book.xhtml", wrap_xhtml("Book", &body))
        .nav(NavSpec::Nav(nav))
        .build()
}

fn multi_chapters_per_file() -> Vec<u8> {
    let mut b = EpubBuilder::new(EpubVersion::V2).title("Two Per File");
    let mut nav = Vec::new();
    for f in 0..3usize {
        let mut body = String::new();
        for k in 0..2usize {
            let n = f * 2 + k + 1;
            body.push_str(&format!("<h2>Chapter {n}</h2>\n"));
            for p in paragraphs(n, 2) {
                body.push_str(&format!("<p>{}</p>\n", xml_escape(&p)));
            }
        }
        let href = format!("part{}.xhtml", f + 1);
        b = b.chapter(&href, wrap_xhtml("Part", &body));
        // The nav only references the first chapter of each file, so the detector must
        // find the second chapter from the heading.
        nav.push(NavPoint::new(format!("Chapter {}", f * 2 + 1), href));
    }
    b.nav(NavSpec::Ncx(nav)).build()
}

fn chapter_spanning_files() -> Vec<u8> {
    let nav = vec![
        NavPoint::new("Chapter 1", "c1.xhtml"),
        NavPoint::new("Chapter 2", "c2a.xhtml"),
        NavPoint::new("Chapter 3", "c3.xhtml"),
    ];
    EpubBuilder::new(EpubVersion::V3)
        .title("Spanning")
        .chapter("c1.xhtml", ch(1, "Chapter 1"))
        .chapter("c2a.xhtml", ch(2, "Chapter 2"))
        .chapter("c2b.xhtml", chapter_xhtml(None, &paragraphs(22, 3)))
        .chapter("c2c.xhtml", chapter_xhtml(None, &paragraphs(23, 3)))
        .chapter("c3.xhtml", ch(3, "Chapter 3"))
        .nav(NavSpec::Nav(nav))
        .build()
}

fn missing_toc() -> Vec<u8> {
    EpubBuilder::new(EpubVersion::V3)
        .title("No TOC")
        .chapter("a.xhtml", ch(1, "Chapter 1"))
        .chapter("b.xhtml", ch(2, "Chapter 2"))
        .chapter("c.xhtml", ch(3, "Chapter 3"))
        .build()
}

fn incomplete_toc() -> Vec<u8> {
    let mut b = EpubBuilder::new(EpubVersion::V3).title("Incomplete TOC");
    for n in 1..=6usize {
        b = b.chapter(&format!("c{n}.xhtml"), ch(n, &format!("Chapter {n}")));
    }
    b.nav(NavSpec::Nav(vec![
        NavPoint::new("Chapter 1", "c1.xhtml"),
        NavPoint::new("Chapter 4", "c4.xhtml"),
    ]))
    .build()
}

fn front_back_matter() -> Vec<u8> {
    let docs: Vec<(&str, &str)> = vec![
        ("cover.xhtml", "Cover"),
        ("copyright.xhtml", "Copyright"),
        ("dedication.xhtml", "Dedication"),
        ("prologue.xhtml", "Prologue"),
        ("c1.xhtml", "Chapter 1"),
        ("c2.xhtml", "Chapter 2"),
        ("epilogue.xhtml", "Epilogue"),
        ("note.xhtml", "Author's Note"),
        ("bonus.xhtml", "Bonus Chapter: The Lost Scene"),
    ];
    let mut b = EpubBuilder::new(EpubVersion::V3).title("Matter");
    let mut nav = Vec::new();
    for (i, (href, title)) in docs.iter().enumerate() {
        b = b.chapter(href, ch(i, title));
        nav.push(NavPoint::new(*title, *href));
    }
    b.nav(NavSpec::Nav(nav)).build()
}

fn noncontiguous_numbering() -> Vec<u8> {
    let titles = [
        "Chapter 1",
        "Chapter 2",
        "Chapter 3",
        "Chapter 5",
        "Chapter 6",
        "Chapter 10",
        "Chapter 10.5",
        "Chapter 11",
    ];
    let mut b = EpubBuilder::new(EpubVersion::V3).title("Gaps");
    let mut nav = Vec::new();
    for (i, t) in titles.iter().enumerate() {
        let href = format!("f{i}.xhtml");
        b = b.chapter(&href, ch(i, t));
        nav.push(NavPoint::new(*t, href));
    }
    b.nav(NavSpec::Nav(nav)).build()
}

fn duplicate_titles() -> Vec<u8> {
    let mut b = EpubBuilder::new(EpubVersion::V3).title("Duplicates");
    let mut nav = Vec::new();
    for i in 0..5usize {
        let title = if i % 2 == 0 { "Interlude" } else { "The Road" };
        let href = format!("d{i}.xhtml");
        b = b.chapter(&href, ch(i, title));
        nav.push(NavPoint::new(title, href));
    }
    b.nav(NavSpec::Nav(nav)).build()
}

fn nav_non_chapter_entries() -> Vec<u8> {
    let nav = vec![
        NavPoint::new("Cover", "cover.xhtml"),
        NavPoint::new("Contents", "toc.xhtml"),
        NavPoint::new("Copyright", "copyright.xhtml"),
        NavPoint::new("Start Reading", "c1.xhtml"),
        NavPoint::new("Chapter 1", "c1.xhtml"),
        NavPoint::new("Chapter 2", "c2.xhtml"),
        NavPoint::new("About the Author", "about.xhtml"),
    ];
    EpubBuilder::new(EpubVersion::V3)
        .title("Nav Noise")
        .chapter("cover.xhtml", ch(0, "Cover"))
        .chapter("toc.xhtml", ch(0, "Contents"))
        .chapter("copyright.xhtml", ch(0, "Copyright"))
        .chapter("c1.xhtml", ch(1, "Chapter 1"))
        .chapter("c2.xhtml", ch(2, "Chapter 2"))
        .chapter("about.xhtml", ch(0, "About the Author"))
        .nav(NavSpec::Nav(nav))
        .build()
}

fn cjk_numbering() -> Vec<u8> {
    let titles = ["第一章 开始", "第二章 旅途", "第十章 终点"];
    let mut b = EpubBuilder::new(EpubVersion::V3)
        .title("中文小说")
        .language("zh");
    let mut nav = Vec::new();
    for (i, t) in titles.iter().enumerate() {
        let href = format!("z{i}.xhtml");
        b = b.chapter(
            &href,
            chapter_xhtml(Some(t), &["这是第一段。这是第二句话。".to_string()]),
        );
        nav.push(NavPoint::new(*t, href));
    }
    b.nav(NavSpec::Nav(nav)).build()
}

fn very_long_chapter() -> Vec<u8> {
    EpubBuilder::new(EpubVersion::V3)
        .title("Long")
        .chapter(
            "long.xhtml",
            chapter_xhtml(Some("Chapter 1: The Long One"), &paragraphs(1, 4000)),
        )
        .nav(NavSpec::Nav(vec![NavPoint::new(
            "Chapter 1: The Long One",
            "long.xhtml",
        )]))
        .build()
}

fn linear_no() -> Vec<u8> {
    EpubBuilder::new(EpubVersion::V3)
        .title("Linear No")
        .chapter("c1.xhtml", ch(1, "Chapter 1"))
        .document("notes.xhtml", ch(0, "Notes"), true, false)
        .chapter("c2.xhtml", ch(2, "Chapter 2"))
        .nav(NavSpec::Nav(vec![
            NavPoint::new("Chapter 1", "c1.xhtml"),
            NavPoint::new("Chapter 2", "c2.xhtml"),
        ]))
        .build()
}

fn empty_document() -> Vec<u8> {
    EpubBuilder::new(EpubVersion::V3)
        .title("Empty Doc")
        .chapter("c1.xhtml", ch(1, "Chapter 1"))
        .chapter("blank.xhtml", wrap_xhtml("Blank", ""))
        .chapter("c2.xhtml", ch(2, "Chapter 2"))
        .nav(NavSpec::Nav(vec![
            NavPoint::new("Chapter 1", "c1.xhtml"),
            NavPoint::new("Chapter 2", "c2.xhtml"),
        ]))
        .build()
}

fn unusual_paragraphs() -> Vec<u8> {
    let body = "<h2>Chapter 1</h2>\n\
        <div><div><p>Nested   div   paragraph with <em>emphasis</em> and <b>bold</b>.</p></div></div>\n\
        <p>Line one<br/>Line two<br />Line three</p>\n\
        <p>Entities: caf&#233; &amp; cr&#232;me &#8212; &quot;quoted&quot;&#160;text.</p>\n\
        <hr/>\n<p>After a scene break.</p>\n\
        <p>   </p>\n<p>Ruby: <ruby>漢<rt>kan</rt></ruby> and a footnote<sup>1</sup>.</p>\n\
        <p>Tab\tseparated\tand   multiple   spaces.</p>\n";
    EpubBuilder::new(EpubVersion::V3)
        .title("Unusual")
        .chapter("u.xhtml", wrap_xhtml("Unusual", body))
        .nav(NavSpec::Nav(vec![NavPoint::new("Chapter 1", "u.xhtml")]))
        .build()
}

fn malformed_xhtml() -> Vec<u8> {
    EpubBuilder::new(EpubVersion::V3)
        .title("Malformed")
        .chapter("c1.xhtml", ch(1, "Chapter 1"))
        .chapter(
            "bad.xhtml",
            "<html><body><h2>Chapter 2</h2><p>Unclosed <b>bold<p>Overlap</b></i>&bogus; <</body>",
        )
        .chapter("c3.xhtml", ch(3, "Chapter 3"))
        .nav(NavSpec::Nav(vec![
            NavPoint::new("Chapter 1", "c1.xhtml"),
            NavPoint::new("Chapter 2", "bad.xhtml"),
            NavPoint::new("Chapter 3", "c3.xhtml"),
        ]))
        .build()
}

fn missing_nav_targets() -> Vec<u8> {
    EpubBuilder::new(EpubVersion::V3)
        .title("Dangling Nav")
        .chapter("c1.xhtml", ch(1, "Chapter 1"))
        .nav(NavSpec::Nav(vec![
            NavPoint::new("Chapter 1", "c1.xhtml"),
            NavPoint::new("Ghost", "ghost.xhtml"),
            NavPoint::new("Bad fragment", "c1.xhtml#nope"),
        ]))
        .build()
}

fn bad_manifest_paths() -> Vec<u8> {
    EpubBuilder::new(EpubVersion::V3)
        .title("Bad Manifest")
        .chapter("c1.xhtml", ch(1, "Chapter 1"))
        .missing_document("not-in-archive.xhtml")
        .nav(NavSpec::Nav(vec![NavPoint::new("Chapter 1", "c1.xhtml")]))
        .build()
}

fn path_traversal() -> Vec<u8> {
    EpubBuilder::new(EpubVersion::V3)
        .title("Traversal")
        .chapter("c1.xhtml", ch(1, "Chapter 1"))
        .raw_entry("../../evil.txt", b"should never be written".to_vec())
        .raw_entry("OEBPS/../../escape.xhtml", b"<html/>".to_vec())
        .nav(NavSpec::Nav(vec![NavPoint::new("Chapter 1", "c1.xhtml")]))
        .build()
}

fn zip_bomb() -> Vec<u8> {
    // 256 MiB of zeros in 1 MiB chunks; deflate shrinks it to about 256 KiB.
    use std::io::{Cursor, Write};
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let o =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let _ = zip.start_file("mimetype", o);
    let _ = zip.write_all(b"application/epub+zip");
    let d = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .large_file(true);
    let _ = zip.start_file("OEBPS/bomb.xhtml", d);
    let chunk = vec![0u8; 1 << 20];
    for _ in 0..256 {
        let _ = zip.write_all(&chunk);
    }
    zip.finish().map(Cursor::into_inner).unwrap_or_default()
}

fn not_a_zip() -> Vec<u8> {
    b"This is not an EPUB. It is plain text.\n".to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::io::{Cursor, Read};

    #[test]
    fn names_are_unique_and_every_fixture_builds() {
        let all = corpus();
        let names: HashSet<_> = all.iter().map(|f| f.name).collect();
        assert_eq!(names.len(), all.len());
        for f in &all {
            assert!(!f.bytes().is_empty(), "{} is empty", f.name);
        }
    }

    #[test]
    fn valid_fixtures_are_zips_with_container_and_opf() {
        for f in corpus().iter().filter(|f| f.kind == FixtureKind::Valid) {
            let mut z = zip::ZipArchive::new(Cursor::new(f.bytes()))
                .unwrap_or_else(|e| panic!("{}: {e}", f.name));
            assert!(z.by_name("META-INF/container.xml").is_ok(), "{}", f.name);
            assert!(z.by_name("OEBPS/content.opf").is_ok(), "{}", f.name);
        }
    }

    #[test]
    fn mismatched_filenames_shape() {
        let bytes = (corpus()
            .into_iter()
            .find(|f| f.name == "mismatched_filenames")
            .expect("fixture"))
        .bytes();
        let mut z = zip::ZipArchive::new(Cursor::new(bytes)).expect("zip");
        let mut first = String::new();
        z.by_name("OEBPS/ch001.xhtml")
            .expect("ch001")
            .read_to_string(&mut first)
            .expect("read");
        assert!(first.contains("Chapter 1:"));
        let mut second = String::new();
        z.by_name("OEBPS/ch002.xhtml")
            .expect("ch002")
            .read_to_string(&mut second)
            .expect("read");
        assert!(second.contains("Chapter 11:"), "{second}");
        let mut last = String::new();
        z.by_name("OEBPS/ch341.xhtml")
            .expect("ch341")
            .read_to_string(&mut last)
            .expect("read");
        assert!(last.contains("Chapter 350:"));
    }

    #[test]
    fn path_traversal_entry_is_present() {
        let bytes = (corpus()
            .into_iter()
            .find(|f| f.name == "path_traversal")
            .expect("fixture"))
        .bytes();
        let z = zip::ZipArchive::new(Cursor::new(bytes)).expect("zip");
        assert!(
            z.file_names()
                .any(|n| n.map(|n| n.starts_with("../")).unwrap_or(true))
        );
    }

    #[test]
    fn zip_bomb_is_small_but_declares_a_huge_entry() {
        let bytes = (corpus()
            .into_iter()
            .find(|f| f.name == "zip_bomb")
            .expect("fixture"))
        .bytes();
        assert!(bytes.len() < 4 << 20, "compressed size {}", bytes.len());
        let mut z = zip::ZipArchive::new(Cursor::new(bytes)).expect("zip");
        let e = z.by_name("OEBPS/bomb.xhtml").expect("entry");
        assert_eq!(e.size(), 256 << 20);
    }
}
