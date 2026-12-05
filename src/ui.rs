use crate::config::{
    self, AppConfig, AppTheme, ResumePolicy, RuntimeMode, APP_VERSION, AUTHOR_AFFILIATION,
    AUTHOR_EMAIL, AUTHOR_GITHUB, AUTHOR_GITHUB_URL, AUTHOR_NAME, AUTHOR_PAYPAL, AUTHOR_PAYPAL_URL,
    AUTHOR_SCHOOL_DOMAIN, AUTHOR_SCHOOL_URL, AUTHOR_TELEGRAM, AUTHOR_TELEGRAM_URL, COPYRIGHT_LINE,
    FFMPEG_MANUAL_URL, FFMPEG_OFFICIAL_URL, LICENSE_LINE,
};
use crate::ffmpeg_engine::{
    self, AudioProOptions, ConversionJob, GifProOptions, MediaKind, MergeProOptions, RunnerEvent,
    SimpleExtraOptions, SimpleQuality, SimpleTask, SubWmOptions, ValidationFix, ValidationIssue,
    ValidationSeverity, VideoProOptions,
};
use crate::hardware::{self, GpuAccel, HardwareInfo, InstallEvent, MediaInfo, ProbeResult};
use crate::i18n::{tr, LANGUAGES};
use eframe::egui;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};

const EMBEDDED_APP_ICON_PNG: &[u8] = include_bytes!("../assets/app_icon.png");

const MEDIA_EXTENSIONS: &[&str] = &[
    "mp4", "mkv", "mov", "avi", "webm", "flv", "wmv", "m4v", "ts", "mts", "m2ts", "3gp", "mpg",
    "mpeg", "mp3", "wav", "flac", "aac", "m4a", "ogg", "opus", "wma", "aiff", "gif",
];

#[derive(Debug, Clone)]
struct QueueItem {
    path: PathBuf,
    size_bytes: u64,
    media_info: Option<MediaInfo>,
    custom_output: Option<PathBuf>,
    last_output: Option<PathBuf>,
    status: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DevTab {
    Video,
    Audio,
    Gif,
    Merge,
    SubWm,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    General,
    Appearance,
    System,
    About,
}

pub struct FFmpegStudioApp {
    mode: RuntimeMode,
    cfg: AppConfig,
    draft_cfg: AppConfig,
    hw: HardwareInfo,
    ffmpeg_found: bool,
    ffmpeg_version: String,
    scanning_ffmpeg: bool,
    probe_rx: Option<mpsc::Receiver<ProbeResult>>,

    installing_ffmpeg: bool,
    install_progress: f32,
    install_status: String,
    install_rx: Option<mpsc::Receiver<InstallEvent>>,

    items: Vec<QueueItem>,
    simple_task: SimpleTask,
    simple_quality: SimpleQuality,
    simple_extra: SimpleExtraOptions,

    dev_tab: DevTab,
    video_opt: VideoProOptions,
    audio_opt: AudioProOptions,
    gif_opt: GifProOptions,
    merge_opt: MergeProOptions,
    sub_opt: SubWmOptions,
    custom_args: String,
    custom_ext: String,

    show_settings: bool,
    settings_tab: SettingsTab,
    show_logs_panel: bool,
    saved_banner_ticks: u32,

    app_icon_tex: Option<egui::TextureHandle>,
    bg_tex: Option<egui::TextureHandle>,
    bg_loaded_path: String,
    bg_error: String,

    running: bool,
    progress_pct: f32,
    speed_label: String,
    status_line: String,
    logs: Vec<String>,
    last_output_dir: Option<PathBuf>,

    cancel_flag: Arc<AtomicBool>,
    active_child: Arc<Mutex<Option<Child>>>,
    rx: Option<mpsc::Receiver<RunnerEvent>>,
}

impl FFmpegStudioApp {
    pub fn new(mode: RuntimeMode, initial_files: Vec<PathBuf>) -> Self {
        let cfg = config::load_config(mode);
        let hw = hardware::detect_cpu_fast();
        let draft_cfg = cfg.clone();
        let probe_rx = Some(hardware::spawn_hardware_probe(
            cfg.ffmpeg_path.clone(),
            mode,
        ));

        let mut video_opt = VideoProOptions::default();
        video_opt.gpu_mode = cfg.default_gpu_accel;

        let mut app = Self {
            mode,
            cfg,
            draft_cfg,
            hw,
            ffmpeg_found: false,
            ffmpeg_version: String::new(),
            scanning_ffmpeg: true,
            probe_rx,
            installing_ffmpeg: false,
            install_progress: 0.0,
            install_status: String::new(),
            install_rx: None,
            items: Vec::new(),
            simple_task: SimpleTask::VideoMp4,
            simple_quality: SimpleQuality::Balanced,
            simple_extra: SimpleExtraOptions::default(),
            dev_tab: DevTab::Video,
            video_opt,
            audio_opt: AudioProOptions::default(),
            gif_opt: GifProOptions::default(),
            merge_opt: MergeProOptions::default(),
            sub_opt: SubWmOptions::default(),
            custom_args: "-i {in} -c:v libx264 -crf 23 -c:a aac {out}".to_string(),
            custom_ext: "mp4".to_string(),
            show_settings: false,
            settings_tab: SettingsTab::General,
            show_logs_panel: false,
            saved_banner_ticks: 0,
            app_icon_tex: None,
            bg_tex: None,
            bg_loaded_path: String::new(),
            bg_error: String::new(),
            running: false,
            progress_pct: 0.0,
            speed_label: String::new(),
            status_line: String::new(),
            logs: Vec::new(),
            last_output_dir: None,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            active_child: Arc::new(Mutex::new(None)),
            rx: None,
        };

        if app.cfg.resume_policy != ResumePolicy::Off && initial_files.is_empty() {
            for recovered in config::load_queue_state(mode) {
                app.add_file(recovered);
            }
        }
        for p in initial_files {
            if p.is_dir() {
                app.add_folder(&p);
            } else {
                app.add_file(p);
            }
        }
        app
    }

    fn trigger_rescan_ffmpeg(&mut self, preferred_override: Option<String>) {
        if self.scanning_ffmpeg {
            return;
        }
        let pref = preferred_override.unwrap_or_else(|| self.cfg.ffmpeg_path.clone());
        self.scanning_ffmpeg = true;
        self.probe_rx = Some(hardware::spawn_hardware_probe(pref, self.mode));
    }

    fn trigger_auto_install_ffmpeg(&mut self) {
        if self.installing_ffmpeg {
            return;
        }
        self.installing_ffmpeg = true;
        self.install_progress = 0.08;
        self.install_status = tr(&self.cfg.lang, "ffmpeg_installing").to_string();
        self.install_rx = Some(hardware::spawn_ffmpeg_installer(self.mode));
    }

    fn pick_ffmpeg_exe(&mut self, update_draft: bool) {
        let mut dialog = rfd::FileDialog::new();
        #[cfg(windows)]
        {
            dialog = dialog.add_filter("FFmpeg Executable", &["exe"]);
        }
        if let Some(p) = dialog.pick_file() {
            let s = p.to_string_lossy().into_owned();
            if update_draft {
                self.draft_cfg.ffmpeg_path = s.clone();
            } else {
                self.cfg.ffmpeg_path = s.clone();
                self.draft_cfg.ffmpeg_path = s.clone();
                config::save_config(self.mode, &self.cfg);
            }
            self.trigger_rescan_ffmpeg(Some(s));
        }
    }

    fn active_cfg(&self) -> &AppConfig {
        if self.show_settings {
            &self.draft_cfg
        } else {
            &self.cfg
        }
    }

    fn accent_color(theme: AppTheme) -> egui::Color32 {
        match theme {
            AppTheme::Light => egui::Color32::from_rgb(29, 78, 216),
            AppTheme::Dark => egui::Color32::from_rgb(59, 130, 246),
            AppTheme::Ocean => egui::Color32::from_rgb(14, 116, 144),
            AppTheme::Sakura => egui::Color32::from_rgb(190, 24, 93),
        }
    }

    fn card_fill(theme: AppTheme, has_bg: bool) -> egui::Color32 {
        let a = if has_bg { 222 } else { 255 };
        match theme {
            AppTheme::Light => egui::Color32::from_rgba_unmultiplied(255, 255, 255, a),
            AppTheme::Dark => egui::Color32::from_rgba_unmultiplied(20, 27, 41, a),
            AppTheme::Ocean => egui::Color32::from_rgba_unmultiplied(245, 252, 254, a),
            AppTheme::Sakura => egui::Color32::from_rgba_unmultiplied(255, 250, 253, a),
        }
    }

    fn card_stroke(theme: AppTheme) -> egui::Stroke {
        let color = match theme {
            AppTheme::Light => egui::Color32::from_rgb(215, 224, 236),
            AppTheme::Dark => egui::Color32::from_rgb(42, 54, 77),
            AppTheme::Ocean => egui::Color32::from_rgb(180, 216, 226),
            AppTheme::Sakura => egui::Color32::from_rgb(228, 195, 211),
        };
        egui::Stroke::new(1.0_f32, color)
    }

    fn ensure_app_icon_texture(&mut self, ctx: &egui::Context) {
        if self.app_icon_tex.is_some() {
            return;
        }
        if let Ok(img) = image::load_from_memory(EMBEDDED_APP_ICON_PNG) {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            self.app_icon_tex =
                Some(ctx.load_texture("app_icon_emblem", color_img, egui::TextureOptions::LINEAR));
        }
    }

    fn sync_wallpaper_texture(&mut self, ctx: &egui::Context) {
        let wanted = self.active_cfg().bg_image_path.trim().to_string();
        if wanted == self.bg_loaded_path {
            return;
        }
        self.bg_loaded_path = wanted.clone();
        self.bg_error.clear();
        if wanted.is_empty() {
            self.bg_tex = None;
            return;
        }
        match image::open(&wanted) {
            Ok(img) => {
                let img = if img.width() > 1920 || img.height() > 1080 {
                    img.thumbnail(1920, 1080)
                } else {
                    img
                };
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                self.bg_tex =
                    Some(ctx.load_texture("custom_wallpaper", color_img, egui::TextureOptions::LINEAR));
            }
            Err(e) => {
                self.bg_tex = None;
                self.bg_error = format!("Could not load image: {e}");
            }
        }
    }

