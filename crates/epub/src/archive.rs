//! Safe, in-memory access to the entries of an EPUB zip (PRD §9.10).
//!
//! Nothing is ever extracted to disk. All entry names are validated when the archive is
//! opened and every read is bounded, so a hostile file cannot escape the book folder or
//! exhaust memory.

use std::collections::HashMap;
use std::io::{Read, Seek};

use zip::ZipArchive;

use crate::error::{EpubError, UnsafeReason};
use crate::path::validate_entry_name;

/// Resource limits for one archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Largest decompressed size of a single entry.
    pub max_entry_bytes: u64,
    /// Largest sum of all decompressed sizes.
    pub max_total_bytes: u64,
    /// Compression ratio above which an entry is a zip bomb (applied to entries over
    /// `ratio_floor_bytes`, because tiny entries compress extremely well legitimately).
    pub max_ratio: u64,
    pub ratio_floor_bytes: u64,
    pub max_entries: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entry_bytes: 64 << 20,
            max_total_bytes: 1 << 30,
            max_ratio: 200,
            ratio_floor_bytes: 1 << 20,
            max_entries: 50_000,
        }
    }
}

pub struct EpubArchive<R: Read + Seek> {
    zip: ZipArchive<R>,
    /// Normalised entry name → index.
    index: HashMap<String, usize>,
    names: Vec<String>,
    limits: Limits,
}

impl<R: Read + Seek> EpubArchive<R> {
    /// Open the archive and validate every entry before anything is read.
    pub fn open(reader: R, limits: Limits) -> Result<Self, EpubError> {
        let mut zip = ZipArchive::new(reader).map_err(|e| EpubError::NotAZip(e.to_string()))?;
        let count = zip.len();
        if count > limits.max_entries {
            return Err(EpubError::Unsafe(UnsafeReason::TooManyEntries(count)));
        }
        let mut index = HashMap::with_capacity(count);
        let mut names = Vec::with_capacity(count);
        let mut total = 0u64;
        for i in 0..count {
            let f = zip.by_index_raw(i)?;
            let name = f
                .name()
                .map_err(|_| EpubError::Unsafe(UnsafeReason::InvalidName))?
                .into_owned();
            validate_entry_name(&name).map_err(EpubError::Unsafe)?;
            if f.is_dir() || name.ends_with('/') {
                continue;
            }
            let (size, packed) = (f.size(), f.compressed_size());
            if size > limits.max_entry_bytes {
                return Err(EpubError::Unsafe(UnsafeReason::EntryTooLarge {
                    name,
                    size,
                }));
            }
            if size > limits.ratio_floor_bytes && size / packed.max(1) > limits.max_ratio {
                return Err(EpubError::Unsafe(UnsafeReason::CompressionRatio { name }));
            }
            total = total.saturating_add(size);
            if total > limits.max_total_bytes {
                return Err(EpubError::Unsafe(UnsafeReason::TotalTooLarge {
                    size: total,
                }));
            }
            // Duplicate names: the last one wins, as in most readers.
            index.insert(name.replace('\\', "/"), i);
            names.push(name);
        }
        Ok(Self {
            zip,
            index,
            names,
            limits,
        })
    }

    /// File names (not directories) in archive order.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn contains(&self, name: &str) -> bool {
        self.lookup(name).is_some()
    }

    /// Exact match first; then a case-insensitive match if it is unambiguous (EPUBs written on
    /// Windows often disagree with their own hrefs about case).
    fn lookup(&self, name: &str) -> Option<usize> {
        if let Some(&i) = self.index.get(name) {
            return Some(i);
        }
        let lower = name.to_lowercase();
        let mut hits = self
            .index
            .iter()
            .filter(|(k, _)| k.to_lowercase() == lower)
            .map(|(_, &i)| i);
        let first = hits.next()?;
        hits.next().is_none().then_some(first)
    }

    /// Read one entry fully, never more than the per-entry limit even if the header lies.
    pub fn read(&mut self, name: &str) -> Result<Vec<u8>, EpubError> {
        let i = self
            .lookup(name)
            .ok_or_else(|| EpubError::EntryMissing(name.to_string()))?;
        let f = self.zip.by_index(i)?;
        let limit = self.limits.max_entry_bytes;
        let mut out = Vec::with_capacity(f.size().min(limit) as usize);
        f.take(limit + 1).read_to_end(&mut out)?;
        if out.len() as u64 > limit {
            return Err(EpubError::Unsafe(UnsafeReason::EntryTooLarge {
                name: name.to_string(),
                size: out.len() as u64,
            }));
        }
        Ok(out)
    }

    /// Read an entry as text, handling a UTF-8 or UTF-16 byte-order mark.
    pub fn read_text(&mut self, name: &str) -> Result<String, EpubError> {
        Ok(decode_text(&self.read(name)?))
    }
}

