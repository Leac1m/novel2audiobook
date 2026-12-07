//! A programmatic EPUB 2/3 writer for tests, including deliberately broken variants.

use std::io::{Cursor, Write};
use std::path::Path;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EpubVersion {
    V2,
    V3,
}

/// One entry of a table of contents. `href` is relative to the OPF directory and may
/// carry a `#fragment`.
#[derive(Debug, Clone)]
pub struct NavPoint {
    pub title: String,
    pub href: String,
    pub children: Vec<NavPoint>,
}

impl NavPoint {
    pub fn new(title: impl Into<String>, href: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            href: href.into(),
            children: vec![],
        }
    }
}

#[derive(Debug, Clone)]
pub enum NavSpec {
    /// No navigation document at all.
    None,
    /// EPUB 3 `nav.xhtml` only.
    Nav(Vec<NavPoint>),
    /// EPUB 2 `toc.ncx` only.
    Ncx(Vec<NavPoint>),
    /// Both documents.
    Both(Vec<NavPoint>),
}

#[derive(Debug, Clone)]
struct Item {
    id: String,
    href: String,
    media_type: String,
    data: Vec<u8>,
    properties: Option<String>,
    /// Listed in the manifest but not written into the archive.
    missing: bool,
}

#[derive(Debug, Clone)]
struct SpineRef {
    idref: String,
    linear: bool,
}

pub struct EpubBuilder {
    version: EpubVersion,
    title: String,
    author: String,
    language: String,
    identifier: String,
    cover: Option<Vec<u8>>,
    items: Vec<Item>,
    spine: Vec<SpineRef>,
    nav: NavSpec,
    raw_entries: Vec<(String, Vec<u8>)>,
    opf_dir: String,
}

/// Minimal valid 1x1 PNG, used as a cover.
pub const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

pub fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A well-formed XHTML chapter document.
pub fn chapter_xhtml(heading: Option<&str>, paragraphs: &[String]) -> String {
    let mut body = String::new();
    if let Some(h) = heading {
        body.push_str(&format!("<h2>{}</h2>\n", xml_escape(h)));
    }
    for p in paragraphs {
        body.push_str(&format!("<p>{}</p>\n", xml_escape(p)));
    }
    wrap_xhtml(heading.unwrap_or("Untitled"), &body)
}

pub fn wrap_xhtml(title: &str, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html>\n\
         <html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\">\n\
         <head><title>{}</title></head>\n<body>\n{}</body>\n</html>\n",
        xml_escape(title),
        body
    )
}

/// Deterministic filler sentences so fixtures are reviewable and stable.
pub fn paragraphs(chapter: usize, count: usize) -> Vec<String> {
    (1..=count)
        .map(|p| {
            format!(
                "This is paragraph {p} of chapter {chapter}. It has two short sentences, \
                 so that text extraction can be checked."
            )
        })
        .collect()
}

impl EpubBuilder {
    pub fn new(version: EpubVersion) -> Self {
        Self {
            version,
            title: "Test Book".into(),
            author: "Test Author".into(),
            language: "en".into(),
            identifier: "urn:uuid:00000000-0000-4000-8000-000000000001".into(),
            cover: None,
            items: vec![],
            spine: vec![],
            nav: NavSpec::None,
            raw_entries: vec![],
            opf_dir: "OEBPS".into(),
        }
    }

    pub fn title(mut self, t: &str) -> Self {
        self.title = t.into();
        self
    }
    pub fn author(mut self, a: &str) -> Self {
        self.author = a.into();
        self
    }
    pub fn language(mut self, l: &str) -> Self {
        self.language = l.into();
        self
    }
    pub fn identifier(mut self, i: &str) -> Self {
        self.identifier = i.into();
        self
    }
    pub fn with_cover(mut self) -> Self {
        self.cover = Some(TINY_PNG.to_vec());
        self
    }
    pub fn nav(mut self, nav: NavSpec) -> Self {
        self.nav = nav;
        self
    }

    /// Add an XHTML document to the manifest and the spine (linear).
    pub fn chapter(self, href: &str, xhtml: impl Into<String>) -> Self {
        self.document(href, xhtml, true, true)
    }

    /// Add an XHTML document with full control over spine membership.
    pub fn document(
        mut self,
        href: &str,
        xhtml: impl Into<String>,
        in_spine: bool,
        linear: bool,
    ) -> Self {
        let id = format!("item{}", self.items.len() + 1);
        self.items.push(Item {
            id: id.clone(),
            href: href.into(),
            media_type: "application/xhtml+xml".into(),
            data: xhtml.into().into_bytes(),
            properties: None,
            missing: false,
        });
        if in_spine {
            self.spine.push(SpineRef { idref: id, linear });
        }
        self
    }

    /// List a document in the manifest and spine but leave it out of the archive.
    pub fn missing_document(mut self, href: &str) -> Self {
        let id = format!("item{}", self.items.len() + 1);
        self.items.push(Item {
            id: id.clone(),
            href: href.into(),
            media_type: "application/xhtml+xml".into(),
            data: vec![],
            properties: None,
            missing: true,
        });
        self.spine.push(SpineRef {
            idref: id,
            linear: true,
        });
        self
    }

