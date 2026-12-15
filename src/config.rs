use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const APP_VERSION: &str = "4.0.0";
pub const AUTHOR_NAME: &str = "ManhLuu";
pub const AUTHOR_AFFILIATION: &str =
    "ManhLuu — Sinh viên lớp 06UDPM1 tại Trường Cao đẳng Lý Thái Tổ";
pub const AUTHOR_SCHOOL_DOMAIN: &str = "lic.edu.vn";
pub const AUTHOR_SCHOOL_URL: &str = "https://lic.edu.vn";
pub const AUTHOR_GITHUB: &str = "github.com/manhokok";
pub const AUTHOR_GITHUB_URL: &str = "https://github.com/manhokok";
pub const AUTHOR_GITHUB_REPO_URL: &str = "https://github.com/manhokok/ffmpeg-ui";
pub const GITHUB_RELEASES_API: &str =
    "https://api.github.com/repos/manhokok/ffmpeg-ui/releases/latest";
pub const AUTHOR_EMAIL: &str = "yanagifumimitsu@gmail.com";
pub const AUTHOR_TELEGRAM: &str = "@FumiMitsu";
pub const AUTHOR_TELEGRAM_URL: &str = "https://t.me/FumiMitsu";
pub const AUTHOR_PAYPAL: &str = "@yanagifumimitsu";
pub const AUTHOR_PAYPAL_URL: &str = "https://paypal.me/yanagifumimitsu";
pub const LICENSE_LINE: &str = "MIT License · 100% Open Source";
pub const COPYRIGHT_LINE: &str =
    "© 2026 ManhLuu (06UDPM1 · Cao đẳng Lý Thái Tổ) — FFmpeg Studio v4.0.0 (Open Source Rust)";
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
    pub bg_blur_px: f32,
    pub ffmpeg_path: String,
    pub default_out_dir: String,
    pub suffix: String,
    pub overwrite: bool,
    pub open_folder_done: bool,
    pub shutdown_done: bool,
    pub play_sound: bool,
    pub default_gpu_accel: usize,
    pub resume_policy: ResumePolicy,
    /// Eco Mode: 0 = Auto (full speed), 1..16 = capped FFmpeg `-threads`
    pub cpu_threads: u32,
    /// Process Priority: 0 = Normal, 1 = Below Normal (Eco), 2 = Low / Background
    pub process_priority: u8,
    pub minimize_to_tray: bool,
    pub taskbar_progress: bool,
    pub auto_check_updates: bool,
    /// v4.0: Persist user's custom watermark label & style so toggling T Logo never resets to default
    pub last_watermark_text: String,
    pub watermark_pos: usize,
    pub watermark_size: u32,
    pub watermark_color: String,
    pub watermark_opacity: u32,
    /// v4.0: Automatically retry on CPU (libx264/libx265) if GPU encoder fails
    pub auto_gpu_fallback: bool,
    /// v4.0: Show live CPU/RAM usage badge in top bar
    pub show_perf_monitor: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            developer_mode: false,
            lang: "vi".to_string(),
            theme: AppTheme::Dark,
            bg_image_path: String::new(),
            bg_dim_opacity: 0.45,
            bg_blur_px: 10.0,
            ffmpeg_path: String::new(),
            default_out_dir: String::new(),
            suffix: "_converted".to_string(),
            overwrite: false,
            open_folder_done: true,
            shutdown_done: false,
            play_sound: true,
            default_gpu_accel: 0,
            resume_policy: ResumePolicy::Auto,
            cpu_threads: 0,
            process_priority: 1,
            minimize_to_tray: true,
            taskbar_progress: true,
            auto_check_updates: true,
            last_watermark_text: String::new(),
            watermark_pos: 3, // Bottom-Right
            watermark_size: 28,
            watermark_color: "white".to_string(),
            watermark_opacity: 90,
            auto_gpu_fallback: true,
            show_perf_monitor: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedPreset {
    pub name: String,
    pub developer_mode: bool,
    pub simple_task_idx: usize,
    pub simple_quality_idx: usize,
    pub target_mb: u32,
    pub lossless_trim: bool,
    pub strip_meta: bool,
    pub loudnorm: bool,
    pub denoise: bool,
    pub video_format: String,
    pub video_codec: String,
    pub video_crf: u32,
    pub video_resolution: usize,
    pub video_custom_res: String,
    pub video_fps: String,
    pub video_crop: String,
    pub video_rotate: usize,
    pub video_speed: f64,
    pub video_reverse: bool,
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

/// Strictly isolates Portable vs Installed storage:
/// - Portable: writes `config.json` and `ffmpeg/` right next to the `.exe`
/// - Installed: writes into `%APPDATA%\ManhLuu\FFmpegStudio\` so Program Files never hits Admin UAC errors
pub fn config_dir(mode: RuntimeMode) -> PathBuf {
    match mode {
        RuntimeMode::Portable => std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from(".")),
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
    let dir = config_dir(mode);
    let primary = dir.join("config.json");
    if let Ok(raw) = std::fs::read_to_string(&primary) {
        if let Ok(cfg) = serde_json::from_str::<AppConfig>(&raw) {
            return cfg;
        }
    }
    // Seamless migration from v2.x Portable `./data/config.json`
    if mode == RuntimeMode::Portable {
        let legacy = dir.join("data").join("config.json");
        if let Ok(raw) = std::fs::read_to_string(&legacy) {
            if let Ok(cfg) = serde_json::from_str::<AppConfig>(&raw) {
                return cfg;
            }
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

pub fn load_presets(mode: RuntimeMode) -> Vec<SavedPreset> {
    let path = config_dir(mode).join("presets.json");
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(list) = serde_json::from_str::<Vec<SavedPreset>>(&raw) {
            return list;
        }
    }
    Vec::new()
}

pub fn save_presets(mode: RuntimeMode, presets: &[SavedPreset]) {
    let dir = config_dir(mode);
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string_pretty(presets) {
        let _ = std::fs::write(dir.join("presets.json"), json);
    }
}

pub fn export_preset_file(path: &Path, preset: &SavedPreset) -> Result<(), String> {
    let json = serde_json::to_string_pretty(preset).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
}

pub fn import_preset_file(path: &Path) -> Result<SavedPreset, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str::<SavedPreset>(&raw).map_err(|e| e.to_string())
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
