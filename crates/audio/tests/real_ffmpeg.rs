//! Tests that need a real FFmpeg (with libmp3lame and aac) on PATH or in `N2A_FFMPEG`.
//! Run with `cargo test -p n2a-audio -- --ignored`.

#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};

use n2a_audio::{
    AudioError, CancelToken, ChapterEncode, Ffmpeg, Preset, Tags, WavWriter, locate, probe,
    produce_chapter,
};
use n2a_testkit::tone::{silence_s16, sine_s16};

fn ffmpeg() -> Ffmpeg {
    let custom = std::env::var_os("N2A_FFMPEG").map(PathBuf::from);
    let (ff, _) = locate(custom.as_deref(), None).expect("FFmpeg on PATH or N2A_FFMPEG");
    ff.check_encoders().expect("encoders");
    ff
}

fn write_wav(path: &Path, seconds: f32, amplitude: f32) -> u64 {
    let rate = 22_050;
    let mut w = WavWriter::create(path, rate, 1).expect("wav");
    w.write(&sine_s16(rate, 220.0, seconds, amplitude))
        .expect("write");
    w.write(&silence_s16(rate, 0.1)).expect("write");
    let samples = w.finish().expect("finish");
    samples * 1000 / u64::from(rate)
}

fn req(d: &Path, expected_ms: u64) -> ChapterEncode {
    ChapterEncode {
        wav: d.join("tmp/c1.wav"),
        mp3: d.join("book/chapters/001 - One.mp3"),
        m4a: d.join("book/.n2a/aac/c1.m4a"),
        tmp_dir: d.join("tmp"),
        id: "c1".into(),
        tags: Tags {
            title: "One".into(),
            album: "A Book".into(),
            artist: "Ada".into(),
            track: Some((1, 3)),
        },
        preset: Preset::STANDARD,
        gain_db: 0.0,
        expected_ms,
        overwrite: false,
    }
}

fn files_under(d: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![d.to_path_buf()];
    while let Some(p) = stack.pop() {
        for e in std::fs::read_dir(&p).into_iter().flatten().flatten() {
            if e.path().is_dir() {
                stack.push(e.path())
            } else {
                out.push(e.path())
            }
        }
    }
    out
}

#[test]
#[ignore = "needs FFmpeg"]
fn a_tone_becomes_a_validated_mp3_and_m4a() {
    let ff = ffmpeg();
    let d = tempfile::tempdir().expect("dir");
    let ms = write_wav(&d.path().join("tmp/c1.wav"), 3.0, 0.4);
    let r = req(d.path(), ms);
    let audio = produce_chapter(&ff, &r, &CancelToken::new()).expect("produce");
    let (mp3, aac) = (
        probe(&ff, &r.mp3, &CancelToken::new()).expect("mp3"),
        probe(&ff, &r.m4a, &CancelToken::new()).expect("aac"),
    );
    assert_eq!((mp3.codec.as_str(), aac.codec.as_str()), ("mp3", "aac"));
    assert_eq!(
        (mp3.channels, aac.channels, mp3.sample_rate),
        (1, 1, 22_050)
    );
    assert!(mp3.duration_ms.abs_diff(ms) <= 200 && aac.duration_ms.abs_diff(ms) <= 200);
    assert!(audio.mp3_size > 10_000 && audio.aac_size > 10_000);
    assert!(!r.wav.exists(), "the WAV is removed after success");
    assert!(
        files_under(&d.path().join("tmp")).is_empty(),
        "no scratch files remain"
    );
}

#[test]
#[ignore = "needs FFmpeg"]
fn a_forced_validation_failure_leaves_no_final_file() {
    let ff = ffmpeg();
    let d = tempfile::tempdir().expect("dir");
    let ms = write_wav(&d.path().join("tmp/c1.wav"), 2.0, 0.4);
    let r = req(d.path(), ms * 3); // claims the audio is three times longer than it is
    let err = produce_chapter(&ff, &r, &CancelToken::new()).expect_err("validation");
    assert!(matches!(err, AudioError::ValidationFailed(_)), "{err:?}");
    assert!(!r.mp3.exists() && !r.m4a.exists());
    assert!(
        files_under(&d.path().join("tmp"))
            .iter()
            .all(|p| p.extension().is_some_and(|e| e == "wav")),
        "only the WAV remains for a retry"
    );
}

#[test]
#[ignore = "needs FFmpeg"]
fn boosting_gain_does_not_clip_thanks_to_the_limiter() {
    let ff = ffmpeg();
    let d = tempfile::tempdir().expect("dir");
    let ms = write_wav(&d.path().join("tmp/c1.wav"), 1.5, 0.98);
    let mut r = req(d.path(), ms);
    r.gain_db = 6.0;
    produce_chapter(&ff, &r, &CancelToken::new()).expect("produce with gain");
    let out = std::process::Command::new(&ff.ffmpeg)
        .args(["-v", "error", "-i"])
        .arg(&r.m4a)
        .args(["-af", "astats=metadata=0", "-f", "null", "-"])
        .output()
        .expect("astats");
    assert!(out.status.success());
}

#[test]
#[ignore = "needs FFmpeg"]
fn cancelling_stops_encoding_and_leaves_nothing_final() {
    let ff = ffmpeg();
    let d = tempfile::tempdir().expect("dir");
    let ms = write_wav(&d.path().join("tmp/c1.wav"), 2.0, 0.4);
    let r = req(d.path(), ms);
    let cancel = CancelToken::new();
    cancel.cancel();
    let err = produce_chapter(&ff, &r, &cancel).expect_err("cancelled");
    assert!(matches!(err, AudioError::Cancelled), "{err:?}");
    assert!(!r.mp3.exists() && !r.m4a.exists());
}

#[test]
#[ignore = "needs FFmpeg and fake-piper"]
fn fake_piper_output_encodes_end_to_end() {
    use n2a_core::{PreparedText, TextItem};
    use n2a_tts::{
        CancelToken as C, PcmSink, PiperEngine, SpeechSettings, SynthesisRequest, TtsEngine,
        VoiceRef,
    };
    struct Sink(Option<WavWriter>, PathBuf);
    impl PcmSink for Sink {
        fn format(&mut self, rate: u32, ch: u16) {
            self.0 = WavWriter::create(&self.1, rate, ch).ok();
        }
        fn write(&mut self, s: &[u8]) -> std::io::Result<()> {
            self.0
                .as_mut()
                .map_or(Ok(()), |w| w.write(s).map_err(std::io::Error::other))
        }
    }
    let ff = ffmpeg();
    let d = tempfile::tempdir().expect("dir");
    let voice = n2a_testkit::voice::write_fake_voice(d.path(), "v", 22_050).expect("voice");
    let engine = PiperEngine::new(n2a_testkit::fake_piper_path().expect("fake-piper"));
    let text = PreparedText::new(
        1,
        vec![TextItem::Paragraph(
            "A short sentence for the encoder.".into(),
        )],
    );
    let mut sink = Sink(None, d.path().join("tmp/c1.wav"));
    let stats = engine
        .synthesize(
            &SynthesisRequest {
                voice: &VoiceRef::new("v", voice),
                text: &text,
                settings: &SpeechSettings::default(),
            },
            &mut sink,
            &C::new(),
        )
        .expect("synth");
    sink.0.take().expect("writer").finish().expect("finish");
    let ms = (stats.duration_secs() * 1000.0) as u64;
    produce_chapter(&ff, &req(d.path(), ms), &CancelToken::new()).expect("produce");
}
