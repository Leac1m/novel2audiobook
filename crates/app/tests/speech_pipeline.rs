//! Settings persistence and the sample pipeline. The audio test needs FFmpeg:
//! `cargo test -p n2a-app --test speech_pipeline -- --ignored`.
#![allow(clippy::expect_used)]

use n2a_app::audio::CancelToken;
use n2a_app::core::{PreparedText, TextItem};
use n2a_app::speech::{PiperMode, PresetName, Speech};
use n2a_app::tts::SpeechSettings;
use n2a_store::{AppDirs, Store};
use n2a_testkit::{fake_piper_path, voice::write_fake_voice};

fn store(d: &std::path::Path) -> Store {
    Store::open(AppDirs::at(d.join("data"))).expect("store")
}

#[test]
fn choices_are_remembered_across_restarts() {
    let d = tempfile::tempdir().expect("dir");
    {
        let s = store(d.path());
        let sp = Speech::new(&s);
        assert_eq!(sp.piper_mode().expect("mode"), PiperMode::Managed);
        assert_eq!(
            sp.speech_settings().expect("speech"),
            SpeechSettings::default()
        );
        sp.set_last_voice("en_US-x-low").expect("voice");
        sp.set_speech_settings(&SpeechSettings {
            speed: 1.25,
            ..SpeechSettings::default()
        })
        .expect("speech");
        sp.set_audio_preset(PresetName::High).expect("preset");
        sp.set_custom_voice_dirs(&[d.path().join("voices")])
            .expect("dirs");
        sp.set_piper_mode(&PiperMode::Custom {
            exe: fake_piper_path().expect("fake-piper"),
        })
        .expect("custom");
    }
    let s = store(d.path());
    let sp = Speech::new(&s);
    assert_eq!(
        sp.last_voice().expect("voice").as_deref(),
        Some("en_US-x-low")
    );
    assert!((sp.speech_settings().expect("speech").speed - 1.25).abs() < 1e-6);
    assert_eq!(sp.audio_preset().expect("preset"), PresetName::High);
    assert_eq!(sp.preset_name().expect("name"), "high");
    sp.set_custom_kbps(96, 5000).expect("custom");
    sp.set_audio_preset(PresetName::Custom).expect("preset");
    assert_eq!(sp.preset_name().expect("name"), "custom:96:320");
    assert_eq!(sp.preset().expect("preset").mp3_kbps, 96);
    assert_eq!(sp.custom_voice_dirs().expect("dirs").len(), 1);
    assert!(matches!(
        sp.piper_mode().expect("mode"),
        PiperMode::Custom { .. }
    ));
    assert!(sp.runtime_health().ok);
}

#[test]
fn a_custom_runtime_that_is_not_piper_is_refused() {
    let d = tempfile::tempdir().expect("dir");
    let s = store(d.path());
    let sp = Speech::new(&s);
    assert!(
        sp.set_piper_mode(&PiperMode::Custom {
            exe: d.path().join("nothing")
        })
        .is_err()
    );
    assert_eq!(
        sp.piper_mode().expect("mode"),
        PiperMode::Managed,
        "a refused choice is not saved"
    );
    assert!(!sp.runtime_health().ok);
}

#[test]
#[ignore = "needs FFmpeg"]
fn a_sample_is_rendered_with_an_installed_voice_and_remembers_it() {
    let d = tempfile::tempdir().expect("dir");
    let s = store(d.path());
    let sp = Speech::new(&s);
    sp.set_piper_mode(&PiperMode::Custom {
        exe: fake_piper_path().expect("fake-piper"),
    })
    .expect("custom");
    write_fake_voice(&d.path().join("custom"), "xx-test-low", 22_050).expect("voice");
    sp.set_custom_voice_dirs(&[d.path().join("custom")])
        .expect("dirs");
    let mp3 = sp
        .voice_sample("xx-test-low", &CancelToken::new())
        .expect("sample");
    assert!(mp3.is_file() && mp3.metadata().expect("meta").len() > 5_000);
    assert_eq!(
        sp.last_voice().expect("last").as_deref(),
        Some("xx-test-low")
    );
    let text = PreparedText::new(
        1,
        vec![TextItem::Paragraph(
            "Hello there. More words follow here.".into(),
        )],
    );
    let t = sp
        .generate_test("t", "xx-test-low", &text, "T", 12, &CancelToken::new())
        .expect("test");
    assert!(t.is_file());
    assert!(sp.voice_sample("missing", &CancelToken::new()).is_err());
}
