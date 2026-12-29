//! Settings, saved as JSON next to the other KianFloppa apps' settings.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Mode {
    #[default]
    Rectangle,
    Window,
    FullScreen,
    Freehand,
    /// every connected screen in one picture
    AllScreens,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mode: Mode,
    /// seconds to wait before the picture is taken (0, 3, 5, 10)
    pub delay: u32,
    pub auto_save: bool,
    pub save_dir: Option<PathBuf>,
    pub copy_to_clipboard: bool,
    pub open_editor: bool,
    /// Windows: Print Screen opens Floppa Shot
    pub print_screen: bool,
    /// Windows: Win+Shift+S opens Floppa Shot
    pub win_shift_s: bool,
    pub start_with_windows: bool,
    /// remove the Snipping Tool again whenever Windows puts it back
    pub keep_snipping_tool_removed: bool,
    /// close Windows' own capture screen if it opens and use Floppa Shot instead
    pub replace_windows_capture: bool,
    /// updates itself: looks once a day and installs
    pub check_updates: bool,
    /// "Allow automatic updates?" was answered
    pub updates_asked: bool,
    pub last_update_check: i64,
    pub skipped_version: String,
    pub pen_color: [u8; 4],
    pub pen_width: f32,
    /// Windows: Win+Shift+R starts a screen recording
    pub win_shift_r: bool,
    /// record what the PC plays
    pub record_sound: bool,
    pub record_fps: u32,
    pub record_dir: Option<PathBuf>,
    /// Linux: an icon in the tray (on Windows it is always there)
    pub tray_icon: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            mode: Mode::Rectangle,
            delay: 0,
            auto_save: true,
            save_dir: None,
            copy_to_clipboard: true,
            open_editor: false,
            print_screen: true,
            win_shift_s: true,
            start_with_windows: true,
            keep_snipping_tool_removed: false,
            replace_windows_capture: true,
            check_updates: true,
            updates_asked: false,
            last_update_check: 0,
            skipped_version: String::new(),
            pen_color: [0xE0, 0x45, 0x45, 255],
            pen_width: 4.0,
            win_shift_r: true,
            record_sound: true,
            record_fps: 30,
            record_dir: None,
            tray_icon: true,
        }
    }
}

impl Settings {
    /// Asked once, also in copies from before the question; not when somebody already switched it off
    pub fn ask_updates(&self) -> bool {
        self.check_updates && !self.updates_asked
    }
    pub fn auto_update(&self) -> bool {
        self.check_updates && self.updates_asked
    }
}

pub fn config_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(a) = std::env::var_os("APPDATA") {
            return PathBuf::from(a).join("FloppaShot");
        }
    }
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".config"));
    base.join("floppa-shot")
}

pub fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// Where screenshots are saved: Pictures\Screenshots, the same folder the Snipping Tool uses.
pub fn default_save_dir() -> PathBuf {
    #[cfg(not(windows))]
    {
        if let Ok(o) = std::process::Command::new("xdg-user-dir").arg("PICTURES").output() {
            let p = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if !p.is_empty() {
                return PathBuf::from(p).join("Screenshots");
            }
        }
    }
    home().join("Pictures").join("Screenshots")
}

impl Settings {
    pub fn load() -> Settings {
        std::fs::read_to_string(config_dir().join("settings.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        let d = config_dir();
        let _ = std::fs::create_dir_all(&d);
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let tmp = d.join("settings.json.tmp");
            if std::fs::write(&tmp, t).is_ok() {
                let _ = std::fs::rename(tmp, d.join("settings.json"));
            }
        }
    }
    pub fn record_dir(&self) -> PathBuf {
        self.record_dir.clone().unwrap_or_else(crate::record::default_dir)
    }

    pub fn save_dir(&self) -> PathBuf {
        self.save_dir.clone().unwrap_or_else(default_save_dir)
    }
}
