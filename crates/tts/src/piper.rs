//! The Piper adapter (architecture §6.2). Spawns the executable directly (never a shell),
//! feeds one line per text item on stdin and reads raw PCM from stdout.

use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use n2a_core::TextItem;

use crate::engine::*;
use crate::model::{ModelInfo, load_model_info};

/// How much of the engine's stderr is kept for error details.
const STDERR_TAIL_BYTES: usize = 8 * 1024;
const CANCEL_POLL: Duration = Duration::from_millis(25);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// rhasspy/piper 2023.11.x (C++).
    Legacy,
    /// piper1-gpl (Python).
    Modern,
}

pub struct PiperEngine {
    exe: PathBuf,
    dialect: OnceLock<Dialect>,
}

impl PiperEngine {
    pub fn new(exe: impl Into<PathBuf>) -> Self {
        Self {
            exe: exe.into(),
            dialect: OnceLock::new(),
        }
    }

    pub fn exe(&self) -> &Path {
        &self.exe
    }

    /// Detect the CLI dialect from `--help`: modern lists `--volume`, legacy does not.
    pub fn dialect(&self) -> Result<Dialect, TtsError> {
        if let Some(d) = self.dialect.get() {
            return Ok(*d);
        }
        let out = self.run_help()?;
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let d = if text.contains("--volume") {
            Dialect::Modern
        } else {
            Dialect::Legacy
        };
        Ok(*self.dialect.get_or_init(|| d))
    }

    /// Run `--help`. A freshly written executable can briefly be "text file busy" on Linux
    /// while another thread forks, so that one error is retried.
    pub(crate) fn run_help(&self) -> Result<std::process::Output, TtsError> {
        let mut attempt = 0;
        loop {
            match self.command().arg("--help").stdin(Stdio::null()).output() {
                Ok(o) => return Ok(o),
                Err(e) if e.raw_os_error() == Some(26) && attempt < 10 => {
                    attempt += 1;
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return Err(self.spawn_error(&e)),
            }
        }
    }

    fn command(&self) -> Command {
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut c = Command::new(&self.exe);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        c
    }

    fn spawn_error(&self, e: &std::io::Error) -> TtsError {
        if e.kind() == std::io::ErrorKind::NotFound {
            TtsError::RuntimeMissing(self.exe.clone())
        } else {
            TtsError::Spawn(e.to_string())
        }
    }

    /// The argument vector, identical for both dialects apart from `-q`.
    pub fn args(
        &self,
        voice: &VoiceRef,
        settings: &SpeechSettings,
        dialect: Dialect,
        speakers: u32,
    ) -> Vec<String> {
        let mut a = vec![
            "-m".to_string(),
            voice.model.to_string_lossy().into_owned(),
            "-c".to_string(),
            voice.config.to_string_lossy().into_owned(),
            "--output_raw".to_string(),
            "--length_scale".to_string(),
            format!("{:.4}", settings.length_scale()),
            "--sentence_silence".to_string(),
            format!("{:.3}", settings.sentence_pause.max(0.0)),
        ];
        if speakers > 1
            && let Some(s) = settings.speaker
        {
            a.push("-s".to_string());
            a.push(s.to_string());
        }
        if dialect == Dialect::Legacy {
            a.push("-q".to_string());
        }
        a
    }

    /// Run one process over `lines` and stream its PCM to the sink.
    fn run_segment(
        &self,
        job: &Job<'_>,
        lines: &[String],
        sink: &mut dyn PcmSink,
        cancel: &CancelToken,
        samples: &mut u64,
    ) -> Result<(), TtsError> {
        let mut cmd = self.command();
        cmd.args(self.args(job.voice, job.settings, job.dialect, job.info.num_speakers))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| self.spawn_error(&e))?;
        let stdin = child.stdin.take();
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| TtsError::Spawn("no stdout".into()))?;
        let stderr = child.stderr.take();
        let child = Arc::new(Mutex::new(child));
        let done = Arc::new(AtomicBool::new(false));

