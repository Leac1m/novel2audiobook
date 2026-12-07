//! Safe extraction (architecture §5.1 rules): every entry path is validated before anything
//! is written; absolute paths, `..`, drive prefixes, devices and links that escape the
//! destination are rejected, and total size and entry count are capped.

use std::fs::File;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use crate::{FetchError, Result, io as io_err};

#[derive(Debug, Clone, Copy)]
pub struct ExtractLimits {
    pub max_entries: usize,
    pub max_total_bytes: u64,
}

impl Default for ExtractLimits {
    fn default() -> Self {
        Self {
            max_entries: 20_000,
            max_total_bytes: 2 << 30,
        }
    }
}

/// Validate an archive entry name and join it under `dest`.
fn safe_join(dest: &Path, name: &str) -> Result<PathBuf> {
    let bad = || FetchError::UnsafeEntry(name.to_string());
    if name.is_empty() || name.contains(['\0', '\\', ':']) {
        return Err(bad());
    }
    let mut out = dest.to_path_buf();
    for c in Path::new(name).components() {
        match c {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => return Err(bad()),
        }
    }
    if out == dest { Err(bad()) } else { Ok(out) }
}

/// A symlink target must be relative and stay inside `dest` once resolved lexically.
fn link_target_ok(dest: &Path, link_path: &Path, target: &Path) -> bool {
    if target.is_absolute() {
        return false;
    }
    let mut cur = link_path.parent().unwrap_or(dest).to_path_buf();
    for c in target.components() {
        match c {
            Component::Normal(p) => cur.push(p),
            Component::CurDir => {}
            Component::ParentDir => {
                if !cur.pop() {
                    return false;
                }
            }
            _ => return false,
        }
        if !cur.starts_with(dest) {
            return false;
        }
    }
    cur.starts_with(dest)
}

struct Budget {
    limits: ExtractLimits,
    entries: usize,
    bytes: u64,
}

impl Budget {
    fn entry(&mut self) -> Result<()> {
        self.entries += 1;
        if self.entries > self.limits.max_entries {
            return Err(FetchError::ArchiveTooLarge(format!(
                "more than {} entries",
                self.limits.max_entries
            )));
        }
        Ok(())
    }
    fn declared(&mut self, size: u64) -> Result<()> {
        self.bytes = self.bytes.saturating_add(size);
        if self.bytes > self.limits.max_total_bytes {
            return Err(FetchError::ArchiveTooLarge(format!(
                "more than {} bytes unpacked",
                self.limits.max_total_bytes
            )));
        }
        Ok(())
    }
}

/// Copy at most `limit` bytes; a stream longer than declared means a lying header.
fn copy_capped(r: &mut dyn Read, w: &mut File, limit: u64, path: &Path) -> Result<()> {
    let n = io::copy(&mut r.take(limit.saturating_add(1)), w).map_err(|e| io_err(path, e))?;
    if n > limit {
        return Err(FetchError::ArchiveTooLarge(
            "an entry is larger than it declares".into(),
        ));
    }
    Ok(())
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode & 0o755 | 0o600));
}
#[cfg(not(unix))]
fn set_mode(_: &Path, _: u32) {}

#[cfg(unix)]
fn make_symlink(target: &Path, link: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}
#[cfg(not(unix))]
fn make_symlink(_: &Path, _: &Path) -> io::Result<()> {
    Ok(()) // Windows archives carry no symlinks we need; skip them.
}

/// Extract a `.tar.gz` into `dest` (created if needed).
pub fn extract_tar_gz(archive: &Path, dest: &Path, limits: ExtractLimits) -> Result<()> {
    let f = File::open(archive).map_err(|e| io_err(archive, e))?;
    extract_tar(flate2::read::GzDecoder::new(f), dest, limits)
}

