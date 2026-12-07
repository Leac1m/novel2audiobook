//! `META-INF/container.xml`: where the package document lives.

use std::io::{Read, Seek};

use crate::archive::EpubArchive;
use crate::error::EpubError;
use crate::path::validate_entry_name;
use crate::xml;

pub const CONTAINER_PATH: &str = "META-INF/container.xml";
const OPF_MEDIA_TYPE: &str = "application/oebps-package+xml";

/// Path of the package (OPF) document inside the archive.
pub fn find_package_path<R: Read + Seek>(
    archive: &mut EpubArchive<R>,
) -> Result<String, EpubError> {
    let text = match archive.read_text(CONTAINER_PATH) {
        Ok(t) => t,
        Err(EpubError::EntryMissing(_)) => return Err(EpubError::MissingContainer),
        Err(e) => return Err(e),
    };
    let path = package_path_from(&text)?;
    if !archive.contains(&path) {
        return Err(EpubError::PackageMissing(path));
    }
    Ok(path)
}

fn package_path_from(container_xml: &str) -> Result<String, EpubError> {
    let doc = xml::parse(container_xml, CONTAINER_PATH)?;
    let rootfiles: Vec<_> = doc
        .descendants()
        .filter(|n| xml::is(*n, "rootfile"))
        .collect();
    let chosen = rootfiles
        .iter()
        .find(|n| xml::attr(**n, "media-type") == Some(OPF_MEDIA_TYPE))
        .or_else(|| rootfiles.first())
        .and_then(|n| xml::attr(*n, "full-path"))
        .map(|p| p.trim().replace('\\', "/"))
        .filter(|p| !p.is_empty())
        .ok_or(EpubError::NoRootfile)?;
    validate_entry_name(&chosen).map_err(EpubError::Unsafe)?;
    Ok(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::Limits;
    use n2a_testkit::corpus;
    use std::io::Cursor;

    fn container(rootfiles: &str) -> String {
        format!(
            r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles>{rootfiles}</rootfiles></container>"#
        )
    }

    #[test]
    fn finds_the_package_in_corpus_epubs() {
        let f = corpus()
            .into_iter()
            .find(|f| f.name == "epub3_basic")
            .expect("fixture");
        let mut a = EpubArchive::open(Cursor::new(f.bytes()), Limits::default()).expect("open");
        assert_eq!(
            find_package_path(&mut a).as_deref(),
            Ok("OEBPS/content.opf")
        );
    }

    #[test]
    fn prefers_the_opf_media_type_over_other_rootfiles() {
        let x = container(
            r#"<rootfile full-path="alt/other.xml" media-type="text/xml"/><rootfile full-path="pkg/book.opf" media-type="application/oebps-package+xml"/>"#,
        );
        assert_eq!(package_path_from(&x).as_deref(), Ok("pkg/book.opf"));
    }

    #[test]
    fn falls_back_to_the_first_rootfile() {
        let x = container(r#"<rootfile full-path="only.opf"/>"#);
        assert_eq!(package_path_from(&x).as_deref(), Ok("only.opf"));
    }

    #[test]
    fn missing_or_empty_rootfiles_are_reported() {
        assert_eq!(
            package_path_from(&container("")),
            Err(EpubError::NoRootfile)
        );
        assert_eq!(
            package_path_from(&container(r#"<rootfile full-path=" "/>"#)),
            Err(EpubError::NoRootfile)
        );
        assert_eq!(
            package_path_from(&container(r#"<rootfile media-type="x"/>"#)),
            Err(EpubError::NoRootfile)
        );
    }

    #[test]
    fn unsafe_rootfile_paths_are_refused() {
        assert!(matches!(
            package_path_from(&container(r#"<rootfile full-path="../../x.opf"/>"#)),
            Err(EpubError::Unsafe(_))
        ));
        assert!(matches!(
            package_path_from(&container(r#"<rootfile full-path="/abs.opf"/>"#)),
            Err(EpubError::Unsafe(_))
        ));
    }

    #[test]
    fn missing_container_and_missing_package() {
        let no_container = zip_of(&[("mimetype", b"application/epub+zip")]);
        let mut a = EpubArchive::open(Cursor::new(no_container), Limits::default()).expect("open");
        assert_eq!(find_package_path(&mut a), Err(EpubError::MissingContainer));

        let dangling = zip_of(&[(
            "META-INF/container.xml",
            container(r#"<rootfile full-path="gone.opf"/>"#).as_bytes(),
        )]);
        let mut a = EpubArchive::open(Cursor::new(dangling), Limits::default()).expect("open");
        assert_eq!(
            find_package_path(&mut a),
            Err(EpubError::PackageMissing("gone.opf".into()))
        );
    }

    fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write;
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (n, d) in entries {
            z.start_file(*n, zip::write::SimpleFileOptions::default())
                .expect("start");
            z.write_all(d).expect("write");
        }
        z.finish().expect("finish").into_inner()
    }
}
