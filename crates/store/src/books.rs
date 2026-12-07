//! Books and their stored source files.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use n2a_core::BookId;
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::db::{Store, path_text};
use crate::error::{Result, StoreError};
use crate::fs::atomic_write;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Book {
    pub id: BookId,
    pub title: String,
    pub authors: Vec<String>,
    pub language: Option<String>,
    /// Remaining package metadata, as JSON.
    pub metadata: serde_json::Value,
    pub source_sha256: String,
    pub source_filename: String,
    pub epub_version: String,
    pub cover_ext: Option<String>,
    pub output_root: Option<PathBuf>,
    pub tts_profile: Option<serde_json::Value>,
    pub imported_at: i64,
}

/// What was stored for a book's source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceInfo {
    pub sha256: String,
    pub size: u64,
    pub path: PathBuf,
}

const COLUMNS: &str = "id, title, authors, language, metadata, source_sha256, source_filename, \
                       epub_version, cover_ext, output_root, tts_profile, imported_at";

fn invalid(what: &str, e: impl std::fmt::Display) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        0,
        rusqlite::types::Type::Text,
        format!("{what}: {e}").into(),
    )
}

fn row_to_book(r: &Row<'_>) -> rusqlite::Result<Book> {
    let id: String = r.get(0)?;
    let authors: String = r.get(2)?;
    let metadata: String = r.get(4)?;
    let output_root: Option<String> = r.get(9)?;
    let tts: Option<String> = r.get(10)?;
    Ok(Book {
        id: BookId::parse(&id).ok_or_else(|| invalid("book id", &id))?,
        title: r.get(1)?,
        authors: serde_json::from_str(&authors).map_err(|e| invalid("authors", e))?,
        language: r.get(3)?,
        metadata: serde_json::from_str(&metadata).map_err(|e| invalid("metadata", e))?,
        source_sha256: r.get(5)?,
        source_filename: r.get(6)?,
        epub_version: r.get(7)?,
        cover_ext: r.get(8)?,
        output_root: output_root.map(PathBuf::from),
        tts_profile: tts
            .map(|t| serde_json::from_str(&t))
            .transpose()
            .map_err(|e| invalid("tts_profile", e))?,
        imported_at: r.get(11)?,
    })
}

/// SHA-256 and size of a file, read in chunks.
pub fn hash_file(path: &Path) -> Result<(String, u64)> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut size = 0u64;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        size += n as u64;
    }
    Ok((hex::encode(h.finalize()), size))
}

impl Store {
    pub fn insert_book(&self, b: &Book) -> Result<()> {
        let output_root = b.output_root.as_deref().map(path_text).transpose()?;
        self.with_conn(|c| {
            c.execute(
                &format!(
                    "INSERT INTO books ({COLUMNS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)"
                ),
                params![
                    b.id.to_string(),
                    b.title,
                    serde_json::to_string(&b.authors)?,
                    b.language,
                    serde_json::to_string(&b.metadata)?,
                    b.source_sha256,
                    b.source_filename,
                    b.epub_version,
                    b.cover_ext,
                    output_root,
                    b.tts_profile
                        .as_ref()
                        .map(serde_json::to_string)
                        .transpose()?,
                    b.imported_at,
                ],
            )?;
            Ok(())
        })
    }

    pub fn get_book(&self, id: BookId) -> Result<Option<Book>> {
        self.with_conn(|c| {
            Ok(c.query_row(
                &format!("SELECT {COLUMNS} FROM books WHERE id = ?1"),
                params![id.to_string()],
                row_to_book,
            )
            .optional()?)
        })
    }

    pub fn require_book(&self, id: BookId) -> Result<Book> {
        self.get_book(id)?
            .ok_or_else(|| StoreError::NotFound(format!("book {id}")))
    }

