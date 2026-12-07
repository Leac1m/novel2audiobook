//! Process-level tests of the `fake-piper` binary.

use std::io::Write;
use std::process::{Command, Stdio};

use n2a_testkit::voice::write_fake_voice;

const BIN: &str = env!("CARGO_BIN_EXE_fake-piper");

fn run(args: &[&str], stdin: &str) -> std::process::Output {
    let mut child = Command::new(BIN)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(stdin.as_bytes())
        .expect("write");
    child.wait_with_output().expect("wait")
}

fn voice(rate: u32) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().expect("tempdir");
    let model = write_fake_voice(dir.path(), "v", rate).expect("voice");
    let model = model.to_string_lossy().into_owned();
    (dir, model)
}

#[test]
fn help_lists_the_legacy_flags() {
    let out = run(&["--help"], "");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success());
    assert!(text.contains("--output_raw") && text.contains("--length_scale"));
}

#[test]
fn raw_output_length_matches_the_sample_rate() {
    let (_d, model) = voice(16_000);
    let out = run(
        &[
            "-m",
            &model,
            "--output_raw",
            "-q",
            "--sentence_silence",
            "0",
        ],
        "Hello world\n",
    );
    assert!(out.status.success());
    // 11 chars * 0.05 s = 0.55 s at 16 kHz, s16le.
    assert_eq!(out.stdout.len(), (16_000.0f32 * 0.55).round() as usize * 2);
}

#[test]
fn fail_marker_exits_with_one_and_a_message() {
    let (_d, model) = voice(22_050);
    let out = run(
        &["-m", &model, "--output_raw"],
        "fine\nbad [[FAIL]]\nnever\n",
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("synthesis failed"));
    assert!(
        !out.stdout.is_empty(),
        "audio before the failing line is still emitted"
    );
}

#[cfg(unix)]
#[test]
fn crash_marker_aborts_like_a_native_crash() {
    use std::os::unix::process::ExitStatusExt;
    let (_d, model) = voice(22_050);
    let out = run(&["-m", &model, "--output_raw"], "[[CRASH]]\n");
    assert_eq!(out.status.signal(), Some(6));
}

#[test]
fn slow_marker_delays_the_line() {
    let (_d, model) = voice(22_050);
    let start = std::time::Instant::now();
    let mut cmd = Command::new(BIN);
    cmd.args(["-m", &model, "--output_raw"])
        .env("FAKE_PIPER_SLOW_MS", "300")
        .stdin(Stdio::piped())
        .stdout(Stdio::null());
    let mut child = cmd.spawn().expect("spawn");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(b"[[SLOW]]\n")
        .expect("write");
    assert!(child.wait().expect("wait").success());
    assert!(start.elapsed().as_millis() >= 300);
}

#[test]
fn missing_model_aborts() {
    let out = run(&["-m", "/nonexistent/model.onnx", "--output_raw"], "x\n");
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("Model file doesn't exist"));
}

#[test]
fn wav_output_file_is_written() {
    let (d, model) = voice(22_050);
    let wav = d.path().join("out.wav");
    let out = run(
        &["-m", &model, "-f", wav.to_str().expect("utf8")],
        "One line\n",
    );
    assert!(out.status.success());
    let bytes = std::fs::read(&wav).expect("wav");
    assert_eq!(&bytes[0..4], b"RIFF");
    assert!(bytes.len() > 44);
}

#[test]
fn locator_finds_the_binary() {
    assert!(n2a_testkit::fake_piper_path().is_some());
}