    fn add_file(&mut self, path: PathBuf) {
        if !path.is_file() || self.items.iter().any(|x| x.path == path) {
            return;
        }
        let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let status = tr(&self.cfg.lang, "waiting").to_string();
        let ff_opt = if self.ffmpeg_found && !self.cfg.ffmpeg_path.is_empty() {
            Some(PathBuf::from(&self.cfg.ffmpeg_path))
        } else {
            None
        };
        let media_info = hardware::probe_media_info(ff_opt.as_deref(), &path);
        self.items.push(QueueItem {
            path,
            size_bytes,
            media_info,
            custom_output: None,
            last_output: None,
            status,
        });
    }

    fn add_folder(&mut self, dir: &Path) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            let mut found: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .map(|ext| MEDIA_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
                            .unwrap_or(false)
                })
                .collect();
            found.sort();
            for p in found {
                self.add_file(p);
            }
        }
    }

    fn probe_missing_items(&mut self) {
        if !self.ffmpeg_found || self.cfg.ffmpeg_path.is_empty() {
            return;
        }
        let ff = PathBuf::from(&self.cfg.ffmpeg_path);
        for item in &mut self.items {
            if item.media_info.is_none() {
                item.media_info = hardware::probe_media_info(Some(&ff), &item.path);
            }
        }
    }

    fn apply_theme(&self, ctx: &egui::Context) {
        let theme = self.active_cfg().theme;
        let accent = Self::accent_color(theme);
        let mut visuals = match theme {
            AppTheme::Dark => egui::Visuals::dark(),
            _ => egui::Visuals::light(),
        };
        visuals.selection.bg_fill = accent;
        visuals.selection.stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
        visuals.hyperlink_color = accent;
        visuals.widgets.inactive.rounding = egui::Rounding::same(10.0);
        visuals.widgets.hovered.rounding = egui::Rounding::same(10.0);
        visuals.widgets.active.rounding = egui::Rounding::same(10.0);
        visuals.widgets.noninteractive.rounding = egui::Rounding::same(10.0);
        visuals.window_rounding = egui::Rounding::same(14.0);

        match theme {
            AppTheme::Light => {
                visuals.panel_fill = egui::Color32::from_rgb(238, 242, 247);
                visuals.window_fill = egui::Color32::from_rgb(255, 255, 255);
            }
            AppTheme::Dark => {
                visuals.panel_fill = egui::Color32::from_rgb(12, 17, 27);
                visuals.window_fill = egui::Color32::from_rgb(20, 27, 41);
            }
            AppTheme::Ocean => {
                visuals.panel_fill = egui::Color32::from_rgb(227, 241, 245);
                visuals.window_fill = egui::Color32::from_rgb(247, 252, 253);
            }
            AppTheme::Sakura => {
                visuals.panel_fill = egui::Color32::from_rgb(249, 237, 242);
                visuals.window_fill = egui::Color32::from_rgb(255, 250, 253);
            }
        }
        ctx.set_visuals(visuals);

        let mut style = (*ctx.style()).clone();
        style.spacing.button_padding = egui::vec2(14.0, 8.0);
        style.spacing.item_spacing = egui::vec2(10.0, 9.0);
        style.spacing.interact_size.y = 34.0;
        ctx.set_style(style);
    }

    fn resolve_output_path(&self, item: &QueueItem, ext: &str) -> PathBuf {
        if let Some(ref custom) = item.custom_output {
            return custom.clone();
        }
        let dir = if !self.cfg.default_out_dir.trim().is_empty() {
            PathBuf::from(self.cfg.default_out_dir.trim())
        } else {
            item.path
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| PathBuf::from("."))
        };
        let stem = item
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("output");
        let base = dir.join(format!("{stem}{}.{ext}", self.cfg.suffix));
        if self.cfg.overwrite || !base.exists() {
            return base;
        }
        for i in 1..999 {
            let cand = dir.join(format!("{stem}{} ({i}).{ext}", self.cfg.suffix));
            if !cand.exists() {
                return cand;
            }
        }
        base
    }

    fn build_preview_command(&self) -> String {
        let sample_in = self
            .items
            .first()
            .map(|i| i.path.clone())
            .unwrap_or_else(|| PathBuf::from("input.mp4"));
        let sample_dur = self
            .items
            .first()
            .and_then(|i| i.media_info.as_ref())
            .and_then(|m| m.duration_sec);
        let sample_out = PathBuf::from("output.mp4");
        let mut extra = self.simple_extra.clone();
        extra.overwrite = self.cfg.overwrite;

        let args = if !self.cfg.developer_mode {
            ffmpeg_engine::build_simple_args(
                &sample_in,
                &sample_out,
                self.simple_task,
                self.simple_quality,
                &extra,
                sample_dur,
                self.hw.auto_gpu,
            )
        } else {
            match self.dev_tab {
                DevTab::Video => ffmpeg_engine::build_video_pro_args(
                    &sample_in,
                    &sample_out,
                    &self.video_opt,
                    self.hw.auto_gpu,
                    self.cfg.overwrite,
                ),
                DevTab::Audio => ffmpeg_engine::build_audio_pro_args(
                    &sample_in,
                    &PathBuf::from(format!("output.{}", self.audio_opt.format)),
                    &self.audio_opt,
                    sample_dur,
                    self.cfg.overwrite,
                ),
                DevTab::Gif => ffmpeg_engine::build_gif_pro_args(
                    &sample_in,
                    &PathBuf::from(if self.gif_opt.mode == 0 {
                        "output.gif".to_string()
                    } else {
                        format!("frame_%04d.{}", self.gif_opt.image_format)
                    }),
                    &self.gif_opt,
                    self.cfg.overwrite,
                ),
                DevTab::Merge => vec![
                    "-f".into(),
                    "concat".into(),
                    "-safe".into(),
                    "0".into(),
                    "-i".into(),
                    "concat_list.txt".into(),
                    if self.merge_opt.reencode {
                        "-c:v libx264 -c:a aac"
                    } else {
                        "-c copy"
                    }
                    .into(),
                    format!("merged.{}", self.merge_opt.format),
                ],
                DevTab::SubWm => ffmpeg_engine::build_subwm_args(
                    &sample_in,
                    &PathBuf::from(format!("output.{}", self.sub_opt.format)),
                    &self.sub_opt,
                    self.cfg.overwrite,
                ),
                DevTab::Custom => ffmpeg_engine::build_custom_cli_args(
                    &sample_in,
                    &PathBuf::from(format!("output.{}", self.custom_ext)),
                    &self.custom_args,
                    self.cfg.overwrite,
                ),
            }
        };
        ffmpeg_engine::format_command_preview(&self.cfg.ffmpeg_path, &args)
    }

    fn compute_validation_issues(&self) -> Vec<ValidationIssue> {
        let paths: Vec<PathBuf> = self.items.iter().map(|i| i.path.clone()).collect();
        let dev_idx = match self.dev_tab {
            DevTab::Video => 0,
            DevTab::Audio => 1,
            DevTab::Gif => 2,
            DevTab::Merge => 3,
            DevTab::SubWm => 4,
            DevTab::Custom => 5,
        };
        ffmpeg_engine::validate_conversion_plan(
            &self.active_cfg().lang,
            self.active_cfg().developer_mode,
            &paths,
            self.simple_task,
            &self.simple_extra,
            dev_idx,
            &self.video_opt,
            &self.audio_opt,
            &self.merge_opt,
            &self.sub_opt,
            &self.custom_args,
        )
    }

    fn apply_validation_fix(&mut self, fix: ValidationFix) {
        match fix {
            ValidationFix::SwitchExtractAudio => {
                self.simple_task = SimpleTask::ExtractAudio;
            }
            ValidationFix::SwitchDevAudio => {
                self.dev_tab = DevTab::Audio;
            }
            ValidationFix::AutoFixCodecs => {
                let (vc, ac) = ffmpeg_engine::auto_codecs_for_container(&self.video_opt.format);
                self.video_opt.vcodec = vc.to_string();
                self.video_opt.acodec = ac.to_string();
            }
            ValidationFix::EnableMergeReencode => {
                self.merge_opt.reencode = true;
            }
            ValidationFix::RemoveInvalidFiles => {
                self.items.retain(|item| {
                    matches!(
                        ffmpeg_engine::detect_media_kind(&item.path),
                        MediaKind::Video | MediaKind::Audio
                    )
                });
            }
        }
    }

    fn start_jobs(&mut self) {
        if self.running || self.items.is_empty() {
            return;
        }
        let issues = self.compute_validation_issues();
        if let Some(err) = issues
            .iter()
            .find(|i| i.severity == ValidationSeverity::Error)
        {
            self.status_line = err.message.clone();
            return;
        }
        let ff = PathBuf::from(self.cfg.ffmpeg_path.trim());
        if !ff.is_file() {
            self.ffmpeg_found = false;
            self.status_line = tr(&self.cfg.lang, "ffmpeg_missing_title").to_string();
            return;
        }

        let mut jobs = Vec::new();
        if (!self.cfg.developer_mode && self.simple_task == SimpleTask::MergeVideos)
            || (self.cfg.developer_mode && self.dev_tab == DevTab::Merge)
        {
            let ext = if self.cfg.developer_mode {
                self.merge_opt.format.as_str()
            } else {
                "mp4"
            };
            let reencode = if self.cfg.developer_mode {
                self.merge_opt.reencode
            } else {
                false
            };
            let paths: Vec<PathBuf> = self.items.iter().map(|i| i.path.clone()).collect();
            let out = self.resolve_output_path(&self.items[0], ext);
            if let Some(job) =
                ffmpeg_engine::build_merge_job(&paths, &out, reencode, ext, self.cfg.overwrite)
            {
                jobs.push(job);
            } else {
                self.status_line = tr(&self.cfg.lang, "need_2_merge").to_string();
                return;
            }
        } else {
            let mut simple_extra = self.simple_extra.clone();
            simple_extra.overwrite = self.cfg.overwrite;
            let eff_gpu = match self.cfg.default_gpu_accel {
                1 => GpuAccel::Cpu,
                2 => GpuAccel::Nvenc,
                3 => GpuAccel::Qsv,
                4 => GpuAccel::Amf,
                _ => self.hw.auto_gpu,
            };

            for item in &self.items {
                let probed_dur = item.media_info.as_ref().and_then(|m| m.duration_sec);
                let (out, args, spd, exp_dur) = if !self.cfg.developer_mode {
                    let ext = match self.simple_task {
                        SimpleTask::VideoMp4
                        | SimpleTask::CompressChat
                        | SimpleTask::TargetSize
                        | SimpleTask::MuteVideo
                        | SimpleTask::MergeVideos => "mp4",
                        SimpleTask::ExtractAudio => match self.simple_quality {
                            SimpleQuality::High | SimpleQuality::LosslessCopy => "flac",
                            _ => "mp3",
                        },
                        SimpleTask::MakeGif => "gif",
                        SimpleTask::CaptureThumb => "jpg",
                    };
                    let out = self.resolve_output_path(item, ext);
                    let args = ffmpeg_engine::build_simple_args(
                        &item.path,
                        &out,
                        self.simple_task,
                        self.simple_quality,
                        &simple_extra,
                        probed_dur,
                        eff_gpu,
                    );
                    let exp = ffmpeg_engine::compute_expected_duration(
                        probed_dur,
                        &simple_extra.trim_start,
                        &simple_extra.trim_end,
                        1.0,
                    );
                    (out, args, 1.0, exp)
                } else {
                    match self.dev_tab {
                        DevTab::Video => {
                            let ext = self.video_opt.format.clone();
                            let out = self.resolve_output_path(item, &ext);
                            let args = ffmpeg_engine::build_video_pro_args(
                                &item.path,
                                &out,
                                &self.video_opt,
                                self.hw.auto_gpu,
                                self.cfg.overwrite,
                            );
                            let exp = ffmpeg_engine::compute_expected_duration(
                                probed_dur,
                                &self.video_opt.trim_start,
                                &self.video_opt.trim_end,
                                self.video_opt.speed,
                            );
                            (out, args, self.video_opt.speed, exp)
                        }
                        DevTab::Audio => {
                            let ext = self.audio_opt.format.clone();
                            let out = self.resolve_output_path(item, &ext);
                            let args = ffmpeg_engine::build_audio_pro_args(
                                &item.path,
                                &out,
                                &self.audio_opt,
                                probed_dur,
                                self.cfg.overwrite,
                            );
                            let exp = ffmpeg_engine::compute_expected_duration(
                                probed_dur,
                                &self.audio_opt.trim_start,
                                &self.audio_opt.trim_end,
                                1.0,
                            );
                            (out, args, 1.0, exp)
                        }
                        DevTab::Gif => {
                            let ext = if self.gif_opt.mode == 0 {
                                "gif".to_string()
                            } else {
                                self.gif_opt.image_format.clone()
                            };
                            let out = if self.gif_opt.mode == 1 {
                                let dir = self
                                    .resolve_output_path(item, &ext)
                                    .parent()
                                    .map(|p| p.to_path_buf())
                                    .unwrap_or_else(|| PathBuf::from("."));
                                let stem = item
                                    .path
                                    .file_stem()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("frame");
                                dir.join(format!("{stem}_%04d.{ext}"))
                            } else {
                                self.resolve_output_path(item, &ext)
                            };
                            let args = ffmpeg_engine::build_gif_pro_args(
                                &item.path,
                                &out,
                                &self.gif_opt,
                                self.cfg.overwrite,
                            );
                            let exp = if self.gif_opt.duration > 0 {
                                Some(self.gif_opt.duration as f64)
                            } else {
                                probed_dur
                            };
                            (out, args, 1.0, exp)
                        }
                        DevTab::SubWm => {
                            let ext = self.sub_opt.format.clone();
                            let out = self.resolve_output_path(item, &ext);
                            let args = ffmpeg_engine::build_subwm_args(
                                &item.path,
                                &out,
                                &self.sub_opt,
                                self.cfg.overwrite,
                            );
                            (out, args, 1.0, probed_dur)
                        }
                        DevTab::Custom => {
                            let ext = self.custom_ext.trim().trim_start_matches('.');
                            let ext = if ext.is_empty() { "mp4" } else { ext };
                            let out = self.resolve_output_path(item, ext);
                            let args = ffmpeg_engine::build_custom_cli_args(
                                &item.path,
                                &out,
                                &self.custom_args,
                                self.cfg.overwrite,
                            );
                            (out, args, 1.0, probed_dur)
                        }
                        DevTab::Merge => unreachable!(),
                    }
                };

                jobs.push(ConversionJob {
                    input: item.path.clone(),
                    output: out,
                    args,
                    temp_files: Vec::new(),
                    speed_factor: spd,
                    expected_duration_sec: exp_dur,
                });
            }
        }

        if self.cfg.resume_policy != ResumePolicy::Off {
            let paths: Vec<PathBuf> = self.items.iter().map(|i| i.path.clone()).collect();
            config::save_queue_state(self.mode, &paths);
        }

        self.cancel_flag.store(false, Ordering::SeqCst);
        self.running = true;
        self.progress_pct = 0.0;
        self.speed_label.clear();
        self.status_line = tr(&self.cfg.lang, "processing").to_string();
        self.rx = Some(ffmpeg_engine::spawn_batch_runner(
            ff,
            jobs,
            Arc::clone(&self.cancel_flag),
            Arc::clone(&self.active_child),
        ));
    }

    fn stop_jobs(&mut self) {
        self.cancel_flag.store(true, Ordering::SeqCst);
        if let Ok(mut guard) = self.active_child.lock() {
            if let Some(ref mut child) = *guard {
                let _ = child.kill();
            }
        }
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        // 1. Poll background FFmpeg + GPU hardware probe
        let mut probe_done = false;
        if let Some(ref rx) = self.probe_rx {
            if let Ok(res) = rx.try_recv() {
                probe_done = true;
                self.hw.auto_gpu = res.auto_gpu;
                if let Some(p) = res.ffmpeg_path {
                    let s = p.to_string_lossy().into_owned();
                    self.ffmpeg_found = true;
                    self.cfg.ffmpeg_path = s.clone();
                    self.draft_cfg.ffmpeg_path = s;
                    self.ffmpeg_version = res
                        .ffmpeg_version
                        .unwrap_or_else(|| "FFmpeg detected".to_string());
                    config::save_config(self.mode, &self.cfg);
                    self.probe_missing_items();
                } else {
                    self.ffmpeg_found = false;
                    self.ffmpeg_version.clear();
                }
            }
        }
        if probe_done {
            self.scanning_ffmpeg = false;
            self.probe_rx = None;
        }
        if self.scanning_ffmpeg {
            ctx.request_repaint();
        }

        // 2. Poll 1-Click FFmpeg Auto-Installer
        let mut install_done_path: Option<Option<PathBuf>> = None;
        if let Some(ref rx) = self.install_rx {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    InstallEvent::Status { message, progress } => {
                        self.install_status = message;
                        self.install_progress = progress;
                    }
                    InstallEvent::Finished { ok, path, message } => {
                        self.install_status = message;
                        self.install_progress = if ok { 1.0 } else { 0.0 };
                        install_done_path = Some(if ok { path } else { None });
                    }
                }
            }
        }
        if let Some(maybe_path) = install_done_path {
            self.installing_ffmpeg = false;
            self.install_rx = None;
            if let Some(p) = maybe_path {
                let s = p.to_string_lossy().into_owned();
                self.cfg.ffmpeg_path = s.clone();
                self.draft_cfg.ffmpeg_path = s.clone();
                config::save_config(self.mode, &self.cfg);
                self.trigger_rescan_ffmpeg(Some(s));
            }
        }
        if self.installing_ffmpeg {
            ctx.request_repaint();
        }

        // 3. Poll FFmpeg Conversion Runner
        let mut finished = false;
        let mut all_ok_count = 0usize;
        let mut was_cancelled = false;
        let lang = self.cfg.lang.clone();
        if let Some(ref rx) = self.rx {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    RunnerEvent::Progress {
                        job_index,
                        job_percent,
                        overall_percent,
                        speed,
                    } => {
                        self.progress_pct = overall_percent;
                        if !speed.is_empty() {
                            self.speed_label = speed;
                        }
                        if let Some(item) = self.items.get_mut(job_index) {
                            item.status = format!("{job_percent:.0}%");
                        }
                    }
                    RunnerEvent::Log(line) => {
                        if self.logs.len() > 500 {
                            self.logs.drain(0..150);
                        }
                        self.logs.push(line);
                    }
                    RunnerEvent::JobDone {
                        job_index,
                        ok,
                        code,
                        output,
                    } => {
                        if let Some(item) = self.items.get_mut(job_index) {
                            item.status = if ok {
                                tr(&lang, "done").to_string()
                            } else {
                                format!("ERR ({code})")
                            };
                            if ok {
                                item.last_output = Some(output.clone());
                            }
                        }
                        if ok {
                            if let Some(parent) = output.parent() {
                                self.last_output_dir = Some(parent.to_path_buf());
                            }
                        }
                    }
                    RunnerEvent::AllFinished {
                        ok_count,
                        fail_count,
                        cancelled,
                    } => {
                        finished = true;
                        all_ok_count = ok_count;
                        was_cancelled = cancelled;
                        self.status_line = if cancelled {
                            tr(&lang, "cancelled").to_string()
                        } else {
                            format!("{}: {ok_count} OK · {fail_count} ERR", tr(&lang, "done"))
                        };
                    }
                }
            }
        }
        if finished {
            self.running = false;
            self.rx = None;
            config::clear_queue_state(self.mode);
            if !was_cancelled && all_ok_count > 0 {
                if self.cfg.play_sound {
                    hardware::play_done_sound();
                }
                if self.cfg.open_folder_done {
                    if let Some(ref dir) = self.last_output_dir {
                        let _ = open::that(dir);
                    }
                }
                if self.cfg.shutdown_done {
                    hardware::schedule_shutdown();
                }
            }
        }
        if self.running {
            ctx.request_repaint();
        }
    }

    fn paint_wallpaper(&self, ui: &egui::Ui) {
        if let Some(ref tex) = self.bg_tex {
            let rect = ui.max_rect();
            let tex_sz = tex.size_vec2();
            let rect_aspect = rect.width() / rect.height().max(1.0);
            let tex_aspect = tex_sz.x / tex_sz.y.max(1.0);
            let uv = if tex_aspect > rect_aspect {
                let scale = rect_aspect / tex_aspect;
                let pad = (1.0 - scale) * 0.5;
                egui::Rect::from_min_max(egui::pos2(pad, 0.0), egui::pos2(1.0 - pad, 1.0))
            } else {
                let scale = tex_aspect / rect_aspect;
                let pad = (1.0 - scale) * 0.5;
                egui::Rect::from_min_max(egui::pos2(0.0, pad), egui::pos2(1.0, 1.0 - pad))
            };
            ui.painter().image(tex.id(), rect, uv, egui::Color32::WHITE);

            let dim = (self.active_cfg().bg_dim_opacity.clamp(0.0, 0.85) * 255.0) as u8;
            let scrim = match self.active_cfg().theme {
                AppTheme::Dark => egui::Color32::from_rgba_unmultiplied(8, 12, 22, dim),
                _ => egui::Color32::from_rgba_unmultiplied(240, 245, 250, dim),
            };
            ui.painter().rect_filled(rect, 0.0, scrim);
        }
    }

    fn render_missing_ffmpeg_banner(&mut self, ui: &mut egui::Ui, lang: &str, theme: AppTheme) {
        let is_dark = theme == AppTheme::Dark;
        let fill = if is_dark {
            egui::Color32::from_rgba_unmultiplied(69, 26, 3, 235)
        } else {
            egui::Color32::from_rgba_unmultiplied(255, 251, 235, 242)
        };
        let stroke = egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(217, 119, 6));
        let title_col = if is_dark {
            egui::Color32::from_rgb(253, 230, 138)
        } else {
            egui::Color32::from_rgb(146, 64, 14)
        };

        egui::Frame::none()
            .fill(fill)
            .stroke(stroke)
            .rounding(egui::Rounding::same(14.0))
            .inner_margin(egui::Margin::same(16.0))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!("⚠  {}", tr(lang, "ffmpeg_missing_title")))
                        .strong()
                        .size(16.0)
                        .color(title_col),
                );
                ui.add_space(4.0);
                ui.label(tr(lang, "ffmpeg_missing_desc"));
                ui.add_space(10.0);

                ui.horizontal_wrapped(|ui| {
                    let auto_btn = egui::Button::new(
                        egui::RichText::new(format!("⬇  {}", tr(lang, "ffmpeg_auto_install")))
                            .strong()
                            .size(14.0)
                            .color(egui::Color32::WHITE),
                    )
                    .fill(egui::Color32::from_rgb(22, 163, 74))
                    .min_size(egui::vec2(215.0, 40.0));
                    if ui.add_enabled(!self.installing_ffmpeg, auto_btn).clicked() {
                        self.trigger_auto_install_ffmpeg();
                    }

                    let scan_btn = egui::Button::new(
                        egui::RichText::new(format!("🔍  {}", tr(lang, "ffmpeg_rescan"))).strong(),
                    )
                    .min_size(egui::vec2(120.0, 40.0));
                    if ui.add_enabled(!self.scanning_ffmpeg, scan_btn).clicked() {
                        self.trigger_rescan_ffmpeg(Some(String::new()));
                    }

                    let browse_btn = egui::Button::new(
                        egui::RichText::new(format!("📂  {}", tr(lang, "ffmpeg_browse"))).strong(),
                    )
                    .min_size(egui::vec2(150.0, 40.0));
                    if ui.add(browse_btn).clicked() {
                        self.pick_ffmpeg_exe(false);
                    }

                    let manual_btn = egui::Button::new(
                        egui::RichText::new(format!("🌐  {}", tr(lang, "ffmpeg_manual_dl"))).strong(),
                    )
                    .min_size(egui::vec2(135.0, 40.0));
                    if ui.add(manual_btn).clicked() {
                        let _ = open::that(FFMPEG_MANUAL_URL);
                    }
                });

                if self.installing_ffmpeg || !self.install_status.is_empty() {
                    ui.add_space(8.0);
                    if self.installing_ffmpeg {
                        ui.add(
                            egui::ProgressBar::new(self.install_progress)
                                .animate(true)
                                .desired_height(20.0),
                        );
                    }
                    ui.label(egui::RichText::new(&self.install_status).strong());
                }
            });
    }
}

