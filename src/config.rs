use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const APP_VERSION: &str = "2.3.0";
pub const AUTHOR_NAME: &str = "ManhLuu";
pub const AUTHOR_AFFILIATION: &str =
    "ManhLuu — Sinh viên lớp 06UDPM1 tại Trường Cao đẳng Lý Thái Tổ";
pub const AUTHOR_SCHOOL_DOMAIN: &str = "lic.edu.vn";
pub const AUTHOR_SCHOOL_URL: &str = "https://lic.edu.vn";
pub const AUTHOR_GITHUB: &str = "github.com/manhokok";
pub const AUTHOR_GITHUB_URL: &str = "https://github.com/manhokok";
pub const AUTHOR_EMAIL: &str = "yanagifumimitsu@gmail.com";
pub const AUTHOR_TELEGRAM: &str = "@FumiMitsu";
pub const AUTHOR_TELEGRAM_URL: &str = "https://t.me/FumiMitsu";
pub const AUTHOR_PAYPAL: &str = "@yanagifumimitsu";
pub const AUTHOR_PAYPAL_URL: &str = "https://paypal.me/yanagifumimitsu";
pub const LICENSE_LINE: &str = "MIT License · 100% Open Source";
pub const COPYRIGHT_LINE: &str =
    "© 2026 ManhLuu (06UDPM1 · Cao đẳng Lý Thái Tổ) — FFmpeg Studio v2.3.0 (Open Source Rust)";
pub const FFMPEG_MANUAL_URL: &str = "https://www.gyan.dev/ffmpeg/builds/";
pub const FFMPEG_OFFICIAL_URL: &str = "https://ffmpeg.org/download.html";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeMode {
    Installed,
    Portable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppTheme {
    Light,
    Dark,
    Ocean,
    Sakura,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResumePolicy {
    Ask,
    Auto,
    Off,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub developer_mode: bool,
    pub lang: String,
    pub theme: AppTheme,
    pub bg_image_path: String,
    pub bg_dim_opacity: f32,
    pub ffmpeg_path: String,
    pub default_out_dir: String,
    pub suffix: String,
    pub overwrite: bool,
    pub open_folder_done: bool,
    pub shutdown_done: bool,
    pub play_sound: bool,
    pub default_gpu_accel: usize,
    pub resume_policy: ResumePolicy,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            developer_mode: false,
            lang: "vi".to_string(),
            theme: AppTheme::Light,
            bg_image_path: String::new(),
            bg_dim_opacity: 0.42,
            ffmpeg_path: String::new(),
            default_out_dir: String::new(),
            suffix: "_converted".to_string(),
            overwrite: false,
            open_folder_done: true,
            shutdown_done: false,
            play_sound: true,
            default_gpu_accel: 0,
            resume_policy: ResumePolicy::Auto,
        }
    }
}

pub fn detect_runtime_mode() -> RuntimeMode {
    if std::env::args().any(|a| a.eq_ignore_ascii_case("--portable")) {
        return RuntimeMode::Portable;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(stem) = exe.file_stem().and_then(|s| s.to_str()) {
            if stem.to_ascii_lowercase().contains("portable") {
                return RuntimeMode::Portable;
            }
        }
        if let Some(dir) = exe.parent() {
            if dir.join("portable.flag").exists() {
                return RuntimeMode::Portable;
            }
        }
    }
    RuntimeMode::Installed
}

pub fn config_dir(mode: RuntimeMode) -> PathBuf {
    match mode {
        RuntimeMode::Portable => std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("data")))
            .unwrap_or_else(|| PathBuf::from("./data")),
        RuntimeMode::Installed => {
            if let Some(proj) = directories::ProjectDirs::from("com", "ManhLuu", "FFmpegStudio") {
                proj.config_dir().to_path_buf()
            } else {
                PathBuf::from("./config")
            }
        }
    }
}

pub fn managed_ffmpeg_dir(mode: RuntimeMode) -> PathBuf {
    config_dir(mode).join("ffmpeg")
}

pub fn load_config(mode: RuntimeMode) -> AppConfig {
    let path = config_dir(mode).join("config.json");
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<AppConfig>(&raw) {
            return cfg;
        }
    }
    AppConfig::default()
}

pub fn save_config(mode: RuntimeMode, cfg: &AppConfig) {
    let dir = config_dir(mode);
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(dir.join("config.json"), json);
    }
}

pub fn save_queue_state(mode: RuntimeMode, files: &[PathBuf]) {
    let dir = config_dir(mode);
    let _ = std::fs::create_dir_all(&dir);
    let list: Vec<String> = files
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    if let Ok(json) = serde_json::to_string_pretty(&list) {
        let _ = std::fs::write(dir.join("queue.json"), json);
    }
}

pub fn load_queue_state(mode: RuntimeMode) -> Vec<PathBuf> {
    let path = config_dir(mode).join("queue.json");
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(list) = serde_json::from_str::<Vec<String>>(&raw) {
            return list
                .into_iter()
                .map(PathBuf::from)
                .filter(|p| p.is_file())
                .collect();
        }
    }
    Vec::new()
}

pub fn clear_queue_state(mode: RuntimeMode) {
    let _ = std::fs::remove_file(config_dir(mode).join("queue.json"));
}
