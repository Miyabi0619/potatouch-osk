//! User settings stored in `%APPDATA%\potatouch\config.toml` (pure logic, no
//! Win32). A missing or corrupt file never stops the app: it yields defaults.

use std::fs;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::compose::DEFAULT_MULTITAP_TIMEOUT_MS;
use crate::longpress::LONGPRESS_START_MS;

/// Multi-tap (ガラケー打ち) wait time range in milliseconds.
pub const MULTITAP_TIMEOUT_RANGE: (u32, u32) = (300, 2000);
/// Flick distance range in millimetres.
pub const FLICK_THRESHOLD_RANGE: (f64, f64) = (1.0, 10.0);
/// Long-press start time range in milliseconds.
pub const LONGPRESS_RANGE: (u32, u32) = (200, 1000);
/// Window scale range in percent.
pub const SCALE_RANGE: (u32, u32) = (70, 200);
/// Flick keyboard mode (`mode`).
pub const MODE_FLICK: &str = "flick";
/// Full keyboard mode (`mode`).
pub const MODE_FULL: &str = "full";

/// Default flick distance in millimetres.
const DEFAULT_FLICK_THRESHOLD_MM: f64 = 3.0;
/// Default window scale in percent.
const DEFAULT_SCALE_PERCENT: u32 = 100;

/// Directory under `%APPDATA%` that holds the settings.
const APP_DIR: &str = "potatouch";
/// Settings file name.
const FILE_NAME: &str = "config.toml";

/// All user settings plus the state restored on the next launch.
///
/// `#[serde(default)]` makes every missing field fall back to its default, so
/// an older or hand-edited file keeps working.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// ガラケー打ち on/off.
    pub multitap: bool,
    /// ガラケー打ち wait time (ms).
    pub multitap_timeout_ms: u32,
    /// Pointer travel before a press counts as a flick (mm).
    pub flick_threshold_mm: f64,
    /// Hold time before a long press fires (ms).
    pub longpress_ms: u32,
    /// Show the flick guide while a flick key is held.
    pub show_flick_guide: bool,
    /// Convert Japanese flick input in the keyboard's own candidate strip
    /// instead of leaving it to MS-IME.
    pub candidate_bar: bool,
    /// Window size relative to the 360x288 DIP base size (%).
    pub window_scale_percent: u32,
    /// Start with Windows (mirrors the `HKCU\...\Run` value).
    pub startup: bool,
    /// Keyboard shown on the next launch: `MODE_FLICK` or `MODE_FULL`.
    #[serde(default = "default_mode")]
    pub mode: String,
    /// Last window position (left edge, screen pixels).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_x: Option<i32>,
    /// Last window position (top edge, screen pixels).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_y: Option<i32>,
    /// Identifier of the tab shown when the app last ran.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_tab: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            multitap: true,
            multitap_timeout_ms: DEFAULT_MULTITAP_TIMEOUT_MS,
            flick_threshold_mm: DEFAULT_FLICK_THRESHOLD_MM,
            longpress_ms: LONGPRESS_START_MS,
            show_flick_guide: true,
            candidate_bar: true,
            window_scale_percent: DEFAULT_SCALE_PERCENT,
            startup: true,
            mode: default_mode(),
            window_x: None,
            window_y: None,
            last_tab: None,
        }
    }
}

impl Config {
    /// Clamps every setting into its allowed range.
    pub fn validate(&mut self) {
        self.multitap_timeout_ms = self
            .multitap_timeout_ms
            .clamp(MULTITAP_TIMEOUT_RANGE.0, MULTITAP_TIMEOUT_RANGE.1);
        self.flick_threshold_mm = clamp_mm(self.flick_threshold_mm);
        self.longpress_ms = self
            .longpress_ms
            .clamp(LONGPRESS_RANGE.0, LONGPRESS_RANGE.1);
        self.window_scale_percent = self
            .window_scale_percent
            .clamp(SCALE_RANGE.0, SCALE_RANGE.1);
        // An unknown mode falls back to the flick keyboard.
        if self.mode != MODE_FLICK && self.mode != MODE_FULL {
            self.mode = default_mode();
        }
    }

    /// Parses TOML text. Unparsable text yields the defaults.
    pub fn parse(text: &str) -> Self {
        let mut config: Self = toml::from_str(text).unwrap_or_default();
        config.validate();
        config
    }

    /// Serialises to TOML text.
    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string(self)
    }

    /// Loads the settings file. Missing, unreadable or corrupt files yield
    /// the defaults.
    pub fn load() -> Self {
        config_path()
            .and_then(|path| fs::read_to_string(path).ok())
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    /// Writes the settings file atomically: a temp file is written first and
    /// then renamed over the real one, so a crash never leaves a torn file.
    pub fn save(&self) -> io::Result<()> {
        let path = config_path().ok_or_else(|| io::Error::other("APPDATA is not set"))?;
        let text = self.to_toml().map_err(io::Error::other)?;
        write_atomic(&path, &text)
    }
}

/// Default keyboard mode: the flick keyboard.
fn default_mode() -> String {
    MODE_FLICK.to_string()
}

/// Rounds a distance to one decimal and clamps it. Non-finite values become
/// the default.
pub fn clamp_mm(mm: f64) -> f64 {
    if !mm.is_finite() {
        return DEFAULT_FLICK_THRESHOLD_MM;
    }
    ((mm * 10.0).round() / 10.0).clamp(FLICK_THRESHOLD_RANGE.0, FLICK_THRESHOLD_RANGE.1)
}

