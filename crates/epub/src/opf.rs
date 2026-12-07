//! The package document: metadata, manifest, spine and guide (EPUB 2 and 3).

use std::collections::HashMap;
use std::io::{Read, Seek};

use roxmltree::Node;

use crate::archive::EpubArchive;
use crate::error::EpubError;
use crate::path::{dir_of, is_external, resolve_href, split_fragment};
use crate::xml::{self, attr, children, is, text_of};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EpubVersion {
    V2,
    V3,
}

impl EpubVersion {
    pub fn as_str(self) -> &'static str {
        match self {
            EpubVersion::V2 => "2.0",
            EpubVersion::V3 => "3.0",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Creator {
    pub name: String,
    /// MARC relator code such as `aut`, when the book declares one.
    pub role: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Series {
    pub name: String,
    pub index: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Metadata {
    pub title: Option<String>,
    pub creators: Vec<Creator>,
    pub language: Option<String>,
    pub publisher: Option<String>,
    pub date: Option<String>,
    pub identifiers: Vec<String>,
    pub description: Option<String>,
    pub series: Option<Series>,
    /// `dcterms:modified` (EPUB 3).
    pub modified: Option<String>,
    /// The manifest id named by `<meta name="cover" content="…"/>`.
    pub cover_meta_id: Option<String>,
}

impl Metadata {
    /// Authors: creators with the `aut` role, or with no role at all; if there are none,
    /// every creator.
    pub fn authors(&self) -> Vec<String> {
        let pick = |f: &dyn Fn(&Creator) -> bool| -> Vec<String> {
            self.creators
                .iter()
                .filter(|c| f(c))
                .map(|c| c.name.clone())
                .collect()
        };
        let authors = pick(&|c| {
            c.role
                .as_deref()
                .is_none_or(|r| r.eq_ignore_ascii_case("aut"))
        });
        if authors.is_empty() {
            pick(&|_| true)
        } else {
            authors
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestItem {
    pub id: String,
    /// Resolved path inside the archive.
    pub href: String,
    pub media_type: String,
    pub properties: Vec<String>,
}

impl ManifestItem {
    pub fn has_property(&self, p: &str) -> bool {
        self.properties.iter().any(|x| x == p)
    }
    pub fn is_image(&self) -> bool {
        self.media_type.starts_with("image/")
    }
    pub fn is_xhtml(&self) -> bool {
        matches!(
            self.media_type.as_str(),
            "application/xhtml+xml" | "text/html"
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpineItem {
    pub idref: String,
    pub linear: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideRef {
    /// The `type` attribute (`cover`, `toc`, `text` …).
    pub kind: String,
    pub title: Option<String>,
    /// Resolved path inside the archive.
    pub href: String,
    pub fragment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub opf_path: String,
    pub version: EpubVersion,
    pub metadata: Metadata,
    pub manifest: Vec<ManifestItem>,
    pub spine: Vec<SpineItem>,
    /// Manifest id of the NCX, from `<spine toc="…">`.
    pub spine_toc: Option<String>,
    pub guide: Vec<GuideRef>,
    /// Things that were wrong but did not stop the import.
    pub warnings: Vec<String>,
}

impl Package {
    pub fn item(&self, id: &str) -> Option<&ManifestItem> {
        self.manifest.iter().find(|m| m.id == id)
    }

    pub fn item_by_path(&self, path: &str) -> Option<&ManifestItem> {
        self.manifest.iter().find(|m| m.href == path)
    }

    /// Spine entries joined with their manifest items, in reading order.
    pub fn spine_items(&self) -> impl Iterator<Item = (&SpineItem, &ManifestItem)> {
        self.spine
            .iter()
            .filter_map(|s| self.item(&s.idref).map(|m| (s, m)))
    }

    /// The EPUB 3 navigation document (`properties="nav"`).
    pub fn nav_item(&self) -> Option<&ManifestItem> {
        self.manifest.iter().find(|m| m.has_property("nav"))
    }

    /// The NCX: the spine's `toc` item, else any NCX media type.
    pub fn ncx_item(&self) -> Option<&ManifestItem> {
        self.spine_toc
            .as_deref()
            .and_then(|id| self.item(id))
            .or_else(|| {
                self.manifest
                    .iter()
                    .find(|m| m.media_type == "application/x-dtbncx+xml")
            })
    }

    pub fn base_dir(&self) -> &str {
        dir_of(&self.opf_path)
    }

    pub fn parse<R: Read + Seek>(
        archive: &mut EpubArchive<R>,
        opf_path: &str,
    ) -> Result<Package, EpubError> {
        let text = archive.read_text(opf_path)?;
        Self::parse_str(&text, opf_path)
    }

    pub fn parse_str(text: &str, opf_path: &str) -> Result<Package, EpubError> {
        let doc = xml::parse(text, opf_path)?;
        let root = doc.root_element();
        if !is(root, "package") {
            return Err(EpubError::Invalid(format!(
                "{opf_path} is not a package document"
            )));
        }
        let base = dir_of(opf_path);
        let mut warnings = Vec::new();

        let version = match attr(root, "version").map(str::trim) {
            Some(v) if v.starts_with('3') => EpubVersion::V3,
            Some(v) if v.starts_with('2') || v.starts_with('1') => EpubVersion::V2,
            Some(other) => {
                return Err(EpubError::Invalid(format!(
                    "unsupported EPUB version {other:?}"
                )));
            }
            None => {
                warnings.push("the package has no version; assuming EPUB 2".to_string());
                EpubVersion::V2
            }
        };

        let metadata = children(root, "metadata")
            .next()
            .map(parse_metadata)
            .unwrap_or_default();

        let mut manifest: Vec<ManifestItem> = Vec::new();
        if let Some(m) = children(root, "manifest").next() {
            for item in children(m, "item") {
                let (Some(id), Some(href)) = (attr(item, "id"), attr(item, "href")) else {
                    warnings.push("a manifest item without an id or href was ignored".into());
                    continue;
                };
                if is_external(href) {
                    warnings.push(format!("the remote manifest item {id:?} was ignored"));
                    continue;
                }
                if manifest.iter().any(|x| x.id == id) {
                    warnings.push(format!(
                        "duplicate manifest id {id:?}; the first one is used"
                    ));
                    continue;
                }
                manifest.push(ManifestItem {
                    id: id.to_string(),
                    href: resolve_href(base, href)?,
                    media_type: attr(item, "media-type")
                        .unwrap_or("")
                        .trim()
                        .to_ascii_lowercase(),
                    properties: attr(item, "properties")
                        .unwrap_or("")
                        .split_whitespace()
                        .map(str::to_string)
                        .collect(),
                });
            }
        }

        let mut spine = Vec::new();
        let mut spine_toc = None;
        if let Some(s) = children(root, "spine").next() {
            spine_toc = attr(s, "toc").map(str::to_string);
            for r in children(s, "itemref") {
                let Some(idref) = attr(r, "idref") else {
                    continue;
                };
                if !manifest.iter().any(|m| m.id == idref) {
                    warnings.push(format!(
                        "the spine item {idref:?} is not in the manifest and was ignored"
                    ));
                    continue;
                }
                spine.push(SpineItem {
                    idref: idref.to_string(),
                    linear: !attr(r, "linear").is_some_and(|l| l.trim().eq_ignore_ascii_case("no")),
                });
            }
        }
        if spine.is_empty() {
            return Err(EpubError::Invalid(
                "the book has no readable content (its spine is empty)".into(),
            ));
        }

        let mut guide = Vec::new();
        if let Some(g) = children(root, "guide").next() {
            for r in children(g, "reference") {
                let (Some(kind), Some(href)) = (attr(r, "type"), attr(r, "href")) else {
                    continue;
                };
                if is_external(href) {
                    continue;
                }
                let (_, fragment) = split_fragment(href);
                guide.push(GuideRef {
                    kind: kind.trim().to_ascii_lowercase(),
                    title: attr(r, "title").map(xml::collapse_whitespace),
                    href: resolve_href(base, href)?,
                    fragment: fragment.map(str::to_string),
                });
            }
        }

        Ok(Package {
            opf_path: opf_path.to_string(),
            version,
            metadata,
            manifest,
            spine,
            spine_toc,
            guide,
            warnings,
        })
    }
}

fn parse_metadata(meta: Node<'_, '_>) -> Metadata {
    let mut out = Metadata::default();
    // EPUB 3 refinements: id → (property → value).
    let mut refines: HashMap<String, HashMap<String, String>> = HashMap::new();
    for m in children(meta, "meta") {
        if let (Some(target), Some(prop)) = (attr(m, "refines"), attr(m, "property")) {
            refines
                .entry(target.trim_start_matches('#').to_string())
                .or_default()
                .insert(prop.to_string(), text_of(m));
        }
    }
    let prop_of = |id: Option<&str>, prop: &str| -> Option<String> {
        id.and_then(|i| refines.get(i))
            .and_then(|p| p.get(prop))
            .cloned()
    };

    let mut titles: Vec<(String, Option<String>)> = Vec::new();
    for c in meta.children().filter(|c| c.is_element()) {
        let value = text_of(c);
        match c.tag_name().name() {
            "title" if !value.is_empty() => titles.push((value, attr(c, "id").map(str::to_string))),
            "creator" if !value.is_empty() => {
                let role = attr(c, "role")
                    .map(str::to_string)
                    .or_else(|| prop_of(attr(c, "id"), "role"));
                out.creators.push(Creator {
                    name: value,
                    role: role.filter(|r| !r.is_empty()),
                });
            }
            "language" if out.language.is_none() && !value.is_empty() => out.language = Some(value),
            "publisher" if out.publisher.is_none() && !value.is_empty() => {
                out.publisher = Some(value)
            }
            "date" if out.date.is_none() && !value.is_empty() => out.date = Some(value),
            "description" if out.description.is_none() && !value.is_empty() => {
                out.description = Some(value)
            }
            "identifier" if !value.is_empty() => out.identifiers.push(value),
            "meta" => match (attr(c, "name"), attr(c, "property")) {
                (Some("cover"), _) => {
                    out.cover_meta_id = attr(c, "content").map(|s| s.trim().to_string())
                }
                (Some("calibre:series"), _) => {
                    let name = attr(c, "content")
                        .map(xml::collapse_whitespace)
                        .unwrap_or_default();
                    if !name.is_empty() {
                        out.series
                            .get_or_insert(Series {
                                name: String::new(),
                                index: None,
                            })
                            .name = name;
                    }
                }
                (Some("calibre:series_index"), _) => {
                    let idx = attr(c, "content")
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());
                    out.series
                        .get_or_insert(Series {
                            name: String::new(),
                            index: None,
                        })
                        .index = idx;
                }
                (_, Some("dcterms:modified")) => out.modified = Some(value),
                (_, Some("belongs-to-collection"))
                    if attr(c, "refines").is_none() && !value.is_empty() =>
                {
                    let id = attr(c, "id");
                    let kind = prop_of(id, "collection-type");
                    if kind.as_deref().is_none_or(|k| k == "series")
                        && out.series.as_ref().is_none_or(|s| s.name.is_empty())
                    {
                        out.series = Some(Series {
                            name: value,
                            index: prop_of(id, "group-position"),
                        });
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    // A series that only got an index (no name) is meaningless.
    if out.series.as_ref().is_some_and(|s| s.name.is_empty()) {
        out.series = None;
    }
    out.title = titles
        .iter()
        .find(|(_, id)| prop_of(id.as_deref(), "title-type").as_deref() == Some("main"))
        .or_else(|| titles.first())
        .map(|(t, _)| t.clone());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Epub;
    use n2a_testkit::corpus;

    fn opf(version: &str, metadata: &str, manifest: &str, spine: &str, guide: &str) -> String {
        format!(
            r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="{version}" unique-identifier="id">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">{metadata}</metadata>
<manifest>{manifest}</manifest><spine toc="ncx">{spine}</spine>{guide}</package>"#
        )
    }

    const ONE_ITEM: &str =
        r#"<item id="c1" href="text/c%201.xhtml" media-type="application/xhtml+xml"/>"#;
    const ONE_REF: &str = r#"<itemref idref="c1"/>"#;

    fn parse(meta: &str) -> Package {
        Package::parse_str(
            &opf("3.0", meta, ONE_ITEM, ONE_REF, ""),
            "OEBPS/content.opf",
        )
        .expect("parse")
    }

    #[test]
    fn parses_the_epub3_corpus_fixture() {
        let f = corpus()
            .into_iter()
            .find(|f| f.name == "epub3_basic")
            .expect("fixture");
        let e = Epub::from_bytes(f.bytes()).expect("open");
        let p = &e.package;
        assert_eq!(p.version, EpubVersion::V3);
        assert_eq!(p.metadata.title.as_deref(), Some("Basic Book"));
        assert_eq!(p.metadata.authors(), vec!["Ada Example"]);
        assert_eq!(p.metadata.language.as_deref(), Some("en"));
        assert_eq!(p.metadata.modified.as_deref(), Some("2020-01-01T00:00:00Z"));
        assert_eq!(p.spine.len(), 3);
        assert_eq!(p.spine_items().count(), 3);
        assert_eq!(
            p.nav_item().map(|m| m.href.as_str()),
            Some("OEBPS/nav.xhtml")
        );
        assert!(p.ncx_item().is_none());
        assert!(
            p.manifest
                .iter()
                .any(|m| m.has_property("cover-image") && m.is_image())
        );
        assert_eq!(p.base_dir(), "OEBPS");
    }

    #[test]
    fn parses_the_epub2_corpus_fixture() {
        let f = corpus()
            .into_iter()
            .find(|f| f.name == "epub2_ncx")
            .expect("fixture");
        let e = Epub::from_bytes(f.bytes()).expect("open");
        assert_eq!(e.package.version, EpubVersion::V2);
        assert_eq!(
            e.package.ncx_item().map(|m| m.href.as_str()),
            Some("OEBPS/toc.ncx")
        );
        assert!(e.package.nav_item().is_none());
        assert_eq!(
            e.package.metadata.cover_meta_id.as_deref(),
            Some("cover-image")
        );
    }

    #[test]
    fn every_valid_corpus_fixture_parses_with_a_spine() {
        for f in corpus()
            .iter()
            .filter(|f| f.kind == n2a_testkit::FixtureKind::Valid)
        {
            let e = Epub::from_bytes(f.bytes()).unwrap_or_else(|err| panic!("{}: {err}", f.name));
            assert!(!e.package.spine.is_empty(), "{}", f.name);
            assert!(e.package.metadata.title.is_some(), "{}", f.name);
        }
    }

    #[test]
    fn spine_linear_no_and_hrefs_with_escapes() {
        let f = corpus()
            .into_iter()
            .find(|f| f.name == "linear_no")
            .expect("fixture");
        let e = Epub::from_bytes(f.bytes()).expect("open");
        assert_eq!(
            e.package.spine.iter().map(|s| s.linear).collect::<Vec<_>>(),
            vec![true, false, true]
        );
        let p = parse("");
        assert_eq!(
            p.manifest[0].href, "OEBPS/text/c 1.xhtml",
            "percent escapes are decoded and the OPF directory applied"
        );
    }

    #[test]
    fn creators_use_roles_from_attributes_and_refinements() {
        let p = parse(
            r#"<dc:creator opf:role="aut">Ann Author</dc:creator>
               <dc:creator opf:role="ill">Ivy Illustrator</dc:creator>
               <dc:creator id="c3">Ed Editor</dc:creator>
               <meta refines='#c3' property="role" scheme="marc:relators">edt</meta>
               <dc:creator>No Role</dc:creator>"#,
        );
        assert_eq!(p.metadata.creators.len(), 4);
        assert_eq!(p.metadata.creators[2].role.as_deref(), Some("edt"));
        assert_eq!(p.metadata.authors(), vec!["Ann Author", "No Role"]);
    }

    #[test]
    fn authors_fall_back_to_every_creator() {
        let p = parse(r#"<dc:creator opf:role="trl">Tia Translator</dc:creator>"#);
        assert_eq!(p.metadata.authors(), vec!["Tia Translator"]);
        assert!(parse("").metadata.authors().is_empty());
    }

    #[test]
    fn main_title_is_chosen_by_refinement_else_first() {
        let p = parse(
            r#"<dc:title id="t1">The Subtitle</dc:title><dc:title id="t2">The Real Title</dc:title>
               <meta refines='#t2' property="title-type">main</meta>"#,
        );
        assert_eq!(p.metadata.title.as_deref(), Some("The Real Title"));
        let p = parse("<dc:title>  First \n  Title </dc:title><dc:title>Second</dc:title>");
        assert_eq!(p.metadata.title.as_deref(), Some("First Title"));
        assert_eq!(parse("").metadata.title, None);
    }

    #[test]
    fn calibre_and_epub3_series() {
        let p = parse(
            r#"<meta name="calibre:series" content="The Saga"/><meta name="calibre:series_index" content="3.0"/>"#,
        );
        assert_eq!(
            p.metadata.series,
            Some(Series {
                name: "The Saga".into(),
                index: Some("3.0".into())
            })
        );
        let p = parse(
            r#"<meta property="belongs-to-collection" id="c">Epic Series</meta>
               <meta refines='#c' property="collection-type">series</meta>
               <meta refines='#c' property="group-position">2</meta>"#,
        );
        assert_eq!(
            p.metadata.series,
            Some(Series {
                name: "Epic Series".into(),
                index: Some("2".into())
            })
        );
        let p = parse(r#"<meta name="calibre:series_index" content="3"/>"#);
        assert_eq!(
            p.metadata.series, None,
            "an index without a name is dropped"
        );
        let p = parse(
            r#"<meta property="belongs-to-collection" id="c">Some Set</meta><meta refines='#c' property="collection-type">set</meta>"#,
        );
        assert_eq!(p.metadata.series, None, "only series collections count");
    }

    #[test]
    fn other_metadata_fields() {
        let p = parse(
            r#"<dc:language>en-GB</dc:language><dc:publisher>Pub</dc:publisher><dc:date>2020-05-01</dc:date>
               <dc:identifier id="id">urn:isbn:123</dc:identifier><dc:identifier>other</dc:identifier>
               <dc:description>A   long
               description.</dc:description>"#,
        );
        let m = p.metadata;
        assert_eq!(
            (
                m.language.as_deref(),
                m.publisher.as_deref(),
                m.date.as_deref()
            ),
            (Some("en-GB"), Some("Pub"), Some("2020-05-01"))
        );
        assert_eq!(m.identifiers, vec!["urn:isbn:123", "other"]);
        assert_eq!(m.description.as_deref(), Some("A long description."));
    }

    #[test]
    fn guide_references_are_resolved() {
        let guide = r#"<guide><reference type="Cover" title="The  Cover" href="../cover.xhtml#top"/><reference type="toc" href="toc.xhtml"/><reference type="x" href="http://e.com"/></guide>"#;
        let p = Package::parse_str(
            &opf("2.0", "", ONE_ITEM, ONE_REF, guide),
            "OEBPS/content.opf",
        )
        .expect("parse");
        assert_eq!(p.guide.len(), 2);
        assert_eq!(
            p.guide[0],
            GuideRef {
                kind: "cover".into(),
                title: Some("The Cover".into()),
                href: "cover.xhtml".into(),
                fragment: Some("top".into())
            }
        );
        assert_eq!(p.guide[1].href, "OEBPS/toc.xhtml");
    }

    #[test]
    fn problems_become_warnings_not_failures() {
        let manifest = r#"<item id="c1" href="a.xhtml" media-type="application/xhtml+xml"/>
            <item id="c1" href="dup.xhtml"/><item href="noid.xhtml"/><item id="r" href="http://x.com/f.css" media-type="text/css"/>"#;
        let spine = r#"<itemref idref="c1"/><itemref idref="ghost"/><itemref/>"#;
        let p =
            Package::parse_str(&opf("3.0", "", manifest, spine, ""), "content.opf").expect("parse");
        assert_eq!(p.manifest.len(), 1);
        assert_eq!(p.spine.len(), 1);
        assert_eq!(p.warnings.len(), 4, "{:?}", p.warnings);
    }

    #[test]
    fn versions() {
        for (v, want) in [
            ("3.0", EpubVersion::V3),
            ("3.1", EpubVersion::V3),
            ("2.0", EpubVersion::V2),
            ("1.0", EpubVersion::V2),
        ] {
            let p = Package::parse_str(&opf(v, "", ONE_ITEM, ONE_REF, ""), "c.opf").expect("parse");
            assert_eq!(p.version, want, "{v}");
        }
        assert!(matches!(
            Package::parse_str(&opf("9.9", "", ONE_ITEM, ONE_REF, ""), "c.opf"),
            Err(EpubError::Invalid(_))
        ));
        let no_version = opf("", "", ONE_ITEM, ONE_REF, "").replace(r#"version="""#, "");
        let p = Package::parse_str(&no_version, "c.opf").expect("parse");
        assert_eq!(p.version, EpubVersion::V2);
        assert_eq!(p.warnings.len(), 1);
    }

    #[test]
    fn structural_problems_are_errors() {
        assert!(matches!(
            Package::parse_str("<html/>", "c.opf"),
            Err(EpubError::Invalid(_))
        ));
        assert!(
            matches!(
                Package::parse_str(&opf("3.0", "", ONE_ITEM, "", ""), "c.opf"),
                Err(EpubError::Invalid(_))
            ),
            "empty spine"
        );
        assert!(matches!(
            Package::parse_str("<package", "c.opf"),
            Err(EpubError::Xml { .. })
        ));
        let evil = r#"<item id="c1" href="../../../etc/passwd" media-type="text/plain"/>"#;
        assert!(matches!(
            Package::parse_str(&opf("3.0", "", evil, ONE_REF, ""), "OEBPS/c.opf"),
            Err(EpubError::Unsafe(_))
        ));
    }

    #[test]
    fn the_bad_manifest_fixture_still_parses_but_its_missing_file_is_absent() {
        let f = corpus()
            .into_iter()
            .find(|f| f.name == "bad_manifest_paths")
            .expect("fixture");
        let e = Epub::from_bytes(f.bytes()).expect("open");
        assert!(
            e.package
                .manifest
                .iter()
                .any(|m| m.href == "OEBPS/not-in-archive.xhtml")
        );
        assert!(!e.archive.contains("OEBPS/not-in-archive.xhtml"));
    }
}
