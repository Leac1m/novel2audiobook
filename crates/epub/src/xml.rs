//! XML helpers. Documents are parsed with `roxmltree`, which never fetches external
//! entities or DTDs; internal DTDs (common in EPUB 2) are tolerated.

use roxmltree::{Document, Node, ParsingOptions};

use crate::error::EpubError;

/// Parse XML text. `file` names the document in error messages.
pub fn parse<'a>(text: &'a str, file: &str) -> Result<Document<'a>, EpubError> {
    let opts = ParsingOptions {
        allow_dtd: true,
        ..ParsingOptions::default()
    };
    Document::parse_with_options(text, opts).map_err(|e| EpubError::Xml {
        file: file.to_string(),
        message: e.to_string(),
    })
}

/// Attribute value by local name, ignoring any namespace prefix (`opf:role`, `xlink:href`).
pub fn attr<'a>(n: Node<'a, '_>, name: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name() == name).map(|a| a.value())
}

/// True if the element's local name matches.
pub fn is(n: Node<'_, '_>, local: &str) -> bool {
    n.is_element() && n.tag_name().name() == local
}

/// All text beneath a node, with runs of whitespace collapsed to single spaces.
pub fn text_of(n: Node<'_, '_>) -> String {
    let raw: String = n
        .descendants()
        .filter(|d| d.is_text())
        .filter_map(|d| d.text())
        .collect();
    collapse_whitespace(&raw)
}

pub fn collapse_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Child elements with the given local name.
pub fn children<'a, 'i>(
    n: Node<'a, 'i>,
    local: &'static str,
) -> impl Iterator<Item = Node<'a, 'i>> {
    n.children().filter(move |c| is(*c, local))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_reads_attributes_ignoring_prefixes() {
        let d = parse(r#"<a xmlns:opf="http://www.idpf.org/2007/opf" opf:role="aut" plain="x"><b>  Hello   <i>big</i>
 world </b></a>"#, "t.xml").expect("parse");
        let root = d.root_element();
        assert_eq!(attr(root, "role"), Some("aut"));
        assert_eq!(attr(root, "plain"), Some("x"));
        assert_eq!(attr(root, "missing"), None);
        let b = children(root, "b").next().expect("b");
        assert_eq!(text_of(b), "Hello big world");
        assert!(is(b, "b") && !is(b, "a"));
    }

    #[test]
    fn tolerates_an_internal_dtd_but_reports_malformed_xml() {
        let ok = r#"<?xml version="1.0"?><!DOCTYPE ncx PUBLIC "-//NISO//DTD ncx 2005-1//EN" "http://www.daisy.org/z3986/2005/ncx-2005-1.dtd"><ncx/>"#;
        assert!(parse(ok, "toc.ncx").is_ok());
        let err = parse("<a><b></a>", "bad.xml").err().expect("error");
        assert!(matches!(err, EpubError::Xml { ref file, .. } if file == "bad.xml"));
    }

    #[test]
    fn entity_bombs_do_not_hang_or_expand() {
        let bomb = r#"<?xml version="1.0"?><!DOCTYPE l [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;"><!ENTITY c "&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;"><!ENTITY d "&c;&c;&c;&c;&c;&c;&c;&c;&c;&c;"><!ENTITY e "&d;&d;&d;&d;&d;&d;&d;&d;&d;&d;"><!ENTITY f "&e;&e;&e;&e;&e;&e;&e;&e;&e;&e;"><!ENTITY g "&f;&f;&f;&f;&f;&f;&f;&f;&f;&f;"><!ENTITY h "&g;&g;&g;&g;&g;&g;&g;&g;&g;&g;"><!ENTITY i "&h;&h;&h;&h;&h;&h;&h;&h;&h;&h;">]><l>&i;</l>"#;
        // Either an error or a bounded document; it must finish quickly and not explode.
        if let Ok(d) = parse(bomb, "bomb.xml") {
            assert!(text_of(d.root_element()).len() < 100_000_000);
        }
    }
}