impl eframe::App for FFmpegStudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.ensure_app_icon_texture(ctx);
        self.sync_wallpaper_texture(ctx);
        self.apply_theme(ctx);
        self.poll_background(ctx);

        if self.saved_banner_ticks > 0 {
            self.saved_banner_ticks -= 1;
            ctx.request_repaint();
        }

        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for path in dropped {
            if path.is_dir() {
                self.add_folder(&path);
            } else {
                self.add_file(path);
            }
        }

        let active_cfg = self.active_cfg().clone();
        let lang = active_cfg.lang.clone();
        let theme = active_cfg.theme;
        let accent = Self::accent_color(theme);
        let has_bg = self.bg_tex.is_some();
        let card_frame = egui::Frame::none()
            .fill(Self::card_fill(theme, has_bg))
            .stroke(Self::card_stroke(theme))
            .rounding(egui::Rounding::same(14.0))
            .inner_margin(egui::Margin::same(16.0));

        // Top Bar
        egui::TopBottomPanel::top("top_bar")
            .frame(
                egui::Frame::none()
                    .fill(Self::card_fill(theme, false))
                    .stroke(Self::card_stroke(theme))
                    .inner_margin(egui::Margin::symmetric(18.0, 11.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some(ref icon_tex) = self.app_icon_tex {
                        ui.add(
                            egui::Image::new(icon_tex)
                                .fit_to_exact_size(egui::vec2(28.0, 28.0))
                                .rounding(egui::Rounding::same(6.0)),
                        );
                    }
                    ui.label(
                        egui::RichText::new(format!("FFmpeg Studio v{APP_VERSION}"))
                            .strong()
                            .size(17.0),
                    );
                    ui.separator();
                    let mode_txt = if active_cfg.developer_mode {
                        tr(&lang, "dev_mode")
                    } else {
                        tr(&lang, "simple_mode")
                    };
                    ui.label(egui::RichText::new(mode_txt).strong().color(accent));

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let settings_btn = egui::Button::new(
                            egui::RichText::new(format!("⚙  {}", tr(&lang, "settings")))
                                .strong()
                                .size(14.0)
                                .color(egui::Color32::WHITE),
                        )
                        .fill(accent)
                        .min_size(egui::vec2(124.0, 36.0));

                        if ui.add(settings_btn).clicked() {
                            self.draft_cfg = self.cfg.clone();
                            self.show_settings = true;
                        }

                        let edition = match self.mode {
                            RuntimeMode::Portable => "Portable",
                            RuntimeMode::Installed => "Installed",
                        };
                        let ff_badge = if self.scanning_ffmpeg {
                            "Scanning FFmpeg..."
                        } else if self.ffmpeg_found {
                            tr(&lang, "ffmpeg_ready")
                        } else {
                            "FFmpeg Missing"
                        };
                        ui.weak(format!("{edition} · {} · {ff_badge}", self.hw.auto_gpu.label()));
                    });
                });
            });

        // Footer
        egui::TopBottomPanel::bottom("footer")
            .frame(
                egui::Frame::none()
                    .fill(Self::card_fill(theme, false))
                    .stroke(Self::card_stroke(theme))
                    .inner_margin(egui::Margin::symmetric(18.0, 9.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.weak(COPYRIGHT_LINE);
                    ui.separator();
                    ui.hyperlink_to(AUTHOR_SCHOOL_DOMAIN, AUTHOR_SCHOOL_URL);
                    ui.separator();
                    ui.hyperlink_to(format!("GitHub: {AUTHOR_GITHUB}"), AUTHOR_GITHUB_URL);
                    ui.separator();
                    ui.hyperlink_to(AUTHOR_EMAIL, format!("mailto:{AUTHOR_EMAIL}"));
                    ui.separator();
                    ui.hyperlink_to(format!("Telegram: {AUTHOR_TELEGRAM}"), AUTHOR_TELEGRAM_URL);
                    ui.separator();
                    ui.hyperlink_to(
                        format!("{}: {AUTHOR_PAYPAL}", tr(&lang, "donate_paypal")),
                        AUTHOR_PAYPAL_URL,
                    );
                });
            });

        // Central Workspace
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(ctx.style().visuals.panel_fill))
            .show(ctx, |ui| {
                self.paint_wallpaper(ui);

                egui::ScrollArea::vertical().show(ui, |ui| {
                    egui::Frame::none()
                        .inner_margin(egui::Margin::same(18.0))
                        .show(ui, |ui| {
                            // Scanning banner or Missing FFmpeg Setup Banner
                            if self.scanning_ffmpeg {
                                card_frame.show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spinner();
                                        ui.strong(tr(&lang, "ffmpeg_scanning"));
                                    });
                                });
                                ui.add_space(12.0);
                            } else if !self.ffmpeg_found {
                                self.render_missing_ffmpeg_banner(ui, &lang, theme);
                                ui.add_space(12.0);
                            }

                            if self.saved_banner_ticks > 0 {
                                egui::Frame::none()
                                    .fill(egui::Color32::from_rgb(22, 163, 74))
                                    .rounding(egui::Rounding::same(10.0))
                                    .inner_margin(egui::Margin::symmetric(14.0, 9.0))
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new(format!("✓ {}", tr(&lang, "saved_ok")))
                                                .strong()
                                                .color(egui::Color32::WHITE),
                                        );
                                    });
                                ui.add_space(10.0);
                            }

                            // 1. File Queue Card
                            card_frame.show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(tr(&lang, "queue_title"))
                                            .strong()
                                            .size(16.0),
                                    );
                                    ui.weak(format!(
                                        "({} {})",
                                        self.items.len(),
                                        tr(&lang, "files_in_queue")
                                    ));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(tr(&lang, "clear_all"))
                                                    .min_size(egui::vec2(88.0, 34.0)),
                                            )
                                            .clicked()
                                        {
                                            self.items.clear();
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(tr(&lang, "add_folder"))
                                                    .min_size(egui::vec2(115.0, 34.0)),
                                            )
                                            .clicked()
                                        {
                                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                                self.add_folder(&dir);
                                            }
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new(tr(&lang, "add_files"))
                                                        .strong()
                                                        .color(egui::Color32::WHITE),
                                                )
                                                .fill(accent)
                                                .min_size(egui::vec2(130.0, 34.0)),
                                            )
                                            .clicked()
                                        {
                                            if let Some(files) = rfd::FileDialog::new().pick_files() {
                                                for f in files {
                                                    self.add_file(f);
                                                }
                                            }
                                        }
                                    });
                                });

                                ui.add_space(8.0);
                                let mut remove_idx: Option<usize> = None;
                                let mut move_up_idx: Option<usize> = None;
                                let mut move_down_idx: Option<usize> = None;
                                let total_items = self.items.len();

                                egui::ScrollArea::vertical().max_height(165.0).show(ui, |ui| {
                                    if self.items.is_empty() {
                                        ui.add_space(16.0);
                                        ui.centered_and_justified(|ui| {
                                            ui.weak(tr(&lang, "drop_hint"));
                                        });
                                        ui.add_space(16.0);
                                    } else {
                                        for (idx, item) in self.items.iter().enumerate() {
                                            ui.horizontal(|ui| {
                                                let name = item
                                                    .path
                                                    .file_name()
                                                    .and_then(|s| s.to_str())
                                                    .unwrap_or("file");
                                                ui.strong(format!("{}. {name}", idx + 1));
                                                ui.weak(format!(
                                                    "{:.1} MB",
                                                    item.size_bytes as f64 / 1_048_576.0
                                                ));
                                                if let Some(ref info) = item.media_info {
                                                    let sum = info.summary();
                                                    if !sum.is_empty() {
                                                        ui.weak(format!("· {sum}"));
                                                    }
                                                }
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        if ui
                                                            .add_enabled(
                                                                !self.running,
                                                                egui::Button::new("✕").min_size(egui::vec2(26.0, 26.0)),
                                                            )
                                                            .clicked()
                                                        {
                                                            remove_idx = Some(idx);
                                                        }
                                                        if ui
                                                            .add_enabled(
                                                                !self.running && idx + 1 < total_items,
                                                                egui::Button::new("↓").min_size(egui::vec2(26.0, 26.0)),
                                                            )
                                                            .clicked()
                                                        {
                                                            move_down_idx = Some(idx);
                                                        }
                                                        if ui
                                                            .add_enabled(
                                                                !self.running && idx > 0,
                                                                egui::Button::new("↑").min_size(egui::vec2(26.0, 26.0)),
                                                            )
                                                            .clicked()
                                                        {
                                                            move_up_idx = Some(idx);
                                                        }
                                                        if let Some(ref out_p) = item.last_output {
                                                            if ui.small_button(tr(&lang, "open_out")).clicked() {
                                                                if let Some(parent) = out_p.parent() {
                                                                    let _ = open::that(parent);
                                                                }
                                                            }
                                                        }
                                                        ui.label(egui::RichText::new(&item.status).strong());
                                                    },
                                                );
                                            });
                                        }
                                    }
                                });

                                if let Some(i) = remove_idx {
                                    self.items.remove(i);
                                } else if let Some(i) = move_up_idx {
                                    self.items.swap(i, i - 1);
                                } else if let Some(i) = move_down_idx {
                                    self.items.swap(i, i + 1);
                                }
                            });

                            ui.add_space(12.0);

                            // 2. Simple Mode OR Developer Mode Card
                            card_frame.show(ui, |ui| {
                                if !active_cfg.developer_mode {
                                    ui.label(
                                        egui::RichText::new(tr(&lang, "choose_goal"))
                                            .strong()
                                            .size(16.0),
                                    );
                                    ui.add_space(8.0);
                                    ui.horizontal_wrapped(|ui| {
                                        for (task, key) in [
                                            (SimpleTask::VideoMp4, "task_mp4"),
                                            (SimpleTask::ExtractAudio, "task_audio"),
                                            (SimpleTask::MakeGif, "task_gif"),
                                            (SimpleTask::CompressChat, "task_chat"),
                                            (SimpleTask::TargetSize, "task_target_mb"),
                                            (SimpleTask::MuteVideo, "task_mute"),
                                            (SimpleTask::CaptureThumb, "task_thumb"),
                                            (SimpleTask::MergeVideos, "task_merge"),
                                        ] {
                                            let selected = self.simple_task == task;
                                            let btn = egui::Button::new(
                                                egui::RichText::new(tr(&lang, key))
                                                    .strong()
                                                    .size(13.5)
                                                    .color(if selected {
                                                        egui::Color32::WHITE
                                                    } else {
                                                        ui.visuals().text_color()
                                                    }),
                                            )
                                            .fill(if selected {
                                                accent
                                            } else {
                                                ui.visuals().widgets.inactive.bg_fill
                                            })
                                            .min_size(egui::vec2(176.0, 40.0));
                                            if ui.add(btn).clicked() {
                                                self.simple_task = task;
                                            }
                                        }
                                    });

                                    ui.add_space(10.0);

                                    // Contextual controls for Target Size / Thumbnail / Quality / Quick Trim
                                    match self.simple_task {
                                        SimpleTask::TargetSize => {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.strong(tr(&lang, "target_mb_label"));
                                                for (preset_mb, label) in [
                                                    (8u32, "8 MB (Discord)"),
                                                    (25u32, "25 MB (Email/Zalo)"),
                                                    (50u32, "50 MB (Telegram)"),
                                                    (100u32, "100 MB"),
                                                ] {
                                                    let sel = self.simple_extra.target_mb == preset_mb;
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                egui::RichText::new(label).color(if sel {
                                                                    egui::Color32::WHITE
                                                                } else {
                                                                    ui.visuals().text_color()
                                                                }),
                                                            )
                                                            .fill(if sel {
                                                                accent
                                                            } else {
                                                                ui.visuals().widgets.inactive.bg_fill
                                                            }),
                                                        )
                                                        .clicked()
                                                    {
                                                        self.simple_extra.target_mb = preset_mb;
                                                    }
                                                }
                                                ui.add(
                                                    egui::DragValue::new(&mut self.simple_extra.target_mb)
                                                        .range(1..=4000)
                                                        .suffix(" MB"),
                                                );
                                            });
                                        }
                                        SimpleTask::CaptureThumb => {
                                            ui.horizontal(|ui| {
                                                ui.strong(tr(&lang, "thumb_time_label"));
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut self.simple_extra.thumb_time)
                                                        .desired_width(120.0)
                                                        .hint_text("00:00:02"),
                                                );
                                            });
                                        }
                                        SimpleTask::MuteVideo | SimpleTask::MergeVideos => {}
                                        _ => {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.strong(tr(&lang, "quality_label"));
                                                for (qual, key) in [
                                                    (SimpleQuality::Light, "qual_light"),
                                                    (SimpleQuality::Balanced, "qual_balanced"),
                                                    (SimpleQuality::High, "qual_high"),
                                                    (SimpleQuality::LosslessCopy, "qual_copy"),
                                                ] {
                                                    let selected = self.simple_quality == qual;
                                                    let btn = egui::Button::new(
                                                        egui::RichText::new(tr(&lang, key))
                                                            .strong()
                                                            .color(if selected {
                                                                egui::Color32::WHITE
                                                            } else {
                                                                ui.visuals().text_color()
                                                            }),
                                                    )
                                                    .fill(if selected {
                                                        accent
                                                    } else {
                                                        ui.visuals().widgets.inactive.bg_fill
                                                    })
                                                    .min_size(egui::vec2(120.0, 34.0));
                                                    if ui.add(btn).clicked() {
                                                        self.simple_quality = qual;
                                                    }
                                                }
                                            });
                                        }
                                    }

                                    // Quick Trim available for most tasks
                                    if !matches!(
                                        self.simple_task,
                                        SimpleTask::MergeVideos | SimpleTask::CaptureThumb
                                    ) {
                                        ui.add_space(6.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.weak(tr(&lang, "quick_trim_label"));
                                            ui.add(
                                                egui::TextEdit::singleline(&mut self.simple_extra.trim_start)
                                                    .desired_width(95.0)
                                                    .hint_text("00:00:00"),
                                            );
                                            ui.weak("→");
                                            ui.add(
                                                egui::TextEdit::singleline(&mut self.simple_extra.trim_end)
                                                    .desired_width(95.0)
                                                    .hint_text("00:00:30"),
                                            );
                                        });
                                    }

                                    ui.add_space(8.0);
                                    ui.weak(tr(&lang, "dev_hint"));
                                } else {
                                    // Developer Mode (Full Controls)
                                    ui.horizontal_wrapped(|ui| {
                                        for (tab, key) in [
                                            (DevTab::Video, "tab_video"),
                                            (DevTab::Audio, "tab_audio"),
                                            (DevTab::Gif, "tab_gif"),
                                            (DevTab::Merge, "tab_merge"),
                                            (DevTab::SubWm, "tab_subwm"),
                                            (DevTab::Custom, "tab_custom"),
                                        ] {
                                            let selected = self.dev_tab == tab;
                                            let btn = egui::Button::new(
                                                egui::RichText::new(tr(&lang, key))
                                                    .strong()
                                                    .color(if selected {
                                                        egui::Color32::WHITE
                                                    } else {
                                                        ui.visuals().text_color()
                                                    }),
                                            )
                                            .fill(if selected {
                                                accent
                                            } else {
                                                ui.visuals().widgets.inactive.bg_fill
                                            });
                                            if ui.add(btn).clicked() {
                                                self.dev_tab = tab;
                                            }
                                        }
                                    });
                                    ui.separator();

                                    match self.dev_tab {
                                        DevTab::Video => {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label("Format:");
                                                egui::ComboBox::from_id_salt("v_fmt")
                                                    .selected_text(&self.video_opt.format)
                                                    .show_ui(ui, |ui| {
                                                        for f in ["mp4", "mkv", "mov", "webm", "avi", "m4v"] {
                                                            ui.selectable_value(&mut self.video_opt.format, f.into(), f);
                                                        }
                                                    });
                                                ui.label("Codec:");
                                                egui::ComboBox::from_id_salt("v_codec")
                                                    .selected_text(&self.video_opt.vcodec)
                                                    .show_ui(ui, |ui| {
                                                        for c in ["libx264", "libx265", "libvpx-vp9", "libsvtav1", "prores_ks", "copy"] {
                                                            ui.selectable_value(&mut self.video_opt.vcodec, c.into(), c);
                                                        }
                                                    });
                                                ui.label("GPU:");
                                                let gpu_labels = ["Auto", "CPU", "NVENC", "QSV", "AMF"];
                                                egui::ComboBox::from_id_salt("v_gpu")
                                                    .selected_text(gpu_labels[self.video_opt.gpu_mode.min(4)])
                                                    .show_ui(ui, |ui| {
                                                        for (idx, lbl) in gpu_labels.iter().enumerate() {
                                                            ui.selectable_value(&mut self.video_opt.gpu_mode, idx, *lbl);
                                                        }
                                                    });
                                                ui.label("CRF:");
                                                ui.add(egui::DragValue::new(&mut self.video_opt.crf).range(0..=51));
                                                ui.label("Preset:");
                                                egui::ComboBox::from_id_salt("v_preset")
                                                    .selected_text(&self.video_opt.preset)
                                                    .show_ui(ui, |ui| {
                                                        for p in ["ultrafast", "veryfast", "fast", "medium", "slow", "veryslow"] {
                                                            ui.selectable_value(&mut self.video_opt.preset, p.into(), p);
                                                        }
                                                    });
                                            });
                                            ui.horizontal_wrapped(|ui| {
                                                let res_labels = ["Original", "4K (2160p)", "1440p", "1080p", "720p", "480p", "360p", "Custom"];
                                                ui.label("Res:");
                                                egui::ComboBox::from_id_salt("v_res")
                                                    .selected_text(res_labels[self.video_opt.resolution.min(7)])
                                                    .show_ui(ui, |ui| {
                                                        for (idx, lbl) in res_labels.iter().enumerate() {
                                                            ui.selectable_value(&mut self.video_opt.resolution, idx, *lbl);
                                                        }
                                                    });
                                                if self.video_opt.resolution == 7 {
                                                    ui.add(egui::TextEdit::singleline(&mut self.video_opt.custom_res).desired_width(90.0));
                                                }
                                                ui.label("FPS:");
                                                ui.add(egui::TextEdit::singleline(&mut self.video_opt.fps).desired_width(50.0).hint_text("auto"));
                                                ui.label("Speed:");
                                                ui.add(egui::DragValue::new(&mut self.video_opt.speed).speed(0.05).range(0.25..=4.0).suffix("x"));
                                                let rot_labels = ["0°", "90° CW", "90° CCW", "180°", "HFlip", "VFlip"];
                                                ui.label("Rotate:");
                                                egui::ComboBox::from_id_salt("v_rot")
                                                    .selected_text(rot_labels[self.video_opt.rotate.min(5)])
                                                    .show_ui(ui, |ui| {
                                                        for (idx, lbl) in rot_labels.iter().enumerate() {
                                                            ui.selectable_value(&mut self.video_opt.rotate, idx, *lbl);
                                                        }
                                                    });
                                            });
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label("Audio:");
                                                egui::ComboBox::from_id_salt("v_acodec")
                                                    .selected_text(&self.video_opt.acodec)
                                                    .show_ui(ui, |ui| {
                                                        for a in ["aac", "copy", "libmp3lame", "libopus", "flac", "none"] {
                                                            ui.selectable_value(&mut self.video_opt.acodec, a.into(), a);
                                                        }
                                                    });
                                                ui.add(egui::TextEdit::singleline(&mut self.video_opt.abitrate).desired_width(58.0));
                                                ui.label("Trim:");
                                                ui.add(egui::TextEdit::singleline(&mut self.video_opt.trim_start).desired_width(78.0).hint_text("00:00:00"));
                                                ui.label("→");
                                                ui.add(egui::TextEdit::singleline(&mut self.video_opt.trim_end).desired_width(78.0).hint_text("00:01:00"));
                                                ui.label("Crop:");
                                                ui.add(egui::TextEdit::singleline(&mut self.video_opt.crop).desired_width(95.0).hint_text("w:h:x:y"));
                                            });
                                            ui.horizontal_wrapped(|ui| {
                                                ui.checkbox(&mut self.video_opt.yuv420p, "yuv420p");
                                                ui.checkbox(&mut self.video_opt.faststart, "+faststart");
                                                ui.checkbox(&mut self.video_opt.strip_meta, "Strip metadata");
                                                ui.checkbox(&mut self.video_opt.keep_subs, "Keep subtitles");
                                            });
                                        }
                                        DevTab::Audio => {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label("Format:");
                                                egui::ComboBox::from_id_salt("a_fmt")
                                                    .selected_text(&self.audio_opt.format)
                                                    .show_ui(ui, |ui| {
                                                        for f in ["mp3", "m4a", "flac", "wav", "ogg", "opus"] {
                                                            ui.selectable_value(&mut self.audio_opt.format, f.into(), f);
                                                        }
                                                    });
                                                ui.label("Bitrate:");
                                                egui::ComboBox::from_id_salt("a_br")
                                                    .selected_text(&self.audio_opt.bitrate)
                                                    .show_ui(ui, |ui| {
                                                        for b in ["96k", "128k", "192k", "256k", "320k"] {
                                                            ui.selectable_value(&mut self.audio_opt.bitrate, b.into(), b);
                                                        }
                                                    });
                                                ui.label("Sample Hz:");
                                                ui.add(egui::TextEdit::singleline(&mut self.audio_opt.sample_rate).desired_width(68.0).hint_text("48000"));
                                                let ch_labels = ["Orig", "Mono", "Stereo", "5.1"];
                                                egui::ComboBox::from_id_salt("a_ch")
                                                    .selected_text(ch_labels[self.audio_opt.channels.min(3)])
                                                    .show_ui(ui, |ui| {
                                                        for (idx, lbl) in ch_labels.iter().enumerate() {
                                                            ui.selectable_value(&mut self.audio_opt.channels, idx, *lbl);
                                                        }
                                                    });
                                            });
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label("Volume:");
                                                ui.add(egui::DragValue::new(&mut self.audio_opt.volume_pct).range(10..=400).suffix("%"));
                                                ui.label("Fade In:");
                                                ui.add(egui::DragValue::new(&mut self.audio_opt.fade_in_sec).range(0..=30).suffix("s"));
                                                ui.label("Fade Out:");
                                                ui.add(egui::DragValue::new(&mut self.audio_opt.fade_out_sec).range(0..=30).suffix("s"));
                                                ui.checkbox(&mut self.audio_opt.loudnorm, "Loudnorm EBU R128");
                                                ui.label("Trim:");
                                                ui.add(egui::TextEdit::singleline(&mut self.audio_opt.trim_start).desired_width(72.0).hint_text("start"));
                                                ui.add(egui::TextEdit::singleline(&mut self.audio_opt.trim_end).desired_width(72.0).hint_text("end"));
                                            });
                                        }
                                        DevTab::Gif => {
                                            ui.horizontal_wrapped(|ui| {
                                                let modes = ["Animated GIF", "Image Sequence", "Single Frame"];
                                                egui::ComboBox::from_id_salt("g_mode")
                                                    .selected_text(modes[self.gif_opt.mode.min(2)])
                                                    .show_ui(ui, |ui| {
                                                        for (idx, lbl) in modes.iter().enumerate() {
                                                            ui.selectable_value(&mut self.gif_opt.mode, idx, *lbl);
                                                        }
                                                    });
                                                ui.label("Start:");
                                                ui.add(egui::TextEdit::singleline(&mut self.gif_opt.start).desired_width(76.0).hint_text("00:00:00"));
                                                ui.label("Dur (s):");
                                                ui.add(egui::DragValue::new(&mut self.gif_opt.duration).range(0..=600));
                                                ui.label("FPS:");
                                                ui.add(egui::DragValue::new(&mut self.gif_opt.fps).range(1..=60));
                                                ui.label("Width:");
                                                ui.add(egui::DragValue::new(&mut self.gif_opt.width).range(0..=3840));
                                                if self.gif_opt.mode == 0 {
                                                    ui.checkbox(&mut self.gif_opt.hq_palette, "HQ Palette");
                                                } else {
                                                    egui::ComboBox::from_id_salt("g_img")
                                                        .selected_text(&self.gif_opt.image_format)
                                                        .show_ui(ui, |ui| {
                                                            for f in ["png", "jpg", "webp"] {
                                                                ui.selectable_value(&mut self.gif_opt.image_format, f.into(), f);
                                                            }
                                                        });
                                                }
                                            });
                                        }
                                        DevTab::Merge => {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label("Format:");
                                                egui::ComboBox::from_id_salt("m_fmt")
                                                    .selected_text(&self.merge_opt.format)
                                                    .show_ui(ui, |ui| {
                                                        for f in ["mp4", "mkv", "mov", "mp3", "m4a", "wav"] {
                                                            ui.selectable_value(&mut self.merge_opt.format, f.into(), f);
                                                        }
                                                    });
                                                ui.checkbox(
                                                    &mut self.merge_opt.reencode,
                                                    "Re-encode (safe when resolutions/codecs differ)",
                                                );
                                            });
                                        }
                                        DevTab::SubWm => {
                                            ui.horizontal_wrapped(|ui| {
                                                let sm = ["Sub: Off", "Hardsub (Burn)", "Softsub (Track)"];
                                                egui::ComboBox::from_id_salt("sw_sub")
                                                    .selected_text(sm[self.sub_opt.sub_mode.min(2)])
                                                    .show_ui(ui, |ui| {
                                                        for (idx, lbl) in sm.iter().enumerate() {
                                                            ui.selectable_value(&mut self.sub_opt.sub_mode, idx, *lbl);
                                                        }
                                                    });
                                                ui.add(egui::TextEdit::singleline(&mut self.sub_opt.sub_path).desired_width(240.0).hint_text(".srt / .ass"));
                                                if ui.button("...").clicked() {
                                                    if let Some(p) = rfd::FileDialog::new()
                                                        .add_filter("Subtitles", &["srt", "ass", "vtt"])
                                                        .pick_file()
                                                    {
                                                        self.sub_opt.sub_path = p.to_string_lossy().into_owned();
                                                    }
                                                }
                                                ui.label("Size:");
                                                ui.add(egui::DragValue::new(&mut self.sub_opt.sub_size).range(10..=72));
                                            });
                                            ui.horizontal_wrapped(|ui| {
                                                ui.checkbox(&mut self.sub_opt.img_enabled, "Logo PNG:");
                                                ui.add(egui::TextEdit::singleline(&mut self.sub_opt.img_path).desired_width(220.0));
                                                if ui.button("...").clicked() {
                                                    if let Some(p) = rfd::FileDialog::new()
                                                        .add_filter("Image", &["png", "jpg", "webp"])
                                                        .pick_file()
                                                    {
                                                        self.sub_opt.img_path = p.to_string_lossy().into_owned();
                                                    }
                                                }
                                                ui.label("W:");
                                                ui.add(egui::DragValue::new(&mut self.sub_opt.img_width).range(24..=1000));
                                                ui.label("Opacity:");
                                                ui.add(egui::DragValue::new(&mut self.sub_opt.img_opacity).range(10..=100).suffix("%"));
                                            });
                                            ui.horizontal_wrapped(|ui| {
                                                ui.checkbox(&mut self.sub_opt.txt_enabled, "Text watermark:");
                                                ui.add(egui::TextEdit::singleline(&mut self.sub_opt.txt_content).desired_width(200.0));
                                                ui.label("Size:");
                                                ui.add(egui::DragValue::new(&mut self.sub_opt.txt_size).range(12..=96));
                                                ui.label("Color:");
                                                ui.add(egui::TextEdit::singleline(&mut self.sub_opt.txt_color).desired_width(70.0));
                                            });
                                        }
                                        DevTab::Custom => {
                                            ui.horizontal(|ui| {
                                                ui.label("Output ext:");
                                                ui.add(egui::TextEdit::singleline(&mut self.custom_ext).desired_width(70.0));
                                                ui.weak("Placeholders: {in}  {out}");
                                            });
                                            ui.add(
                                                egui::TextEdit::multiline(&mut self.custom_args)
                                                    .desired_rows(2)
                                                    .desired_width(f32::INFINITY)
                                                    .font(egui::TextStyle::Monospace),
                                            );
                                        }
                                    }
                                }
                            });

                            ui.add_space(12.0);

                            // 2b. Format & Codec Compatibility Guard
                            let validation_issues = self.compute_validation_issues();
                            let has_blocking_error = validation_issues
                                .iter()
                                .any(|i| i.severity == ValidationSeverity::Error);
                            let mut pending_fix: Option<ValidationFix> = None;

                            if !validation_issues.is_empty() {
                                let is_dark = theme == AppTheme::Dark;
                                let (bg, border, title_col) = if has_blocking_error {
                                    (
                                        if is_dark {
                                            egui::Color32::from_rgba_unmultiplied(69, 10, 10, 235)
                                        } else {
                                            egui::Color32::from_rgba_unmultiplied(254, 242, 242, 245)
                                        },
                                        egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(220, 38, 38)),
                                        if is_dark {
                                            egui::Color32::from_rgb(254, 202, 202)
                                        } else {
                                            egui::Color32::from_rgb(153, 27, 27)
                                        },
                                    )
                                } else {
                                    (
                                        if is_dark {
                                            egui::Color32::from_rgba_unmultiplied(69, 26, 3, 235)
                                        } else {
                                            egui::Color32::from_rgba_unmultiplied(255, 251, 235, 245)
                                        },
                                        egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(217, 119, 6)),
                                        if is_dark {
                                            egui::Color32::from_rgb(253, 230, 138)
                                        } else {
                                            egui::Color32::from_rgb(146, 64, 14)
                                        },
                                    )
                                };

                                egui::Frame::none()
                                    .fill(bg)
                                    .stroke(border)
                                    .rounding(egui::Rounding::same(14.0))
                                    .inner_margin(egui::Margin::same(14.0))
                                    .show(ui, |ui| {
                                        let header = if has_blocking_error {
                                            tr(&lang, "fmt_error_header")
                                        } else {
                                            tr(&lang, "fmt_warn_header")
                                        };
                                        ui.label(
                                            egui::RichText::new(format!("⚠  {header}"))
                                                .strong()
                                                .size(15.0)
                                                .color(title_col),
                                        );
                                        ui.add_space(6.0);
                                        for iss in &validation_issues {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label(&iss.message);
                                                if let Some(fix) = iss.fix {
                                                    let fix_key = match fix {
                                                        ValidationFix::SwitchExtractAudio
                                                        | ValidationFix::SwitchDevAudio => "fmt_fix_audio",
                                                        ValidationFix::AutoFixCodecs => "fmt_fix_codecs",
                                                        ValidationFix::EnableMergeReencode => "fmt_fix_reencode",
                                                        ValidationFix::RemoveInvalidFiles => "fmt_fix_remove",
                                                    };
                                                    let fix_btn = egui::Button::new(
                                                        egui::RichText::new(tr(&lang, fix_key))
                                                            .strong()
                                                            .color(egui::Color32::WHITE),
                                                    )
                                                    .fill(accent)
                                                    .min_size(egui::vec2(140.0, 30.0));
                                                    if ui.add(fix_btn).clicked() {
                                                        pending_fix = Some(fix);
                                                    }
                                                }
                                            });
                                        }
                                    });
                                ui.add_space(12.0);
                            }
                            if let Some(fix) = pending_fix {
                                self.apply_validation_fix(fix);
                            }

                            // 3. Execution, Progress & Collapsible Command/Log Drawer
                            card_frame.show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let bar_w = (ui.available_width() - 340.0).max(200.0);
                                    ui.add(
                                        egui::ProgressBar::new(self.progress_pct / 100.0)
                                            .show_percentage()
                                            .desired_height(28.0)
                                            .desired_width(bar_w),
                                    );
                                    let start_btn = egui::Button::new(
                                        egui::RichText::new(format!("▶  {}", tr(&lang, "start_btn")))
                                            .strong()
                                            .size(15.0)
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(accent)
                                    .min_size(egui::vec2(215.0, 44.0));

                                    if ui
                                        .add_enabled(
                                            !self.running
                                                && self.ffmpeg_found
                                                && !self.items.is_empty()
                                                && !has_blocking_error,
                                            start_btn,
                                        )
                                        .clicked()
                                    {
                                        self.start_jobs();
                                    }

                                    let stop_btn = egui::Button::new(
                                        egui::RichText::new(format!("■  {}", tr(&lang, "stop_btn")))
                                            .strong()
                                            .size(14.0)
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(egui::Color32::from_rgb(220, 38, 38))
                                    .min_size(egui::vec2(96.0, 44.0));

                                    if ui.add_enabled(self.running, stop_btn).clicked() {
                                        self.stop_jobs();
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    let st_txt = if self.status_line.is_empty() {
                                        tr(&lang, "ready")
                                    } else {
                                        &self.status_line
                                    };
                                    ui.label(format!("{st_txt} {}", self.speed_label));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui
                                            .small_button(format!(
                                                "{} {}",
                                                if self.show_logs_panel { "▾" } else { "▸" },
                                                tr(&lang, "cmd_log_toggle")
                                            ))
                                            .clicked()
                                        {
                                            self.show_logs_panel = !self.show_logs_panel;
                                        }
                                        if let Some(ref out_dir) = self.last_output_dir {
                                            if ui.small_button(tr(&lang, "open_out")).clicked() {
                                                let _ = open::that(out_dir);
                                            }
                                        }
                                    });
                                });

                                if self.show_logs_panel {
                                    ui.separator();
                                    let preview = self.build_preview_command();
                                    ui.horizontal(|ui| {
                                        ui.weak("CMD:");
                                        if ui.small_button("Copy").clicked() {
                                            ui.output_mut(|o| o.copied_text = preview.clone());
                                        }
                                    });
                                    ui.label(egui::RichText::new(&preview).monospace().size(11.5));
                                    if !self.logs.is_empty() {
                                        ui.add_space(4.0);
                                        egui::ScrollArea::vertical()
                                            .max_height(120.0)
                                            .stick_to_bottom(true)
                                            .show(ui, |ui| {
                                                for l in self.logs.iter().rev().take(80).rev() {
                                                    ui.label(egui::RichText::new(l).monospace().size(11.0));
                                                }
                                            });
                                    }
                                }
                            });
                        });
                });
            });

        // Spacious Settings Modal (800 x 640)
        if self.show_settings {
            let d_lang = self.draft_cfg.lang.clone();
            egui::Window::new(tr(&d_lang, "settings_title"))
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .default_size(egui::vec2(800.0, 620.0))
                .min_size(egui::vec2(720.0, 540.0))
                .collapsible(false)
                .resizable(true)
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (tab, key) in [
                            (SettingsTab::General, "st_general"),
                            (SettingsTab::Appearance, "st_appearance"),
                            (SettingsTab::System, "st_system"),
                            (SettingsTab::About, "st_about"),
                        ] {
                            let active = self.settings_tab == tab;
                            let btn = egui::Button::new(
                                egui::RichText::new(tr(&d_lang, key))
                                    .strong()
                                    .size(14.0)
                                    .color(if active {
                                        egui::Color32::WHITE
                                    } else {
                                        ui.visuals().text_color()
                                    }),
                            )
                            .fill(if active {
                                accent
                            } else {
                                ui.visuals().widgets.inactive.bg_fill
                            })
                            .min_size(egui::vec2(165.0, 38.0));
                            if ui.add(btn).clicked() {
                                self.settings_tab = tab;
                            }
                        }
                    });
                    ui.separator();

                    egui::ScrollArea::vertical()
                        .max_height(445.0)
                        .show(ui, |ui| {
                            ui.add_space(6.0);
                            match self.settings_tab {
                                SettingsTab::General => {
                                    ui.checkbox(
                                        &mut self.draft_cfg.developer_mode,
                                        egui::RichText::new(tr(&d_lang, "dev_mode"))
                                            .strong()
                                            .size(15.0),
                                    );
                                    ui.weak(tr(&d_lang, "dev_hint"));
                                    ui.add_space(16.0);

                                    ui.label(
                                        egui::RichText::new(tr(&d_lang, "language_label"))
                                            .strong()
                                            .size(15.0),
                                    );
                                    ui.add_space(6.0);
                                    ui.horizontal_wrapped(|ui| {
                                        for (code, label) in LANGUAGES {
                                            let sel = self.draft_cfg.lang == *code;
                                            let btn = egui::Button::new(
                                                egui::RichText::new(*label)
                                                    .strong()
                                                    .color(if sel {
                                                        egui::Color32::WHITE
                                                    } else {
                                                        ui.visuals().text_color()
                                                    }),
                                            )
                                            .fill(if sel {
                                                accent
                                            } else {
                                                ui.visuals().widgets.inactive.bg_fill
                                            })
                                            .min_size(egui::vec2(138.0, 38.0));
                                            if ui.add(btn).clicked() {
                                                self.draft_cfg.lang = (*code).to_string();
                                            }
                                        }
                                    });
                                }
                                SettingsTab::Appearance => {
                                    ui.label(
                                        egui::RichText::new(tr(&d_lang, "theme_label"))
                                            .strong()
                                            .size(15.0),
                                    );
                                    ui.add_space(6.0);
                                    ui.horizontal_wrapped(|ui| {
                                        for (t, label) in [
                                            (AppTheme::Light, "Light Studio"),
                                            (AppTheme::Dark, "Midnight Dark"),
                                            (AppTheme::Ocean, "Ocean Teal"),
                                            (AppTheme::Sakura, "Sakura Rose"),
                                        ] {
                                            let sel = self.draft_cfg.theme == t;
                                            let btn = egui::Button::new(
                                                egui::RichText::new(label)
                                                    .strong()
                                                    .color(if sel {
                                                        egui::Color32::WHITE
                                                    } else {
                                                        ui.visuals().text_color()
                                                    }),
                                            )
                                            .fill(if sel {
                                                Self::accent_color(t)
                                            } else {
                                                ui.visuals().widgets.inactive.bg_fill
                                            })
                                            .min_size(egui::vec2(148.0, 38.0));
                                            if ui.add(btn).clicked() {
                                                self.draft_cfg.theme = t;
                                            }
                                        }
                                    });

                                    ui.add_space(18.0);
                                    ui.label(
                                        egui::RichText::new(tr(&d_lang, "wallpaper_title"))
                                            .strong()
                                            .size(15.0),
                                    );
                                    ui.add_space(6.0);
                                    ui.horizontal_wrapped(|ui| {
                                        let pick_btn = egui::Button::new(
                                            egui::RichText::new(format!(
                                                "🖼  {}",
                                                tr(&d_lang, "pick_wallpaper")
                                            ))
                                            .strong()
                                            .color(egui::Color32::WHITE),
                                        )
                                        .fill(accent)
                                        .min_size(egui::vec2(215.0, 38.0));

                                        if ui.add(pick_btn).clicked() {
                                            if let Some(img) = rfd::FileDialog::new()
                                                .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                                                .pick_file()
                                            {
                                                self.draft_cfg.bg_image_path =
                                                    img.to_string_lossy().into_owned();
                                            }
                                        }

                                        if ui
                                            .add_enabled(
                                                !self.draft_cfg.bg_image_path.is_empty(),
                                                egui::Button::new(tr(&d_lang, "clear_wallpaper"))
                                                    .min_size(egui::vec2(145.0, 38.0)),
                                            )
                                            .clicked()
                                        {
                                            self.draft_cfg.bg_image_path.clear();
                                        }
                                    });

                                    if !self.draft_cfg.bg_image_path.is_empty() {
                                        ui.add_space(6.0);
                                        ui.weak(format!("File: {}", self.draft_cfg.bg_image_path));
                                    }
                                    if !self.bg_error.is_empty() {
                                        ui.colored_label(
                                            egui::Color32::from_rgb(220, 38, 38),
                                            &self.bg_error,
                                        );
                                    }

                                    ui.add_space(10.0);
                                    ui.horizontal(|ui| {
                                        ui.label(tr(&d_lang, "wallpaper_dim"));
                                        ui.add(
                                            egui::Slider::new(
                                                &mut self.draft_cfg.bg_dim_opacity,
                                                0.05..=0.80,
                                            )
                                            .show_value(true),
                                        );
                                    });
                                }
                                SettingsTab::System => {
                                    // FFmpeg Detection + 1-Click Auto-Install + Manual Download
                                    ui.horizontal(|ui| {
                                        ui.strong("FFmpeg Engine:");
                                        if self.ffmpeg_found {
                                            ui.colored_label(
                                                egui::Color32::from_rgb(22, 163, 74),
                                                format!("✓ {}", tr(&d_lang, "ffmpeg_ready")),
                                            );
                                        } else {
                                            ui.colored_label(
                                                egui::Color32::from_rgb(217, 119, 6),
                                                format!("⚠ {}", tr(&d_lang, "ffmpeg_missing_title")),
                                            );
                                        }
                                    });
                                    if !self.ffmpeg_version.is_empty() {
                                        ui.weak(&self.ffmpeg_version);
                                    }
                                    ui.add_space(6.0);

                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.draft_cfg.ffmpeg_path)
                                                .desired_width(480.0)
                                                .hint_text(r"C:\ffmpeg\bin\ffmpeg.exe"),
                                        );
                                        if ui
                                            .add(
                                                egui::Button::new(tr(&d_lang, "ffmpeg_browse"))
                                                    .min_size(egui::vec2(140.0, 34.0)),
                                            )
                                            .clicked()
                                        {
                                            self.pick_ffmpeg_exe(true);
                                        }
                                    });
                                    ui.add_space(8.0);
                                    ui.horizontal_wrapped(|ui| {
                                        let install_btn = egui::Button::new(
                                            egui::RichText::new(format!(
                                                "⬇  {}",
                                                tr(&d_lang, "ffmpeg_auto_install")
                                            ))
                                            .strong()
                                            .color(egui::Color32::WHITE),
                                        )
                                        .fill(egui::Color32::from_rgb(22, 163, 74))
                                        .min_size(egui::vec2(215.0, 36.0));
                                        if ui
                                            .add_enabled(!self.installing_ffmpeg, install_btn)
                                            .clicked()
                                        {
                                            self.trigger_auto_install_ffmpeg();
                                        }

                                        if ui
                                            .add_enabled(
                                                !self.scanning_ffmpeg,
                                                egui::Button::new(format!(
                                                    "🔍  {}",
                                                    tr(&d_lang, "ffmpeg_rescan")
                                                ))
                                                .min_size(egui::vec2(120.0, 36.0)),
                                            )
                                            .clicked()
                                        {
                                            self.trigger_rescan_ffmpeg(Some(String::new()));
                                        }

                                        if ui
                                            .add(
                                                egui::Button::new(format!(
                                                    "🌐  {}",
                                                    tr(&d_lang, "ffmpeg_manual_dl")
                                                ))
                                                .min_size(egui::vec2(130.0, 36.0)),
                                            )
                                            .clicked()
                                        {
                                            let _ = open::that(FFMPEG_MANUAL_URL);
                                        }
                                        ui.hyperlink_to("ffmpeg.org", FFMPEG_OFFICIAL_URL);
                                    });

                                    if self.installing_ffmpeg || !self.install_status.is_empty() {
                                        ui.add_space(6.0);
                                        if self.installing_ffmpeg {
                                            ui.add(
                                                egui::ProgressBar::new(self.install_progress)
                                                    .animate(true)
                                                    .desired_height(18.0),
                                            );
                                        }
                                        ui.weak(&self.install_status);
                                    }

                                    ui.add_space(12.0);
                                    ui.separator();
                                    ui.add_space(8.0);

                                    // Output Folder & Suffix
                                    ui.strong(tr(&d_lang, "out_dir_label"));
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.draft_cfg.default_out_dir)
                                                .desired_width(440.0)
                                                .hint_text("(Same folder as input)"),
                                        );
                                        if ui
                                            .add(
                                                egui::Button::new(tr(&d_lang, "browse_folder"))
                                                    .min_size(egui::vec2(125.0, 34.0)),
                                            )
                                            .clicked()
                                        {
                                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                                self.draft_cfg.default_out_dir =
                                                    dir.to_string_lossy().into_owned();
                                            }
                                        }
                                        if !self.draft_cfg.default_out_dir.is_empty()
                                            && ui.button("✕").clicked()
                                        {
                                            self.draft_cfg.default_out_dir.clear();
                                        }
                                    });

                                    ui.add_space(8.0);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.strong("Suffix:");
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.draft_cfg.suffix)
                                                .desired_width(140.0),
                                        );
                                        ui.strong("GPU:");
                                        let gpus = ["Auto", "CPU", "NVIDIA NVENC", "Intel QSV", "AMD AMF"];
                                        egui::ComboBox::from_id_salt("st_gpu")
                                            .selected_text(gpus[self.draft_cfg.default_gpu_accel.min(4)])
                                            .show_ui(ui, |ui| {
                                                for (i, g) in gpus.iter().enumerate() {
                                                    ui.selectable_value(&mut self.draft_cfg.default_gpu_accel, i, *g);
                                                }
                                            });
                                    });

                                    ui.add_space(8.0);
                                    ui.checkbox(&mut self.draft_cfg.overwrite, tr(&d_lang, "opt_overwrite"));
                                    ui.checkbox(&mut self.draft_cfg.open_folder_done, tr(&d_lang, "opt_open_folder"));
                                    ui.checkbox(&mut self.draft_cfg.play_sound, tr(&d_lang, "opt_sound"));
                                    ui.checkbox(&mut self.draft_cfg.shutdown_done, tr(&d_lang, "opt_shutdown"));
                                    ui.add_space(8.0);
                                    ui.weak(format!(
                                        "Hardware: {} ({} threads) · Auto GPU: {}",
                                        self.hw.cpu_brand,
                                        self.hw.logical_cores,
                                        self.hw.auto_gpu.label()
                                    ));
                                }
                                SettingsTab::About => {
                                    ui.horizontal(|ui| {
                                        if let Some(ref icon_tex) = self.app_icon_tex {
                                            ui.add(
                                                egui::Image::new(icon_tex)
                                                    .fit_to_exact_size(egui::vec2(52.0, 52.0))
                                                    .rounding(egui::Rounding::same(10.0)),
                                            );
                                        }
                                        ui.vertical(|ui| {
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "FFmpeg Studio v{APP_VERSION} — {AUTHOR_NAME}"
                                                ))
                                                .strong()
                                                .size(17.0),
                                            );
                                            ui.label(
                                                egui::RichText::new(AUTHOR_AFFILIATION)
                                                    .strong()
                                                    .color(accent),
                                            );
                                            ui.label(LICENSE_LINE);
                                            ui.weak(COPYRIGHT_LINE);
                                        });
                                    });
                                    ui.add_space(12.0);
                                    ui.hyperlink_to(
                                        format!(
                                            "{}: https://{AUTHOR_SCHOOL_DOMAIN}",
                                            tr(&d_lang, "school_website")
                                        ),
                                        AUTHOR_SCHOOL_URL,
                                    );
                                    ui.hyperlink_to(
                                        format!("Open Source GitHub: https://{AUTHOR_GITHUB}"),
                                        AUTHOR_GITHUB_URL,
                                    );
                                    ui.hyperlink_to(
                                        format!("Gmail: {AUTHOR_EMAIL}"),
                                        format!("mailto:{AUTHOR_EMAIL}"),
                                    );
                                    ui.hyperlink_to(
                                        format!("Telegram: {AUTHOR_TELEGRAM}"),
                                        AUTHOR_TELEGRAM_URL,
                                    );
                                    ui.hyperlink_to(
                                        format!("{}: {AUTHOR_PAYPAL}", tr(&d_lang, "donate_paypal")),
                                        AUTHOR_PAYPAL_URL,
                                    );
                                }
                            }
                        });

                    ui.separator();
                    ui.add_space(6.0);

                    // Sticky, Unmissable Emerald SAVE Button
                    ui.horizontal(|ui| {
                        let cancel_btn = egui::Button::new(
                            egui::RichText::new(tr(&d_lang, "cancel_btn")).size(14.0),
                        )
                        .min_size(egui::vec2(115.0, 44.0));
                        if ui.add(cancel_btn).clicked() {
                            self.draft_cfg = self.cfg.clone();
                            self.show_settings = false;
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let save_btn = egui::Button::new(
                                egui::RichText::new(format!("✓  {}", tr(&d_lang, "save_settings")))
                                    .strong()
                                    .size(15.0)
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(egui::Color32::from_rgb(22, 163, 74))
                            .min_size(egui::vec2(215.0, 44.0));

                            if ui.add(save_btn).clicked() {
                                let ffmpeg_changed =
                                    self.cfg.ffmpeg_path != self.draft_cfg.ffmpeg_path;
                                self.cfg = self.draft_cfg.clone();
                                self.video_opt.gpu_mode = self.cfg.default_gpu_accel;
                                config::save_config(self.mode, &self.cfg);
                                if ffmpeg_changed {
                                    self.trigger_rescan_ffmpeg(Some(self.cfg.ffmpeg_path.clone()));
                                }
                                self.show_settings = false;
                                self.saved_banner_ticks = 140;
                            }
                        });
                    });
                });
        }
    }
}
