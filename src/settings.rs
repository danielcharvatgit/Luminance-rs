//! Preferences stored in a key file (the GLib key-file format) under the user
//! config directory: ~/.config/luminance-rs on Linux (~/.var/app/<app-id>/config/...
//! inside Flatpak), %LOCALAPPDATA%\luminance-rs on Windows and
//! ~/Library/Application Support/luminance-rs on macOS. Unlike GSettings this
//! needs no installed schema, so `cargo run` works out of the box.

use std::path::PathBuf;

use crate::dim::Technique;

const GROUP: &str = "Luminance";

/// Colors of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
}

impl Theme {
    pub fn as_str(self) -> &'static str {
        match self {
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }

    /// Unknown values fall back to [`Theme::Light`].
    pub fn parse(s: &str) -> Self {
        match s.trim() {
            "dark" => Theme::Dark,
            _ => Theme::Light,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub brightness_linked: bool,
    pub hide_internal_if_lid_closed: bool,
    pub contrast_hidden: bool,
    /// Extend sliders below the hardware minimum using software dimming.
    pub extra_dimming: bool,
    /// Darkest software dim factor (0.05 - 0.50).
    pub dim_floor: f64,
    pub technique: Technique,
    pub theme: Theme,
    /// The notice about missing access to external monitors was shown once.
    pub ddc_notice_shown: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            brightness_linked: false,
            hide_internal_if_lid_closed: true,
            contrast_hidden: true,
            extra_dimming: true,
            dim_floor: 0.10,
            technique: Technique::Auto,
            theme: Theme::Light,
            ddc_notice_shown: false,
        }
    }
}

use crate::levels::sanitize_dim_floor;
#[cfg(test)]
use crate::levels::MAX_DIM_FLOOR;

#[cfg(target_os = "linux")]
fn user_config_dir() -> PathBuf {
    glib::user_config_dir()
}

/// Where GLib puts it on Windows (CSIDL_LOCAL_APPDATA), so settings written
/// by older, GLib-based versions are found.
#[cfg(windows)]
fn user_config_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("APPDATA"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

#[cfg(target_os = "macos")]
fn user_config_dir() -> PathBuf {
    match std::env::var_os("HOME") {
        Some(home) => PathBuf::from(home).join("Library/Application Support"),
        None => std::env::temp_dir(),
    }
}

pub fn config_dir() -> PathBuf {
    user_config_dir().join("luminance-rs")
}

fn path() -> PathBuf {
    config_dir().join("settings.ini")
}

/// The keys of `[group]` in a GLib-style key file. Comments, other groups and
/// malformed lines are ignored; later keys win.
fn parse_group(text: &str, group: &str) -> Vec<(String, String)> {
    let mut in_group = false;
    let mut keys: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_group = name == group;
            continue;
        }
        if !in_group {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            let (key, value) = (key.trim().to_string(), value.trim().to_string());
            keys.retain(|(k, _)| *k != key);
            keys.push((key, value));
        }
    }
    keys
}

impl Settings {
    /// Settings from key-file text; missing or invalid values keep their default.
    pub fn from_key_file(text: &str) -> Self {
        let mut s = Self::default();
        let keys = parse_group(text, GROUP);
        let get = |key: &str| keys.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        let get_bool = |key: &str, default: bool| match get(key) {
            Some("true") => true,
            Some("false") => false,
            _ => default,
        };
        s.brightness_linked = get_bool("brightness-linked", s.brightness_linked);
        s.hide_internal_if_lid_closed = get_bool("hide-internal-if-lid-closed", s.hide_internal_if_lid_closed);
        s.contrast_hidden = get_bool("contrast-hidden", s.contrast_hidden);
        s.extra_dimming = get_bool("extra-dimming", s.extra_dimming);
        s.ddc_notice_shown = get_bool("ddc-notice-shown", s.ddc_notice_shown);
        if let Some(floor) = get("dim-floor").and_then(|v| v.parse::<f64>().ok()).and_then(sanitize_dim_floor) {
            s.dim_floor = floor;
        }
        if let Some(t) = get("dimming-technique") {
            s.technique = Technique::parse(t);
        }
        if let Some(t) = get("theme") {
            s.theme = Theme::parse(t);
        }
        s
    }