    /// Add an arbitrary archive entry (path relative to the archive root).
    pub fn raw_entry(mut self, path: &str, data: Vec<u8>) -> Self {
        self.raw_entries.push((path.into(), data));
        self
    }

    pub fn build(&self) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let fixed = DateTime::from_date_and_time(2020, 1, 1, 0, 0, 0).unwrap_or_default();
        let stored = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .last_modified_time(fixed);
        let deflated = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .last_modified_time(fixed);
        let put = |zip: &mut ZipWriter<Cursor<Vec<u8>>>, name: &str, opt, data: &[u8]| {
            // Writing to an in-memory cursor cannot fail for these inputs.
            let _ = zip.start_file(name, opt);
            let _ = zip.write_all(data);
        };

        put(&mut zip, "mimetype", stored, b"application/epub+zip");
        put(
            &mut zip,
            "META-INF/container.xml",
            deflated,
            format!(
                "<?xml version=\"1.0\"?>\n<container version=\"1.0\" \
                 xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\n<rootfiles>\
                 <rootfile full-path=\"{}/content.opf\" media-type=\"application/oebps-package+xml\"/>\
                 </rootfiles>\n</container>\n",
                self.opf_dir
            )
            .as_bytes(),
        );

        let mut items = self.items.clone();
        if let Some(cover) = &self.cover {
            items.push(Item {
                id: "cover-image".into(),
                href: "images/cover.png".into(),
                media_type: "image/png".into(),
                data: cover.clone(),
                properties: (self.version == EpubVersion::V3).then(|| "cover-image".to_string()),
                missing: false,
            });
        }
        let nav_points = match &self.nav {
            NavSpec::None => None,
            NavSpec::Nav(p) | NavSpec::Ncx(p) | NavSpec::Both(p) => Some(p),
        };
        let has_nav = matches!(self.nav, NavSpec::Nav(_) | NavSpec::Both(_));
        let has_ncx = matches!(self.nav, NavSpec::Ncx(_) | NavSpec::Both(_));
        if let (true, Some(points)) = (has_nav, nav_points) {
            items.push(Item {
                id: "nav".into(),
                href: "nav.xhtml".into(),
                media_type: "application/xhtml+xml".into(),
                data: nav_xhtml(points).into_bytes(),
                properties: Some("nav".into()),
                missing: false,
            });
        }
        if let (true, Some(points)) = (has_ncx, nav_points) {
            items.push(Item {
                id: "ncx".into(),
                href: "toc.ncx".into(),
                media_type: "application/x-dtbncx+xml".into(),
                data: ncx_xml(&self.identifier, &self.title, points).into_bytes(),
                properties: None,
                missing: false,
            });
        }

        let mut opf = String::new();
        let ver = if self.version == EpubVersion::V3 {
            "3.0"
        } else {
            "2.0"
        };
        opf.push_str(&format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<package xmlns=\"http://www.idpf.org/2007/opf\" \
             version=\"{ver}\" unique-identifier=\"bookid\">\n<metadata \
             xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:opf=\"http://www.idpf.org/2007/opf\">\n\
             <dc:identifier id=\"bookid\">{}</dc:identifier>\n<dc:title>{}</dc:title>\n\
             <dc:creator>{}</dc:creator>\n<dc:language>{}</dc:language>\n",
            xml_escape(&self.identifier),
            xml_escape(&self.title),
            xml_escape(&self.author),
            xml_escape(&self.language)
        ));
        if self.version == EpubVersion::V3 {
            opf.push_str("<meta property=\"dcterms:modified\">2020-01-01T00:00:00Z</meta>\n");
        } else if self.cover.is_some() {
            opf.push_str("<meta name=\"cover\" content=\"cover-image\"/>\n");
        }
        opf.push_str("</metadata>\n<manifest>\n");
        for it in &items {
            let props = it
                .properties
                .as_ref()
                .map(|p| format!(" properties=\"{p}\""))
                .unwrap_or_default();
            opf.push_str(&format!(
                "<item id=\"{}\" href=\"{}\" media-type=\"{}\"{props}/>\n",
                it.id,
                xml_escape(&it.href),
                it.media_type
            ));
        }
        opf.push_str("</manifest>\n");
        if has_ncx {
            opf.push_str("<spine toc=\"ncx\">\n");
        } else {
            opf.push_str("<spine>\n");
        }
        for s in &self.spine {
            let linear = if s.linear { "" } else { " linear=\"no\"" };
            opf.push_str(&format!("<itemref idref=\"{}\"{linear}/>\n", s.idref));
        }
        opf.push_str("</spine>\n</package>\n");
        put(
            &mut zip,
            &format!("{}/content.opf", self.opf_dir),
            deflated,
            opf.as_bytes(),
        );

        for it in &items {
            if !it.missing {
                put(
                    &mut zip,
                    &format!("{}/{}", self.opf_dir, it.href),
                    deflated,
                    &it.data,
                );
            }
        }
        for (path, data) in &self.raw_entries {
            put(&mut zip, path, deflated, data);
        }
        match zip.finish() {
            Ok(c) => c.into_inner(),
            Err(_) => Vec::new(),
        }
    }

    pub fn write_to(&self, path: &Path) -> std::io::Result<()> {
        std::fs::write(path, self.build())
    }
}