/// Decode XML or HTML bytes: UTF-8 (BOM stripped), UTF-16 with a BOM, else lossy UTF-8.
pub fn decode_text(bytes: &[u8]) -> String {
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn utf16(bytes: &[u8], f: fn([u8; 2]) -> u16) -> String {
    let (pairs, _) = bytes.as_chunks::<2>();
    let units: Vec<u16> = pairs.iter().map(|c| f(*c)).collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;
    use n2a_testkit::{EpubBuilder, EpubVersion, corpus};
    use std::io::{Cursor, Write};

    fn fixture(name: &str) -> Vec<u8> {
        corpus()
            .into_iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("no fixture {name}"))
            .bytes()
    }

    fn open(bytes: Vec<u8>) -> Result<EpubArchive<Cursor<Vec<u8>>>, EpubError> {
        EpubArchive::open(Cursor::new(bytes), Limits::default())
    }

    fn zip_with(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in entries {
            z.start_file(*name, zip::write::SimpleFileOptions::default())
                .expect("start");
            z.write_all(data).expect("write");
        }
        z.finish().expect("finish").into_inner()
    }

    #[test]
    fn reads_entries_of_a_valid_epub() {
        let mut a = open(fixture("epub3_basic")).expect("open");
        assert!(a.names().iter().any(|n| n == "OEBPS/content.opf"));
        assert_eq!(a.read("mimetype").expect("read"), b"application/epub+zip");
        assert!(
            a.read_text("OEBPS/content.opf")
                .expect("opf")
                .contains("<package")
        );
        assert!(matches!(a.read("nope"), Err(EpubError::EntryMissing(_))));
    }

    #[test]
    fn path_traversal_entries_are_refused() {
        let err = open(fixture("path_traversal"))
            .err()
            .expect("must be refused");
        assert!(
            matches!(err, EpubError::Unsafe(UnsafeReason::ParentTraversal(_))),
            "{err:?}"
        );
        assert_eq!(err.code(), n2a_core::ErrorCode::EpubUnsafePath);
    }

    #[test]
    fn the_zip_bomb_is_refused() {
        let err = open(fixture("zip_bomb")).err().expect("must be refused");
        assert!(
            matches!(err, EpubError::Unsafe(UnsafeReason::EntryTooLarge { .. })),
            "{err:?}"
        );
        assert_eq!(err.code(), n2a_core::ErrorCode::EpubTooLarge);
    }

    #[test]
    fn a_high_compression_ratio_is_refused_even_under_the_size_limit() {
        let bytes = EpubBuilder::new(EpubVersion::V3)
            .raw_entry("OEBPS/zeros.bin", vec![0u8; 32 << 20])
            .build();
        let err = open(bytes).err().expect("must be refused");
        assert!(
            matches!(
                err,
                EpubError::Unsafe(UnsafeReason::CompressionRatio { .. })
            ),
            "{err:?}"
        );
    }

    #[test]
    fn small_highly_compressible_entries_are_fine() {
        let bytes = EpubBuilder::new(EpubVersion::V3)
            .raw_entry("OEBPS/pad.txt", vec![b' '; 512 << 10])
            .build();
        assert!(open(bytes).is_ok());
    }

    #[test]
    fn total_and_count_limits() {
        let small = Limits {
            max_total_bytes: 100,
            ..Limits::default()
        };
        let err = EpubArchive::open(
            Cursor::new(zip_with(&[("a", vec![1; 80]), ("b", vec![2; 80])])),
            small,
        )
        .err()
        .expect("refused");
        assert!(
            matches!(err, EpubError::Unsafe(UnsafeReason::TotalTooLarge { .. })),
            "{err:?}"
        );
        let few = Limits {
            max_entries: 1,
            ..Limits::default()
        };
        let err = EpubArchive::open(Cursor::new(zip_with(&[("a", vec![]), ("b", vec![])])), few)
            .err()
            .expect("refused");
        assert!(matches!(
            err,
            EpubError::Unsafe(UnsafeReason::TooManyEntries(2))
        ));
    }

    #[test]
    fn reads_are_bounded_even_if_the_entry_is_larger_than_declared() {
        let limits = Limits {
            max_entry_bytes: 10,
            ..Limits::default()
        };
        // Opening already refuses it; build a permissive archive and shrink the limit after.
        let mut a = EpubArchive::open(
            Cursor::new(zip_with(&[("a", vec![7; 10])])),
            Limits::default(),
        )
        .expect("open");
        a.limits = limits;
        assert_eq!(a.read("a").expect("fits").len(), 10);
        a.limits.max_entry_bytes = 9;
        assert!(matches!(
            a.read("a"),
            Err(EpubError::Unsafe(UnsafeReason::EntryTooLarge { .. }))
        ));
    }

    #[test]
    fn not_a_zip_is_reported() {
        let err = open(fixture("not_a_zip")).err().expect("refused");
        assert!(matches!(err, EpubError::NotAZip(_)), "{err:?}");
        assert_eq!(err.code(), n2a_core::ErrorCode::EpubInvalidArchive);
        assert!(matches!(open(vec![]), Err(EpubError::NotAZip(_))));
    }

    #[test]
    fn lookup_falls_back_to_a_unique_case_insensitive_match() {
        let mut a = open(zip_with(&[
            ("OEBPS/Chapter1.XHTML", b"x".to_vec()),
            ("A/b.txt", b"1".to_vec()),
            ("a/B.txt", b"2".to_vec()),
        ]))
        .expect("open");
        assert_eq!(a.read("OEBPS/chapter1.xhtml").expect("ci"), b"x");
        assert_eq!(
            a.read("A/b.txt").expect("exact"),
            b"1",
            "an exact match wins"
        );
        assert_eq!(a.read("a/B.txt").expect("exact"), b"2");
        assert!(
            matches!(a.read("a/b.txt"), Err(EpubError::EntryMissing(_))),
            "two case-insensitive candidates are ambiguous"
        );
        assert!(
            matches!(a.read("A/B.TXT"), Err(EpubError::EntryMissing(_))),
            "ambiguous case-insensitive match is refused"
        );
    }

    #[test]
    fn directories_are_not_listed_and_backslash_names_normalise() {
        let a = open(zip_with(&[
            ("dir/", vec![]),
            ("OEBPS\\x.xhtml", b"1".to_vec()),
        ]))
        .expect("open");
        assert!(a.contains("OEBPS/x.xhtml"));
        assert!(!a.names().iter().any(|n| n == "dir/"));
    }

    #[test]
    fn text_decoding_handles_boms() {
        assert_eq!(decode_text(b"\xEF\xBB\xBFhello"), "hello");
        assert_eq!(decode_text(&[0xFF, 0xFE, b'h', 0, b'i', 0]), "hi");
        assert_eq!(decode_text(&[0xFE, 0xFF, 0, b'h', 0, b'i']), "hi");
        assert_eq!(decode_text("héllo".as_bytes()), "héllo");
        assert_eq!(decode_text(&[b'a', 0xFF, b'b']), "a\u{FFFD}b");
    }

    #[test]
    fn every_valid_corpus_fixture_opens() {
        for f in corpus()
            .iter()
            .filter(|f| f.kind == n2a_testkit::FixtureKind::Valid)
        {
            open(f.bytes()).unwrap_or_else(|e| panic!("{}: {e}", f.name));
        }
    }
}
