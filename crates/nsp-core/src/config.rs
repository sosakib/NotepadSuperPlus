//! User settings, stored as TOML with the same keys as version 1 so an upgrade keeps
//! them. Every field has a default and every value is clamped on load.

use crate::error::{ErrorCode, NspError, NspResult};
use crate::storage;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "config.toml";

/// What `icon` can be.
pub const ICON_LIGHT: &str = "light";
pub const ICON_DARK: &str = "dark";
pub const ICON_THEME: &str = "theme";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    /// Theme id, or "system" to follow the operating system.
    pub theme: String,
    /// Which icons the app wears: "light", "dark", or "theme" for the ones that go with the
    /// theme.
    pub icon: String,
    /// The id of the way the side menu shows where you are.
    pub menu_style: String,
    /// Whether the side menu has names below its icons.
    pub menu_names: bool,
    pub word_wrap: bool,
    pub font_family: String,
    pub font_size: u32,
    /// Zoom step; each step is ten percent.
    pub zoom: i32,
    pub sidebar_width: u32,
    pub split_ratio: f64,
    pub show_hidden_files: bool,
    /// Keep a private copy of unsaved work so it survives a crash.
    pub crash_recovery: bool,
    /// Solid panels instead of glass, for this app only. The system's own setting counts too.
    pub reduce_transparency: bool,
    /// No movement, for this app only. The system's own setting counts too.
    pub reduce_motion: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            icon: ICON_LIGHT.into(),
            menu_style: "lens".into(),
            menu_names: true,
            word_wrap: true,
            font_family: "Cascadia Code".into(),
            font_size: 14,
            zoom: 0,
            sidebar_width: 280,
            split_ratio: 0.5,
            show_hidden_files: false,
            crash_recovery: true,
            reduce_transparency: false,
            reduce_motion: false,
        }
    }
}

impl Config {
    pub fn path(data_dir: &Path) -> PathBuf {
        data_dir.join(FILE_NAME)
    }

    pub fn load(data_dir: &Path) -> Self {
        storage::load_or_default(&Self::path(data_dir), |t| toml::from_str::<Self>(t)).sanitized()
    }

    pub fn save(&self, data_dir: &Path) -> NspResult<()> {
        let text = toml::to_string_pretty(self).map_err(|e| {
            NspError::new(ErrorCode::Io, format!("Could not write the settings: {e}"))
        })?;
        storage::store(&Self::path(data_dir), &text)
    }

    /// Clamps values so a hand edited file can't break the interface.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        self.font_size = self.font_size.clamp(8, 32);
        self.zoom = self.zoom.clamp(-4, 8);
        self.sidebar_width = self.sidebar_width.clamp(240, 400);
        self.split_ratio = if self.split_ratio.is_finite() {
            self.split_ratio.clamp(0.2, 0.8)
        } else {
            0.5
        };
        if ![ICON_LIGHT, ICON_DARK, ICON_THEME].contains(&self.icon.as_str()) {
            self.icon = Self::default().icon;
        }
        if self.font_family.trim().is_empty() {
            self.font_family = Self::default().font_family;
        }
        self
    }

    /// Whether the dark icons are shown, in a theme that is dark or isn't.
    pub fn dark_icon(&self, dark_theme: bool) -> bool {
        self.icon == ICON_DARK || (self.icon == ICON_THEME && dark_theme)
    }

    pub fn zoom_factor(&self) -> f32 {
        1.0 + self.zoom as f32 * 0.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn load_text(text: &str) -> Config {
        let d = tempdir().unwrap();
        std::fs::write(d.path().join(FILE_NAME), text).unwrap();
        Config::load(d.path())
    }

    #[test]
    fn missing_or_invalid_files_give_defaults() {
        assert_eq!(Config::load(tempdir().unwrap().path()), Config::default());
        assert_eq!(load_text("not valid toml {{{"), Config::default());
    }

    #[test]
    fn saves_and_reloads() {
        let d = tempdir().unwrap();
        let cfg = Config {
            theme: "nord".into(),
            menu_style: "wave".into(),
            menu_names: false,
            font_size: 18,
            ..Config::default()
        };
        cfg.save(d.path()).unwrap();
        assert_eq!(Config::load(d.path()), cfg);
    }

    #[test]
    fn reads_a_version_1_file() {
        let cfg = load_text(
            "theme = \"github\"\nwordWrap = false\nfontSize = 20\nsplitRatio = 0.6\nshowHiddenFiles = true\n",
        );
        assert_eq!(cfg.theme, "github");
        assert!(!cfg.word_wrap && cfg.show_hidden_files && cfg.crash_recovery);
        assert_eq!((cfg.font_size, cfg.split_ratio), (20, 0.6));
    }

    #[test]
    fn the_icon_is_chosen_or_follows_the_theme() {
        let night = |text: &str| [false, true].map(|dark| load_text(text).dark_icon(dark));
        assert_eq!(night(""), [false, false]);
        assert_eq!(night("icon = \"dark\"\n"), [true, true]);
        assert_eq!(night("icon = \"theme\"\n"), [false, true]);
        // An unknown word costs nothing but itself.
        let cfg = load_text("icon = \"neon\"\nfontSize = 20\n");
        assert_eq!((cfg.icon.as_str(), cfg.font_size), (ICON_LIGHT, 20));
    }

    #[test]
    fn clamps_out_of_range_values() {
        let cfg = load_text(
            "fontSize = 999\nsplitRatio = nan\nsidebarWidth = 10\nzoom = -90\nfontFamily = ' '\n",
        );
        assert_eq!((cfg.font_size, cfg.split_ratio), (32, 0.5));
        assert_eq!((cfg.sidebar_width, cfg.zoom), (240, -4));
        assert_eq!(cfg.font_family, "Cascadia Code");
    }
}