fn nav_list(points: &[NavPoint], out: &mut String) {
    out.push_str("<ol>\n");
    for p in points {
        out.push_str(&format!(
            "<li><a href=\"{}\">{}</a>",
            xml_escape(&p.href),
            xml_escape(&p.title)
        ));
        if !p.children.is_empty() {
            out.push('\n');
            nav_list(&p.children, out);
        }
        out.push_str("</li>\n");
    }
    out.push_str("</ol>\n");
}

fn nav_xhtml(points: &[NavPoint]) -> String {
    let mut list = String::new();
    nav_list(points, &mut list);
    wrap_xhtml(
        "Contents",
        &format!("<nav epub:type=\"toc\" id=\"toc\"><h1>Contents</h1>\n{list}</nav>\n"),
    )
}

fn ncx_points(points: &[NavPoint], n: &mut usize, out: &mut String) {
    for p in points {
        *n += 1;
        out.push_str(&format!(
            "<navPoint id=\"np{n}\" playOrder=\"{n}\"><navLabel><text>{}</text></navLabel>\
             <content src=\"{}\"/>",
            xml_escape(&p.title),
            xml_escape(&p.href)
        ));
        ncx_points(&p.children, n, out);
        out.push_str("</navPoint>\n");
    }
}

fn ncx_xml(identifier: &str, title: &str, points: &[NavPoint]) -> String {
    let mut body = String::new();
    let mut n = 0;
    ncx_points(points, &mut n, &mut body);
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" \
         version=\"2005-1\">\n<head><meta name=\"dtb:uid\" content=\"{}\"/></head>\n\
         <docTitle><text>{}</text></docTitle>\n<navMap>\n{body}</navMap>\n</ncx>\n",
        xml_escape(identifier),
        xml_escape(title)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn names(bytes: Vec<u8>) -> Vec<String> {
        let mut z = zip::ZipArchive::new(Cursor::new(bytes)).expect("valid zip");
        (0..z.len())
            .map(|i| {
                z.by_index(i)
                    .expect("entry")
                    .name()
                    .expect("name")
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn mimetype_is_first_and_stored() {
        let b = EpubBuilder::new(EpubVersion::V3)
            .chapter("c1.xhtml", chapter_xhtml(Some("One"), &paragraphs(1, 2)));
        let mut z = zip::ZipArchive::new(Cursor::new(b.build())).expect("valid zip");
        let mut f = z.by_index(0).expect("first entry");
        assert_eq!(f.name().expect("name"), "mimetype");
        assert_eq!(f.compression(), CompressionMethod::Stored);
        let mut s = String::new();
        f.read_to_string(&mut s).expect("read");
        assert_eq!(s, "application/epub+zip");
    }

    #[test]
    fn nav_and_ncx_documents_are_written() {
        let pts = vec![NavPoint::new("One", "c1.xhtml")];
        let b = EpubBuilder::new(EpubVersion::V3)
            .chapter("c1.xhtml", chapter_xhtml(Some("One"), &[]))
            .nav(NavSpec::Both(pts))
            .with_cover();
        let n = names(b.build());
        assert!(n.contains(&"OEBPS/nav.xhtml".to_string()));
        assert!(n.contains(&"OEBPS/toc.ncx".to_string()));
        assert!(n.contains(&"OEBPS/images/cover.png".to_string()));
    }

    #[test]
    fn missing_documents_are_listed_but_not_written() {
        let b = EpubBuilder::new(EpubVersion::V2).missing_document("gone.xhtml");
        let bytes = b.build();
        assert!(!names(bytes.clone()).contains(&"OEBPS/gone.xhtml".to_string()));
        let mut z = zip::ZipArchive::new(Cursor::new(bytes)).expect("zip");
        let mut opf = String::new();
        z.by_name("OEBPS/content.opf")
            .expect("opf")
            .read_to_string(&mut opf)
            .expect("read");
        assert!(opf.contains("gone.xhtml"));
    }

    #[test]
    fn output_is_deterministic() {
        let mk = || {
            EpubBuilder::new(EpubVersion::V3)
                .chapter("c.xhtml", chapter_xhtml(Some("A"), &paragraphs(1, 3)))
                .build()
        };
        assert_eq!(mk(), mk());
    }

    #[test]
    fn linear_no_is_emitted() {
        let b = EpubBuilder::new(EpubVersion::V3).document("n.xhtml", "<html/>", true, false);
        let mut z = zip::ZipArchive::new(Cursor::new(b.build())).expect("zip");
        let mut opf = String::new();
        z.by_name("OEBPS/content.opf")
            .expect("opf")
            .read_to_string(&mut opf)
            .expect("read");
        assert!(opf.contains("linear=\"no\""));
    }
}
