//! Archive-internal paths: validation of entry names and resolution of hrefs.

use percent_encoding::percent_decode_str;

use crate::error::{EpubError, UnsafeReason};

/// Check a zip entry name. Rejects absolute paths, drive letters, `..` components and NUL.
/// Backslashes count as separators so that `..\evil` is caught too.
pub fn validate_entry_name(name: &str) -> Result<(), UnsafeReason> {
    if name.contains('\0') {
        return Err(UnsafeReason::NulInName);
    }
    if name.starts_with('/') || name.starts_with('\\') || has_drive_letter(name) {
        return Err(UnsafeReason::AbsolutePath(name.to_string()));
    }
    if name.split(['/', '\\']).any(|c| c == "..") {
        return Err(UnsafeReason::ParentTraversal(name.to_string()));
    }
    Ok(())
}

fn has_drive_letter(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

/// Split `path#fragment` into the path and the (possibly empty) fragment. A query is dropped.
pub fn split_fragment(href: &str) -> (&str, Option<&str>) {
    let (before, frag) = match href.split_once('#') {
        Some((a, b)) => (a, Some(b)),
        None => (href, None),
    };
    (
        before.split('?').next().unwrap_or(before),
        frag.filter(|f| !f.is_empty()),
    )
}

/// True for hrefs that point outside the archive (`http:`, `mailto:`, `data:` …).
pub fn is_external(href: &str) -> bool {
    let h = href.trim_start();
    if h.starts_with("//") {
        return true;
    }
    match h.split_once(':') {
        Some((scheme, _)) => {
            !scheme.is_empty()
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
                && scheme
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic())
                && !has_drive_letter(h) // handled as an absolute path elsewhere
        }
        None => false,
    }
}

/// Resolve `href` (percent-encoded, relative to `base_dir`, fragment ignored) to a normalised
/// archive path. `base_dir` is `""` for the archive root or a directory such as `OEBPS`.
///
/// Errors: undecodable percent-escapes, absolute paths, and any path that climbs above the
/// archive root are rejected as unsafe.
pub fn resolve_href(base_dir: &str, href: &str) -> Result<String, EpubError> {
    let (path, _) = split_fragment(href.trim());
    let decoded = percent_decode_str(path)
        .decode_utf8()
        .map_err(|_| EpubError::Unsafe(UnsafeReason::InvalidName))?;
    if decoded.contains('\0') {
        return Err(EpubError::Unsafe(UnsafeReason::NulInName));
    }
    if decoded.starts_with('/') || decoded.starts_with('\\') || has_drive_letter(&decoded) {
        return Err(EpubError::Unsafe(UnsafeReason::AbsolutePath(
            decoded.into_owned(),
        )));
    }
    let mut parts: Vec<&str> = if base_dir.is_empty() {
        vec![]
    } else {
        base_dir.split('/').collect()
    };
    for c in decoded.split(['/', '\\']) {
        match c {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(EpubError::Unsafe(UnsafeReason::ParentTraversal(
                        decoded.into_owned(),
                    )));
                }
            }
            other => parts.push(other),
        }
    }
    Ok(parts.join("/"))
}

