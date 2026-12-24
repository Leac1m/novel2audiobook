//! Typed key/value settings, stored as JSON.

use rusqlite::{OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};

use crate::db::Store;
use crate::error::Result;

/// Well-known setting keys (PRD SET-02…05).
pub mod keys {
    pub const LAST_VOICE: &str = "last_voice";
    pub const SPEECH_SETTINGS: &str = "speech_settings";
    pub const AUDIO_PRESET: &str = "audio_preset";
    /// `[mp3 kbit/s, aac kbit/s]` used when the preset is `custom`.
    pub const AUDIO_CUSTOM: &str = "audio_custom";
    pub const OUTPUT_ROOT: &str = "output_root";
    pub const PIPER_MODE: &str = "piper_mode";
    pub const FFMPEG_PATH: &str = "ffmpeg_path";
    /// Look for a newer version of the app at launch and once a day (ADR-025).
    pub const UPDATE_AUTO_CHECK: &str = "update_auto_check";
    pub const CUSTOM_VOICE_DIRS: &str = "custom_voice_dirs";
}

impl Store {
    pub fn get_setting<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let raw: Option<String> = self.with_conn(|c| {
            Ok(c.query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?)
        })?;
        raw.map(|s| serde_json::from_str(&s))
            .transpose()
            .map_err(Into::into)
    }

    pub fn set_setting<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        let json = serde_json::to_string(value)?;
        self.with_conn(|c| {
            c.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2) \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, json],
            )?;
            Ok(())
        })
    }

    /// Remove a setting. Returns whether it existed.
    pub fn delete_setting(&self, key: &str) -> Result<bool> {
        self.with_conn(|c| Ok(c.execute("DELETE FROM settings WHERE key = ?1", params![key])? > 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::AppDirs;
    use serde::Deserialize;

    fn store() -> Store {
        Store::open_in_memory(AppDirs::at("/unused")).expect("open")
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Speech {
        speed: f64,
        pause: f64,
    }

    #[test]
    fn round_trips_typed_values_and_overwrites() {
        let s = store();
        assert_eq!(
            s.get_setting::<String>(keys::LAST_VOICE).expect("get"),
            None
        );
        s.set_setting(keys::LAST_VOICE, &"en_US-lessac-medium")
            .expect("set");
        assert_eq!(
            s.get_setting::<String>(keys::LAST_VOICE)
                .expect("get")
                .as_deref(),
            Some("en_US-lessac-medium")
        );
        s.set_setting(
            keys::SPEECH_SETTINGS,
            &Speech {
                speed: 1.2,
                pause: 0.3,
            },
        )
        .expect("set");
        s.set_setting(
            keys::SPEECH_SETTINGS,
            &Speech {
                speed: 0.9,
                pause: 0.2,
            },
        )
        .expect("overwrite");
        assert_eq!(
            s.get_setting::<Speech>(keys::SPEECH_SETTINGS).expect("get"),
            Some(Speech {
                speed: 0.9,
                pause: 0.2
            })
        );
    }

    #[test]
    fn wrong_type_is_an_error_not_a_panic() {
        let s = store();
        s.set_setting("k", &"text").expect("set");
        assert!(s.get_setting::<Speech>("k").is_err());
    }

    #[test]
    fn delete_reports_existence() {
        let s = store();
        s.set_setting("k", &1).expect("set");
        assert!(s.delete_setting("k").expect("delete"));
        assert!(!s.delete_setting("k").expect("delete"));
        assert_eq!(s.get_setting::<i32>("k").expect("get"), None);
    }
}