/// `%APPDATA%\potatouch\config.toml`, when `%APPDATA%` is known.
fn config_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(appdata).join(APP_DIR).join(FILE_NAME))
}

/// Writes `text` to `path` through a sibling temp file.
fn write_atomic(path: &std::path::Path, text: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = path.with_extension("toml.tmp");
    fs::write(&temp, text)?;
    fs::rename(&temp, path).inspect_err(|_| {
        let _ = fs::remove_file(&temp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_spec() {
        let config = Config::default();
        assert!(config.multitap);
        assert_eq!(config.multitap_timeout_ms, 800);
        assert_eq!(config.flick_threshold_mm, 3.0);
        assert_eq!(config.longpress_ms, 400);
        assert!(config.show_flick_guide);
        assert!(config.candidate_bar);
        assert_eq!(config.window_scale_percent, 100);
        assert!(config.startup);
        assert_eq!(config.mode, MODE_FLICK);
        assert_eq!(config.window_x, None);
        assert_eq!(config.window_y, None);
        assert_eq!(config.last_tab, None);
    }

    #[test]
    fn defaults_are_inside_their_ranges() {
        let mut config = Config::default();
        let before = config.clone();
        config.validate();
        assert_eq!(config, before);
    }

    #[test]
    fn validate_clamps_low_and_high() {
        let mut low = Config {
            multitap_timeout_ms: 0,
            flick_threshold_mm: -5.0,
            longpress_ms: 1,
            window_scale_percent: 10,
            ..Config::default()
        };
        low.validate();
        assert_eq!(low.multitap_timeout_ms, 300);
        assert_eq!(low.flick_threshold_mm, 1.0);
        assert_eq!(low.longpress_ms, 200);
        assert_eq!(low.window_scale_percent, 70);

        let mut high = Config {
            multitap_timeout_ms: 99_999,
            flick_threshold_mm: 99.0,
            longpress_ms: 99_999,
            window_scale_percent: 999,
            ..Config::default()
        };
        high.validate();
        assert_eq!(high.multitap_timeout_ms, 2000);
        assert_eq!(high.flick_threshold_mm, 10.0);
        assert_eq!(high.longpress_ms, 1000);
        assert_eq!(high.window_scale_percent, 200);
    }

    #[test]
    fn mm_is_rounded_to_one_decimal_and_nan_falls_back() {
        assert_eq!(clamp_mm(3.26), 3.3);
        assert_eq!(clamp_mm(f64::NAN), 3.0);
        assert_eq!(clamp_mm(f64::INFINITY), 3.0);
    }

    #[test]
    fn round_trip_keeps_every_field() {
        let config = Config {
            multitap: false,
            multitap_timeout_ms: 1200,
            flick_threshold_mm: 4.5,
            longpress_ms: 650,
            show_flick_guide: false,
            candidate_bar: false,
            window_scale_percent: 130,
            startup: false,
            mode: MODE_FULL.to_string(),
            window_x: Some(-1920),
            window_y: Some(420),
            last_tab: Some("gboard_en_lower".to_string()),
        };
        let text = config.to_toml().expect("serialises");
        assert_eq!(Config::parse(&text), config);
    }

    #[test]
    fn unset_options_are_not_written() {
        let text = Config::default().to_toml().expect("serialises");
        assert!(!text.contains("window_x"));
        assert!(!text.contains("last_tab"));
        assert_eq!(Config::parse(&text), Config::default());
    }

    #[test]
    fn missing_fields_use_defaults() {
        let config = Config::parse("longpress_ms = 500\n");
        assert_eq!(config.longpress_ms, 500);
        assert_eq!(
            Config {
                longpress_ms: 400,
                ..config
            },
            Config::default()
        );
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let config = Config::parse("future_option = \"x\"\nmultitap = false\n");
        assert!(!config.multitap);
    }

    #[test]
    fn mode_falls_back_to_flick() {
        assert_eq!(Config::parse("mode = \"unknown\"\n").mode, MODE_FLICK);
        assert_eq!(Config::parse("mode = \"full\"\n").mode, MODE_FULL);
        assert_eq!(Config::parse("mode = \"flick\"\n").mode, MODE_FLICK);
        // A missing field gives the default.
        assert_eq!(Config::parse("multitap = false\n").mode, MODE_FLICK);
    }

    #[test]
    fn out_of_range_values_are_clamped_on_parse() {
        let config = Config::parse("flick_threshold_mm = 50.0\nwindow_scale_percent = 5\n");
        assert_eq!(config.flick_threshold_mm, 10.0);
        assert_eq!(config.window_scale_percent, 70);
    }

    #[test]
    fn corrupt_text_yields_defaults() {
        assert_eq!(Config::parse("this is = = not toml"), Config::default());
        assert_eq!(Config::parse("multitap = \"yes\""), Config::default());
        assert_eq!(Config::parse(""), Config::default());
    }

    #[test]
    fn write_atomic_creates_dirs_and_replaces() {
        let dir = std::env::temp_dir().join(format!("potatouch-test-{}", std::process::id()));
        let path = dir.join("nested").join(FILE_NAME);
        write_atomic(&path, "a = 1\n").expect("first write");
        write_atomic(&path, "a = 2\n").expect("overwrite");
        assert_eq!(fs::read_to_string(&path).expect("read back"), "a = 2\n");
        assert!(!path.with_extension("toml.tmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