/// The directory part of an archive path (`OEBPS/content.opf` → `OEBPS`, `a.opf` → ``).
pub fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_names() {
        for ok in [
            "mimetype",
            "OEBPS/ch1.xhtml",
            "a/b/c.txt",
            "dir/",
            "ünï.xhtml",
        ] {
            assert_eq!(validate_entry_name(ok), Ok(()), "{ok}");
        }
        assert!(matches!(
            validate_entry_name("/etc/passwd"),
            Err(UnsafeReason::AbsolutePath(_))
        ));
        assert!(matches!(
            validate_entry_name("\\evil"),
            Err(UnsafeReason::AbsolutePath(_))
        ));
        assert!(matches!(
            validate_entry_name("C:\\x"),
            Err(UnsafeReason::AbsolutePath(_))
        ));
        assert!(matches!(
            validate_entry_name("c:evil"),
            Err(UnsafeReason::AbsolutePath(_))
        ));
        assert!(matches!(
            validate_entry_name("../../evil.txt"),
            Err(UnsafeReason::ParentTraversal(_))
        ));
        assert!(matches!(
            validate_entry_name("OEBPS/../../x"),
            Err(UnsafeReason::ParentTraversal(_))
        ));
        assert!(matches!(
            validate_entry_name("a\\..\\b"),
            Err(UnsafeReason::ParentTraversal(_))
        ));
        assert_eq!(validate_entry_name("a\0b"), Err(UnsafeReason::NulInName));
        assert_eq!(
            validate_entry_name("..hidden/file"),
            Ok(()),
            "only a whole `..` component is traversal"
        );
    }

    #[test]
    fn fragments_and_queries() {
        assert_eq!(
            split_fragment("ch1.xhtml#sec2"),
            ("ch1.xhtml", Some("sec2"))
        );
        assert_eq!(split_fragment("ch1.xhtml#"), ("ch1.xhtml", None));
        assert_eq!(split_fragment("ch1.xhtml?x=1#a"), ("ch1.xhtml", Some("a")));
        assert_eq!(split_fragment("#top"), ("", Some("top")));
        assert_eq!(split_fragment("plain"), ("plain", None));
    }

    #[test]
    fn external_links_are_recognised() {
        for e in [
            "http://x.com/a",
            "https://x",
            "mailto:a@b",
            "data:image/png;base64,AA",
            "//cdn.example/x",
            "file:///etc/passwd",
        ] {
            assert!(is_external(e), "{e}");
        }
        for r in ["ch1.xhtml", "../a/b.xhtml#x", "a b.xhtml"] {
            assert!(!is_external(r), "{r}");
        }
    }

    #[test]
    fn hrefs_resolve_against_the_base_directory() {
        assert_eq!(
            resolve_href("OEBPS", "ch1.xhtml").as_deref(),
            Ok("OEBPS/ch1.xhtml")
        );
        assert_eq!(
            resolve_href("OEBPS", "text/ch1.xhtml#a").as_deref(),
            Ok("OEBPS/text/ch1.xhtml")
        );
        assert_eq!(
            resolve_href("OEBPS/text", "../images/c.png").as_deref(),
            Ok("OEBPS/images/c.png")
        );
        assert_eq!(
            resolve_href("", "./a/./b.xhtml").as_deref(),
            Ok("a/b.xhtml")
        );
        assert_eq!(
            resolve_href("OEBPS", "My%20Chapter%20%C3%A9.xhtml").as_deref(),
            Ok("OEBPS/My Chapter é.xhtml")
        );
        assert_eq!(
            resolve_href("OEBPS", "a//b.xhtml").as_deref(),
            Ok("OEBPS/a/b.xhtml")
        );
        assert_eq!(
            resolve_href("OEBPS", "..\\x.xhtml").as_deref(),
            Ok("x.xhtml")
        );
    }

    #[test]
    fn hrefs_that_escape_or_are_absolute_are_unsafe() {
        for bad in [
            "../../x",
            "../../../x.xhtml",
            "/abs/x",
            "C:/x",
            "%2e%2e/%2e%2e/x",
        ] {
            assert!(
                matches!(resolve_href("OEBPS", bad), Err(EpubError::Unsafe(_))),
                "{bad}"
            );
        }
        assert!(matches!(
            resolve_href("", "../x"),
            Err(EpubError::Unsafe(UnsafeReason::ParentTraversal(_)))
        ));
        assert!(matches!(
            resolve_href("", "%FF%FE.xhtml"),
            Err(EpubError::Unsafe(UnsafeReason::InvalidName))
        ));
        assert!(matches!(
            resolve_href("", "a%00b"),
            Err(EpubError::Unsafe(UnsafeReason::NulInName))
        ));
    }

    #[test]
    fn directory_of_a_path() {
        assert_eq!(dir_of("OEBPS/content.opf"), "OEBPS");
        assert_eq!(dir_of("a/b/c.opf"), "a/b");
        assert_eq!(dir_of("content.opf"), "");
    }
}
