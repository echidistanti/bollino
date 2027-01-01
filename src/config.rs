//! The settings, kept between one run and the next.

use crate::fsx::write_atomic;
use crate::i18n::Lang;
use crate::musicbrainz::Source;
use crate::theme::{Accent, Mode};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const DEFAULT_RENAME: &str = "$num(%track%,2). %title%";
pub const DEFAULT_READ: &str = "%track%. %title%";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// `None` follows the system.
    pub lang: Option<Lang>,
    /// Light, dark or as the system, and the accent colour.
    pub mode: Mode,
    pub accent: Accent,
    /// Who is asked about the albums.
    pub source: Source,
    /// Writes ID3v2.3 in every MP3, for old players.
    pub id3v23: bool,
    /// The columns to show, by key, in order.
    pub columns: Vec<String>,
    pub show_panel: bool,
    pub show_toolbar: bool,
    /// The last masks used, the newest first.
    pub rename_masks: Vec<String>,
    pub read_masks: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            lang: None,
            mode: Mode::default(),
            accent: Accent::default(),
            source: Source::default(),
            id3v23: false,
            columns: ["_file", "title", "artist", "album", "track", "year", "_kind", "_length"]
                .map(String::from)
                .to_vec(),
            show_panel: true,
            show_toolbar: true,
            rename_masks: vec![
                DEFAULT_RENAME.into(),
                "%artist% - %title%".into(),
                "%albumartist%/%album%/$num(%track%,2). %title%".into(),
            ],
            read_masks: vec![
                DEFAULT_READ.into(),
                "%artist% - %title%".into(),
                "%artist%/%album%/%track%. %title%".into(),
            ],
        }
    }
}

/// Where Bollino keeps its things. `BOLLINO_HOME` moves it, for the tests.
pub fn home() -> PathBuf {
    std::env::var_os("BOLLINO_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::data_dir().map(|d| d.join("bollino")))
        .unwrap_or_else(|| std::env::temp_dir().join("bollino"))
}

impl Config {
    pub fn load() -> Config {
        std::fs::read(home().join("config.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_vec_pretty(self) {
            let _ = write_atomic(&home().join("config.json"), &json);
        }
    }

    pub fn language(&self) -> Lang {
        self.lang.unwrap_or_else(Lang::system)
    }
}

/// Puts a mask first among the recent ones, which are five at most.
pub fn remember(list: &mut Vec<String>, mask: &str) {
    list.retain(|m| m != mask);
    list.insert(0, mask.to_string());
    list.truncate(5);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_settings_still_load() {
        let c: Config = serde_json::from_str(r#"{"id3v23":true,"gone":1}"#).unwrap();
        assert!(c.id3v23 && c.show_panel);
        assert_eq!(c.source, Source::Deezer);
        assert_eq!((c.mode, c.accent), (Mode::System, Accent::Red));
        let c: Config = serde_json::from_str(r#"{"source":"musicbrainz"}"#).unwrap();
        assert_eq!(c.source, Source::MusicBrainz);
        let mut m = vec!["a".to_string(), "b".into()];
        remember(&mut m, "b");
        assert_eq!(m, ["b", "a"]);
    }
}