        // Writer: all lines, then close stdin so the engine finishes.
        let lines_owned: Vec<String> = lines.to_vec();
        let writer = std::thread::spawn(move || {
            if let Some(stdin) = stdin {
                let mut w = BufWriter::new(stdin);
                for l in &lines_owned {
                    if writeln!(w, "{l}").is_err() {
                        return; // the process went away; its exit status explains why
                    }
                }
                let _ = w.flush();
            }
        });
        // Stderr: keep only the tail.
        let tail = std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut e) = stderr {
                let mut chunk = [0u8; 4096];
                while let Ok(n) = e.read(&mut chunk) {
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if buf.len() > STDERR_TAIL_BYTES * 2 {
                        buf.drain(..buf.len() - STDERR_TAIL_BYTES);
                    }
                }
            }
            let start = buf.len().saturating_sub(STDERR_TAIL_BYTES);
            String::from_utf8_lossy(&buf[start..]).into_owned()
        });
        // Watcher: kill the child when cancelled.
        let watcher = {
            let (child, done, cancel) = (child.clone(), done.clone(), cancel.clone());
            std::thread::spawn(move || {
                while !done.load(Ordering::SeqCst) {
                    if cancel.is_cancelled() {
                        if let Ok(mut c) = child.lock() {
                            let _ = c.kill();
                        }
                        return;
                    }
                    std::thread::sleep(CANCEL_POLL);
                }
            })
        };

        let mut result: Result<(), TtsError> = Ok(());
        let mut buf = vec![0u8; 16 * 1024];
        let mut carry: Option<u8> = None;
        loop {
            match stdout.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    // Keep whole 16-bit samples; a split sample waits for its other byte.
                    let mut chunk: Vec<u8> = Vec::with_capacity(n + 1);
                    chunk.extend(carry.take());
                    chunk.extend_from_slice(&buf[..n]);
                    if chunk.len() % 2 == 1 {
                        carry = chunk.pop();
                    }
                    if let Err(e) = sink.write(&chunk) {
                        result = Err(TtsError::Io(e.to_string()));
                        cancel_child(&child);
                        break;
                    }
                    *samples += (chunk.len() / 2) as u64;
                }
                Err(e) => {
                    result = Err(TtsError::Io(e.to_string()));
                    break;
                }
            }
        }
        done.store(true, Ordering::SeqCst);
        let status = child
            .lock()
            .map_err(|_| TtsError::Io("lock poisoned".into()))?
            .wait();
        let _ = watcher.join();
        let _ = writer.join();
        let stderr_tail = tail.join().unwrap_or_default();

        if cancel.is_cancelled() {
            return Err(TtsError::Cancelled);
        }
        result?;
        match status {
            Ok(s) if s.success() => Ok(()),
            Ok(s) => Err(TtsError::ProcessCrashed {
                code: s.code(),
                stderr_tail,
            }),
            Err(e) => Err(TtsError::Io(e.to_string())),
        }
    }
}

struct Job<'a> {
    voice: &'a VoiceRef,
    settings: &'a SpeechSettings,
    info: &'a ModelInfo,
    dialect: Dialect,
}

fn cancel_child(child: &Arc<Mutex<Child>>) {
    if let Ok(mut c) = child.lock() {
        let _ = c.kill();
    }
}

/// One line of stdin per item; line breaks inside a paragraph become spaces.
fn to_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

enum Piece {
    Speak(Vec<String>),
    Silence(f32),
}

