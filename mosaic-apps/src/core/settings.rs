//! Persistent system, display, input, theme, and desktop settings for MOSAIC OS.

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserProfile {
    Personal,
    Work,
    Study,
    Development,
}

impl UserProfile {
    pub fn as_str(&self) -> &'static str {
        match self {
            UserProfile::Personal => "Personal",
            UserProfile::Work => "Work",
            UserProfile::Study => "Study",
            UserProfile::Development => "Development",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim() {
            "Work" => UserProfile::Work,
            "Study" => UserProfile::Study,
            "Development" => UserProfile::Development,
            _ => UserProfile::Personal,
        }
    }

    pub fn next(&self) -> Self {
        match self {
            UserProfile::Personal => UserProfile::Work,
            UserProfile::Work => UserProfile::Study,
            UserProfile::Study => UserProfile::Development,
            UserProfile::Development => UserProfile::Personal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
    Ocean,
    HighContrast,
}

impl Theme {
    pub fn as_str(&self) -> &'static str {
        match self {
            Theme::Light => "Light",
            Theme::Dark => "Dark",
            Theme::Ocean => "Ocean",
            Theme::HighContrast => "HighContrast",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim() {
            "Dark" => Theme::Dark,
            "Ocean" => Theme::Ocean,
            "HighContrast" => Theme::HighContrast,
            _ => Theme::Light,
        }
    }

    pub fn next(&self) -> Self {
        match self {
            Theme::Light => Theme::Dark,
            Theme::Dark => Theme::Ocean,
            Theme::Ocean => Theme::HighContrast,
            Theme::HighContrast => Theme::Light,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub profile: UserProfile,
    pub theme: Theme,
    pub font_scale: i32,
    pub show_status_bar: bool,
    pub scroll_speed: i32,
    pub key_repeat_ms: i32,
    pub show_desktop_clock: bool,
    pub auto_save: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            profile: UserProfile::Personal,
            theme: Theme::Light,
            font_scale: 100,
            show_status_bar: true,
            scroll_speed: 36,
            key_repeat_ms: 35,
            show_desktop_clock: true,
            auto_save: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn new<P: AsRef<Path>>(state_dir: P) -> Result<Self, String> {
        fs::create_dir_all(state_dir.as_ref())
            .map_err(|e| format!("Failed to create settings dir: {}", e))?;
        Ok(Self {
            path: state_dir.as_ref().join("settings.db"),
        })
    }

    pub fn load(&self) -> Settings {
        let mut s = Settings::default();
        let Ok(content) = fs::read_to_string(&self.path) else {
            return s;
        };
        for line in content.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            match k.trim() {
                "profile" => s.profile = UserProfile::from_str(v),
                "theme" => s.theme = Theme::from_str(v),
                "font_scale" => {
                    if let Ok(n) = v.trim().parse::<i32>() {
                        s.font_scale = n.clamp(80, 150);
                    }
                }
                "show_status_bar" => s.show_status_bar = v.trim() == "true",
                "scroll_speed" => {
                    if let Ok(n) = v.trim().parse::<i32>() {
                        s.scroll_speed = n.clamp(12, 120);
                    }
                }
                "key_repeat_ms" => {
                    if let Ok(n) = v.trim().parse::<i32>() {
                        s.key_repeat_ms = n.clamp(15, 100);
                    }
                }
                "show_desktop_clock" => s.show_desktop_clock = v.trim() == "true",
                "auto_save" => s.auto_save = v.trim() == "true",
                _ => {}
            }
        }
        s
    }

    pub fn save(&self, s: &Settings) -> Result<(), String> {
        let data = format!(
            "profile={}\ntheme={}\nfont_scale={}\nshow_status_bar={}\nscroll_speed={}\nkey_repeat_ms={}\nshow_desktop_clock={}\nauto_save={}\n",
            s.profile.as_str(),
            s.theme.as_str(),
            s.font_scale,
            s.show_status_bar,
            s.scroll_speed,
            s.key_repeat_ms,
            s.show_desktop_clock,
            s.auto_save
        );
        fs::write(&self.path, data).map_err(|e| format!("Failed to save settings: {}", e))
    }
}