    pub fn to_key_file(&self) -> String {
        format!(
            "[{GROUP}]\nbrightness-linked={}\nhide-internal-if-lid-closed={}\ncontrast-hidden={}\n\
             extra-dimming={}\ndim-floor={}\ndimming-technique={}\ntheme={}\nddc-notice-shown={}\n",
            self.brightness_linked,
            self.hide_internal_if_lid_closed,
            self.contrast_hidden,
            self.extra_dimming,
            self.dim_floor,
            self.technique.as_str(),
            self.theme.as_str(),
            self.ddc_notice_shown,
        )
    }

    pub fn load() -> Self {
        match std::fs::read_to_string(path()) {
            Ok(text) => Self::from_key_file(&text),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(config_dir());
        // Write a temporary file and rename it over the old one, so a crash
        // never leaves a truncated settings file (as GLib's KeyFile did).
        let path = path();
        let tmp = path.with_extension("ini.tmp");
        let result = std::fs::write(&tmp, self.to_key_file()).and_then(|()| std::fs::rename(&tmp, &path));
        if let Err(e) = result {
            let _ = std::fs::remove_file(&tmp);
            eprintln!("luminance: failed to save settings: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dim_floor_is_validated() {
        assert_eq!(sanitize_dim_floor(0.10), Some(0.10));
        assert_eq!(sanitize_dim_floor(0.5), Some(0.5));
        assert_eq!(sanitize_dim_floor(1.0), Some(MAX_DIM_FLOOR));
        assert_eq!(sanitize_dim_floor(0.01), Some(crate::dim::MIN_FACTOR));
        assert_eq!(sanitize_dim_floor(-3.0), Some(crate::dim::MIN_FACTOR));
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(sanitize_dim_floor(bad), None, "accepted {bad:?}");
        }
    }

    #[test]
    fn defaults() {
        let s = Settings::default();
        assert!(s.hide_internal_if_lid_closed, "hide the built-in display when the lid is closed");
        assert_eq!(s.theme, Theme::Light);
        assert!(s.extra_dimming);
        assert!(!s.brightness_linked);
        assert!(s.contrast_hidden, "contrast controls are hidden");
        assert!(!s.ddc_notice_shown);
        // A stored choice wins over the default.
        assert!(!Settings::from_key_file("[Luminance]\ncontrast-hidden=false").contrast_hidden);
        // A missing file is the same as an empty one.
        assert!(Settings::from_key_file("").hide_internal_if_lid_closed);
        assert_eq!(Settings::from_key_file("").theme, Theme::Light);
    }

    #[test]
    fn reads_files_written_by_glib() {
        // As GLib's GKeyFile (older versions) wrote it.
        let text = "[Luminance]\nbrightness-linked=true\nhide-internal-if-lid-closed=false\n\
                    contrast-hidden=true\nextra-dimming=false\ndim-floor=0.20000000000000001\n\
                    dimming-technique=overlay\n";
        let s = Settings::from_key_file(text);
        assert!(s.brightness_linked && s.contrast_hidden);
        assert!(!s.hide_internal_if_lid_closed && !s.extra_dimming);
        assert!((s.dim_floor - 0.2).abs() < 1e-12);
        assert_eq!(s.technique, Technique::OverlayOnly);
        assert_eq!(s.theme, Theme::Light, "no theme key: light");
    }

    #[test]
    fn ignores_other_groups_comments_and_bad_values() {
        let text = "# comment\n[Other]\nbrightness-linked=true\n[Luminance]\n  extra-dimming = false \n\
                    dim-floor=nan\nbrightness-linked=yes\ntheme=dark\ntheme=purple\njunk\n";
        let s = Settings::from_key_file(text);
        assert!(!s.brightness_linked, "other group and non-boolean ignored");
        assert!(!s.extra_dimming, "whitespace around = is trimmed");
        assert_eq!(s.dim_floor, Settings::default().dim_floor);
        assert_eq!(s.theme, Theme::Light, "the last key wins, unknown -> light");
        assert_eq!(Settings::from_key_file("[Luminance]\ntheme=dark").theme, Theme::Dark);
    }

    #[test]
    fn round_trips() {
        let s = Settings {
            brightness_linked: true,
            hide_internal_if_lid_closed: false,
            contrast_hidden: true,
            extra_dimming: false,
            dim_floor: 0.3,
            technique: Technique::GammaOnly,
            theme: Theme::Dark,
            ddc_notice_shown: true,
        };
        let back = Settings::from_key_file(&s.to_key_file());
        assert_eq!(format!("{s:?}"), format!("{back:?}"));
    }
}