/// Split the text into runs to speak and explicit silences (scene breaks, title pauses).
fn pieces(items: &[TextItem], s: &SpeechSettings) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut run: Vec<String> = Vec::new();
    for item in items {
        match item {
            TextItem::Title(t) => {
                let l = to_line(t);
                if !l.is_empty() {
                    run.push(l);
                    if !run.is_empty() {
                        out.push(Piece::Speak(std::mem::take(&mut run)));
                    }
                    out.push(Piece::Silence(s.title_pause));
                }
            }
            TextItem::Paragraph(p) => {
                let l = to_line(p);
                if !l.is_empty() {
                    run.push(l);
                }
            }
            TextItem::SceneBreak => {
                if !run.is_empty() {
                    out.push(Piece::Speak(std::mem::take(&mut run)));
                }
                out.push(Piece::Silence(s.scene_break_pause));
            }
        }
    }
    if !run.is_empty() {
        out.push(Piece::Speak(run));
    }
    // Silence at the very start or end of a chapter adds nothing.
    while matches!(out.last(), Some(Piece::Silence(_))) {
        out.pop();
    }
    out
}

impl TtsEngine for PiperEngine {
    fn id(&self) -> EngineId {
        EngineId::Piper
    }

    fn capabilities(&self, voice: &VoiceRef) -> Capabilities {
        let mut controls = vec![
            ControlSpec {
                key: ControlKey::Speed,
                min: 0.5,
                max: 2.0,
                step: 0.05,
                default: 1.0,
                unit: "x",
            },
            ControlSpec {
                key: ControlKey::Volume,
                min: -12.0,
                max: 12.0,
                step: 0.5,
                default: 0.0,
                unit: "dB",
            },
            ControlSpec {
                key: ControlKey::SentencePause,
                min: 0.0,
                max: 2.0,
                step: 0.05,
                default: 0.2,
                unit: "s",
            },
        ];
        if let Ok(info) = load_model_info(voice)
            && info.num_speakers > 1
        {
            controls.push(ControlSpec {
                key: ControlKey::Speaker,
                min: 0.0,
                max: f32::from(u16::try_from(info.num_speakers - 1).unwrap_or(u16::MAX)),
                step: 1.0,
                default: 0.0,
                unit: "",
            });
        }
        Capabilities { controls }
    }

