use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const MIN_THRESHOLD_MINUTES: u32 = 1;
pub const MAX_THRESHOLD_MINUTES: u32 = 1440;
pub const DEFAULT_THRESHOLD_MINUTES: u32 = 30;

pub const MIN_WINDOW_WIDTH: u32 = 900;
pub const MIN_WINDOW_HEIGHT: u32 = 600;
pub const DEFAULT_WINDOW_WIDTH: u32 = 1400;
pub const DEFAULT_WINDOW_HEIGHT: u32 = 900;

/// Everything Muse remembers between runs. Written as one hand editable JSON file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub window: WindowState,
    pub hidden_threshold_minutes: u32,
    pub gpu_acceleration: bool,
    pub keep_ready: bool,
    pub start_with_windows: bool,
    pub first_hide_notice_shown: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowState {
    pub width: u32,
    pub height: u32,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: DEFAULT_WINDOW_WIDTH,
            height: DEFAULT_WINDOW_HEIGHT,
            x: None,
            y: None,
            maximized: false,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            window: WindowState::default(),
            hidden_threshold_minutes: DEFAULT_THRESHOLD_MINUTES,
            gpu_acceleration: true,
            keep_ready: false,
            start_with_windows: false,
            first_hide_notice_shown: false,
        }
    }
}

impl Config {
    /// Keeps hand edited values inside ranges the app can survive.
    pub fn sanitize(&mut self) {
        self.hidden_threshold_minutes = self
            .hidden_threshold_minutes
            .clamp(MIN_THRESHOLD_MINUTES, MAX_THRESHOLD_MINUTES);
        self.window.width = self.window.width.clamp(MIN_WINDOW_WIDTH, 10_000);
        self.window.height = self.window.height.clamp(MIN_WINDOW_HEIGHT, 10_000);
    }
}

/// Reads the config file. Missing or unreadable file, and any parse error, both
/// fall back to safe defaults so the app always starts.
pub fn load(path: &Path) -> Config {
    let mut config = match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<Config>(&text) {
            Ok(config) => config,
            Err(error) => {
                log::warn!(
                    "config file {} is not valid JSON ({}), using defaults",
                    path.display(),
                    error
                );
                Config::default()
            }
        },
        Err(_) => Config::default(),
    };
    config.sanitize();
    config
}

pub fn save(path: &Path, config: &Config) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(config).map_err(std::io::Error::other)?;
    fs::write(path, format!("{text}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_config_path(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("muse-config-test-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir.join("config.json")
    }

    #[test]
    fn defaults_match_the_documented_values() {
        let config = Config::default();
        assert_eq!(config.hidden_threshold_minutes, 30);
        assert!(config.gpu_acceleration);
        assert!(!config.keep_ready);
        assert!(!config.start_with_windows);
        assert!(!config.first_hide_notice_shown);
        assert_eq!(config.window.width, 1400);
        assert_eq!(config.window.height, 900);
        assert_eq!(config.window.x, None);
        assert!(!config.window.maximized);
    }

    #[test]
    fn missing_file_gives_defaults() {
        let path = temp_config_path("missing");
        assert_eq!(load(&path), Config::default());
    }

    #[test]
    fn corrupt_file_gives_defaults() {
        let path = temp_config_path("corrupt");
        fs::write(&path, "{ this is not json").expect("write corrupt file");
        assert_eq!(load(&path), Config::default());
    }

    #[test]
    fn partial_file_keeps_written_values_and_defaults_the_rest() {
        let path = temp_config_path("partial");
        fs::write(
            &path,
            r#"{"hidden_threshold_minutes": 5, "keep_ready": true}"#,
        )
        .expect("write partial file");
        let config = load(&path);
        assert_eq!(config.hidden_threshold_minutes, 5);
        assert!(config.keep_ready);
        assert!(config.gpu_acceleration);
        assert_eq!(config.window.width, 1400);
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let path = temp_config_path("clamp");
        fs::write(
            &path,
            r#"{"hidden_threshold_minutes": 0, "window": {"width": 10, "height": 99999}}"#,
        )
        .expect("write clamp file");
        let config = load(&path);
        assert_eq!(config.hidden_threshold_minutes, MIN_THRESHOLD_MINUTES);
        assert_eq!(config.window.width, MIN_WINDOW_WIDTH);
        assert_eq!(config.window.height, 10_000);
    }

    #[test]
    fn round_trip_save_and_load() {
        let path = temp_config_path("round-trip");
        let config = Config {
            keep_ready: true,
            window: WindowState {
                x: Some(-1200),
                y: Some(40),
                maximized: true,
                ..WindowState::default()
            },
            ..Config::default()
        };
        save(&path, &config).expect("save config");
        assert_eq!(load(&path), config);
    }
}
