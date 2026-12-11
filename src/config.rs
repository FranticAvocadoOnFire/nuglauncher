use serde::Deserialize;
use std::{fs, path::PathBuf};

use gtk::glib;

/// User configuration, read from `~/.config/nuglauncher/config.toml`.
/// Every field is optional; missing ones fall back to the defaults below.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Terminal used for apps with `Terminal=true`. Launched as `<terminal> -e <cmd>`.
    pub terminal: String,
    /// Number of columns in the favorites row and the app grid.
    pub columns: u32,
    /// Panel size in pixels.
    pub width: i32,
    pub height: i32,
    /// strftime formats for the clock in the header.
    pub time_format: String,
    pub date_format: String,
    /// Power buttons in the sidebar. Set one to "" to hide it.
    pub lock_cmd: String,
    pub logout_cmd: String,
    pub reboot_cmd: String,
    pub shutdown_cmd: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            terminal: "nuggetty".into(),
            columns: 5,
            width: 940,
            height: 580,
            time_format: "%H:%M".into(),
            date_format: "%a, %b %e".into(),
            lock_cmd: "hyprlock".into(),
            logout_cmd: "hyprctl dispatch exit".into(),
            reboot_cmd: "systemctl reboot".into(),
            shutdown_cmd: "systemctl poweroff".into(),
        }
    }
}

pub fn config_dir() -> PathBuf {
    glib::user_config_dir().join("nuglauncher")
}

impl Config {
    pub fn load() -> Self {
        let path = config_dir().join("config.toml");
        match fs::read_to_string(&path) {
            Ok(text) => toml::from_str::<Config>(&text).unwrap_or_else(|e| {
                eprintln!("nuglauncher: ignoring {}: {e}", path.display());
                Config::default()
            }),
            Err(_) => Config::default(),
        }
        .sanitized()
    }

    fn sanitized(mut self) -> Self {
        self.columns = self.columns.clamp(3, 8);
        self.width = self.width.max(640);
        self.height = self.height.max(420);
        self
    }
}

// ---- favorites (one desktop-file id per line) -------------------------------

fn favorites_path() -> PathBuf {
    glib::user_data_dir().join("nuglauncher").join("favorites")
}

/// `None` means the file doesn't exist yet (first run), so defaults get seeded.
pub fn load_favorites() -> Option<Vec<String>> {
    let text = fs::read_to_string(favorites_path()).ok()?;
    Some(
        text.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect(),
    )
}

pub fn save_favorites(ids: &[String]) {
    let path = favorites_path();
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Err(e) = fs::write(&path, ids.join("\n") + "\n") {
        eprintln!("nuglauncher: couldn't save favorites: {e}");
    }
}