/// Extract a `.tar.xz` into `dest` (created if needed).
pub fn extract_tar_xz(archive: &Path, dest: &Path, limits: ExtractLimits) -> Result<()> {
    let f = File::open(archive).map_err(|e| io_err(archive, e))?;
    extract_tar(xz2::read::XzDecoder::new(f), dest, limits)
}

fn extract_tar<R: Read>(reader: R, dest: &Path, limits: ExtractLimits) -> Result<()> {
    std::fs::create_dir_all(dest).map_err(|e| io_err(dest, e))?;
    let mut tar = tar::Archive::new(reader);
    let mut budget = Budget {
        limits,
        entries: 0,
        bytes: 0,
    };
    let entries = tar
        .entries()
        .map_err(|e| FetchError::BadArchive(e.to_string()))?;
    let mut links: Vec<(PathBuf, PathBuf)> = Vec::new();
    for entry in entries {
        let mut entry = entry.map_err(|e| FetchError::BadArchive(e.to_string()))?;
        budget.entry()?;
        let name = entry
            .path()
            .map_err(|e| FetchError::BadArchive(e.to_string()))?
            .to_string_lossy()
            .into_owned();
        let kind = entry.header().entry_type();
        if kind.is_pax_global_extensions()
            || kind.is_pax_local_extensions()
            || kind.is_gnu_longname()
            || kind.is_gnu_longlink()
        {
            continue;
        }
        let out = safe_join(dest, name.trim_end_matches('/'))?;
        if kind.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| io_err(&out, e))?;
        } else if kind.is_file() {
            let size = entry.size();
            budget.declared(size)?;
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p).map_err(|e| io_err(p, e))?;
            }
            let mut f = File::create(&out).map_err(|e| io_err(&out, e))?;
            copy_capped(&mut entry, &mut f, size, &out)?;
            set_mode(&out, entry.header().mode().unwrap_or(0o644));
        } else if kind.is_symlink() {
            let target = entry
                .link_name()
                .map_err(|e| FetchError::BadArchive(e.to_string()))?
                .ok_or_else(|| FetchError::UnsafeEntry(name.clone()))?
                .into_owned();
            if !link_target_ok(dest, &out, &target) {
                return Err(FetchError::UnsafeEntry(format!(
                    "{name} -> {}",
                    target.display()
                )));
            }
            links.push((out, target));
        } else {
            return Err(FetchError::UnsafeEntry(format!(
                "{name} (unsupported entry type)"
            )));
        }
    }
    // Links last, so a link can never redirect where a later file is written.
    for (out, target) in links {
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p).map_err(|e| io_err(p, e))?;
        }
        let _ = std::fs::remove_file(&out);
        make_symlink(&target, &out).map_err(|e| io_err(&out, e))?;
    }
    Ok(())
}

