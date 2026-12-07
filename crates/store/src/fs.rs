//! Atomic file writes: temp file in the same directory, fsync, rename.

use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::Result;

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Write `bytes` to `path` so that readers see either the old file or the whole new file,
/// never a partial one. The parent directory is created if needed.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(
        ".{name}.{}-{}.part",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    // Persist the rename itself (not possible on Windows, where directories cannot be opened).
    #[cfg(unix)]
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_new_and_replaces_existing_files() {
        let t = tempfile::tempdir().expect("tempdir");
        let p = t.path().join("sub").join("a.json");
        atomic_write(&p, b"one").expect("write");
        assert_eq!(std::fs::read(&p).expect("read"), b"one");
        atomic_write(&p, b"two!").expect("rewrite");
        assert_eq!(std::fs::read(&p).expect("read"), b"two!");
    }

    #[test]
    fn leaves_no_temporary_files_behind() {
        let t = tempfile::tempdir().expect("tempdir");
        let p = t.path().join("a.txt");
        atomic_write(&p, b"x").expect("write");
        atomic_write(&p, b"y").expect("write");
        let names: Vec<_> = std::fs::read_dir(t.path())
            .expect("dir")
            .map(|e| e.expect("entry").file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("a.txt")]);
    }

    #[test]
    fn failure_cleans_up_and_keeps_the_old_file() {
        let t = tempfile::tempdir().expect("tempdir");
        // The target is a directory, so the final rename fails.
        let p = t.path().join("target");
        std::fs::create_dir(&p).expect("mkdir");
        assert!(atomic_write(&p, b"x").is_err());
        assert!(p.is_dir());
        let leftovers = std::fs::read_dir(t.path()).expect("dir").count();
        assert_eq!(leftovers, 1, "no .part file left behind");
    }
}