    /// All books, most recently imported first.
    pub fn list_books(&self) -> Result<Vec<Book>> {
        self.with_conn(|c| {
            let mut st = c.prepare(&format!(
                "SELECT {COLUMNS} FROM books ORDER BY imported_at DESC, id DESC"
            ))?;
            let rows = st
                .query_map([], row_to_book)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows)
        })
    }

    /// Books imported from byte-identical files (duplicate detection, LIB-07).
    pub fn find_books_by_sha256(&self, sha256: &str) -> Result<Vec<Book>> {
        self.with_conn(|c| {
            let mut st = c.prepare(&format!(
                "SELECT {COLUMNS} FROM books WHERE source_sha256 = ?1 ORDER BY imported_at"
            ))?;
            let rows = st
                .query_map(params![sha256], row_to_book)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows)
        })
    }

    pub fn set_book_output_root(&self, id: BookId, root: Option<&Path>) -> Result<()> {
        let text = root.map(path_text).transpose()?;
        self.update_book_column(id, "output_root", text)
    }

    pub fn set_book_tts_profile(
        &self,
        id: BookId,
        profile: Option<&serde_json::Value>,
    ) -> Result<()> {
        let text = profile.map(serde_json::to_string).transpose()?;
        self.update_book_column(id, "tts_profile", text)
    }

    pub fn set_book_cover_ext(&self, id: BookId, ext: Option<&str>) -> Result<()> {
        self.update_book_column(id, "cover_ext", ext.map(str::to_string))
    }

    fn update_book_column(&self, id: BookId, column: &str, value: Option<String>) -> Result<()> {
        let n = self.with_conn(|c| {
            Ok(c.execute(
                &format!("UPDATE books SET {column} = ?1 WHERE id = ?2"),
                params![value, id.to_string()],
            )?)
        })?;
        if n == 0 {
            Err(StoreError::NotFound(format!("book {id}")))
        } else {
            Ok(())
        }
    }

    /// Remove a book, its chapter map, jobs and stored source. Refuses while a job is active.
    /// Output files in the user's output folder are never touched.
    pub fn delete_book(&self, id: BookId) -> Result<()> {
        self.with_tx(|tx| {
            let active: i64 = tx.query_row(
                "SELECT count(*) FROM jobs WHERE book_id = ?1 AND status IN ('queued','running','paused','blocked')",
                params![id.to_string()],
                |r| r.get(0),
            )?;
            if active > 0 {
                return Err(StoreError::ActiveJobExists(id.to_string()));
            }
            let n = tx.execute("DELETE FROM books WHERE id = ?1", params![id.to_string()])?;
            if n == 0 {
                return Err(StoreError::NotFound(format!("book {id}")));
            }
            Ok(())
        })?;
        // Best effort: the database is already consistent without these files.
        let _ = std::fs::remove_dir_all(self.dirs().project_dir(id));
        Ok(())
    }

    /// Copy an EPUB into `projects/<id>/source.epub`, hashing it on the way. The file appears
    /// atomically; a failed copy leaves nothing behind.
    pub fn store_source_epub(&self, id: BookId, src: &Path) -> Result<SourceInfo> {
        let dest = self.dirs().source_epub(id);
        let dir = dest.parent().map(Path::to_path_buf).unwrap_or_default();
        std::fs::create_dir_all(&dir)?;
        let tmp = dir.join("source.epub.part");
        let result = (|| -> Result<(String, u64)> {
            let mut input = std::fs::File::open(src)?;
            let mut out = std::fs::File::create(&tmp)?;
            let mut h = Sha256::new();
            let mut buf = vec![0u8; 1 << 16];
            let mut size = 0u64;
            loop {
                let n = input.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
                out.write_all(&buf[..n])?;
                size += n as u64;
            }
            out.sync_all()?;
            std::fs::rename(&tmp, &dest)?;
            Ok((hex::encode(h.finalize()), size))
        })();
        match result {
            Ok((sha256, size)) => Ok(SourceInfo {
                sha256,
                size,
                path: dest,
            }),
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                Err(e)
            }
        }
    }

    /// Store a cover image next to the source and record its extension.
    pub fn store_cover(&self, id: BookId, ext: &str, bytes: &[u8]) -> Result<PathBuf> {
        let ext = ext.trim_start_matches('.').to_ascii_lowercase();
        if ext.is_empty() || !ext.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(StoreError::InvalidData(format!(
                "bad cover extension {ext:?}"
            )));
        }
        let path = self.dirs().cover(id, &ext);
        atomic_write(&path, bytes)?;
        self.set_book_cover_ext(id, Some(&ext))?;
        Ok(path)
    }

    /// Whether the book has a job that has not finished.
    pub fn has_active_job(&self, id: BookId) -> Result<bool> {
        self.with_conn(|c| {
            let n: i64 = c.query_row(
                "SELECT count(*) FROM jobs WHERE book_id = ?1 AND status IN ('queued','running','paused','blocked')",
                params![id.to_string()],
                |r| r.get(0),
            )?;
            Ok(n > 0)
        })
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    pub fn sample_book(sha: &str) -> Book {
        Book {
            id: BookId::new(),
            title: "A Tale".into(),
            authors: vec!["Ada Example".into(), "Bo Second".into()],
            language: Some("en".into()),
            metadata: serde_json::json!({"publisher": "P", "tags": ["a", "b"]}),
            source_sha256: sha.into(),
            source_filename: "tale.epub".into(),
            epub_version: "3.0".into(),
            cover_ext: None,
            output_root: Some(PathBuf::from("/out")),
            tts_profile: Some(serde_json::json!({"voice": "v", "speed": 1.0})),
            imported_at: 1_700_000_000,
        }
    }

    pub fn temp_store() -> (tempfile::TempDir, Store) {
        let t = tempfile::tempdir().expect("tempdir");
        let s = Store::open(crate::paths::AppDirs::at(t.path().join("data"))).expect("open");
        (t, s)
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;

    #[test]
    fn book_round_trip() {
        let (_t, s) = temp_store();
        let b = sample_book("aa");
        s.insert_book(&b).expect("insert");
        assert_eq!(s.get_book(b.id).expect("get"), Some(b.clone()));
        assert_eq!(s.require_book(b.id).expect("require"), b);
        assert_eq!(s.get_book(BookId::new()).expect("get"), None);
        assert!(matches!(
            s.require_book(BookId::new()),
            Err(StoreError::NotFound(_))
        ));
    }

    #[test]
    fn list_orders_newest_first() {
        let (_t, s) = temp_store();
        let mut old = sample_book("a");
        old.imported_at = 100;
        let mut new = sample_book("b");
        new.imported_at = 200;
        s.insert_book(&old).expect("insert");
        s.insert_book(&new).expect("insert");
        let ids: Vec<_> = s.list_books().expect("list").iter().map(|b| b.id).collect();
        assert_eq!(ids, vec![new.id, old.id]);
    }

    #[test]
    fn duplicate_lookup_by_hash() {
        let (_t, s) = temp_store();
        let a = sample_book("same");
        let b = sample_book("same");
        let c = sample_book("other");
        for x in [&a, &b, &c] {
            s.insert_book(x).expect("insert");
        }
        assert_eq!(s.find_books_by_sha256("same").expect("find").len(), 2);
        assert_eq!(s.find_books_by_sha256("none").expect("find").len(), 0);
    }

    #[test]
    fn column_updates() {
        let (_t, s) = temp_store();
        let b = sample_book("x");
        s.insert_book(&b).expect("insert");
        s.set_book_output_root(b.id, Some(Path::new("/new/root")))
            .expect("set");
        s.set_book_tts_profile(b.id, None).expect("set");
        let got = s.require_book(b.id).expect("get");
        assert_eq!(got.output_root.as_deref(), Some(Path::new("/new/root")));
        assert_eq!(got.tts_profile, None);
        assert!(matches!(
            s.set_book_output_root(BookId::new(), None),
            Err(StoreError::NotFound(_))
        ));
    }

    #[test]
    fn source_is_copied_hashed_and_matches_hash_file() {
        let (t, s) = temp_store();
        let src = t.path().join("in.epub");
        std::fs::write(&src, b"epub bytes").expect("write");
        let id = BookId::new();
        let info = s.store_source_epub(id, &src).expect("store");
        assert_eq!(info.size, 10);
        assert_eq!(info.path, s.dirs().source_epub(id));
        assert_eq!(std::fs::read(&info.path).expect("read"), b"epub bytes");
        assert_eq!(hash_file(&src).expect("hash"), (info.sha256.clone(), 10));
        assert_eq!(info.sha256.len(), 64);
        assert!(!s.dirs().project_dir(id).join("source.epub.part").exists());
    }

    #[test]
    fn missing_source_leaves_nothing_behind() {
        let (t, s) = temp_store();
        let id = BookId::new();
        assert!(
            s.store_source_epub(id, &t.path().join("nope.epub"))
                .is_err()
        );
        assert!(!s.dirs().source_epub(id).exists());
        assert!(!s.dirs().project_dir(id).join("source.epub.part").exists());
    }

    #[test]
    fn cover_is_stored_and_recorded() {
        let (_t, s) = temp_store();
        let b = sample_book("c");
        s.insert_book(&b).expect("insert");
        let p = s.store_cover(b.id, ".PNG", b"png").expect("cover");
        assert!(p.ends_with("cover.png"));
        assert_eq!(
            s.require_book(b.id).expect("get").cover_ext.as_deref(),
            Some("png")
        );
        assert!(s.store_cover(b.id, "../x", b"").is_err());
    }

    #[test]
    fn delete_removes_rows_and_project_files() {
        let (t, s) = temp_store();
        let b = sample_book("d");
        s.insert_book(&b).expect("insert");
        let src = t.path().join("in.epub");
        std::fs::write(&src, b"x").expect("write");
        s.store_source_epub(b.id, &src).expect("store");
        s.delete_book(b.id).expect("delete");
        assert_eq!(s.get_book(b.id).expect("get"), None);
        assert!(!s.dirs().project_dir(b.id).exists());
        assert!(matches!(s.delete_book(b.id), Err(StoreError::NotFound(_))));
    }
}