/// Extract a `.zip` into `dest` (created if needed).
pub fn extract_zip(archive: &Path, dest: &Path, limits: ExtractLimits) -> Result<()> {
    std::fs::create_dir_all(dest).map_err(|e| io_err(dest, e))?;
    let f = File::open(archive).map_err(|e| io_err(archive, e))?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| FetchError::BadArchive(e.to_string()))?;
    let mut budget = Budget {
        limits,
        entries: 0,
        bytes: 0,
    };
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| FetchError::BadArchive(e.to_string()))?;
        budget.entry()?;
        let name = entry
            .name()
            .map_err(|e| FetchError::BadArchive(e.to_string()))?
            .to_string();
        if entry.is_symlink() {
            return Err(FetchError::UnsafeEntry(format!("{name} (symbolic link)")));
        }
        let out = safe_join(dest, name.trim_end_matches('/'))?;
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| io_err(&out, e))?;
            continue;
        }
        let size = entry.size();
        budget.declared(size)?;
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p).map_err(|e| io_err(p, e))?;
        }
        let mut f = File::create(&out).map_err(|e| io_err(&out, e))?;
        copy_capped(&mut entry, &mut f, size, &out)?;
        if let Some(mode) = entry.unix_mode() {
            set_mode(&out, mode);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tar_gz(path: &Path, build: impl FnOnce(&mut tar::Builder<flate2::write::GzEncoder<File>>)) {
        let enc = flate2::write::GzEncoder::new(
            File::create(path).expect("create"),
            flate2::Compression::fast(),
        );
        let mut b = tar::Builder::new(enc);
        build(&mut b);
        b.into_inner().expect("finish").finish().expect("gz");
    }

    fn add_file(
        b: &mut tar::Builder<flate2::write::GzEncoder<File>>,
        name: &str,
        data: &[u8],
        mode: u32,
    ) {
        let mut h = tar::Header::new_gnu();
        h.set_size(data.len() as u64);
        h.set_mode(mode);
        h.set_entry_type(tar::EntryType::Regular);
        // Set the raw name so `..` and absolute names can be written for the hostile cases.
        h.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
        h.set_cksum();
        b.append(&h, data).expect("append");
    }

    fn add_link(b: &mut tar::Builder<flate2::write::GzEncoder<File>>, name: &str, target: &str) {
        let mut h = tar::Header::new_gnu();
        h.set_size(0);
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_mode(0o777);
        b.append_link(&mut h, name, target).expect("link");
    }

    #[test]
    fn extracts_files_modes_and_safe_symlinks() {
        let d = tempfile::tempdir().expect("dir");
        let a = d.path().join("a.tar.gz");
        tar_gz(&a, |b| {
            add_file(b, "piper/piper", b"#!bin", 0o755);
            add_file(b, "piper/lib.so.1", b"lib", 0o644);
            add_link(b, "piper/lib.so", "lib.so.1");
        });
        let out = d.path().join("out");
        extract_tar_gz(&a, &out, ExtractLimits::default()).expect("extract");
        assert_eq!(
            std::fs::read(out.join("piper/piper")).expect("read"),
            b"#!bin"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(out.join("piper/piper"))
                    .expect("meta")
                    .permissions()
                    .mode()
                    & 0o111,
                0o111
            );
            assert_eq!(
                std::fs::read(out.join("piper/lib.so")).expect("via link"),
                b"lib"
            );
        }
    }

    #[test]
    fn hostile_tar_entries_are_rejected_before_writing() {
        for bad in ["../evil", "a/../../evil", "/etc/evil"] {
            let d = tempfile::tempdir().expect("dir");
            let a = d.path().join("a.tar.gz");
            tar_gz(&a, |b| add_file(b, bad, b"x", 0o644));
            let out = d.path().join("out");
            let err = extract_tar_gz(&a, &out, ExtractLimits::default()).expect_err(bad);
            assert!(matches!(err, FetchError::UnsafeEntry(_)), "{bad}: {err:?}");
            assert!(!d.path().join("evil").exists());
        }
    }

    #[test]
    fn symlinks_that_escape_are_rejected() {
        for target in ["/etc/passwd", "../../outside", "a/../../.."] {
            let d = tempfile::tempdir().expect("dir");
            let a = d.path().join("a.tar.gz");
            tar_gz(&a, |b| add_link(b, "x/link", target));
            let err = extract_tar_gz(&a, &d.path().join("out"), ExtractLimits::default())
                .expect_err(target);
            assert!(
                matches!(err, FetchError::UnsafeEntry(_)),
                "{target}: {err:?}"
            );
        }
    }

    #[test]
    fn size_and_entry_limits_apply() {
        let d = tempfile::tempdir().expect("dir");
        let a = d.path().join("a.tar.gz");
        tar_gz(&a, |b| {
            add_file(b, "one", &[0u8; 600], 0o644);
            add_file(b, "two", &[0u8; 600], 0o644);
        });
        let tight = ExtractLimits {
            max_entries: 10,
            max_total_bytes: 1000,
        };
        assert!(matches!(
            extract_tar_gz(&a, &d.path().join("o1"), tight),
            Err(FetchError::ArchiveTooLarge(_))
        ));
        let few = ExtractLimits {
            max_entries: 1,
            max_total_bytes: 1 << 20,
        };
        assert!(matches!(
            extract_tar_gz(&a, &d.path().join("o2"), few),
            Err(FetchError::ArchiveTooLarge(_))
        ));
    }

    #[test]
    fn extracts_tar_xz() {
        let d = tempfile::tempdir().expect("dir");
        let a = d.path().join("a.tar.xz");
        let enc = xz2::write::XzEncoder::new(File::create(&a).expect("create"), 1);
        let mut b = tar::Builder::new(enc);
        let mut h = tar::Header::new_gnu();
        h.set_size(5);
        h.set_mode(0o755);
        h.set_entry_type(tar::EntryType::Regular);
        b.append_data(&mut h, "top/bin/ffmpeg", &b"hello"[..])
            .expect("append");
        b.into_inner().expect("finish").finish().expect("xz");
        extract_tar_xz(&a, &d.path().join("out"), ExtractLimits::default()).expect("extract");
        assert_eq!(
            std::fs::read(d.path().join("out/top/bin/ffmpeg")).expect("read"),
            b"hello"
        );
        std::fs::write(&a, b"not xz").expect("write");
        assert!(extract_tar_xz(&a, &d.path().join("o2"), ExtractLimits::default()).is_err());
    }

    #[test]
    fn garbage_is_a_bad_archive() {
        let d = tempfile::tempdir().expect("dir");
        let a = d.path().join("a.tar.gz");
        std::fs::write(&a, b"definitely not gzip").expect("write");
        assert!(matches!(
            extract_tar_gz(&a, &d.path().join("o"), ExtractLimits::default()),
            Err(FetchError::BadArchive(_))
        ));
        let z = d.path().join("a.zip");
        std::fs::write(&z, b"nor a zip").expect("write");
        assert!(matches!(
            extract_zip(&z, &d.path().join("o2"), ExtractLimits::default()),
            Err(FetchError::BadArchive(_))
        ));
    }

    fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let mut w = zip::ZipWriter::new(File::create(path).expect("create"));
        for (n, data) in entries {
            w.start_file(*n, zip::write::SimpleFileOptions::default())
                .expect("start");
            w.write_all(data).expect("write");
        }
        w.finish().expect("finish");
    }

    #[test]
    fn extracts_zip_and_rejects_traversal() {
        let d = tempfile::tempdir().expect("dir");
        let ok = d.path().join("ok.zip");
        make_zip(
            &ok,
            &[
                ("piper/piper.exe", b"MZ"),
                ("piper/onnxruntime.dll", b"dll"),
            ],
        );
        extract_zip(&ok, &d.path().join("out"), ExtractLimits::default()).expect("extract");
        assert_eq!(
            std::fs::read(d.path().join("out/piper/piper.exe")).expect("read"),
            b"MZ"
        );

        for bad in ["../evil.txt", "/abs.txt", "C:/win.txt", "a\\..\\b"] {
            let z = d.path().join("bad.zip");
            make_zip(&z, &[(bad, b"x")]);
            let err =
                extract_zip(&z, &d.path().join("o"), ExtractLimits::default()).expect_err(bad);
            assert!(matches!(err, FetchError::UnsafeEntry(_)), "{bad}: {err:?}");
        }
        assert!(!d.path().join("evil.txt").exists());
    }

    #[test]
    fn safe_join_rules() {
        let d = Path::new("/dest");
        assert!(safe_join(d, "a/b.txt").is_ok());
        assert!(safe_join(d, "./a").is_ok());
        for bad in ["", "..", "a/../b", "/a", "a\\b", "a\0b"] {
            assert!(safe_join(d, bad).is_err(), "{bad:?}");
        }
    }
}
