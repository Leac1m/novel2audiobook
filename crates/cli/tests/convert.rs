//! `n2a convert` end to end with fake-piper and a real FFmpeg:
//! `cargo test -p n2a-cli --test convert -- --ignored`.
#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use n2a_testkit::epub::{NavPoint, NavSpec, chapter_xhtml, paragraphs};
use n2a_testkit::voice::write_fake_voice;
use n2a_testkit::{EpubBuilder, EpubVersion, fake_piper_path};

struct Env {
    dir: tempfile::TempDir,
}

impl Env {
    fn new() -> Env {
        let dir = tempfile::tempdir().expect("dir");
        write_fake_voice(&dir.path().join("voices"), "xx-test-low", 22_050).expect("voice");
        let e = Env { dir };
        assert!(
            e.run(
                &[
                    "runtime",
                    "use",
                    fake_piper_path()
                        .expect("fake-piper")
                        .to_str()
                        .expect("utf8")
                ],
                &[]
            )
            .status
            .success()
        );
        assert!(
            e.run(
                &[
                    "voices",
                    "add-dir",
                    e.dir.path().join("voices").to_str().expect("utf8")
                ],
                &[]
            )
            .status
            .success()
        );
        e
    }

    fn cmd(&self, args: &[&str], env: &[(&str, &str)]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_n2a"));
        c.args(args)
            .env("N2A_DATA_DIR", self.dir.path().join("data"))
            .stdin(Stdio::null());
        for (k, v) in env {
            c.env(k, v);
        }
        c
    }

    fn run(&self, args: &[&str], env: &[(&str, &str)]) -> std::process::Output {
        self.cmd(args, env).output().expect("run n2a")
    }

    fn spawn(&self, args: &[&str], env: &[(&str, &str)]) -> Child {
        self.cmd(args, env)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn n2a")
    }

    fn out(&self) -> PathBuf {
        self.dir.path().join("out")
    }

    fn book_dir(&self) -> PathBuf {
        self.out().join("Test Book")
    }

    fn convert(&self, epub: &Path, extra: &[&str], env: &[(&str, &str)]) -> std::process::Output {
        let out = self.out();
        let mut args = vec![
            "convert",
            epub.to_str().expect("utf8"),
            "--voice",
            "xx-test-low",
            "--out",
            out.to_str().expect("utf8"),
        ];
        args.extend_from_slice(extra);
        self.run(&args, env)
    }
}

/// A book whose chapter `i` (1-based) has an extra paragraph from `extra[i-1]`.
fn book(dir: &Path, extra: &[&str]) -> PathBuf {
    let mut b = EpubBuilder::new(EpubVersion::V3)
        .title("Test Book")
        .author("Ada Example");
    let mut nav = Vec::new();
    for (i, x) in extra.iter().enumerate() {
        let n = i + 1;
        let title = format!("Chapter {n}: Part {n}");
        let mut ps = paragraphs(n, 2);
        if !x.is_empty() {
            ps.push((*x).to_string());
        }
        b = b.chapter(&format!("c{n}.xhtml"), chapter_xhtml(Some(&title), &ps));
        nav.push(NavPoint::new(title, format!("c{n}.xhtml")));
    }
    let path = dir.join("test-book.epub");
    b.nav(NavSpec::Nav(nav))
        .write_to(&path)
        .expect("write epub");
    path
}

fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
    let t = Instant::now();
    while !cond() {
        assert!(
            t.elapsed() < Duration::from_secs(30),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn mp3s(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir.join("chapters"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    v.sort();
    v
}

fn text(o: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
#[ignore = "needs FFmpeg"]
fn a_failing_chapter_does_not_stop_the_book() {
    let e = Env::new();
    let epub = book(e.dir.path(), &["", "this one [[FAIL]]", ""]);
    let o = e.convert(&epub, &[], &[]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("failed: 002"), "{}", text(&o));
    let names: Vec<String> = mp3s(&e.book_dir())
        .iter()
        .map(|p| p.file_name().expect("name").to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names[0].starts_with("001") && names[1].starts_with("003"));
}

#[test]
#[ignore = "needs FFmpeg"]
fn unselected_chapters_are_never_sent_to_the_speech_engine() {
    let e = Env::new();
    // Chapters 1 and 4 would crash the engine if they were spoken.
    let epub = book(e.dir.path(), &["[[CRASH]]", "", "", "[[CRASH]]"]);
    let o = e.convert(&epub, &["--range", "2..3"], &[]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let names: Vec<String> = mp3s(&e.book_dir())
        .iter()
        .map(|p| p.file_name().expect("name").to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
}

#[cfg(unix)]
#[test]
#[ignore = "needs FFmpeg"]
fn kill_nine_during_a_chapter_then_run_again_resumes_without_regenerating() {
    let e = Env::new();
    let epub = book(e.dir.path(), &["", "", "[[SLOW]]"]);
    let mut child = e.spawn(
        &[
            "convert",
            epub.to_str().expect("utf8"),
            "--voice",
            "xx-test-low",
            "--out",
            e.out().to_str().expect("utf8"),
        ],
        &[("FAKE_PIPER_SLOW_MS", "20000")],
    );
    let dir = e.book_dir();
    wait_for("chapters 1 and 2 plus the start of 3", || {
        mp3s(&dir).len() == 2
            && std::fs::read_dir(dir.join(".n2a/tmp"))
                .map(|d| d.count() > 0)
                .unwrap_or(false)
    });
    child.kill().expect("kill -9");
    child.wait().expect("reap");
    let before: Vec<_> = mp3s(&dir)
        .iter()
        .map(|p| {
            std::fs::metadata(p)
                .expect("meta")
                .modified()
                .expect("mtime")
        })
        .collect();
    assert_eq!(before.len(), 2);

    let o = e.convert(&epub, &[], &[("FAKE_PIPER_SLOW_MS", "50")]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(text(&o).contains("resuming"), "{}", text(&o));
    let after = mp3s(&dir);
    assert_eq!(after.len(), 3);
    let kept: Vec<_> = after[..2]
        .iter()
        .map(|p| {
            std::fs::metadata(p)
                .expect("meta")
                .modified()
                .expect("mtime")
        })
        .collect();
    assert_eq!(before, kept, "finished chapters were not regenerated");
    assert_eq!(
        std::fs::read_dir(dir.join(".n2a/tmp")).expect("ls").count(),
        0
    );
}

#[cfg(unix)]
#[test]
#[ignore = "needs FFmpeg"]
fn ctrl_c_pauses_and_running_again_continues() {
    let e = Env::new();
    let epub = book(e.dir.path(), &["", "[[SLOW]]", ""]);
    let mut child = e.spawn(
        &[
            "convert",
            epub.to_str().expect("utf8"),
            "--voice",
            "xx-test-low",
            "--out",
            e.out().to_str().expect("utf8"),
        ],
        &[("FAKE_PIPER_SLOW_MS", "20000")],
    );
    let dir = e.book_dir();
    wait_for("chapter 2 started", || {
        mp3s(&dir).len() == 1
            && std::fs::read_dir(dir.join(".n2a/tmp"))
                .map(|d| d.count() > 0)
                .unwrap_or(false)
    });
    assert!(
        Command::new("kill")
            .args(["-INT", &child.id().to_string()])
            .status()
            .expect("kill")
            .success()
    );
    let t = Instant::now();
    let status = child.wait().expect("wait");
    assert!(
        t.elapsed() < Duration::from_secs(5),
        "pause must not wait for the slow chapter"
    );
    assert_eq!(status.code(), Some(2));
    assert_eq!(mp3s(&dir).len(), 1);

    let o = e.convert(&epub, &[], &[("FAKE_PIPER_SLOW_MS", "50")]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert_eq!(mp3s(&dir).len(), 3);
}

fn ffprobe_chapters(path: &Path) -> Vec<String> {
    let o = Command::new("ffprobe")
        .args(["-v", "error", "-show_chapters", "-of", "json"])
        .arg(path)
        .output()
        .expect("ffprobe");
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("json");
    v["chapters"]
        .as_array()
        .expect("chapters")
        .iter()
        .map(|c| c["tags"]["title"].as_str().expect("title").to_string())
        .collect()
}

#[test]
#[ignore = "needs FFmpeg"]
fn m4b_has_one_chapter_per_title_in_order_and_a_broken_input_leaves_mp3s_alone() {
    let e = Env::new();
    let epub = book(e.dir.path(), &["", "", ""]);
    let o = e.convert(&epub, &[], &[]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let dir = e.book_dir();
    let mp3_times: Vec<_> = mp3s(&dir)
        .iter()
        .map(|p| {
            std::fs::metadata(p)
                .expect("meta")
                .modified()
                .expect("mtime")
        })
        .collect();

    // A damaged AAC copy: the build must fail, say so, and leave every MP3 as it was.
    let aac: Vec<PathBuf> = std::fs::read_dir(dir.join(".n2a/aac"))
        .expect("aac dir")
        .flatten()
        .map(|d| d.path())
        .collect();
    let victim = aac[0].clone();
    let good = std::fs::read(&victim).expect("read");
    std::fs::write(&victim, b"not audio").expect("damage");
    let bad = e.run(&["m4b", "Test Book"], &[]);
    assert_eq!(bad.status.code(), Some(1), "{}", text(&bad));
    assert!(
        text(&bad).contains("MP3 chapter files are untouched"),
        "{}",
        text(&bad)
    );
    assert!(!dir.join("Test Book.m4b").exists(), "no partial audiobook");
    let after: Vec<_> = mp3s(&dir)
        .iter()
        .map(|p| {
            std::fs::metadata(p)
                .expect("meta")
                .modified()
                .expect("mtime")
        })
        .collect();
    assert_eq!(mp3_times, after);

    // Retry after the damage is gone.
    std::fs::write(&victim, good).expect("restore");
    let ok = e.run(&["m4b", "Test Book"], &[]);
    assert_eq!(ok.status.code(), Some(0), "{}", text(&ok));
    let m4b = dir.join("Test Book.m4b");
    assert!(m4b.is_file());
    assert_eq!(
        ffprobe_chapters(&m4b),
        vec![
            "Chapter 1: Part 1",
            "Chapter 2: Part 2",
            "Chapter 3: Part 3"
        ]
    );
    assert_eq!(
        std::fs::read_dir(dir.join(".n2a/tmp/m4b"))
            .map(|d| d.count())
            .unwrap_or(0),
        0,
        "scratch files are removed"
    );
}

#[test]
#[ignore = "needs FFmpeg"]
fn a_renamed_chapter_is_flagged_stale_and_only_remade_on_command() {
    let e = Env::new();
    let epub = book(e.dir.path(), &["", "", ""]);
    assert_eq!(e.convert(&epub, &[], &[]).status.code(), Some(0));
    let dir = e.book_dir();
    let files = mp3s(&dir);
    let mtimes = |v: &[PathBuf]| -> Vec<_> {
        v.iter()
            .map(|p| {
                std::fs::metadata(p)
                    .expect("meta")
                    .modified()
                    .expect("mtime")
            })
            .collect()
    };
    let before = mtimes(&files);
    let listed = text(&e.run(&["output", "Test Book"], &[]));
    assert!(!listed.contains("STALE"), "{listed}");

    let r = e.run(&["rename", "Test Book", "2", "A Different Name"], &[]);
    assert!(r.status.success(), "{}", text(&r));
    let listed = text(&e.run(&["output", "Test Book"], &[]));
    assert_eq!(listed.matches("STALE").count(), 1, "{listed}");
    assert_eq!(mtimes(&mp3s(&dir)), before, "flagging changes no files");

    std::thread::sleep(Duration::from_millis(1100));
    let g = e.run(&["regenerate", "Test Book"], &[]);
    assert_eq!(g.status.code(), Some(0), "{}", text(&g));
    let after = mtimes(&mp3s(&dir));
    assert_eq!(after[0], before[0]);
    assert_ne!(after[1], before[1], "the stale chapter was remade");
    assert_eq!(after[2], before[2]);
    let listed = text(&e.run(&["output", "Test Book"], &[]));
    assert!(!listed.contains("STALE"), "{listed}");
}
