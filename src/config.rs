// ============================================================================
// config.rs — Persistent User Configuration for QuickShot Studio V2.0
// ============================================================================

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::theme::ThemeMode;

fn default_true() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptureArea {
    #[default]
    FullScreen,
    CurrentScreen,
    RectangularRegion,
    ActiveWindow,
    WindowUnderCursor,
}

impl CaptureArea {
    pub const LABELS: [&'static str; 5] = [
        "Full Screen (All Monitors)",
        "Current Screen",
        "Rectangular Region",
        "Active Window",
        "Window Under Cursor",
    ];

    pub fn from_index(idx: u32) -> Self {
        match idx {
            1 => Self::CurrentScreen,
            2 => Self::RectangularRegion,
            3 => Self::ActiveWindow,
            4 => Self::WindowUnderCursor,
            _ => Self::FullScreen,
        }
    }

    pub fn to_index(self) -> u32 {
        match self {
            Self::FullScreen => 0,
            Self::CurrentScreen => 1,
            Self::RectangularRegion => 2,
            Self::ActiveWindow => 3,
            Self::WindowUnderCursor => 4,
        }
    }

    pub fn is_window_mode(self) -> bool {
        matches!(self, Self::ActiveWindow | Self::WindowUnderCursor)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveMode {
    #[default]
    SaveAs,
    QuickSave,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveFormat {
    #[default]
    Png,
    Jpeg,
    Webp,
}

impl SaveFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Webp => "WebP",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UserConfig {
    #[serde(default)]
    pub theme: ThemeMode,
    #[serde(default)]
    pub capture_area: CaptureArea,
    #[serde(default)]
    pub delay_secs: u32,
    #[serde(default)]
    pub on_click: bool,
    #[serde(default = "default_true")]
    pub include_pointer: bool,
    #[serde(default = "default_true")]
    pub include_decorations: bool,
    #[serde(default = "default_true")]
    pub include_shadow: bool,
    #[serde(default)]
    pub capture_popup_only: bool,
    #[serde(default)]
    pub quit_after_save_or_copy: bool,
    #[serde(default = "default_true")]
    pub capture_on_launch: bool,
    #[serde(default)]
    pub default_save_mode: SaveMode,
    #[serde(default)]
    pub save_dir: Option<PathBuf>,
    #[serde(default)]
    pub default_format: SaveFormat,
}

impl Default for UserConfig {
    fn default() -> Self {
        Self {
            theme: ThemeMode::FrostLight,
            capture_area: CaptureArea::FullScreen,
            delay_secs: 0,
            on_click: false,
            include_pointer: true,
            include_decorations: true,
            include_shadow: true,
            capture_popup_only: false,
            quit_after_save_or_copy: false,
            capture_on_launch: true,
            default_save_mode: SaveMode::SaveAs,
            save_dir: None,
            default_format: SaveFormat::Png,
        }
    }
}

impl UserConfig {
    pub fn config_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("quickshot").join("config.json"))
    }

    pub fn effective_save_dir(&self) -> PathBuf {
        if let Some(ref custom) = self.save_dir {
            if !custom.as_os_str().is_empty() {
                return custom.clone();
            }
        }
        if let Some(pic) = dirs::picture_dir() {
            return pic.join("Screenshots");
        }
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Pictures")
    }

    pub fn load() -> Self {
        if let Some(p) = Self::config_path() {
            if let Ok(raw) = fs::read_to_string(&p) {
                if let Ok(mut cfg) = serde_json::from_str::<Self>(&raw) {
                    cfg.delay_secs = cfg.delay_secs.min(60);
                    return cfg;
                }
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let tmp = path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_json_deserializes_with_sensible_defaults() {
        let raw = r#"{"delay_secs": 5, "capture_area": "RectangularRegion"}"#;
        let cfg: UserConfig = serde_json::from_str(raw).expect("parse partial config");
        assert_eq!(cfg.delay_secs, 5);
        assert_eq!(cfg.capture_area, CaptureArea::RectangularRegion);
        assert!(cfg.include_pointer);
        assert!(cfg.include_decorations);
        assert!(cfg.include_shadow);
        assert!(cfg.capture_on_launch);
        assert!(!cfg.capture_popup_only);
        assert!(!cfg.quit_after_save_or_copy);
        assert_eq!(cfg.default_save_mode, SaveMode::SaveAs);
        assert_eq!(cfg.default_format, SaveFormat::Png);
    }

    #[test]
    fn capture_area_index_roundtrip() {
        for idx in 0..5 {
            assert_eq!(CaptureArea::from_index(idx).to_index(), idx);
        }
        assert!(CaptureArea::ActiveWindow.is_window_mode());
        assert!(CaptureArea::WindowUnderCursor.is_window_mode());
        assert!(!CaptureArea::FullScreen.is_window_mode());
    }
}
