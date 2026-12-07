//! Cover detection (architecture §5.2) and magic-byte sniffing.
//!
//! The declared media type is never trusted: the bytes decide what a file is.

use std::io::{Read, Seek};

use crate::archive::EpubArchive;
use crate::opf::{ManifestItem, Package};
use crate::path::{dir_of, is_external, resolve_href};
use crate::xml;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Jpeg,
    Png,
    Gif,
    Webp,
}

impl ImageKind {
    pub fn ext(self) -> &'static str {
        match self {
            ImageKind::Jpeg => "jpg",
            ImageKind::Png => "png",
            ImageKind::Gif => "gif",
            ImageKind::Webp => "webp",
        }
    }
    pub fn mime(self) -> &'static str {
        match self {
            ImageKind::Jpeg => "image/jpeg",
            ImageKind::Png => "image/png",
            ImageKind::Gif => "image/gif",
            ImageKind::Webp => "image/webp",
        }
    }
}

/// Identify an image by its leading bytes.
pub fn sniff_image(b: &[u8]) -> Option<ImageKind> {
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(ImageKind::Jpeg)
    } else if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(ImageKind::Png)
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Some(ImageKind::Gif)
    } else if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some(ImageKind::Webp)
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverSource {
    /// A manifest item with `properties="cover-image"` (EPUB 3).
    ManifestProperty,
    /// `<meta name="cover" content="ID"/>` (EPUB 2).
    MetaCover,
    /// A guide reference of type `cover`.
    Guide,
    /// An image whose id or file name contains "cover".
    NameHeuristic,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cover {
    pub bytes: Vec<u8>,
    pub kind: ImageKind,
    pub source: CoverSource,
    /// Archive path of the image.
    pub path: String,
}

/// Find the cover: property, meta, guide, then a name heuristic. The first candidate whose
/// bytes really are an image wins; unreadable or non-image candidates are skipped.
pub fn find_cover<R: Read + Seek>(
    archive: &mut EpubArchive<R>,
    package: &Package,
) -> Option<Cover> {
    let mut candidates: Vec<(CoverSource, String)> = Vec::new();
    for m in package
        .manifest
        .iter()
        .filter(|m| m.has_property("cover-image"))
    {
        candidates.push((CoverSource::ManifestProperty, m.href.clone()));
    }
    if let Some(m) = package
        .metadata
        .cover_meta_id
        .as_deref()
        .and_then(|id| package.item(id))
    {
        candidates.push((CoverSource::MetaCover, m.href.clone()));
    }
    for g in package.guide.iter().filter(|g| g.kind == "cover") {
        candidates.push((CoverSource::Guide, g.href.clone()));
    }
    for m in package.manifest.iter().filter(|m| looks_like_cover(m)) {
        candidates.push((CoverSource::NameHeuristic, m.href.clone()));
    }

    for (source, path) in candidates {
        if let Some((bytes, kind, image_path)) = image_at(archive, package, &path) {
            return Some(Cover {
                bytes,
                kind,
                source,
                path: image_path,
            });
        }
    }
    None
}

fn looks_like_cover(m: &ManifestItem) -> bool {
    m.is_image()
        && (m.id.to_lowercase().contains("cover") || m.href.to_lowercase().contains("cover"))
}

/// The image at `path`; if `path` is a page (a common mistake in guides and metas), the first
/// image that page shows.
fn image_at<R: Read + Seek>(
    archive: &mut EpubArchive<R>,
    package: &Package,
    path: &str,
) -> Option<(Vec<u8>, ImageKind, String)> {
    let bytes = archive.read(path).ok()?;
    if let Some(kind) = sniff_image(&bytes) {
        return Some((bytes, kind, path.to_string()));
    }
    let is_page = package.item_by_path(path).is_some_and(|m| m.is_xhtml())
        || path.ends_with(".xhtml")
        || path.ends_with(".html")
        || path.ends_with(".htm");
    if !is_page {
        return None;
    }
    let href = first_image_href(&crate::archive::decode_text(&bytes))?;
    if is_external(&href) {
        return None;
    }
    let image_path = resolve_href(dir_of(path), &href).ok()?;
    let img = archive.read(&image_path).ok()?;
    sniff_image(&img).map(|k| (img, k, image_path))
}

/// The first `<img src>` or SVG `<image href>` in a page.
fn first_image_href(page: &str) -> Option<String> {
    if let Ok(doc) = xml::parse(page, "cover page") {
        for n in doc.descendants() {
            if xml::is(n, "img") {
                if let Some(s) = xml::attr(n, "src") {
                    return Some(s.to_string());
                }
            } else if xml::is(n, "image")
                && let Some(h) = xml::attr(n, "href")
            {
                return Some(h.to_string());
            }
        }
        return None;
    }
    // Malformed XHTML: scan for the attribute by hand.
    let lower = page.to_ascii_lowercase();
    let tag = lower.find("<img")?;
    let rest = &page[tag..];
    let rest_lower = &lower[tag..];
    let at = rest_lower.find("src=")?;
    let after = &rest[at + 4..];
    let quote = after.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let end = after[1..].find(quote)?;
    Some(after[1..1 + end].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Epub;
    use n2a_testkit::{EpubBuilder, EpubVersion, NavSpec, corpus};
    use std::io::{Cursor, Write};

    const PNG: &[u8] = n2a_testkit::epub::TINY_PNG;
    const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10, b'J', b'F', b'I', b'F'];

    fn from_corpus(name: &str) -> Epub<Cursor<Vec<u8>>> {
        Epub::from_bytes(
            corpus()
                .into_iter()
                .find(|f| f.name == name)
                .expect("fixture")
                .bytes(),
        )
        .expect("open")
    }

    fn build(
        opf_extra_meta: &str,
        manifest: &str,
        guide: &str,
        files: &[(&str, &[u8])],
    ) -> Epub<Cursor<Vec<u8>>> {
        let opf = format!(
            r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>T</dc:title>{opf_extra_meta}</metadata>
<manifest><item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/>{manifest}</manifest><spine><itemref idref="c1"/></spine>{guide}</package>"#
        );
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let o = zip::write::SimpleFileOptions::default();
        let mut put = |n: &str, d: &[u8]| {
            z.start_file(n, o).expect("start");
            z.write_all(d).expect("write");
        };
        put("META-INF/container.xml", br#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#);
        put("OEBPS/content.opf", opf.as_bytes());
        put("OEBPS/c1.xhtml", b"<html><body><p>x</p></body></html>");
        for (n, d) in files {
            put(n, d);
        }
        Epub::from_bytes(z.finish().expect("finish").into_inner()).expect("open")
    }

    #[test]
    fn sniffing_identifies_formats_by_magic_bytes() {
        assert_eq!(sniff_image(PNG), Some(ImageKind::Png));
        assert_eq!(sniff_image(JPEG), Some(ImageKind::Jpeg));
        assert_eq!(sniff_image(b"GIF89a...."), Some(ImageKind::Gif));
        assert_eq!(sniff_image(b"GIF87a"), Some(ImageKind::Gif));
        assert_eq!(
            sniff_image(b"RIFF\x24\0\0\0WEBPVP8 "),
            Some(ImageKind::Webp)
        );
        assert_eq!(sniff_image(b"RIFF\x24\0\0\0WAVEfmt "), None);
        assert_eq!(
            sniff_image(b"<svg xmlns='http://www.w3.org/2000/svg'/>"),
            None
        );
        assert_eq!(sniff_image(b""), None);
        assert_eq!(sniff_image(&[0xFF, 0xD8]), None);
        assert_eq!(
            (ImageKind::Jpeg.ext(), ImageKind::Png.mime()),
            ("jpg", "image/png")
        );
    }

    #[test]
    fn epub3_cover_image_property() {
        let mut e = from_corpus("epub3_basic");
        let c = e.cover().expect("cover");
        assert_eq!(
            (c.source, c.kind, c.path.as_str()),
            (
                CoverSource::ManifestProperty,
                ImageKind::Png,
                "OEBPS/images/cover.png"
            )
        );
        assert_eq!(c.bytes, PNG);
    }

    #[test]
    fn epub2_meta_cover() {
        let mut e = from_corpus("epub2_ncx");
        assert_eq!(e.cover().map(|c| c.source), Some(CoverSource::MetaCover));
    }

    #[test]
    fn books_without_covers_have_none() {
        assert!(from_corpus("missing_toc").cover().is_none());
        let b = EpubBuilder::new(EpubVersion::V3)
            .chapter("c.xhtml", "<html/>")
            .nav(NavSpec::None)
            .build();
        assert!(Epub::from_bytes(b).expect("open").cover().is_none());
    }

    #[test]
    fn the_property_beats_the_meta() {
        let mut e = build(
            r#"<meta name="cover" content="old"/>"#,
            r#"<item id="old" href="old.jpg" media-type="image/jpeg"/><item id="new" href="new.png" media-type="image/png" properties="cover-image"/>"#,
            "",
            &[("OEBPS/old.jpg", JPEG), ("OEBPS/new.png", PNG)],
        );
        let c = e.cover().expect("cover");
        assert_eq!(
            (c.source, c.kind),
            (CoverSource::ManifestProperty, ImageKind::Png)
        );
    }

    #[test]
    fn declared_media_type_is_not_trusted() {
        // Declared PNG, actually a JPEG; the sniffed type wins.
        let mut e = build(
            r#"<meta name="cover" content="i"/>"#,
            r#"<item id="i" href="i.png" media-type="image/png"/>"#,
            "",
            &[("OEBPS/i.png", JPEG)],
        );
        assert_eq!(e.cover().map(|c| c.kind), Some(ImageKind::Jpeg));
    }

    #[test]
    fn non_image_candidates_are_skipped_in_favour_of_the_next() {
        let mut e = build(
            r#"<meta name="cover" content="bad"/>"#,
            r#"<item id="bad" href="bad.jpg" media-type="image/jpeg"/><item id="mycover" href="front.png" media-type="image/png"/>"#,
            "",
            &[
                ("OEBPS/bad.jpg", b"this is not an image"),
                ("OEBPS/front.png", PNG),
            ],
        );
        let c = e.cover().expect("cover");
        assert_eq!(
            (c.source, c.path.as_str()),
            (CoverSource::NameHeuristic, "OEBPS/front.png")
        );
    }

    #[test]
    fn guide_cover_page_leads_to_its_image() {
        let page = br#"<html xmlns="http://www.w3.org/1999/xhtml"><body><div><img src="../img/front.jpg" alt="cover"/></div></body></html>"#;
        let mut e = build(
            "",
            r#"<item id="cp" href="text/cover.xhtml" media-type="application/xhtml+xml"/><item id="f" href="img/front.jpg" media-type="image/jpeg"/>"#,
            r#"<guide><reference type="cover" title="Cover" href="text/cover.xhtml"/></guide>"#,
            &[
                ("OEBPS/text/cover.xhtml", page),
                ("OEBPS/img/front.jpg", JPEG),
            ],
        );
        let c = e.cover().expect("cover");
        assert_eq!(
            (c.source, c.path.as_str(), c.kind),
            (CoverSource::Guide, "OEBPS/img/front.jpg", ImageKind::Jpeg)
        );
    }

    #[test]
    fn svg_cover_pages_and_malformed_pages() {
        let svg = br#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:xlink="http://www.w3.org/1999/xlink"><body><svg><image xlink:href="c.png"/></svg></body></html>"#;
        let mut e = build(
            "",
            r#"<item id="cp" href="cover.xhtml" media-type="application/xhtml+xml"/>"#,
            r#"<guide><reference type="cover" href="cover.xhtml"/></guide>"#,
            &[("OEBPS/cover.xhtml", svg), ("OEBPS/c.png", PNG)],
        );
        assert_eq!(e.cover().map(|c| c.path), Some("OEBPS/c.png".to_string()));

        let broken = b"<html><body><p>unclosed<img src='c.png'></body>";
        let mut e = build(
            "",
            r#"<item id="cp" href="cover.xhtml" media-type="application/xhtml+xml"/>"#,
            r#"<guide><reference type="cover" href="cover.xhtml"/></guide>"#,
            &[("OEBPS/cover.xhtml", broken), ("OEBPS/c.png", PNG)],
        );
        assert_eq!(
            e.cover().map(|c| c.path),
            Some("OEBPS/c.png".to_string()),
            "malformed pages are scanned by hand"
        );
    }

    #[test]
    fn a_cover_page_pointing_outside_the_archive_is_ignored() {
        let page = br#"<html xmlns="http://www.w3.org/1999/xhtml"><body><img src="../../../outside.png"/></body></html>"#;
        let mut e = build(
            "",
            r#"<item id="cp" href="cover.xhtml" media-type="application/xhtml+xml"/>"#,
            r#"<guide><reference type="cover" href="cover.xhtml"/></guide>"#,
            &[("OEBPS/cover.xhtml", page)],
        );
        assert!(e.cover().is_none());
        let remote = br#"<html xmlns="http://www.w3.org/1999/xhtml"><body><img src="http://evil.example/c.png"/></body></html>"#;
        let mut e = build(
            "",
            r#"<item id="cp" href="cover.xhtml" media-type="application/xhtml+xml"/>"#,
            r#"<guide><reference type="cover" href="cover.xhtml"/></guide>"#,
            &[("OEBPS/cover.xhtml", remote)],
        );
        assert!(e.cover().is_none(), "external resources are never fetched");
    }

    #[test]
    fn name_heuristic_needs_an_image_media_type() {
        let mut e = build(
            "",
            r#"<item id="cover-note" href="cover-note.xhtml" media-type="application/xhtml+xml"/>"#,
            "",
            &[("OEBPS/cover-note.xhtml", b"<html/>")],
        );
        assert!(e.cover().is_none());
    }
}
