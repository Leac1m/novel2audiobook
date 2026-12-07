//! Writes every corpus fixture to `<dir>/<name>.epub` (default `target/fixtures`) for manual
//! inspection in a reader or `epubcheck`. Pass `--skip-broken` to omit the broken ones.

use std::path::PathBuf;

use n2a_testkit::{FixtureKind, corpus};

fn main() -> std::io::Result<()> {
    let mut dir = PathBuf::from("target/fixtures");
    let mut skip_broken = false;
    for a in std::env::args().skip(1) {
        if a == "--skip-broken" {
            skip_broken = true;
        } else {
            dir = PathBuf::from(a);
        }
    }
    std::fs::create_dir_all(&dir)?;
    for f in corpus() {
        if skip_broken && f.kind == FixtureKind::Broken {
            continue;
        }
        let path = dir.join(format!("{}.epub", f.name));
        std::fs::write(&path, f.bytes())?;
        println!("{:<28} {:?}  {}", f.name, f.kind, path.display());
    }
    Ok(())
}