    fn synthesize(
        &self,
        req: &SynthesisRequest<'_>,
        sink: &mut dyn PcmSink,
        cancel: &CancelToken,
    ) -> Result<SynthesisStats, TtsError> {
        if req.text.is_empty() {
            return Err(TtsError::TextEmpty);
        }
        // Everything that can be checked without a process is checked first.
        let info = load_model_info(req.voice)?;
        if !self.exe.is_file() {
            return Err(TtsError::RuntimeMissing(self.exe.clone()));
        }
        let dialect = self.dialect()?;
        let plan = pieces(&req.text.items, req.settings);
        if plan.iter().all(|p| !matches!(p, Piece::Speak(_))) {
            return Err(TtsError::TextEmpty);
        }
        let job = Job {
            voice: req.voice,
            settings: req.settings,
            info: &info,
            dialect,
        };
        sink.format(info.sample_rate, 1);
        let mut samples = 0u64;
        for piece in plan {
            if cancel.is_cancelled() {
                return Err(TtsError::Cancelled);
            }
            match piece {
                Piece::Speak(lines) => {
                    self.run_segment(&job, &lines, sink, cancel, &mut samples)?;
                }
                Piece::Silence(secs) => {
                    let n =
                        (f64::from(secs.max(0.0)) * f64::from(info.sample_rate)).round() as usize;
                    sink.write(&vec![0u8; n * 2])
                        .map_err(|e| TtsError::Io(e.to_string()))?;
                    samples += n as u64;
                }
            }
        }
        Ok(SynthesisStats {
            sample_rate: info.sample_rate,
            samples,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use n2a_core::PreparedText;
    use n2a_testkit::voice::write_fake_voice;
    use std::time::Instant;

    #[derive(Default)]
    struct Collect {
        rate: u32,
        formats: u32,
        pcm: Vec<u8>,
    }

    impl PcmSink for Collect {
        fn format(&mut self, sample_rate: u32, channels: u16) {
            assert_eq!(channels, 1);
            self.rate = sample_rate;
            self.formats += 1;
        }
        fn write(&mut self, s: &[u8]) -> std::io::Result<()> {
            assert_eq!(s.len() % 2, 0, "whole samples only");
            self.pcm.extend_from_slice(s);
            Ok(())
        }
    }

    fn fake() -> PathBuf {
        n2a_testkit::fake_piper_path()
            .expect("fake-piper is not built: run `cargo build -p n2a-testkit --bins`")
    }

    fn setup() -> (tempfile::TempDir, PiperEngine, VoiceRef) {
        let d = tempfile::tempdir().expect("dir");
        let model = write_fake_voice(d.path(), "test-voice", 22_050).expect("voice");
        (
            d,
            PiperEngine::new(fake()),
            VoiceRef::new("test-voice", model),
        )
    }

    fn text(items: Vec<TextItem>) -> PreparedText {
        PreparedText::new(1, items)
    }

    fn p(s: &str) -> TextItem {
        TextItem::Paragraph(s.into())
    }

    fn run(
        e: &PiperEngine,
        v: &VoiceRef,
        t: &PreparedText,
        s: &SpeechSettings,
    ) -> (Result<SynthesisStats, TtsError>, Collect) {
        let mut sink = Collect::default();
        let r = e.synthesize(
            &SynthesisRequest {
                voice: v,
                text: t,
                settings: s,
            },
            &mut sink,
            &CancelToken::new(),
        );
        (r, sink)
    }

    #[test]
    fn dialect_is_legacy_for_the_fake_and_cached() {
        let (_d, e, _) = setup();
        assert_eq!(e.dialect().expect("dialect"), Dialect::Legacy);
        assert_eq!(e.dialect().expect("cached"), Dialect::Legacy);
    }

    #[test]
    fn arguments_follow_the_documented_vector() {
        let (_d, e, v) = setup();
        let s = SpeechSettings {
            speed: 2.0,
            sentence_pause: 0.5,
            speaker: Some(3),
            ..SpeechSettings::default()
        };
        let a = e.args(&v, &s, Dialect::Legacy, 1);
        assert!(a.windows(2).any(|w| w == ["--length_scale", "0.5000"]));
        assert!(a.windows(2).any(|w| w == ["--sentence_silence", "0.500"]));
        assert!(a.contains(&"--output_raw".to_string()) && a.contains(&"-q".to_string()));
        assert!(
            !a.contains(&"-s".to_string()),
            "no speaker flag for a single-speaker model"
        );
        let multi = e.args(&v, &s, Dialect::Modern, 8);
        assert!(multi.windows(2).any(|w| w == ["-s", "3"]));
        assert!(!multi.contains(&"-q".to_string()), "-q is legacy only");
    }

    #[test]
    fn synthesizes_pcm_with_the_model_sample_rate() {
        let (_d, e, v) = setup();
        let t = text(vec![
            TextItem::Title("Chapter 1".into()),
            p("Hello there."),
            p("A second paragraph."),
        ]);
        let (r, sink) = run(&e, &v, &t, &SpeechSettings::default());
        let stats = r.expect("synth");
        assert_eq!((sink.rate, sink.formats), (22_050, 1));
        assert_eq!(stats.sample_rate, 22_050);
        assert_eq!(stats.samples as usize * 2, sink.pcm.len());
        assert!(stats.duration_secs() > 1.5, "{}", stats.duration_secs());
    }

    #[test]
    fn faster_speech_is_shorter() {
        let (_d, e, v) = setup();
        let t = text(vec![p("The quick brown fox jumps over the lazy dog.")]);
        let slow = run(
            &e,
            &v,
            &t,
            &SpeechSettings {
                speed: 0.5,
                ..SpeechSettings::default()
            },
        )
        .0
        .expect("slow")
        .duration_secs();
        let fast = run(
            &e,
            &v,
            &t,
            &SpeechSettings {
                speed: 2.0,
                ..SpeechSettings::default()
            },
        )
        .0
        .expect("fast")
        .duration_secs();
        assert!(slow > fast * 2.0, "{slow} vs {fast}");
    }

    #[test]
    fn scene_breaks_and_title_pauses_are_explicit_silence() {
        let (_d, e, v) = setup();
        let s = SpeechSettings {
            scene_break_pause: 1.0,
            title_pause: 0.5,
            ..SpeechSettings::default()
        };
        let plain = run(&e, &v, &text(vec![p("One."), p("Two.")]), &s)
            .0
            .expect("plain")
            .duration_secs();
        let broken = run(
            &e,
            &v,
            &text(vec![p("One."), TextItem::SceneBreak, p("Two.")]),
            &s,
        )
        .0
        .expect("broken")
        .duration_secs();
        assert!(
            (broken - plain - 1.0).abs() < 0.35,
            "plain {plain} broken {broken}"
        );
        let titled = run(
            &e,
            &v,
            &text(vec![TextItem::Title("T".into()), p("One.")]),
            &s,
        )
        .0
        .expect("titled")
        .duration_secs();
        let untitled = run(&e, &v, &text(vec![p("One.")]), &s)
            .0
            .expect("untitled")
            .duration_secs();
        assert!(titled - untitled >= 0.5, "{titled} {untitled}");
    }

    #[test]
    fn trailing_and_empty_pieces_add_no_silence() {
        let plan = pieces(
            &[p("One."), TextItem::SceneBreak],
            &SpeechSettings::default(),
        );
        assert!(matches!(plan.as_slice(), [Piece::Speak(_)]));
        let plan = pieces(
            &[p("  "), TextItem::Paragraph("a\nb".into())],
            &SpeechSettings::default(),
        );
        assert!(matches!(plan.as_slice(), [Piece::Speak(l)] if l == &vec!["a b".to_string()]));
    }

    #[test]
    fn empty_text_is_rejected_without_spawning() {
        let (_d, e, v) = setup();
        assert!(matches!(
            run(&e, &v, &text(vec![]), &SpeechSettings::default()).0,
            Err(TtsError::TextEmpty)
        ));
        assert!(matches!(
            run(
                &e,
                &v,
                &text(vec![TextItem::SceneBreak]),
                &SpeechSettings::default()
            )
            .0,
            Err(TtsError::TextEmpty)
        ));
    }

    #[test]
    fn a_failing_line_is_a_recoverable_crash_with_stderr() {
        let (_d, e, v) = setup();
        let (r, _) = run(
            &e,
            &v,
            &text(vec![p("fine."), p("this [[FAIL]] line")]),
            &SpeechSettings::default(),
        );
        match r {
            Err(TtsError::ProcessCrashed { code, stderr_tail }) => {
                assert_eq!(code, Some(1));
                assert!(stderr_tail.contains("synthesis failed"), "{stderr_tail}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_native_crash_is_reported_with_its_exit_code() {
        let (_d, e, v) = setup();
        let (r, _) = run(
            &e,
            &v,
            &text(vec![p("[[CRASH]]")]),
            &SpeechSettings::default(),
        );
        let err = r.expect_err("crash");
        assert!(
            matches!(&err, TtsError::ProcessCrashed { .. }) && !err.is_fatal(),
            "{err:?}"
        );
        assert_eq!(err.code(), n2a_core::ErrorCode::PiperCrashed);
    }

    #[test]
    fn cancelling_a_slow_synthesis_kills_the_process_promptly() {
        let (_d, e, v) = setup();
        let t = text(vec![p("[[SLOW]] take your time")]);
        let cancel = CancelToken::new();
        let c2 = cancel.clone();
        let canceller = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            c2.cancel();
        });
        let started = Instant::now();
        let mut sink = Collect::default();
        let r = e.synthesize(
            &SynthesisRequest {
                voice: &v,
                text: &t,
                settings: &SpeechSettings::default(),
            },
            &mut sink,
            &cancel,
        );
        canceller.join().expect("join");
        assert!(matches!(r, Err(TtsError::Cancelled)), "{r:?}");
        assert!(
            started.elapsed() < Duration::from_millis(1500),
            "took {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn missing_voice_and_runtime_are_fatal_and_checked_before_spawning() {
        let (d, e, v) = setup();
        let t = text(vec![p("x.")]);
        std::fs::remove_file(&v.model).expect("rm");
        let err = run(&e, &v, &t, &SpeechSettings::default())
            .0
            .expect_err("voice missing");
        assert!(matches!(err, TtsError::VoiceMissing(_)) && err.is_fatal());
        let v2 = VoiceRef::new(
            "k",
            write_fake_voice(d.path(), "k2", 22_050).expect("voice"),
        );
        let gone = PiperEngine::new(d.path().join("no-such-piper"));
        let err = run(&gone, &v2, &t, &SpeechSettings::default())
            .0
            .expect_err("runtime missing");
        assert!(matches!(err, TtsError::RuntimeMissing(_)) && err.is_fatal());
    }

    #[test]
    fn an_incompatible_voice_config_is_fatal() {
        let (_d, e, v) = setup();
        std::fs::write(&v.config, "{}").expect("write");
        let err = run(&e, &v, &text(vec![p("x.")]), &SpeechSettings::default())
            .0
            .expect_err("incompatible");
        assert!(matches!(err, TtsError::VoiceIncompatible(_)) && err.is_fatal());
    }

    #[test]
    fn capabilities_depend_on_the_voice() {
        let (d, e, v) = setup();
        let keys = |c: &Capabilities| c.controls.iter().map(|x| x.key).collect::<Vec<_>>();
        assert_eq!(
            keys(&e.capabilities(&v)),
            vec![
                ControlKey::Speed,
                ControlKey::Volume,
                ControlKey::SentencePause
            ]
        );
        let multi = write_fake_voice(d.path(), "multi", 22_050).expect("voice");
        let cfg = std::fs::read_to_string(format!("{}.json", multi.display()))
            .expect("read")
            .replace("\"num_speakers\":1", "\"num_speakers\":4");
        std::fs::write(format!("{}.json", multi.display()), cfg).expect("write");
        let c = e.capabilities(&VoiceRef::new("multi", multi));
        assert_eq!(keys(&c).last(), Some(&ControlKey::Speaker));
        assert_eq!(c.controls.last().map(|s| s.max), Some(3.0));
        assert!(!keys(&c).iter().any(|k| format!("{k:?}") == "Pitch"));
    }

    #[test]
    fn sink_write_errors_stop_synthesis() {
        struct Broken;
        impl PcmSink for Broken {
            fn format(&mut self, _: u32, _: u16) {}
            fn write(&mut self, _: &[u8]) -> std::io::Result<()> {
                Err(std::io::Error::other("disk full"))
            }
        }
        let (_d, e, v) = setup();
        let t = text(vec![p("Hello.")]);
        let r = e.synthesize(
            &SynthesisRequest {
                voice: &v,
                text: &t,
                settings: &SpeechSettings::default(),
            },
            &mut Broken,
            &CancelToken::new(),
        );
        assert!(matches!(r, Err(TtsError::Io(m)) if m.contains("disk full")));
    }

    /// Needs `N2A_PIPER` (executable) and `N2A_VOICE` (path to a `.onnx` with its `.onnx.json`).
    #[test]
    #[ignore = "needs a real Piper install"]
    fn real_piper_speaks() {
        let (Ok(exe), Ok(model)) = (std::env::var("N2A_PIPER"), std::env::var("N2A_VOICE")) else {
            panic!("set N2A_PIPER and N2A_VOICE");
        };
        let e = PiperEngine::new(exe);
        let v = VoiceRef::new("real", model);
        let t = text(vec![
            TextItem::Title("Chapter 1".into()),
            p("Hello there. This is a test."),
        ]);
        let (r, sink) = run(&e, &v, &t, &SpeechSettings::default());
        let stats = r.expect("synth");
        assert!(stats.duration_secs() > 1.0, "{}", stats.duration_secs());
        assert_eq!(sink.pcm.len() as u64, stats.samples * 2);
    }
}
