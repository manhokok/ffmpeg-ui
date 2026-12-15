use crate::config::{
    self, AppConfig, AppTheme, ResumePolicy, RuntimeMode, SavedPreset, APP_VERSION,
    AUTHOR_AFFILIATION, AUTHOR_EMAIL, AUTHOR_GITHUB, AUTHOR_GITHUB_REPO_URL, AUTHOR_GITHUB_URL,
    AUTHOR_NAME, AUTHOR_PAYPAL, AUTHOR_PAYPAL_URL, AUTHOR_SCHOOL_DOMAIN, AUTHOR_SCHOOL_URL,
    AUTHOR_TELEGRAM, AUTHOR_TELEGRAM_URL, COPYRIGHT_LINE, FFMPEG_MANUAL_URL, FFMPEG_OFFICIAL_URL,
    LICENSE_LINE,
};
use crate::ffmpeg_engine::{
    self, AudioProOptions, ConversionJob, GifProOptions, MediaKind, MergeProOptions, RunnerEvent,
    SimpleExtraOptions, SimpleQuality, SimpleTask, SubWmOptions, ValidationFix, ValidationIssue,
    ValidationSeverity, VideoProOptions,
};
use crate::hardware::{
    self, GpuAccel, HardwareInfo, InstallEvent, MediaInfo, ProbeResult, UpdateCheckResult,
};
use crate::i18n::{tr, LANGUAGES};
use crate::preview::{
    self, CropAspect, CropRectNorm, PreviewFrameResult,
};
use crate::theme::{self, StudioPalette};
use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};
use std::time::Instant;

const EMBEDDED_APP_ICON_PNG: &[u8] = include_bytes!("../assets/app_icon.png");

const MEDIA_EXTENSIONS: &[&str] = &[
    "mp4", "mkv", "mov", "avi", "webm", "flv", "wmv", "m4v", "ts", "mts", "m2ts", "3gp", "mpg",
    "mpeg", "mp3", "wav", "flac", "aac", "m4a", "ogg", "opus", "wma", "aiff", "gif", "png", "jpg",
    "jpeg", "webp",
];

#[derive(Debug, Clone)]
struct QueueItem {
    path: PathBuf,
    size_bytes: u64,
    media_info: Option<MediaInfo>,
    custom_output: Option<PathBuf>,
    last_output: Option<PathBuf>,
    output_bytes: Option<u64>,
    status: String,
    checked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LeftTab {
    Media,
    Presets,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SimpleInspectorTab {
    Format,
    Enhance,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CropDragMode {
    Move,
    Nw,
    Ne,
    Sw,
    Se,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TimelineDragMode {
    Playhead,
    InHandle,
    OutHandle,
}

#[derive(Debug, Clone)]
struct EditorSnapshot {
    simple_task: SimpleTask,
    simple_quality: SimpleQuality,
    simple_extra: SimpleExtraOptions,
    video_opt: VideoProOptions,
    audio_opt: AudioProOptions,
    crop_mode: bool,
    crop_rect: CropRectNorm,
    crop_aspect: CropAspect,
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
    install_cancel_flag: Arc<AtomicBool>,

    media_probe_rx: Option<mpsc::Receiver<(PathBuf, MediaInfo)>>,
    waveform_cache: HashMap<PathBuf, Vec<f32>>,
    waveform_rx: Option<mpsc::Receiver<(PathBuf, Vec<f32>)>>,
    cropdetect_rx: Option<mpsc::Receiver<Option<(u32, u32, u32, u32)>>>,
    cropdetect_running: bool,

    items: Vec<QueueItem>,
    selected_idx: Option<usize>,
    left_tab: LeftTab,
    simple_inspector_tab: SimpleInspectorTab,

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

    // Live Cinema Preview & Visual NLE State
    preview_raw_rgba: Vec<u8>,
    preview_raw_w: usize,
    preview_raw_h: usize,
    preview_nat_w: u32,
    preview_nat_h: u32,
    preview_orig_tex: Option<egui::TextureHandle>,
    preview_edit_tex: Option<egui::TextureHandle>,
    preview_tex_rotate: usize,
    preview_rx: Option<mpsc::Receiver<PreviewFrameResult>>,
    preview_req_id: u64,
    preview_loaded_path: Option<PathBuf>,
    preview_loaded_ts: f64,
    preview_error: String,
    playhead_sec: f64,
    is_playing: bool,
    preview_muted: bool,
    playback: Option<preview::PlaybackSession>,
    last_play_tick: Instant,
    last_scrub_fetch: Instant,
    pending_scrub_fetch: bool,

    // Visual Crop, Before/After Compare & Timeline Drag State
    crop_mode: bool,
    crop_aspect: CropAspect,
    crop_rect: CropRectNorm,
    crop_drag: Option<CropDragMode>,
    crop_drag_start_rect: CropRectNorm,
    crop_drag_start_pos: egui::Pos2,
    compare_split: bool,
    compare_pct: f32,
    timeline_drag: Option<TimelineDragMode>,

    // Undo / Redo History
    undo_stack: Vec<EditorSnapshot>,
    redo_stack: Vec<EditorSnapshot>,

    // Modals & Popups
    show_settings: bool,
    settings_tab: SettingsTab,
    settings_demo_split: f32,
    show_logs_panel: bool,
    show_watermark_bar: bool,
    show_cmd_palette: bool,
    cmd_palette_query: String,
    show_shortcuts_modal: bool,
    last_applied_theme: Option<AppTheme>,
    toast_msg: String,
    toast_until: Option<Instant>,
    pending_resume_files: Vec<PathBuf>,

    app_icon_tex: Option<egui::TextureHandle>,
    bg_tex: Option<egui::TextureHandle>,
    bg_loaded_path: String,
    bg_loaded_blur: f32,
    bg_error: String,

    running: bool,
    is_merge_batch: bool,
    job_item_indices: Vec<usize>,
    run_started_at: Option<Instant>,
    progress_pct: f32,
    speed_label: String,
    status_line: String,
    logs: Vec<String>,
    last_output_dir: Option<PathBuf>,

    cancel_flag: Arc<AtomicBool>,
    active_child: Arc<Mutex<Option<Child>>>,
    rx: Option<mpsc::Receiver<RunnerEvent>>,

    inspected_item_idx: Option<usize>,
    saved_presets: Vec<SavedPreset>,
    new_preset_name: String,
    preset_status: String,
    update_rx: Option<mpsc::Receiver<UpdateCheckResult>>,
    update_info: Option<UpdateCheckResult>,
    checking_update: bool,
    last_title_pct: i32,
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
        let saved_presets = config::load_presets(mode);
        let auto_upd = cfg.auto_check_updates;
        let update_rx = if auto_upd {
            Some(hardware::spawn_update_checker())
        } else {
            None
        };

        let mut video_opt = VideoProOptions::default();
        video_opt.gpu_mode = cfg.default_gpu_accel;
        video_opt.watermark_pos = cfg.watermark_pos;
        video_opt.watermark_size = cfg.watermark_size;
        video_opt.watermark_color = cfg.watermark_color.clone();
        video_opt.watermark_opacity = cfg.watermark_opacity;

        let mut simple_extra = SimpleExtraOptions::default();
        simple_extra.watermark_pos = cfg.watermark_pos;
        simple_extra.watermark_size = cfg.watermark_size;
        simple_extra.watermark_color = cfg.watermark_color.clone();
        simple_extra.watermark_opacity = cfg.watermark_opacity;

        let mut sub_opt = SubWmOptions::default();
        sub_opt.txt_content = cfg.last_watermark_text.clone();
        sub_opt.txt_pos = cfg.watermark_pos;
        sub_opt.txt_size = cfg.watermark_size;
        sub_opt.txt_color = cfg.watermark_color.clone();

        let now = Instant::now();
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
            install_cancel_flag: Arc::new(AtomicBool::new(false)),
            media_probe_rx: None,
            waveform_cache: HashMap::new(),
            waveform_rx: None,
            cropdetect_rx: None,
            cropdetect_running: false,
            items: Vec::new(),
            selected_idx: None,
            left_tab: LeftTab::Media,
            simple_inspector_tab: SimpleInspectorTab::Format,
            simple_task: SimpleTask::VideoMp4,
            simple_quality: SimpleQuality::Balanced,
            simple_extra,
            dev_tab: DevTab::Video,
            video_opt,
            audio_opt: AudioProOptions::default(),
            gif_opt: GifProOptions::default(),
            merge_opt: MergeProOptions::default(),
            sub_opt,
            custom_args: "-i {in} -c:v libx264 -crf 23 -c:a aac {out}".to_string(),
            custom_ext: "mp4".to_string(),
            preview_raw_rgba: Vec::new(),
            preview_raw_w: 0,
            preview_raw_h: 0,
            preview_nat_w: 1280,
            preview_nat_h: 720,
            preview_orig_tex: None,
            preview_edit_tex: None,
            preview_tex_rotate: 0,
            preview_rx: None,
            preview_req_id: 0,
            preview_loaded_path: None,
            preview_loaded_ts: -1.0,
            preview_error: String::new(),
            playhead_sec: 0.0,
            is_playing: false,
            preview_muted: false,
            playback: None,
            last_play_tick: now,
            last_scrub_fetch: now,
            pending_scrub_fetch: false,
            crop_mode: false,
            crop_aspect: CropAspect::Free,
            crop_rect: CropRectNorm::default(),
            crop_drag: None,
            crop_drag_start_rect: CropRectNorm::default(),
            crop_drag_start_pos: egui::Pos2::ZERO,
            compare_split: false,
            compare_pct: 0.5,
            timeline_drag: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            show_settings: false,
            settings_tab: SettingsTab::General,
            settings_demo_split: 0.5,
            show_logs_panel: false,
            show_watermark_bar: false,
            show_cmd_palette: false,
            cmd_palette_query: String::new(),
            show_shortcuts_modal: false,
            last_applied_theme: None,
            toast_msg: String::new(),
            toast_until: None,
            pending_resume_files: Vec::new(),
            app_icon_tex: None,
            bg_tex: None,
            bg_loaded_path: String::new(),
            bg_loaded_blur: -1.0,
            bg_error: String::new(),
            running: false,
            is_merge_batch: false,
            job_item_indices: Vec::new(),
            run_started_at: None,
            progress_pct: 0.0,
            speed_label: String::new(),
            status_line: String::new(),
            logs: Vec::new(),
            last_output_dir: None,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            active_child: Arc::new(Mutex::new(None)),
            rx: None,
            inspected_item_idx: None,
            saved_presets,
            new_preset_name: String::new(),
            preset_status: String::new(),
            update_rx,
            update_info: None,
            checking_update: auto_upd,
            last_title_pct: -1,
        };

        if initial_files.is_empty() {
            match app.cfg.resume_policy {
                ResumePolicy::Auto => {
                    for recovered in config::load_queue_state(mode) {
                        app.add_file(recovered);
                    }
                }
                ResumePolicy::Ask => {
                    app.pending_resume_files = config::load_queue_state(mode);
                }
                ResumePolicy::Off => {}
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

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast_msg = msg.into();
        self.toast_until = Some(Instant::now() + std::time::Duration::from_secs(3));
    }

    fn effective_gpu(&self) -> GpuAccel {
        match self.cfg.default_gpu_accel {
            1 => GpuAccel::Cpu,
            2 => GpuAccel::Nvenc,
            3 => GpuAccel::Qsv,
            4 => GpuAccel::Amf,
            _ => self.hw.auto_gpu,
        }
    }

    fn sync_natural_dims_from_selected(&mut self) {
        if let Some(item) = self.selected_item() {
            if let Some(ref mi) = item.media_info {
                if let (Some(w), Some(h)) = (mi.width, mi.height) {
                    if w > 0 && h > 0 {
                        self.preview_nat_w = w;
                        self.preview_nat_h = h;
                    }
                }
            }
        } else {
            self.preview_nat_w = 1280;
            self.preview_nat_h = 720;
            self.preview_error.clear();
        }
    }

    fn push_undo(&mut self) {
        let snap = EditorSnapshot {
            simple_task: self.simple_task,
            simple_quality: self.simple_quality,
            simple_extra: self.simple_extra.clone(),
            video_opt: self.video_opt.clone(),
            audio_opt: self.audio_opt.clone(),
            crop_mode: self.crop_mode,
            crop_rect: self.crop_rect,
            crop_aspect: self.crop_aspect,
        };
        if self.undo_stack.len() >= 40 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(snap);
        self.redo_stack.clear();
    }

    fn undo(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            let cur = EditorSnapshot {
                simple_task: self.simple_task,
                simple_quality: self.simple_quality,
                simple_extra: self.simple_extra.clone(),
                video_opt: self.video_opt.clone(),
                audio_opt: self.audio_opt.clone(),
                crop_mode: self.crop_mode,
                crop_rect: self.crop_rect,
                crop_aspect: self.crop_aspect,
            };
            self.redo_stack.push(cur);
            self.restore_snapshot(prev);
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            let cur = EditorSnapshot {
                simple_task: self.simple_task,
                simple_quality: self.simple_quality,
                simple_extra: self.simple_extra.clone(),
                video_opt: self.video_opt.clone(),
                audio_opt: self.audio_opt.clone(),
                crop_mode: self.crop_mode,
                crop_rect: self.crop_rect,
                crop_aspect: self.crop_aspect,
            };
            self.undo_stack.push(cur);
            self.restore_snapshot(next);
        }
    }

    fn restore_snapshot(&mut self, snap: EditorSnapshot) {
        self.simple_task = snap.simple_task;
        self.simple_quality = snap.simple_quality;
        self.simple_extra = snap.simple_extra;
        self.video_opt = snap.video_opt;
        self.audio_opt = snap.audio_opt;
        self.crop_mode = snap.crop_mode;
        self.crop_rect = snap.crop_rect;
        self.crop_aspect = snap.crop_aspect;
        self.preview_tex_rotate = usize::MAX;
    }

    fn selected_item(&self) -> Option<&QueueItem> {
        let idx = self.selected_idx.unwrap_or(0);
        self.items.get(idx).or_else(|| self.items.first())
    }

    fn active_duration_sec(&self) -> f64 {
        self.selected_item()
            .and_then(|i| i.media_info.as_ref())
            .and_then(|m| m.duration_sec)
            .filter(|d| *d > 0.2)
            .unwrap_or(10.0)
    }

    fn active_trim_bounds(&self) -> (f64, f64) {
        let dur = self.active_duration_sec();
        let start_s = if self.cfg.developer_mode && self.dev_tab == DevTab::Audio {
            &self.audio_opt.trim_start
        } else if self.cfg.developer_mode {
            &self.video_opt.trim_start
        } else {
            &self.simple_extra.trim_start
        };
        let end_s = if self.cfg.developer_mode && self.dev_tab == DevTab::Audio {
            &self.audio_opt.trim_end
        } else if self.cfg.developer_mode {
            &self.video_opt.trim_end
        } else {
            &self.simple_extra.trim_end
        };
        let in_sec = preview::parse_timecode(start_s).unwrap_or(0.0).clamp(0.0, dur);
        let raw_out = preview::parse_timecode(end_s).unwrap_or(dur);
        let out_sec = if raw_out > in_sec + 0.05 && raw_out <= dur + 0.5 {
            raw_out.min(dur)
        } else {
            dur
        };
        (in_sec, out_sec)
    }

    fn set_trim_strings(&mut self, start: String, end: String) {
        self.simple_extra.trim_start = start.clone();
        self.simple_extra.trim_end = end.clone();
        self.video_opt.trim_start = start.clone();
        self.video_opt.trim_end = end.clone();
        self.audio_opt.trim_start = start;
        self.audio_opt.trim_end = end;
    }

    fn sync_preview_crop_string(&mut self) {
        let s = if self.crop_mode {
            preview::crop_rect_to_ffmpeg(self.crop_rect, self.preview_nat_w, self.preview_nat_h)
        } else {
            String::new()
        };
        self.video_opt.crop = s.clone();
        self.simple_extra.crop = s.clone();
        if !s.is_empty() {
            self.simple_extra.lossless_trim = false;
            self.video_opt.lossless_trim = false;
        }
    }

    fn set_rotate_all(&mut self, rot: usize) {
        self.push_undo();
        self.video_opt.rotate = rot;
        self.simple_extra.rotate = rot;
        if rot != 0 {
            self.simple_extra.lossless_trim = false;
            self.video_opt.lossless_trim = false;
        }
        self.preview_tex_rotate = usize::MAX;
    }

    fn set_speed_all(&mut self, spd: f64) {
        self.push_undo();
        self.video_opt.speed = spd;
        self.simple_extra.speed = spd;
        if (spd - 1.0).abs() > 0.01 {
            self.simple_extra.lossless_trim = false;
            self.video_opt.lossless_trim = false;
        }
        if self.is_playing {
            self.stop_playback();
            self.start_playback();
        }
    }

    fn stop_playback(&mut self) {
        if let Some(mut pb) = self.playback.take() {
            pb.stop();
        }
        self.is_playing = false;
    }

    fn start_playback(&mut self) {
        self.stop_playback();
        let Some(item) = self.selected_item().cloned() else {
            return;
        };
        let kind = ffmpeg_engine::detect_media_kind(&item.path);
        if kind == MediaKind::Image {
            return;
        }
        if !self.ffmpeg_found || self.cfg.ffmpeg_path.trim().is_empty() {
            self.preview_error = tr(&self.cfg.lang, "ffmpeg_missing_title").to_string();
            return;
        }
        let (in_s, out_s) = self.active_trim_bounds();
        if self.playhead_sec < in_s || self.playhead_sec >= out_s - 0.05 {
            self.playhead_sec = in_s;
        }
        let spd = self.video_opt.speed.clamp(0.25, 4.0);
        let session = preview::PlaybackSession::start(
            PathBuf::from(self.cfg.ffmpeg_path.trim()),
            item.path,
            kind == MediaKind::Audio,
            self.playhead_sec,
            out_s,
            spd,
            self.preview_nat_w,
            self.preview_nat_h,
            self.preview_muted,
        );
        self.playback = Some(session);
        self.is_playing = true;
        self.last_play_tick = Instant::now();
        self.preview_error.clear();
    }

    fn toggle_playback(&mut self) {
        if self.is_playing {
            self.stop_playback();
        } else {
            self.start_playback();
        }
    }

    fn toggle_mute(&mut self) {
        self.preview_muted = !self.preview_muted;
        if let Some(ref pb) = self.playback {
            pb.set_muted(self.preview_muted);
        }
    }

    fn toggle_reverse_all(&mut self) {
        self.push_undo();
        let next = !self.video_opt.reverse;
        self.video_opt.reverse = next;
        self.simple_extra.reverse = next;
        if next {
            self.simple_extra.lossless_trim = false;
            self.video_opt.lossless_trim = false;
        }
    }

    fn toggle_lossless_trim_all(&mut self) {
        self.push_undo();
        let next = !(self.simple_extra.lossless_trim || self.video_opt.lossless_trim);
        self.simple_extra.lossless_trim = next;
        self.video_opt.lossless_trim = next;
        if next {
            self.simple_extra.loudnorm = false;
            self.simple_extra.denoise = false;
            self.video_opt.loudnorm = false;
            self.video_opt.denoise = false;
        }
    }

    fn request_preview_frame(&mut self, force: bool) {
        let Some(item) = self.selected_item().cloned() else {
            self.preview_orig_tex = None;
            self.preview_edit_tex = None;
            self.preview_raw_rgba.clear();
            self.preview_loaded_path = None;
            return;
        };

        let kind = ffmpeg_engine::detect_media_kind(&item.path);
        if kind == MediaKind::Audio {
            self.preview_loaded_path = Some(item.path.clone());
            self.preview_orig_tex = None;
            self.preview_edit_tex = None;
            self.preview_error.clear();
            return;
        }

        let same_file = self.preview_loaded_path.as_ref() == Some(&item.path);
        let ts_diff = (self.playhead_sec - self.preview_loaded_ts).abs();
        if !force && same_file && ts_diff < 0.12 {
            return;
        }

        self.preview_loaded_path = Some(item.path.clone());
        self.preview_loaded_ts = self.playhead_sec;
        self.preview_req_id = self.preview_req_id.wrapping_add(1);
        let ff_opt = if self.ffmpeg_found && !self.cfg.ffmpeg_path.is_empty() {
            Some(PathBuf::from(&self.cfg.ffmpeg_path))
        } else {
            None
        };
        if let Some(ref mi) = item.media_info {
            if let (Some(w), Some(h)) = (mi.width, mi.height) {
                if w > 0 && h > 0 {
                    self.preview_nat_w = w;
                    self.preview_nat_h = h;
                }
            }
        }
        self.preview_rx = Some(preview::spawn_preview_frame(
            ff_opt,
            item.path,
            self.playhead_sec,
            self.preview_req_id,
        ));
    }

    fn rebuild_edited_preview_texture(&mut self, ctx: &egui::Context) {
        if self.preview_raw_rgba.is_empty() || self.preview_raw_w == 0 || self.preview_raw_h == 0 {
            return;
        }
        let rot = self.video_opt.rotate;
        if self.preview_tex_rotate == rot && self.preview_edit_tex.is_some() {
            return;
        }
        self.preview_tex_rotate = rot;
        let (rgba, nw, nh) = preview::transform_rgba(
            &self.preview_raw_rgba,
            self.preview_raw_w,
            self.preview_raw_h,
            rot,
        );
        let cimg = egui::ColorImage::from_rgba_unmultiplied([nw, nh], &rgba);
        self.preview_edit_tex =
            Some(ctx.load_texture("nle_preview_edited", cimg, egui::TextureOptions::LINEAR));
    }

    fn apply_saved_preset(&mut self, p: &SavedPreset) {
        self.push_undo();
        self.simple_task = match p.simple_task_idx {
            1 => SimpleTask::ExtractAudio,
            2 => SimpleTask::MakeGif,
            3 => SimpleTask::CompressChat,
            4 => SimpleTask::TargetSize,
            5 => SimpleTask::MuteVideo,
            6 => SimpleTask::CaptureThumb,
            7 => SimpleTask::MergeVideos,
            8 => SimpleTask::CompressImage,
            9 => SimpleTask::ReplaceBgm,
            10 => SimpleTask::SplitVideo,
            _ => SimpleTask::VideoMp4,
        };
        self.simple_quality = match p.simple_quality_idx {
            0 => SimpleQuality::Light,
            2 => SimpleQuality::High,
            3 => SimpleQuality::LosslessCopy,
            _ => SimpleQuality::Balanced,
        };
        self.simple_extra.target_mb = p.target_mb;
        self.simple_extra.lossless_trim = p.lossless_trim;
        self.simple_extra.strip_meta = p.strip_meta;
        self.simple_extra.loudnorm = p.loudnorm;
        self.simple_extra.denoise = p.denoise;
        self.simple_extra.crop = p.video_crop.clone();
        self.simple_extra.rotate = p.video_rotate;
        self.simple_extra.speed = p.video_speed;
        self.simple_extra.reverse = p.video_reverse;
        self.video_opt.format = p.video_format.clone();
        self.video_opt.vcodec = p.video_codec.clone();
        self.video_opt.crf = p.video_crf;
        self.video_opt.resolution = p.video_resolution;
        self.video_opt.custom_res = p.video_custom_res.clone();
        self.video_opt.fps = p.video_fps.clone();
        self.video_opt.crop = p.video_crop.clone();
        self.video_opt.rotate = p.video_rotate;
        self.video_opt.speed = p.video_speed;
        self.video_opt.reverse = p.video_reverse;
        self.video_opt.lossless_trim = p.lossless_trim;
        self.video_opt.strip_meta = p.strip_meta;
        self.video_opt.loudnorm = p.loudnorm;
        self.video_opt.denoise = p.denoise;
        self.crop_mode = !p.video_crop.trim().is_empty();
        self.preview_tex_rotate = usize::MAX;
        self.preset_status = format!("✓ {}", p.name);
        self.show_toast(format!("✓ Loaded preset: {}", p.name));
    }

    fn capture_current_preset(&self, name: String) -> SavedPreset {
        let simple_task_idx = match self.simple_task {
            SimpleTask::VideoMp4 => 0,
            SimpleTask::ExtractAudio => 1,
            SimpleTask::MakeGif => 2,
            SimpleTask::CompressChat => 3,
            SimpleTask::TargetSize => 4,
            SimpleTask::MuteVideo => 5,
            SimpleTask::CaptureThumb => 6,
            SimpleTask::MergeVideos => 7,
            SimpleTask::CompressImage => 8,
            SimpleTask::ReplaceBgm => 9,
            SimpleTask::SplitVideo => 10,
        };
        let simple_quality_idx = match self.simple_quality {
            SimpleQuality::Light => 0,
            SimpleQuality::Balanced => 1,
            SimpleQuality::High => 2,
            SimpleQuality::LosslessCopy => 3,
        };
        SavedPreset {
            name,
            developer_mode: self.cfg.developer_mode,
            simple_task_idx,
            simple_quality_idx,
            target_mb: self.simple_extra.target_mb,
            lossless_trim: self.simple_extra.lossless_trim || self.video_opt.lossless_trim,
            strip_meta: self.simple_extra.strip_meta || self.video_opt.strip_meta,
            loudnorm: self.simple_extra.loudnorm || self.video_opt.loudnorm,
            denoise: self.simple_extra.denoise || self.video_opt.denoise,
            video_format: self.video_opt.format.clone(),
            video_codec: self.video_opt.vcodec.clone(),
            video_crf: self.video_opt.crf,
            video_resolution: self.video_opt.resolution,
            video_custom_res: self.video_opt.custom_res.clone(),
            video_fps: self.video_opt.fps.clone(),
            video_crop: self.video_opt.crop.clone(),
            video_rotate: self.video_opt.rotate,
            video_speed: self.video_opt.speed,
            video_reverse: self.video_opt.reverse,
        }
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
        self.install_cancel_flag.store(false, Ordering::Relaxed);
        self.installing_ffmpeg = true;
        self.install_progress = 0.05;
        self.install_status = tr(&self.cfg.lang, "ffmpeg_installing").to_string();
        self.install_rx = Some(hardware::spawn_ffmpeg_installer(
            self.mode,
            Arc::clone(&self.install_cancel_flag),
        ));
    }

    fn cancel_auto_install_ffmpeg(&mut self) {
        self.install_cancel_flag.store(true, Ordering::Relaxed);
    }

    fn sync_watermark_all(&mut self) {
        let txt = self.simple_extra.watermark_text.clone();
        let pos = self.simple_extra.watermark_pos;
        let size = self.simple_extra.watermark_size;
        let col = self.simple_extra.watermark_color.clone();
        let op = self.simple_extra.watermark_opacity;

        self.video_opt.watermark_text = txt.clone();
        self.video_opt.watermark_pos = pos;
        self.video_opt.watermark_size = size;
        self.video_opt.watermark_color = col.clone();
        self.video_opt.watermark_opacity = op;

        self.sub_opt.txt_enabled = !txt.trim().is_empty();
        self.sub_opt.txt_content = txt.clone();
        self.sub_opt.txt_pos = pos;
        self.sub_opt.txt_size = size;
        self.sub_opt.txt_color = col.clone();

        if !txt.trim().is_empty() {
            self.cfg.last_watermark_text = txt;
            self.draft_cfg.last_watermark_text = self.cfg.last_watermark_text.clone();
            self.simple_extra.lossless_trim = false;
            self.video_opt.lossless_trim = false;
        }
        self.cfg.watermark_pos = pos;
        self.cfg.watermark_size = size;
        self.cfg.watermark_color = col;
        self.cfg.watermark_opacity = op;
    }

    fn request_waveform_for_selected(&mut self) {
        if !self.ffmpeg_found || self.cfg.ffmpeg_path.trim().is_empty() {
            return;
        }
        let Some(item) = self.selected_item() else {
            return;
        };
        if ffmpeg_engine::detect_media_kind(&item.path) != MediaKind::Audio {
            return;
        }
        if self.waveform_cache.contains_key(&item.path) {
            return;
        }
        self.waveform_rx = Some(hardware::spawn_waveform_extractor(
            PathBuf::from(self.cfg.ffmpeg_path.trim()),
            item.path.clone(),
            72,
        ));
    }

    fn trigger_auto_crop(&mut self) {
        if self.cropdetect_running || !self.ffmpeg_found || self.cfg.ffmpeg_path.trim().is_empty() {
            return;
        }
        let Some(path) = self.selected_item().map(|i| i.path.clone()) else {
            return;
        };
        if ffmpeg_engine::detect_media_kind(&path) != MediaKind::Video {
            return;
        }
        self.cropdetect_running = true;
        self.cropdetect_rx = Some(hardware::spawn_cropdetect(
            PathBuf::from(self.cfg.ffmpeg_path.trim()),
            path,
            self.playhead_sec,
        ));
    }

    fn checked_count(&self) -> usize {
        self.items.iter().filter(|i| i.checked).count()
    }

    fn pick_ffmpeg_exe(&mut self, update_draft: bool) {
        #[allow(unused_mut)]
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
        StudioPalette::for_theme(theme, false).accent
    }

    fn card_fill(theme: AppTheme, has_bg: bool) -> egui::Color32 {
        StudioPalette::for_theme(theme, has_bg).card_bg
    }

    fn subtle_fill(theme: AppTheme) -> egui::Color32 {
        StudioPalette::for_theme(theme, false).subtle_bg
    }

    fn card_stroke(theme: AppTheme) -> egui::Stroke {
        StudioPalette::for_theme(theme, false).stroke()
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
        let wanted_blur = self.active_cfg().bg_blur_px.clamp(0.0, 24.0);
        if wanted == self.bg_loaded_path && (wanted_blur - self.bg_loaded_blur).abs() < 0.5 {
            return;
        }
        self.bg_loaded_path = wanted.clone();
        self.bg_loaded_blur = wanted_blur;
        self.bg_error.clear();
        if wanted.is_empty() {
            self.bg_tex = None;
            return;
        }
        match image::open(&wanted) {
            Ok(img) => {
                // Downscale further when blurring so live slider dragging stays fast
                let (max_w, max_h) = if wanted_blur >= 1.0 { (960, 540) } else { (1920, 1080) };
                let mut img = if img.width() > max_w || img.height() > max_h {
                    img.thumbnail(max_w, max_h)
                } else {
                    img
                };
                if wanted_blur >= 0.5 {
                    img = img.blur(wanted_blur * 0.45);
                }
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
        self.items.push(QueueItem {
            path,
            size_bytes,
            media_info: None,
            custom_output: None,
            last_output: None,
            output_bytes: None,
            status,
            checked: true,
        });
        if self.selected_idx.is_none() {
            self.selected_idx = Some(0);
            self.playhead_sec = 0.0;
            self.sync_natural_dims_from_selected();
            self.request_preview_frame(true);
            self.request_waveform_for_selected();
        }
        self.probe_missing_items();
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
            let status = tr(&self.cfg.lang, "waiting").to_string();
            let mut added = false;
            for p in found {
                if self.items.iter().any(|x| x.path == p) {
                    continue;
                }
                let size_bytes = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                self.items.push(QueueItem {
                    path: p,
                    size_bytes,
                    media_info: None,
                    custom_output: None,
                    last_output: None,
                    output_bytes: None,
                    status: status.clone(),
                    checked: true,
                });
                added = true;
            }
            if added {
                if self.selected_idx.is_none() && !self.items.is_empty() {
                    self.selected_idx = Some(0);
                    self.playhead_sec = 0.0;
                    self.sync_natural_dims_from_selected();
                    self.request_preview_frame(true);
                    self.request_waveform_for_selected();
                }
                self.probe_missing_items();
            }
        }
    }

    fn probe_missing_items(&mut self) {
        if !self.ffmpeg_found || self.cfg.ffmpeg_path.is_empty() {
            return;
        }
        let missing: Vec<PathBuf> = self
            .items
            .iter()
            .filter(|i| i.media_info.is_none())
            .map(|i| i.path.clone())
            .collect();
        if missing.is_empty() {
            return;
        }
        let ff = PathBuf::from(&self.cfg.ffmpeg_path);
        self.media_probe_rx = Some(hardware::spawn_media_probe_batch(ff, missing));
    }

    fn apply_theme(&mut self, ctx: &egui::Context) {
        let theme = self.active_cfg().theme;
        if self.last_applied_theme == Some(theme) {
            return;
        }
        self.last_applied_theme = Some(theme);
        theme::apply_studio_visuals(ctx, theme);
    }

    fn resolve_output_path(&self, item: &QueueItem, ext: &str, used: &mut HashSet<PathBuf>) -> PathBuf {
        if let Some(ref custom) = item.custom_output {
            used.insert(custom.clone());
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
        let same_as_input = base == item.path;
        if !same_as_input && !used.contains(&base) && (self.cfg.overwrite || !base.exists()) {
            used.insert(base.clone());
            return base;
        }
        for i in 1..999 {
            let cand = dir.join(format!("{stem}{} ({i}).{ext}", self.cfg.suffix));
            if cand != item.path && !used.contains(&cand) && (self.cfg.overwrite || !cand.exists()) {
                used.insert(cand.clone());
                return cand;
            }
        }
        used.insert(base.clone());
        base
    }

    fn build_preview_command(&self) -> String {
        let sample_in = self
            .selected_item()
            .map(|i| i.path.clone())
            .unwrap_or_else(|| PathBuf::from("input.mp4"));
        let sample_dur = self
            .selected_item()
            .and_then(|i| i.media_info.as_ref())
            .and_then(|m| m.duration_sec);
        let eff_gpu = self.effective_gpu();
        let mut extra = self.simple_extra.clone();
        extra.overwrite = self.cfg.overwrite;

        let simple_ext = match self.simple_task {
            SimpleTask::ExtractAudio => match self.simple_quality {
                SimpleQuality::High | SimpleQuality::LosslessCopy => "flac",
                _ => "mp3",
            },
            SimpleTask::MakeGif => "gif",
            SimpleTask::CaptureThumb => "jpg",
            SimpleTask::CompressImage => self.simple_extra.image_format.as_str(),
            _ => "mp4",
        };
        let sample_simple_out = PathBuf::from(format!("output.{simple_ext}"));

        let raw_args = if !self.cfg.developer_mode {
            ffmpeg_engine::build_simple_args(
                &sample_in,
                &sample_simple_out,
                self.simple_task,
                self.simple_quality,
                &extra,
                sample_dur,
                eff_gpu,
            )
        } else {
            match self.dev_tab {
                DevTab::Video => ffmpeg_engine::build_video_pro_args(
                    &sample_in,
                    &PathBuf::from(format!("output.{}", self.video_opt.format)),
                    &self.video_opt,
                    eff_gpu,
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
                    &PathBuf::from(match self.gif_opt.mode {
                        0 => "output.gif".to_string(),
                        1 => format!("frame_%04d.{}", self.gif_opt.image_format),
                        _ => format!("capture.{}", self.gif_opt.image_format),
                    }),
                    &self.gif_opt,
                    self.cfg.overwrite,
                ),
                DevTab::Merge => ffmpeg_engine::build_merge_preview_args(
                    Path::new("concat_list.txt"),
                    &PathBuf::from(format!("merged.{}", self.merge_opt.format)),
                    self.merge_opt.reencode,
                    &self.merge_opt.format,
                    self.cfg.overwrite,
                ),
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
        let args = ffmpeg_engine::apply_cpu_threads_to_args(&raw_args, self.cfg.cpu_threads);
        ffmpeg_engine::format_command_preview(&self.cfg.ffmpeg_path, &args)
    }

    fn compute_validation_issues(&self) -> Vec<ValidationIssue> {
        let paths: Vec<PathBuf> = self
            .items
            .iter()
            .filter(|i| i.checked)
            .map(|i| i.path.clone())
            .collect();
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
                let allows_images = (!self.active_cfg().developer_mode
                    && self.simple_task == SimpleTask::CompressImage)
                    || (self.active_cfg().developer_mode && self.dev_tab == DevTab::Custom);
                self.stop_playback();
                self.items.retain(|item| match ffmpeg_engine::detect_media_kind(&item.path) {
                    MediaKind::Video | MediaKind::Audio => true,
                    MediaKind::Image => allows_images,
                    MediaKind::Unsupported => false,
                });
                if self.items.is_empty() {
                    self.selected_idx = None;
                    self.preview_orig_tex = None;
                    self.preview_edit_tex = None;
                    self.preview_raw_rgba.clear();
                    self.preview_loaded_path = None;
                    self.preview_loaded_ts = -1.0;
                    self.sync_natural_dims_from_selected();
                } else {
                    let cur = self.selected_idx.unwrap_or(0).min(self.items.len() - 1);
                    self.selected_idx = Some(cur);
                    self.playhead_sec = 0.0;
                    self.sync_natural_dims_from_selected();
                    self.request_preview_frame(true);
                }
            }
        }
    }

    fn start_jobs(&mut self) {
        self.stop_playback();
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

        if !self.cfg.default_out_dir.trim().is_empty() {
            let _ = std::fs::create_dir_all(self.cfg.default_out_dir.trim());
        }

        let checked_indices: Vec<usize> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| i.checked)
            .map(|(idx, _)| idx)
            .collect();
        if checked_indices.is_empty() {
            self.status_line = if self.cfg.lang == "vi" {
                "Hãy tích chọn ít nhất 1 tệp để chuyển đổi.".to_string()
            } else {
                "Select at least 1 file to convert.".to_string()
            };
            return;
        }

        let eff_gpu = self.effective_gpu();
        let mut used_outputs: HashSet<PathBuf> = HashSet::new();
        let mut jobs = Vec::new();
        let is_merge_mode = (!self.cfg.developer_mode && self.simple_task == SimpleTask::MergeVideos)
            || (self.cfg.developer_mode && self.dev_tab == DevTab::Merge);
        self.is_merge_batch = is_merge_mode;
        self.job_item_indices = checked_indices.clone();

        if is_merge_mode {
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
            let paths: Vec<PathBuf> = checked_indices
                .iter()
                .map(|&idx| self.items[idx].path.clone())
                .collect();
            let out = self.resolve_output_path(&self.items[checked_indices[0]], ext, &mut used_outputs);
            if let Some(mut job) =
                ffmpeg_engine::build_merge_job(&paths, &out, reencode, ext, self.cfg.overwrite)
            {
                let total_dur: f64 = checked_indices
                    .iter()
                    .filter_map(|&idx| self.items[idx].media_info.as_ref().and_then(|m| m.duration_sec))
                    .sum();
                if total_dur > 0.2 {
                    job.expected_duration_sec = Some(total_dur);
                }
                jobs.push(job);
            } else {
                self.is_merge_batch = false;
                self.status_line = tr(&self.cfg.lang, "need_2_merge").to_string();
                return;
            }
        } else {
            let mut simple_extra = self.simple_extra.clone();
            simple_extra.overwrite = self.cfg.overwrite;

            for &item_idx in &checked_indices {
                let item = &self.items[item_idx];
                let probed_dur = item.media_info.as_ref().and_then(|m| m.duration_sec);
                let (out, args, fallback_args, spd, exp_dur) = if !self.cfg.developer_mode {
                    let ext = match self.simple_task {
                        SimpleTask::VideoMp4
                        | SimpleTask::CompressChat
                        | SimpleTask::TargetSize
                        | SimpleTask::MuteVideo
                        | SimpleTask::MergeVideos
                        | SimpleTask::ReplaceBgm
                        | SimpleTask::SplitVideo => "mp4",
                        SimpleTask::ExtractAudio => match self.simple_quality {
                            SimpleQuality::High | SimpleQuality::LosslessCopy => "flac",
                            _ => "mp3",
                        },
                        SimpleTask::MakeGif => "gif",
                        SimpleTask::CaptureThumb => "jpg",
                        SimpleTask::CompressImage => self.simple_extra.image_format.as_str(),
                    };
                    let out = if self.simple_task == SimpleTask::SplitVideo {
                        let base = self.resolve_output_path(item, ext, &mut used_outputs);
                        let dir = base.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
                        let stem = item.path.file_stem().and_then(|s| s.to_str()).unwrap_or("clip");
                        dir.join(format!("{stem}_part%03d.{ext}"))
                    } else {
                        self.resolve_output_path(item, ext, &mut used_outputs)
                    };
                    let args = ffmpeg_engine::build_simple_args(
                        &item.path,
                        &out,
                        self.simple_task,
                        self.simple_quality,
                        &simple_extra,
                        probed_dur,
                        eff_gpu,
                    );
                    let fb = if self.cfg.auto_gpu_fallback && eff_gpu != GpuAccel::Cpu {
                        Some(ffmpeg_engine::build_simple_args(
                            &item.path,
                            &out,
                            self.simple_task,
                            self.simple_quality,
                            &simple_extra,
                            probed_dur,
                            GpuAccel::Cpu,
                        ))
                    } else {
                        None
                    };
                    let safe_spd = simple_extra.speed.clamp(0.25, 4.0);
                    let exp = ffmpeg_engine::compute_expected_duration(
                        probed_dur,
                        &simple_extra.trim_start,
                        &simple_extra.trim_end,
                        safe_spd,
                    );
                    (out, args, fb, safe_spd, exp)
                } else {
                    match self.dev_tab {
                        DevTab::Video => {
                            let ext = self.video_opt.format.clone();
                            let out = self.resolve_output_path(item, &ext, &mut used_outputs);
                            let args = ffmpeg_engine::build_video_pro_args(
                                &item.path,
                                &out,
                                &self.video_opt,
                                eff_gpu,
                                self.cfg.overwrite,
                            );
                            let fb = if self.cfg.auto_gpu_fallback
                                && (self.video_opt.gpu_mode != 1)
                                && (eff_gpu != GpuAccel::Cpu || self.video_opt.gpu_mode >= 2)
                            {
                                let mut cpu_opt = self.video_opt.clone();
                                cpu_opt.gpu_mode = 1;
                                Some(ffmpeg_engine::build_video_pro_args(
                                    &item.path,
                                    &out,
                                    &cpu_opt,
                                    GpuAccel::Cpu,
                                    self.cfg.overwrite,
                                ))
                            } else {
                                None
                            };
                            let safe_spd = self.video_opt.speed.clamp(0.25, 4.0);
                            let exp = ffmpeg_engine::compute_expected_duration(
                                probed_dur,
                                &self.video_opt.trim_start,
                                &self.video_opt.trim_end,
                                safe_spd,
                            );
                            (out, args, fb, safe_spd, exp)
                        }
                        DevTab::Audio => {
                            let ext = self.audio_opt.format.clone();
                            let out = self.resolve_output_path(item, &ext, &mut used_outputs);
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
                            (out, args, None, 1.0, exp)
                        }
                        DevTab::Gif => {
                            let ext = if self.gif_opt.mode == 0 {
                                "gif".to_string()
                            } else {
                                self.gif_opt.image_format.clone()
                            };
                            let out = if self.gif_opt.mode == 1 {
                                let base_out = self.resolve_output_path(item, &ext, &mut used_outputs);
                                let dir = base_out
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
                                self.resolve_output_path(item, &ext, &mut used_outputs)
                            };
                            let args = ffmpeg_engine::build_gif_pro_args(
                                &item.path,
                                &out,
                                &self.gif_opt,
                                self.cfg.overwrite,
                            );
                            let exp = if self.gif_opt.mode == 2 {
                                Some(0.1)
                            } else if self.gif_opt.duration > 0 {
                                Some(self.gif_opt.duration as f64)
                            } else {
                                probed_dur
                            };
                            (out, args, None, 1.0, exp)
                        }
                        DevTab::SubWm => {
                            let ext = self.sub_opt.format.clone();
                            let out = self.resolve_output_path(item, &ext, &mut used_outputs);
                            let args = ffmpeg_engine::build_subwm_args(
                                &item.path,
                                &out,
                                &self.sub_opt,
                                self.cfg.overwrite,
                            );
                            (out, args, None, 1.0, probed_dur)
                        }
                        DevTab::Custom => {
                            let ext = self.custom_ext.trim().trim_start_matches('.');
                            let ext = if ext.is_empty() { "mp4" } else { ext };
                            let out = self.resolve_output_path(item, ext, &mut used_outputs);
                            let args = ffmpeg_engine::build_custom_cli_args(
                                &item.path,
                                &out,
                                &self.custom_args,
                                self.cfg.overwrite,
                            );
                            (out, args, None, 1.0, probed_dur)
                        }
                        DevTab::Merge => unreachable!(),
                    }
                };

                jobs.push(ConversionJob {
                    input: item.path.clone(),
                    output: out,
                    args,
                    fallback_args,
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
        self.run_started_at = Some(Instant::now());
        self.progress_pct = 0.0;
        self.speed_label.clear();
        self.status_line = tr(&self.cfg.lang, "processing").to_string();
        self.rx = Some(ffmpeg_engine::spawn_batch_runner(
            ff,
            jobs,
            Arc::clone(&self.cancel_flag),
            Arc::clone(&self.active_child),
            self.cfg.cpu_threads,
            self.cfg.process_priority,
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
        // 1. Poll background FFmpeg + GPU probe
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

        // 1b. Poll Async Background Media Prober (zero UI freeze on folder drop)
        let mut probed_updates: Vec<(PathBuf, MediaInfo)> = Vec::new();
        let mut probe_disconnected = false;
        if let Some(ref rx) = self.media_probe_rx {
            loop {
                match rx.try_recv() {
                    Ok(pair) => probed_updates.push(pair),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        probe_disconnected = true;
                        break;
                    }
                }
            }
        }
        if !probed_updates.is_empty() {
            for (path, info) in probed_updates {
                if let Some(item) = self.items.iter_mut().find(|i| i.path == path) {
                    item.media_info = Some(info);
                }
            }
            self.sync_natural_dims_from_selected();
            if !self.items.is_empty() && self.preview_orig_tex.is_none() {
                self.request_preview_frame(true);
            }
            ctx.request_repaint();
        }
        if probe_disconnected {
            self.media_probe_rx = None;
        } else if self.media_probe_rx.is_some() {
            ctx.request_repaint();
        }

        // 1c. Poll Real Audio Waveform Extractor
        let mut got_wf: Option<(PathBuf, Vec<f32>)> = None;
        if let Some(ref rx) = self.waveform_rx {
            if let Ok(pair) = rx.try_recv() {
                got_wf = Some(pair);
            }
        }
        if let Some((path, bars)) = got_wf {
            self.waveform_cache.insert(path, bars);
            self.waveform_rx = None;
            ctx.request_repaint();
        }

        // 1d. Poll 1-Click Auto-Crop Black Bars (cropdetect)
        let mut got_crop: Option<Option<(u32, u32, u32, u32)>> = None;
        if let Some(ref rx) = self.cropdetect_rx {
            if let Ok(res) = rx.try_recv() {
                got_crop = Some(res);
            }
        }
        if let Some(res) = got_crop {
            self.cropdetect_running = false;
            self.cropdetect_rx = None;
            if let Some((cw, ch, cx, cy)) = res {
                let nw = self.preview_nat_w.max(1) as f32;
                let nh = self.preview_nat_h.max(1) as f32;
                self.push_undo();
                self.crop_mode = true;
                self.crop_aspect = CropAspect::Free;
                self.crop_rect = CropRectNorm {
                    x: (cx as f32 / nw).clamp(0.0, 0.9),
                    y: (cy as f32 / nh).clamp(0.0, 0.9),
                    w: (cw as f32 / nw).clamp(0.05, 1.0),
                    h: (ch as f32 / nh).clamp(0.05, 1.0),
                };
                self.sync_preview_crop_string();
                self.show_toast(format!("✨ Auto-Crop: {cw}:{ch}:{cx}:{cy}"));
            } else {
                self.show_toast(if self.cfg.lang == "vi" {
                    "Không phát hiện viền đen để cắt"
                } else {
                    "No black bars detected"
                });
            }
            ctx.request_repaint();
        }
        if self.cropdetect_running {
            ctx.request_repaint();
        }

        // 2. Poll Live Preview Frame Decoder
        let mut got_frame: Option<PreviewFrameResult> = None;
        if let Some(ref rx) = self.preview_rx {
            if let Ok(res) = rx.try_recv() {
                got_frame = Some(res);
            }
        }
        if let Some(res) = got_frame {
            self.preview_rx = None;
            if res.request_id == self.preview_req_id {
                if let Some(err) = res.error {
                    self.preview_error = err;
                } else if res.width > 0 && res.height > 0 {
                    self.preview_error.clear();
                    self.preview_raw_w = res.width;
                    self.preview_raw_h = res.height;
                    if res.natural_w > 0 && res.natural_h > 0 {
                        self.preview_nat_w = res.natural_w;
                        self.preview_nat_h = res.natural_h;
                    } else {
                        self.sync_natural_dims_from_selected();
                    }
                    let cimg = egui::ColorImage::from_rgba_unmultiplied(
                        [res.width, res.height],
                        &res.rgba,
                    );
                    self.preview_orig_tex = Some(ctx.load_texture(
                        "nle_preview_original",
                        cimg,
                        egui::TextureOptions::LINEAR,
                    ));
                    self.preview_raw_rgba = res.rgba;
                    self.preview_tex_rotate = usize::MAX;
                    self.rebuild_edited_preview_texture(ctx);
                }
            }
        }
        if self.preview_rx.is_some() {
            ctx.request_repaint();
        }
        self.rebuild_edited_preview_texture(ctx);

        // 2b. Smooth 24 FPS Streaming Video + Audio Playback Pump
        if self.is_playing {
            let ended;
            let mut latest_frame = None;
            let mut cur_sec = self.playhead_sec;
            if let Some(ref pb) = self.playback {
                latest_frame = pb.take_latest_frame();
                cur_sec = pb.current_sec();
                ended = pb.is_ended();
            } else {
                ended = true;
            }

            if let Some(frame) = latest_frame {
                self.playhead_sec = frame.media_sec;
                self.preview_raw_w = frame.width;
                self.preview_raw_h = frame.height;
                let cimg = egui::ColorImage::from_rgba_unmultiplied(
                    [frame.width, frame.height],
                    &frame.rgba,
                );
                if let Some(ref mut orig) = self.preview_orig_tex {
                    orig.set(cimg.clone(), egui::TextureOptions::LINEAR);
                } else {
                    self.preview_orig_tex = Some(ctx.load_texture(
                        "nle_preview_original",
                        cimg.clone(),
                        egui::TextureOptions::LINEAR,
                    ));
                }

                let rot = self.video_opt.rotate;
                self.preview_tex_rotate = rot;
                if rot == 0 {
                    if let Some(ref mut ed) = self.preview_edit_tex {
                        ed.set(cimg, egui::TextureOptions::LINEAR);
                    } else {
                        self.preview_edit_tex = Some(ctx.load_texture(
                            "nle_preview_edited",
                            cimg,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                } else {
                    let (rot_rgba, nw, nh) =
                        preview::transform_rgba(&frame.rgba, frame.width, frame.height, rot);
                    let rimg = egui::ColorImage::from_rgba_unmultiplied([nw, nh], &rot_rgba);
                    if let Some(ref mut ed) = self.preview_edit_tex {
                        ed.set(rimg, egui::TextureOptions::LINEAR);
                    } else {
                        self.preview_edit_tex = Some(ctx.load_texture(
                            "nle_preview_edited",
                            rimg,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                }
                self.preview_raw_rgba = frame.rgba;
            } else {
                self.playhead_sec = cur_sec;
            }

            if ended {
                let (in_sec, _) = self.active_trim_bounds();
                self.stop_playback();
                self.playhead_sec = in_sec;
                self.request_preview_frame(true);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(16));
            }
        } else if self.pending_scrub_fetch && self.last_scrub_fetch.elapsed().as_millis() >= 110 {
            self.pending_scrub_fetch = false;
            self.last_scrub_fetch = Instant::now();
            self.request_preview_frame(true);
        }

        // 3. Poll 1-Click FFmpeg Auto-Installer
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

        // 4. Poll GitHub Releases Auto-Updater
        let mut update_done = false;
        if let Some(ref rx) = self.update_rx {
            if let Ok(res) = rx.try_recv() {
                self.update_info = Some(res);
                update_done = true;
            }
        }
        if update_done {
            self.checking_update = false;
            self.update_rx = None;
        }

        // 5. Poll FFmpeg Conversion Runner
        let mut finished = false;
        let mut all_ok_count = 0usize;
        let mut all_fail_count = 0usize;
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
                        if self.is_merge_batch {
                            for &item_idx in &self.job_item_indices {
                                if let Some(item) = self.items.get_mut(item_idx) {
                                    item.status = format!("{job_percent:.0}%");
                                }
                            }
                        } else if let Some(&item_idx) = self.job_item_indices.get(job_index) {
                            if let Some(item) = self.items.get_mut(item_idx) {
                                item.status = format!("{job_percent:.0}%");
                            }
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
                        output_bytes,
                    } => {
                        let status_str = if ok {
                            tr(&lang, "done").to_string()
                        } else {
                            format!("ERR ({code})")
                        };
                        if self.is_merge_batch {
                            for &item_idx in &self.job_item_indices {
                                if let Some(item) = self.items.get_mut(item_idx) {
                                    item.status = status_str.clone();
                                    if ok {
                                        item.last_output = Some(output.clone());
                                        if output_bytes > 0 {
                                            item.output_bytes = Some(output_bytes);
                                        }
                                    }
                                }
                            }
                        } else if let Some(&item_idx) = self.job_item_indices.get(job_index) {
                            if let Some(item) = self.items.get_mut(item_idx) {
                                item.status = status_str;
                                if ok {
                                    item.last_output = Some(output.clone());
                                    if output_bytes > 0 {
                                        item.output_bytes = Some(output_bytes);
                                    }
                                }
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
                        all_fail_count = fail_count;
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
            self.is_merge_batch = false;
            self.run_started_at = None;
            self.rx = None;
            if !was_cancelled && all_fail_count == 0 {
                config::clear_queue_state(self.mode);
            }
            if !was_cancelled && all_ok_count > 0 && all_fail_count == 0 {
                self.show_toast(format!("✓ {}: {all_ok_count} OK", tr(&lang, "done")));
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
            } else if all_fail_count > 0 {
                self.show_logs_panel = true;
                self.show_toast(format!("⚠ {all_fail_count} failed — check Log"));
            }
            ctx.request_repaint();
        }

        if self.cfg.taskbar_progress {
            let pct_i = if self.running {
                self.progress_pct.round() as i32
            } else {
                -1
            };
            if pct_i != self.last_title_pct {
                self.last_title_pct = pct_i;
                let base_title = match self.mode {
                    RuntimeMode::Portable => "FFmpeg Studio [Portable] — ManhLuu",
                    RuntimeMode::Installed => "FFmpeg Studio — ManhLuu",
                };
                let title = if pct_i >= 0 {
                    format!("[{pct_i}%] {base_title}")
                } else {
                    base_title.to_string()
                };
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
            }
        }
        if self.running {
            ctx.request_repaint();
        }
    }

    fn handle_nle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.show_settings || self.inspected_item_idx.is_some() || self.show_cmd_palette || ctx.wants_keyboard_input() {
            // Allow Escape to close Command Palette or Shortcuts modal
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.show_cmd_palette = false;
                self.show_shortcuts_modal = false;
            }
            return;
        }
        let mut do_undo = false;
        let mut do_redo = false;
        let mut toggle_play = false;
        let mut step_delta: f64 = 0.0;
        let mut mark_in = false;
        let mut mark_out = false;
        let mut open_palette = false;
        let mut open_shortcuts = false;
        let mut shuttle_delta: Option<f64> = None;

        ctx.input(|i| {
            if i.modifiers.command && i.key_pressed(egui::Key::K) {
                open_palette = true;
            } else if i.key_pressed(egui::Key::F1) {
                open_shortcuts = true;
            } else if i.modifiers.command && i.key_pressed(egui::Key::Z) {
                if i.modifiers.shift {
                    do_redo = true;
                } else {
                    do_undo = true;
                }
            } else if i.modifiers.command && i.key_pressed(egui::Key::Y) {
                do_redo = true;
            } else if i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::K) {
                toggle_play = true;
            } else if i.key_pressed(egui::Key::J) {
                shuttle_delta = Some(-0.5);
            } else if i.key_pressed(egui::Key::L) {
                shuttle_delta = Some(0.5);
            } else if i.key_pressed(egui::Key::ArrowLeft) {
                step_delta = -1.0 / 30.0;
            } else if i.key_pressed(egui::Key::ArrowRight) {
                step_delta = 1.0 / 30.0;
            } else if i.key_pressed(egui::Key::I) {
                mark_in = true;
            } else if i.key_pressed(egui::Key::O) {
                mark_out = true;
            }
        });

        if open_palette {
            self.show_cmd_palette = true;
            self.cmd_palette_query.clear();
            return;
        }
        if open_shortcuts {
            self.show_shortcuts_modal = !self.show_shortcuts_modal;
            return;
        }
        if let Some(ds) = shuttle_delta {
            let next_spd = (self.video_opt.speed + ds).clamp(0.5, 4.0);
            self.set_speed_all(next_spd);
            self.show_toast(format!("⚡ Speed: {next_spd:.1}x"));
        }

        if do_undo {
            self.undo();
        }
        if do_redo {
            self.redo();
        }
        if toggle_play && !self.items.is_empty() {
            self.toggle_playback();
        }
        if step_delta.abs() > 0.0 && !self.items.is_empty() {
            self.stop_playback();
            let dur = self.active_duration_sec();
            self.playhead_sec = (self.playhead_sec + step_delta).clamp(0.0, dur);
            self.pending_scrub_fetch = true;
            self.last_scrub_fetch = Instant::now();
        }
        if mark_in && !self.items.is_empty() {
            self.push_undo();
            let (_, out_s) = self.active_trim_bounds();
            let next_in = self.playhead_sec.min((out_s - 0.1).max(0.0));
            let end_str = if self.simple_extra.trim_end.is_empty() {
                String::new()
            } else {
                self.simple_extra.trim_end.clone()
            };
            self.set_trim_strings(preview::format_timecode(next_in, true), end_str);
        }
        if mark_out && !self.items.is_empty() {
            self.push_undo();
            let (in_s, _) = self.active_trim_bounds();
            let next_out = self.playhead_sec.max(in_s + 0.1);
            let start_str = if self.simple_extra.trim_start.is_empty() {
                preview::format_timecode(in_s, true)
            } else {
                self.simple_extra.trim_start.clone()
            };
            self.set_trim_strings(start_str, preview::format_timecode(next_out, true));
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

    fn render_left_pane(&mut self, ui: &mut egui::Ui, lang: &str, theme: AppTheme, accent: egui::Color32) {
        let is_vi = lang == "vi";

        // Segmented 2-Tab Switch (Media Pool | Smart Presets & .json) — Zero vertical cramming!
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 6.0) * 0.5;
            let media_lbl = if is_vi {
                format!("Kho Media ({})", self.items.len())
            } else {
                format!("Media ({})", self.items.len())
            };
            let preset_lbl = if is_vi { "Preset & .json" } else { "Presets" };

            for (tab, lbl) in [(LeftTab::Media, media_lbl), (LeftTab::Presets, preset_lbl.to_string())] {
                let active = self.left_tab == tab;
                let btn = egui::Button::new(
                    egui::RichText::new(lbl)
                        .strong()
                        .size(12.0)
                        .color(if active { egui::Color32::WHITE } else { ui.visuals().text_color() }),
                )
                .fill(if active { accent } else { Self::subtle_fill(theme) })
                .min_size(egui::vec2(half, 30.0));
                if ui.add(btn).clicked() {
                    self.left_tab = tab;
                }
            }
        });
        ui.separator();

        match self.left_tab {
            LeftTab::Media => {
                // Action Row: Add Files / Add Folder / Clear
                ui.horizontal(|ui| {
                    let add_btn = egui::Button::new(
                        egui::RichText::new(format!("+ {}", tr(lang, "add_files")))
                            .strong()
                            .size(12.0)
                            .color(egui::Color32::WHITE),
                    )
                    .fill(accent)
                    .min_size(egui::vec2(105.0, 30.0));
                    if ui.add_enabled(!self.running, add_btn).clicked() {
                        if let Some(files) = rfd::FileDialog::new()
                            .add_filter("Media", MEDIA_EXTENSIONS)
                            .pick_files()
                        {
                            for f in files {
                                self.add_file(f);
                            }
                        }
                    }

                    if ui
                        .add_enabled(
                            !self.running,
                            egui::Button::new(egui::RichText::new(if is_vi { "Thư mục" } else { "Folder" }).size(11.5))
                                .min_size(egui::vec2(64.0, 30.0)),
                        )
                        .clicked()
                    {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            self.add_folder(&dir);
                        }
                    }

                    if !self.items.is_empty()
                        && ui
                            .add_enabled(
                                !self.running,
                                egui::Button::new(egui::RichText::new("🗑").size(12.0))
                                    .min_size(egui::vec2(30.0, 30.0)),
                            )
                            .on_hover_text(tr(lang, "clear_queue"))
                            .clicked()
                    {
                        self.stop_playback();
                        self.items.clear();
                        self.selected_idx = None;
                        self.preview_orig_tex = None;
                        self.preview_edit_tex = None;
                        self.preview_raw_rgba.clear();
                        self.preview_loaded_path = None;
                        self.preview_loaded_ts = -1.0;
                        self.sync_natural_dims_from_selected();
                        config::clear_queue_state(self.mode);
                    }
                });

                ui.add_space(4.0);

                if !self.pending_resume_files.is_empty() {
                    let count = self.pending_resume_files.len();
                    egui::Frame::none()
                        .fill(Self::subtle_fill(theme))
                        .stroke(egui::Stroke::new(1.0_f32, accent))
                        .rounding(egui::Rounding::same(8.0))
                        .inner_margin(egui::Margin::same(8.0))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(if is_vi {
                                    format!("Khôi phục {count} tệp từ phiên trước?")
                                } else {
                                    format!("Restore {count} file(s) from last session?")
                                })
                                .strong()
                                .size(11.5),
                            );
                            ui.horizontal(|ui| {
                                if ui.small_button(if is_vi { "Khôi phục" } else { "Restore" }).clicked() {
                                    let files = std::mem::take(&mut self.pending_resume_files);
                                    for p in files {
                                        self.add_file(p);
                                    }
                                }
                                if ui.small_button(if is_vi { "Bỏ qua" } else { "Dismiss" }).clicked() {
                                    self.pending_resume_files.clear();
                                    config::clear_queue_state(self.mode);
                                }
                            });
                        });
                    ui.add_space(4.0);
                }

                if !self.items.is_empty() {
                    let total = self.items.len();
                    let checked = self.checked_count();
                    let mut all_checked = checked == total && total > 0;
                    ui.horizontal(|ui| {
                        let lbl = if is_vi {
                            format!("Chọn tất cả ({checked}/{total})")
                        } else {
                            format!("Select All ({checked}/{total})")
                        };
                        if ui
                            .add_enabled(!self.running, egui::Checkbox::new(&mut all_checked, egui::RichText::new(lbl).size(11.0).strong()))
                            .changed()
                        {
                            for it in &mut self.items {
                                it.checked = all_checked;
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    !self.running,
                                    egui::Button::new(egui::RichText::new(if is_vi { "Đảo" } else { "Invert" }).size(10.5)).small(),
                                )
                                .on_hover_text(if is_vi { "Đảo ngược lựa chọn" } else { "Invert selection" })
                                .clicked()
                            {
                                for it in &mut self.items {
                                    it.checked = !it.checked;
                                }
                            }
                        });
                    });
                    ui.add_space(2.0);
                }

                if self.items.is_empty() {
                    egui::Frame::none()
                        .fill(Self::subtle_fill(theme))
                        .stroke(Self::card_stroke(theme))
                        .rounding(egui::Rounding::same(10.0))
                        .inner_margin(egui::Margin::same(14.0))
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.add_space(12.0);
                                ui.label(egui::RichText::new(tr(lang, "drop_hint")).strong().size(13.0));
                                ui.add_space(4.0);
                                ui.weak(if is_vi {
                                    "Hỗ trợ Video, Âm thanh, GIF & Ảnh (PNG/JPG/WebP)"
                                } else {
                                    "Supports Video, Audio, GIF & Images"
                                });
                                ui.add_space(12.0);
                            });
                        });
                } else {
                    let mut select_new: Option<usize> = None;
                    let mut remove_idx: Option<usize> = None;
                    let mut move_up: Option<usize> = None;
                    let mut move_down: Option<usize> = None;
                    let mut inspect_idx: Option<usize> = None;
                    let mut toggle_check_idx: Option<usize> = None;
                    let mut open_out_path: Option<PathBuf> = None;

                    egui::ScrollArea::vertical()
                        .id_salt("nle_media_pool_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (idx, item) in self.items.iter().enumerate() {
                                let selected = self.selected_idx.unwrap_or(0) == idx;
                                let row_fill = if selected {
                                    egui::Color32::from_rgba_unmultiplied(
                                        accent.r(),
                                        accent.g(),
                                        accent.b(),
                                        38,
                                    )
                                } else if !item.checked {
                                    egui::Color32::from_rgba_unmultiplied(
                                        Self::subtle_fill(theme).r(),
                                        Self::subtle_fill(theme).g(),
                                        Self::subtle_fill(theme).b(),
                                        120,
                                    )
                                } else {
                                    Self::subtle_fill(theme)
                                };
                                let row_stroke = if selected {
                                    egui::Stroke::new(1.5_f32, accent)
                                } else {
                                    Self::card_stroke(theme)
                                };

                                let resp = egui::Frame::none()
                                    .fill(row_fill)
                                    .stroke(row_stroke)
                                    .rounding(egui::Rounding::same(9.0))
                                    .inner_margin(egui::Margin::same(8.0))
                                    .show(ui, |ui| {
                                        let name = item
                                            .path
                                            .file_name()
                                            .and_then(|n| n.to_str())
                                            .unwrap_or("file");
                                        let kind_icon = match ffmpeg_engine::detect_media_kind(&item.path) {
                                            MediaKind::Audio => "🎵",
                                            MediaKind::Image => "🖼",
                                            _ => "🎬",
                                        };

                                        ui.horizontal(|ui| {
                                            let mut is_chk = item.checked;
                                            if ui
                                                .add_enabled(!self.running, egui::Checkbox::without_text(&mut is_chk))
                                                .on_hover_text(if is_vi {
                                                    "Tích chọn để chuyển đổi tệp này"
                                                } else {
                                                    "Include this file in conversion"
                                                })
                                                .changed()
                                            {
                                                toggle_check_idx = Some(idx);
                                            }
                                            let name_rt = egui::RichText::new(format!("{kind_icon} {name}"))
                                                .strong()
                                                .size(12.0);
                                            let name_rt = if item.checked { name_rt } else { name_rt.weak() };
                                            if ui
                                                .add(
                                                    egui::Label::new(name_rt)
                                                        .truncate()
                                                        .sense(egui::Sense::click()),
                                                )
                                                .clicked()
                                            {
                                                select_new = Some(idx);
                                            }
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .small_button("ℹ")
                                                        .on_hover_text(if is_vi {
                                                            "Chi tiết định dạng, bitrate, codec (i)"
                                                        } else {
                                                            "Detailed FFprobe info (i)"
                                                        })
                                                        .clicked()
                                                    {
                                                        inspect_idx = Some(idx);
                                                    }
                                                },
                                            );
                                        });

                                        let mb = item.size_bytes as f64 / (1024.0 * 1024.0);
                                        let meta = if let Some(ref m) = item.media_info {
                                            let sum = m.summary();
                                            if sum.is_empty() {
                                                format!("{mb:.1} MB")
                                            } else {
                                                format!("{mb:.1} MB · {sum}")
                                            }
                                        } else {
                                            format!("{mb:.1} MB")
                                        };
                                        ui.label(egui::RichText::new(meta).weak().size(10.5));

                                        ui.horizontal(|ui| {
                                            if let Some(out_b) = item.output_bytes {
                                                let saved_pct = if item.size_bytes > 0 {
                                                    (((item.size_bytes as f64 - out_b as f64)
                                                        / item.size_bytes as f64)
                                                        * 100.0)
                                                        .round() as i32
                                                } else {
                                                    0
                                                };
                                                let badge = format!(
                                                    "✓ {} ({}{}%)",
                                                    theme::format_bytes_short(out_b),
                                                    if saved_pct >= 0 { "-" } else { "+" },
                                                    saved_pct.abs()
                                                );
                                                ui.label(
                                                    egui::RichText::new(badge)
                                                        .size(10.5)
                                                        .strong()
                                                        .color(egui::Color32::from_rgb(16, 185, 129)),
                                                );
                                            } else {
                                                ui.label(
                                                    egui::RichText::new(&item.status)
                                                        .size(10.5)
                                                        .color(accent),
                                                );
                                            }
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .add_enabled(!self.running, egui::Button::new("✕").small())
                                                        .clicked()
                                                    {
                                                        remove_idx = Some(idx);
                                                    }
                                                    if ui
                                                        .add_enabled(
                                                            !self.running && idx + 1 < self.items.len(),
                                                            egui::Button::new("↓").small(),
                                                        )
                                                        .clicked()
                                                    {
                                                        move_down = Some(idx);
                                                    }
                                                    if ui
                                                        .add_enabled(
                                                            !self.running && idx > 0,
                                                            egui::Button::new("↑").small(),
                                                        )
                                                        .clicked()
                                                    {
                                                        move_up = Some(idx);
                                                    }
                                                    if let Some(ref out_p) = item.last_output {
                                                        if ui
                                                            .small_button("📂")
                                                            .on_hover_text(if is_vi {
                                                                "Mở thư mục tệp đã xuất"
                                                            } else {
                                                                "Open output folder"
                                                            })
                                                            .clicked()
                                                        {
                                                            open_out_path = out_p.parent().map(|p| p.to_path_buf());
                                                        }
                                                    }
                                                },
                                            );
                                        });
                                    })
                                    .response;

                                if resp.clicked() {
                                    select_new = Some(idx);
                                }
                                ui.add_space(4.0);
                            }
                        });

                    if let Some(i) = toggle_check_idx {
                        if let Some(it) = self.items.get_mut(i) {
                            it.checked = !it.checked;
                        }
                    }
                    if let Some(dir) = open_out_path {
                        let _ = open::that(dir);
                    }
                    if let Some(i) = inspect_idx {
                        self.inspected_item_idx = Some(i);
                    }
                    if let Some(i) = select_new {
                        if self.selected_idx != Some(i) {
                            self.stop_playback();
                            self.selected_idx = Some(i);
                            self.playhead_sec = 0.0;
                            self.preview_error.clear();
                            self.sync_natural_dims_from_selected();
                            if self.crop_mode {
                                self.sync_preview_crop_string();
                            }
                            self.request_preview_frame(true);
                            self.request_waveform_for_selected();
                        }
                    }
                    if let Some(i) = move_up {
                        let prev_path = self.selected_item().map(|x| x.path.clone());
                        self.items.swap(i, i - 1);
                        self.selected_idx = Some(i - 1);
                        if self.selected_item().map(|x| x.path.clone()) != prev_path {
                            self.stop_playback();
                            self.playhead_sec = 0.0;
                            self.sync_natural_dims_from_selected();
                            self.request_preview_frame(true);
                        }
                    }
                    if let Some(i) = move_down {
                        let prev_path = self.selected_item().map(|x| x.path.clone());
                        self.items.swap(i, i + 1);
                        self.selected_idx = Some(i + 1);
                        if self.selected_item().map(|x| x.path.clone()) != prev_path {
                            self.stop_playback();
                            self.playhead_sec = 0.0;
                            self.sync_natural_dims_from_selected();
                            self.request_preview_frame(true);
                        }
                    }
                    if let Some(i) = remove_idx {
                        self.stop_playback();
                        self.items.remove(i);
                        if self.items.is_empty() {
                            self.selected_idx = None;
                            self.preview_orig_tex = None;
                            self.preview_edit_tex = None;
                            self.preview_raw_rgba.clear();
                            self.preview_loaded_path = None;
                            self.preview_loaded_ts = -1.0;
                            self.sync_natural_dims_from_selected();
                        } else {
                            self.selected_idx = Some(i.min(self.items.len() - 1));
                            self.playhead_sec = 0.0;
                            self.preview_error.clear();
                            self.sync_natural_dims_from_selected();
                            if self.crop_mode {
                                self.sync_preview_crop_string();
                            }
                            self.request_preview_frame(true);
                        }
                    }
                }
            }
            LeftTab::Presets => {
                egui::ScrollArea::vertical()
                    .id_salt("nle_presets_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(if is_vi {
                                "Preset nền tảng (1 chạm)"
                            } else {
                                "Platform Smart Presets"
                            })
                            .strong()
                            .size(12.5),
                        );
                        ui.add_space(4.0);

                        let half = (ui.available_width() - 6.0) * 0.5;
                        egui::Grid::new("rust_platform_presets")
                            .num_columns(2)
                            .spacing([6.0, 6.0])
                            .show(ui, |ui| {
                                if ui
                                    .add(
                                        egui::Button::new("📱 TikTok 9:16\n1080×1920")
                                            .min_size(egui::vec2(half, 42.0)),
                                    )
                                    .clicked()
                                {
                                    self.push_undo();
                                    self.simple_task = SimpleTask::VideoMp4;
                                    self.simple_quality = SimpleQuality::High;
                                    self.simple_extra.loudnorm = true;
                                    self.crop_mode = true;
                                    self.crop_aspect = CropAspect::Ratio9x16;
                                    self.crop_rect = preview::compute_aspect_crop(
                                        CropAspect::Ratio9x16,
                                        self.preview_nat_w,
                                        self.preview_nat_h,
                                    );
                                    self.sync_preview_crop_string();
                                    self.video_opt.resolution = 7;
                                    self.video_opt.custom_res = "1080x1920".into();
                                    self.video_opt.crf = 18;
                                    self.show_toast("✓ TikTok / Reels 9:16");
                                }
                                if ui
                                    .add(
                                        egui::Button::new("▶ YouTube HD\n16:9 · CRF 18")
                                            .min_size(egui::vec2(half, 42.0)),
                                    )
                                    .clicked()
                                {
                                    self.push_undo();
                                    self.simple_task = SimpleTask::VideoMp4;
                                    self.simple_quality = SimpleQuality::High;
                                    self.simple_extra.loudnorm = true;
                                    self.crop_mode = false;
                                    self.sync_preview_crop_string();
                                    self.video_opt.resolution = 3;
                                    self.video_opt.crf = 18;
                                    self.show_toast("✓ YouTube 1080p HD");
                                }
                                ui.end_row();

                                if ui
                                    .add(
                                        egui::Button::new("💬 Discord <10MB\n9 MB Auto")
                                            .min_size(egui::vec2(half, 42.0)),
                                    )
                                    .clicked()
                                {
                                    self.push_undo();
                                    self.simple_task = SimpleTask::TargetSize;
                                    self.simple_extra.target_mb = 9;
                                    self.show_toast("✓ Discord < 10 MB");
                                }
                                if ui
                                    .add(
                                        egui::Button::new("🎞 GIF Mượt HQ\nPalette + Dither")
                                            .min_size(egui::vec2(half, 42.0)),
                                    )
                                    .clicked()
                                {
                                    self.push_undo();
                                    self.simple_task = SimpleTask::MakeGif;
                                    self.simple_quality = SimpleQuality::High;
                                    self.gif_opt.hq_palette = true;
                                    self.gif_opt.fps = 15;
                                    self.gif_opt.width = 540;
                                    self.show_toast("✓ HQ Anti-Banding GIF");
                                }
                                ui.end_row();

                                if ui
                                    .add(
                                        egui::Button::new("🖼 Nén WebP\nQ82 · Nhẹ 70%")
                                            .min_size(egui::vec2(half, 42.0)),
                                    )
                                    .clicked()
                                {
                                    self.push_undo();
                                    self.simple_task = SimpleTask::CompressImage;
                                    self.simple_extra.image_format = "webp".into();
                                    self.simple_extra.image_quality = 82;
                                    self.show_toast("✓ WebP Q82");
                                }
                                if ui
                                    .add(
                                        egui::Button::new("✨ Nén AVIF\nSiêu nén mới")
                                            .min_size(egui::vec2(half, 42.0)),
                                    )
                                    .clicked()
                                {
                                    self.push_undo();
                                    self.simple_task = SimpleTask::CompressImage;
                                    self.simple_extra.image_format = "avif".into();
                                    self.simple_extra.image_quality = 75;
                                    self.show_toast("✓ AVIF Q75");
                                }
                                ui.end_row();
                            });

                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);

                        // Custom .json Presets
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(if is_vi {
                                    "Preset cá nhân (.json)"
                                } else {
                                    "Saved Presets (.json)"
                                })
                                .strong()
                                .size(12.0),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button(if is_vi { "Nhập .json" } else { "Import" }).clicked() {
                                    if let Some(p) = rfd::FileDialog::new()
                                        .add_filter("Preset JSON", &["json"])
                                        .pick_file()
                                    {
                                        match config::import_preset_file(&p) {
                                            Ok(preset) => {
                                                self.apply_saved_preset(&preset);
                                                self.saved_presets.push(preset);
                                                config::save_presets(self.mode, &self.saved_presets);
                                            }
                                            Err(err) => {
                                                self.preset_status = err.clone();
                                                self.show_toast(format!("⚠ {err}"));
                                            }
                                        }
                                    }
                                }
                            });
                        });

                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.new_preset_name)
                                    .desired_width(ui.available_width() - 56.0)
                                    .hint_text(if is_vi { "Tên preset..." } else { "Preset name..." }),
                            );
                            if ui
                                .add_enabled(
                                    !self.new_preset_name.trim().is_empty(),
                                    egui::Button::new(if is_vi { "Lưu" } else { "Save" }),
                                )
                                .clicked()
                            {
                                let preset =
                                    self.capture_current_preset(self.new_preset_name.trim().to_string());
                                self.saved_presets.push(preset);
                                config::save_presets(self.mode, &self.saved_presets);
                                self.new_preset_name.clear();
                                self.show_toast("✓ Saved .json preset");
                            }
                        });

                        ui.add_space(4.0);
                        let mut apply_p: Option<SavedPreset> = None;
                        let mut del_p: Option<usize> = None;
                        let mut exported_json: Option<Result<(), String>> = None;
                        for (i, sp) in self.saved_presets.iter().enumerate() {
                            ui.horizontal(|ui| {
                                if ui.button(&sp.name).clicked() {
                                    apply_p = Some(sp.clone());
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("✕").clicked() {
                                        del_p = Some(i);
                                    }
                                    if ui
                                        .small_button("⬇")
                                        .on_hover_text("Export .json")
                                        .clicked()
                                    {
                                        if let Some(out) = rfd::FileDialog::new()
                                            .set_file_name(format!("{}.json", sp.name))
                                            .save_file()
                                        {
                                            exported_json = Some(config::export_preset_file(&out, sp));
                                        }
                                    }
                                });
                            });
                        }
                        if let Some(res) = exported_json {
                            match res {
                                Ok(()) => self.show_toast("✓ Exported .json"),
                                Err(err) => self.show_toast(format!("⚠ {err}")),
                            }
                        }
                        if let Some(p) = apply_p {
                            self.apply_saved_preset(&p);
                        }
                        if let Some(i) = del_p {
                            self.saved_presets.remove(i);
                            config::save_presets(self.mode, &self.saved_presets);
                        }
                    });
            }
        }
    }

    fn render_center_nle_monitor(
        &mut self,
        ui: &mut egui::Ui,
        lang: &str,
        theme: AppTheme,
        accent: egui::Color32,
        has_bg: bool,
    ) {
        let is_vi = lang == "vi";

        // 1. Missing FFmpeg compact strip (only if missing)
        if !self.scanning_ffmpeg && !self.ffmpeg_found {
            egui::Frame::none()
                .fill(egui::Color32::from_rgba_unmultiplied(120, 53, 15, 225))
                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(245, 158, 11)))
                .rounding(egui::Rounding::same(10.0))
                .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(format!("⚠ {}", tr(lang, "ffmpeg_missing_title")))
                                .strong()
                                .size(12.0)
                                .color(egui::Color32::from_rgb(254, 243, 199)),
                        );
                        if ui
                            .add_enabled(
                                !self.installing_ffmpeg,
                                egui::Button::new(
                                    egui::RichText::new(format!("⬇ {}", tr(lang, "ffmpeg_auto_install")))
                                        .color(egui::Color32::WHITE)
                                        .size(11.5),
                                )
                                .fill(egui::Color32::from_rgb(22, 163, 74)),
                            )
                            .clicked()
                        {
                            self.trigger_auto_install_ffmpeg();
                        }
                        if ui.small_button(tr(lang, "ffmpeg_rescan")).clicked() {
                            self.trigger_rescan_ffmpeg(Some(String::new()));
                        }
                        if ui.small_button(tr(lang, "ffmpeg_browse")).clicked() {
                            self.pick_ffmpeg_exe(false);
                        }
                        if ui.small_button(tr(lang, "ffmpeg_manual_dl")).clicked() {
                            let _ = open::that(FFMPEG_MANUAL_URL);
                        }
                    });
                    if self.installing_ffmpeg {
                        ui.add_space(3.0);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::ProgressBar::new(self.install_progress.clamp(0.0, 1.0))
                                    .text(&self.install_status)
                                    .desired_width((ui.available_width() - 68.0).max(120.0))
                                    .animate(true),
                            );
                            let cancel_btn = egui::Button::new(
                                egui::RichText::new(if is_vi { "✕ Hủy" } else { "✕ Cancel" })
                                    .size(11.0)
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(egui::Color32::from_rgb(220, 38, 38));
                            if ui.add(cancel_btn).clicked() {
                                self.cancel_auto_install_ffmpeg();
                            }
                        });
                    }
                });
            ui.add_space(4.0);
        }

        // 2. Format / Codec Guard strip (only if issues exist)
        let issues = self.compute_validation_issues();
        if !issues.is_empty() {
            let first = &issues[0];
            let err_col = if first.severity == ValidationSeverity::Error {
                egui::Color32::from_rgb(220, 38, 38)
            } else {
                egui::Color32::from_rgb(217, 119, 6)
            };
            egui::Frame::none()
                .fill(egui::Color32::from_rgba_unmultiplied(err_col.r(), err_col.g(), err_col.b(), 32))
                .stroke(egui::Stroke::new(1.0_f32, err_col))
                .rounding(egui::Rounding::same(9.0))
                .inner_margin(egui::Margin::symmetric(10.0, 5.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("⚠ {}", first.message))
                                .size(11.5)
                                .strong(),
                        );
                        if let Some(fix) = first.fix {
                            if ui.small_button(if is_vi { "Sửa nhanh" } else { "Quick Fix" }).clicked() {
                                self.apply_validation_fix(fix);
                            }
                        }
                    });
                });
            ui.add_space(4.0);
        }

        // 3. Cinema Preview Monitor + Visual Crop + Transform Toolbar + Dual-Handle Trim Timeline
        // (Render Bar is docked FIRST via TopBottomPanel::bottom so this card strictly fills remaining space above it!)
        egui::Frame::none()
            .fill(Self::card_fill(theme, has_bg))
            .stroke(Self::card_stroke(theme))
            .rounding(egui::Rounding::same(12.0))
            .inner_margin(egui::Margin::same(10.0))
            .show(ui, |ui| {

                // Monitor Header Strip
                ui.horizontal(|ui| {
                    let sel_name = self
                        .selected_item()
                        .and_then(|i| i.path.file_name())
                        .and_then(|n| n.to_str())
                        .unwrap_or(if is_vi { "Chưa chọn tệp" } else { "No media selected" })
                        .to_string();
                    ui.label(egui::RichText::new(sel_name).strong().size(12.5));
                    if !self.items.is_empty() {
                        let crop_note = if self.video_opt.crop.is_empty() {
                            String::new()
                        } else {
                            format!(" → crop {}", self.video_opt.crop)
                        };
                        ui.weak(format!(
                            "{}×{}{}",
                            self.preview_nat_w, self.preview_nat_h, crop_note
                        ));
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(!self.redo_stack.is_empty(), egui::Button::new("↪").small())
                            .on_hover_text("Redo (Ctrl+Y)")
                            .clicked()
                        {
                            self.redo();
                        }
                        if ui
                            .add_enabled(!self.undo_stack.is_empty(), egui::Button::new("↩").small())
                            .on_hover_text("Undo (Ctrl+Z)")
                            .clicked()
                        {
                            self.undo();
                        }
                        let cmp_btn = egui::Button::new(
                            egui::RichText::new(if is_vi { "Trước / Sau" } else { "Before / After" })
                                .size(11.5)
                                .color(if self.compare_split {
                                    egui::Color32::WHITE
                                } else {
                                    ui.visuals().text_color()
                                }),
                        )
                        .fill(if self.compare_split {
                            accent
                        } else {
                            Self::subtle_fill(theme)
                        });
                        if ui.add(cmp_btn).clicked() {
                            self.compare_split = !self.compare_split;
                        }
                        if !self.items.is_empty()
                            && ui
                                .small_button(if is_vi { "ℹ Chi tiết" } else { "ℹ Info" })
                                .clicked()
                        {
                            self.inspected_item_idx = Some(self.selected_idx.unwrap_or(0));
                        }
                    });
                });

                ui.add_space(4.0);

                // Interactive Cinema Canvas (strictly sized so Transform Toolbar + Inline Watermark + Timeline fit without clipping)
                let mut controls_overhead = if self.crop_mode { 208.0 } else { 180.0 };
                if self.show_watermark_bar {
                    controls_overhead += 36.0;
                }
                let stage_h = (ui.available_height() - controls_overhead).max(110.0);
                let (stage_rect, stage_resp) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), stage_h),
                    egui::Sense::click_and_drag(),
                );
                let painter = ui.painter_at(stage_rect);
                painter.rect_filled(stage_rect, 8.0, egui::Color32::from_rgb(7, 11, 18));

                let active_kind = self
                    .selected_item()
                    .map(|i| ffmpeg_engine::detect_media_kind(&i.path))
                    .unwrap_or(MediaKind::Video);

                if self.items.is_empty() {
                    painter.text(
                        stage_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        if is_vi {
                            "🎬 Kéo thả Video, Âm thanh, GIF hoặc Ảnh vào đây để xem trước & chỉnh sửa trực tiếp"
                        } else {
                            "🎬 Drop Video, Audio, GIF, or Image here for live preview & visual editing"
                        },
                        egui::FontId::proportional(13.0),
                        egui::Color32::from_rgb(148, 163, 184),
                    );
                } else if active_kind == MediaKind::Audio {
                    // Real Audio RMS Waveform Visualizer (falls back to placeholder while decoding)
                    let cur_path = self.selected_item().map(|i| i.path.clone());
                    let seed = cur_path
                        .as_ref()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let bars = cur_path
                        .as_ref()
                        .and_then(|p| self.waveform_cache.get(p).cloned())
                        .unwrap_or_else(|| preview::generate_waveform_bars(&seed, 64));
                    let dur = self.active_duration_sec();
                    let (in_s, out_s) = self.active_trim_bounds();
                    let in_p = (in_s / dur) as f32;
                    let out_p = (out_s / dur) as f32;
                    let play_p = (self.playhead_sec / dur) as f32;

                    let pad_x = 24.0;
                    let wf_w = (stage_rect.width() - pad_x * 2.0).max(60.0);
                    let wf_h = stage_rect.height() * 0.56;
                    let base_y = stage_rect.center().y + wf_h * 0.35;
                    let bar_step = wf_w / bars.len() as f32;

                    for (i, h_norm) in bars.iter().enumerate() {
                        let p = i as f32 / bars.len() as f32;
                        let col = if p <= play_p {
                            egui::Color32::from_rgb(96, 165, 250)
                        } else if p >= in_p && p <= out_p {
                            egui::Color32::from_rgb(52, 211, 153)
                        } else {
                            egui::Color32::from_rgb(71, 85, 105)
                        };
                        let bh = h_norm * wf_h;
                        let x0 = stage_rect.left() + pad_x + i as f32 * bar_step;
                        let r = egui::Rect::from_min_max(
                            egui::pos2(x0, base_y - bh),
                            egui::pos2(x0 + (bar_step - 2.0).max(2.0), base_y),
                        );
                        painter.rect_filled(r, 2.0, col);
                    }
                    painter.text(
                        egui::pos2(stage_rect.center().x, stage_rect.top() + 24.0),
                        egui::Align2::CENTER_CENTER,
                        format!(
                            "🎵 AUDIO · {} / {}",
                            preview::format_timecode(self.playhead_sec, true),
                            preview::format_timecode(dur, true)
                        ),
                        egui::FontId::monospace(12.0),
                        egui::Color32::from_rgb(167, 243, 208),
                    );
                } else if let Some(ref edit_tex) = self.preview_edit_tex {
                    // Compute aspect-fit display rect inside stage_rect
                    let tex_sz = edit_tex.size_vec2();
                    let scale = (stage_rect.width() / tex_sz.x.max(1.0))
                        .min(stage_rect.height() / tex_sz.y.max(1.0));
                    let disp_sz = tex_sz * scale;
                    let media_rect = egui::Rect::from_center_size(stage_rect.center(), disp_sz);

                    // Draw Edited Preview Frame
                    painter.image(
                        edit_tex.id(),
                        media_rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );

                    // Live Watermark Overlay (reflects exact text, position, color, size & opacity in Simple + Pro Mode)
                    let (wm_txt, wm_pos, wm_size, wm_col, wm_op) =
                        if self.cfg.developer_mode && self.dev_tab == DevTab::SubWm && self.sub_opt.txt_enabled {
                            (
                                self.sub_opt.txt_content.trim(),
                                self.sub_opt.txt_pos,
                                self.sub_opt.txt_size,
                                self.sub_opt.txt_color.as_str(),
                                self.simple_extra.watermark_opacity,
                            )
                        } else {
                            (
                                self.simple_extra.watermark_text.trim(),
                                self.simple_extra.watermark_pos,
                                self.simple_extra.watermark_size,
                                self.simple_extra.watermark_color.as_str(),
                                self.simple_extra.watermark_opacity,
                            )
                        };
                    if !wm_txt.is_empty() {
                        let (anchor_pos, align) = match wm_pos {
                            0 => (egui::pos2(media_rect.left() + 12.0, media_rect.top() + 12.0), egui::Align2::LEFT_TOP),
                            1 => (egui::pos2(media_rect.right() - 12.0, media_rect.top() + 12.0), egui::Align2::RIGHT_TOP),
                            2 => (egui::pos2(media_rect.left() + 12.0, media_rect.bottom() - 12.0), egui::Align2::LEFT_BOTTOM),
                            4 => (media_rect.center(), egui::Align2::CENTER_CENTER),
                            _ => (egui::pos2(media_rect.right() - 12.0, media_rect.bottom() - 12.0), egui::Align2::RIGHT_BOTTOM),
                        };
                        let disp_font_px = (wm_size as f32 * 0.52).clamp(11.0, 28.0);
                        let fg = theme::watermark_color32(wm_col, wm_op);
                        let galley = painter.layout_no_wrap(
                            wm_txt.to_string(),
                            egui::FontId::proportional(disp_font_px),
                            fg,
                        );
                        let text_rect = align.anchor_size(anchor_pos, galley.size());
                        let bg_alpha = ((wm_op as f32 / 100.0) * 120.0).round() as u8;
                        painter.rect_filled(
                            text_rect.expand2(egui::vec2(7.0, 3.0)),
                            5.0,
                            egui::Color32::from_rgba_unmultiplied(0, 0, 0, bg_alpha),
                        );
                        painter.galley(text_rect.min, galley, fg);
                    }

                    // Interactive Before / After Split Wipe
                    if self.compare_split {
                        if stage_resp.dragged() && !self.crop_mode {
                            if let Some(pos) = stage_resp.interact_pointer_pos() {
                                self.compare_pct =
                                    ((pos.x - media_rect.left()) / media_rect.width().max(1.0))
                                        .clamp(0.06, 0.94);
                            }
                        }
                        let split_x = media_rect.left() + media_rect.width() * self.compare_pct;
                        if let Some(ref orig_tex) = self.preview_orig_tex {
                            let left_rect = egui::Rect::from_min_max(
                                media_rect.min,
                                egui::pos2(split_x, media_rect.max.y),
                            );
                            let left_uv = egui::Rect::from_min_max(
                                egui::pos2(0.0, 0.0),
                                egui::pos2(self.compare_pct, 1.0),
                            );
                            painter.image(orig_tex.id(), left_rect, left_uv, egui::Color32::WHITE);
                        }
                        painter.line_segment(
                            [
                                egui::pos2(split_x, media_rect.top()),
                                egui::pos2(split_x, media_rect.bottom()),
                            ],
                            egui::Stroke::new(2.0_f32, egui::Color32::WHITE),
                        );
                        painter.circle_filled(
                            egui::pos2(split_x, media_rect.center().y),
                            11.0,
                            egui::Color32::WHITE,
                        );
                        painter.text(
                            egui::pos2(split_x, media_rect.center().y),
                            egui::Align2::CENTER_CENTER,
                            "↔",
                            egui::FontId::proportional(11.0),
                            egui::Color32::from_rgb(15, 23, 42),
                        );
                        // Top badges
                        painter.rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(stage_rect.left() + 8.0, stage_rect.top() + 8.0),
                                egui::vec2(92.0, 20.0),
                            ),
                            4.0,
                            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 190),
                        );
                        painter.text(
                            egui::pos2(stage_rect.left() + 54.0, stage_rect.top() + 18.0),
                            egui::Align2::CENTER_CENTER,
                            if is_vi { "TRƯỚC · Gốc" } else { "BEFORE" },
                            egui::FontId::proportional(10.5),
                            egui::Color32::WHITE,
                        );
                        painter.rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(stage_rect.right() - 104.0, stage_rect.top() + 8.0),
                                egui::vec2(96.0, 20.0),
                            ),
                            4.0,
                            egui::Color32::from_rgb(37, 99, 235),
                        );
                        painter.text(
                            egui::pos2(stage_rect.right() - 56.0, stage_rect.top() + 18.0),
                            egui::Align2::CENTER_CENTER,
                            if is_vi { "SAU · Chỉnh sửa" } else { "AFTER" },
                            egui::FontId::proportional(10.5),
                            egui::Color32::WHITE,
                        );
                    }

                    // Interactive Visual Crop Overlay (Drag box or 4 corner handles)
                    if self.crop_mode {
                        let cr = egui::Rect::from_min_size(
                            egui::pos2(
                                media_rect.left() + self.crop_rect.x * media_rect.width(),
                                media_rect.top() + self.crop_rect.y * media_rect.height(),
                            ),
                            egui::vec2(
                                self.crop_rect.w * media_rect.width(),
                                self.crop_rect.h * media_rect.height(),
                            ),
                        );
                        // Exterior scrim
                        let scrim = egui::Color32::from_rgba_unmultiplied(0, 0, 0, 145);
                        painter.rect_filled(
                            egui::Rect::from_min_max(media_rect.min, egui::pos2(media_rect.max.x, cr.top())),
                            0.0,
                            scrim,
                        );
                        painter.rect_filled(
                            egui::Rect::from_min_max(egui::pos2(media_rect.min.x, cr.bottom()), media_rect.max),
                            0.0,
                            scrim,
                        );
                        painter.rect_filled(
                            egui::Rect::from_min_max(egui::pos2(media_rect.min.x, cr.top()), egui::pos2(cr.left(), cr.bottom())),
                            0.0,
                            scrim,
                        );
                        painter.rect_filled(
                            egui::Rect::from_min_max(egui::pos2(cr.right(), cr.top()), egui::pos2(media_rect.max.x, cr.bottom())),
                            0.0,
                            scrim,
                        );
                        // Border + Rule of thirds
                        painter.rect_stroke(cr, 0.0, egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(96, 165, 250)));
                        let grid_stroke = egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 70));
                        for k in [1.0 / 3.0, 2.0 / 3.0] {
                            let gx = cr.left() + cr.width() * k;
                            let gy = cr.top() + cr.height() * k;
                            painter.line_segment([egui::pos2(gx, cr.top()), egui::pos2(gx, cr.bottom())], grid_stroke);
                            painter.line_segment([egui::pos2(cr.left(), gy), egui::pos2(cr.right(), gy)], grid_stroke);
                        }
                        // 4 Corner Handles
                        let corners = [
                            (cr.left_top(), CropDragMode::Nw),
                            (cr.right_top(), CropDragMode::Ne),
                            (cr.left_bottom(), CropDragMode::Sw),
                            (cr.right_bottom(), CropDragMode::Se),
                        ];
                        for (pt, _) in corners {
                            painter.rect_filled(
                                egui::Rect::from_center_size(pt, egui::vec2(12.0, 12.0)),
                                2.0,
                                egui::Color32::WHITE,
                            );
                            painter.rect_stroke(
                                egui::Rect::from_center_size(pt, egui::vec2(12.0, 12.0)),
                                2.0,
                                egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(37, 99, 235)),
                            );
                        }
                        // Crop coords pill at bottom-left inside crop box (never collides with TRƯỚC!)
                        let cstr = if self.video_opt.crop.is_empty() {
                            format!("{}:{}", self.preview_nat_w, self.preview_nat_h)
                        } else {
                            self.video_opt.crop.clone()
                        };
                        painter.rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(cr.left() + 6.0, cr.bottom() - 22.0),
                                egui::vec2((cstr.len() as f32 * 6.8 + 12.0).min((cr.width() - 12.0).max(20.0)), 17.0),
                            ),
                            4.0,
                            egui::Color32::from_rgb(37, 99, 235),
                        );
                        painter.text(
                            egui::pos2(cr.left() + 12.0, cr.bottom() - 13.5),
                            egui::Align2::LEFT_CENTER,
                            cstr,
                            egui::FontId::monospace(10.0),
                            egui::Color32::WHITE,
                        );

                        // Handle pointer drag for Crop
                        if stage_resp.drag_started() {
                            if let Some(pos) = stage_resp.interact_pointer_pos() {
                                let mut hit = None;
                                for (pt, mode) in corners {
                                    if pos.distance(pt) <= 14.0 {
                                        hit = Some(mode);
                                        break;
                                    }
                                }
                                if hit.is_none() && cr.contains(pos) {
                                    hit = Some(CropDragMode::Move);
                                }
                                if let Some(m) = hit {
                                    self.push_undo();
                                    self.crop_drag = Some(m);
                                    self.crop_drag_start_rect = self.crop_rect;
                                    self.crop_drag_start_pos = pos;
                                }
                            }
                        } else if stage_resp.dragged() {
                            if let (Some(mode), Some(pos)) = (self.crop_drag, stage_resp.interact_pointer_pos()) {
                                let dx = (pos.x - self.crop_drag_start_pos.x) / media_rect.width().max(1.0);
                                let dy = (pos.y - self.crop_drag_start_pos.y) / media_rect.height().max(1.0);
                                let mut r = self.crop_drag_start_rect;
                                match mode {
                                    CropDragMode::Move => {
                                        r.x = (r.x + dx).clamp(0.0, 1.0 - r.w);
                                        r.y = (r.y + dy).clamp(0.0, 1.0 - r.h);
                                    }
                                    CropDragMode::Se => {
                                        r.w = (r.w + dx).clamp(0.1, 1.0 - r.x);
                                        r.h = (r.h + dy).clamp(0.1, 1.0 - r.y);
                                    }
                                    CropDragMode::Nw => {
                                        let nx = (r.x + dx).clamp(0.0, r.x + r.w - 0.1);
                                        let ny = (r.y + dy).clamp(0.0, r.y + r.h - 0.1);
                                        r.w += r.x - nx;
                                        r.h += r.y - ny;
                                        r.x = nx;
                                        r.y = ny;
                                    }
                                    CropDragMode::Ne => {
                                        let ny = (r.y + dy).clamp(0.0, r.y + r.h - 0.1);
                                        r.w = (r.w + dx).clamp(0.1, 1.0 - r.x);
                                        r.h += r.y - ny;
                                        r.y = ny;
                                    }
                                    CropDragMode::Sw => {
                                        let nx = (r.x + dx).clamp(0.0, r.x + r.w - 0.1);
                                        r.w += r.x - nx;
                                        r.x = nx;
                                        r.h = (r.h + dy).clamp(0.1, 1.0 - r.y);
                                    }
                                }
                                self.crop_rect = r;
                                self.sync_preview_crop_string();
                            }
                        } else if stage_resp.drag_stopped() {
                            self.crop_drag = None;
                        }
                    }
                } else {
                    let msg = if self.preview_rx.is_some() {
                        if is_vi { "Đang tải khung hình xem trước..." } else { "Decoding preview frame..." }
                    } else if !self.preview_error.is_empty() {
                        self.preview_error.as_str()
                    } else {
                        if is_vi { "Chọn tệp để xem trước" } else { "Select a file to preview" }
                    };
                    painter.text(
                        stage_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        msg,
                        egui::FontId::proportional(12.5),
                        egui::Color32::from_rgb(148, 163, 184),
                    );
                }

                ui.add_space(5.0);

                // Compact Quick Preview Transform Toolbar (Rotate, Flip, Crop Ratios, Speed, Reverse, Watermark)
                ui.horizontal_wrapped(|ui| {
                    let cur_rot = self.video_opt.rotate;
                    for (lbl, val) in [
                        ("↺", 2usize),
                        ("↻", 1usize),
                        ("180°", 3usize),
                        ("⇄", 4usize),
                        ("⇅", 5usize),
                    ] {
                        let active = cur_rot == val;
                        let b = egui::Button::new(
                            egui::RichText::new(lbl)
                                .size(11.5)
                                .color(if active { egui::Color32::WHITE } else { ui.visuals().text_color() }),
                        )
                        .fill(if active { accent } else { Self::subtle_fill(theme) });
                        if ui.add(b).clicked() {
                            self.set_rotate_all(if active { 0 } else { val });
                        }
                    }

                    ui.separator();

                    let crop_btn = egui::Button::new(
                        egui::RichText::new(if is_vi { "✂ Cắt khung" } else { "✂ Crop" })
                            .size(11.5)
                            .color(if self.crop_mode { egui::Color32::WHITE } else { ui.visuals().text_color() }),
                    )
                    .fill(if self.crop_mode { accent } else { Self::subtle_fill(theme) });
                    if ui.add(crop_btn).clicked() {
                        self.push_undo();
                        self.crop_mode = !self.crop_mode;
                        self.sync_preview_crop_string();
                    }

                    if self.crop_mode {
                        for ar in [
                            CropAspect::Free,
                            CropAspect::Ratio1x1,
                            CropAspect::Ratio4x3,
                            CropAspect::Ratio16x9,
                            CropAspect::Ratio9x16,
                        ] {
                            let active = self.crop_aspect == ar;
                            if ui
                                .selectable_label(active, egui::RichText::new(ar.label(is_vi)).size(11.0))
                                .clicked()
                            {
                                self.push_undo();
                                self.crop_aspect = ar;
                                self.crop_rect =
                                    preview::compute_aspect_crop(ar, self.preview_nat_w, self.preview_nat_h);
                                self.sync_preview_crop_string();
                            }
                        }
                        if ui
                            .add_enabled(
                                !self.cropdetect_running && !self.items.is_empty(),
                                egui::Button::new(
                                    egui::RichText::new(if self.cropdetect_running {
                                        "⏳..."
                                    } else if is_vi {
                                        "✨ Tự cắt viền"
                                    } else {
                                        "✨ Auto-Crop"
                                    })
                                    .size(11.0),
                                )
                                .small(),
                            )
                            .on_hover_text(if is_vi {
                                "Tự phát hiện và cắt viền đen (cropdetect)"
                            } else {
                                "Auto-detect and remove black bars (cropdetect)"
                            })
                            .clicked()
                        {
                            self.trigger_auto_crop();
                        }
                    }

                    ui.separator();

                    // Speed Quick Chips
                    for sp in [0.5_f64, 1.0, 1.5, 2.0] {
                        let active = (self.video_opt.speed - sp).abs() < 0.02;
                        let lbl = if sp == 1.0 { "1x".to_string() } else { format!("{sp}x") };
                        if ui
                            .selectable_label(active, egui::RichText::new(lbl).monospace().size(11.0))
                            .clicked()
                        {
                            self.set_speed_all(sp);
                        }
                    }

                    let rev_btn = egui::Button::new(
                        egui::RichText::new(if is_vi { "◀ Đảo ngược" } else { "◀ Reverse" })
                            .size(11.0)
                            .color(if self.video_opt.reverse {
                                egui::Color32::WHITE
                            } else {
                                ui.visuals().text_color()
                            }),
                    )
                    .fill(if self.video_opt.reverse {
                        egui::Color32::from_rgb(217, 119, 6)
                    } else {
                        Self::subtle_fill(theme)
                    });
                    if ui.add(rev_btn).clicked() {
                        self.toggle_reverse_all();
                    }

                    let wm_on = !self.simple_extra.watermark_text.trim().is_empty() || self.show_watermark_bar;
                    let wm_btn = egui::Button::new(
                        egui::RichText::new(if is_vi { "🏷 Gắn nhãn" } else { "🏷 Label" })
                            .size(11.0)
                            .color(if wm_on { egui::Color32::WHITE } else { ui.visuals().text_color() }),
                    )
                    .fill(if wm_on { accent } else { Self::subtle_fill(theme) });
                    if ui
                        .add(wm_btn)
                        .on_hover_text(if is_vi {
                            "Mở thanh chỉnh chữ đóng dấu (vị trí, màu, cỡ chữ)"
                        } else {
                            "Toggle inline watermark label editor"
                        })
                        .clicked()
                    {
                        self.show_watermark_bar = !self.show_watermark_bar;
                        if self.show_watermark_bar
                            && self.simple_extra.watermark_text.trim().is_empty()
                            && !self.cfg.last_watermark_text.trim().is_empty()
                        {
                            self.simple_extra.watermark_text = self.cfg.last_watermark_text.clone();
                            self.sync_watermark_all();
                        }
                    }
                });

                // v4.0 Inline Watermark / Label Bar (direct edit, position, color, size, opacity — never stuck on default!)
                if self.show_watermark_bar {
                    ui.add_space(3.0);
                    egui::Frame::none()
                        .fill(Self::subtle_fill(theme))
                        .stroke(egui::Stroke::new(1.0_f32, accent))
                        .rounding(egui::Rounding::same(8.0))
                        .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let mut wm_changed = false;
                                ui.label(egui::RichText::new(if is_vi { "Nhãn:" } else { "Label:" }).strong().size(11.0));
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(&mut self.simple_extra.watermark_text)
                                            .desired_width(165.0)
                                            .hint_text(if is_vi { "Nhập chữ gắn nhãn..." } else { "Type watermark text..." }),
                                    )
                                    .changed()
                                {
                                    wm_changed = true;
                                }
                                let pos_lbls = ["Top-L", "Top-R", "Bot-L", "Bot-R", "Center"];
                                egui::ComboBox::from_id_salt("inline_wm_pos")
                                    .width(64.0)
                                    .selected_text(pos_lbls[self.simple_extra.watermark_pos.min(4)])
                                    .show_ui(ui, |ui| {
                                        for (i, l) in pos_lbls.iter().enumerate() {
                                            if ui.selectable_value(&mut self.simple_extra.watermark_pos, i, *l).changed() {
                                                wm_changed = true;
                                            }
                                        }
                                    });
                                egui::ComboBox::from_id_salt("inline_wm_col")
                                    .width(62.0)
                                    .selected_text(&self.simple_extra.watermark_color)
                                    .show_ui(ui, |ui| {
                                        for c in ["white", "yellow", "cyan", "green", "red", "black"] {
                                            if ui.selectable_value(&mut self.simple_extra.watermark_color, c.into(), c).changed() {
                                                wm_changed = true;
                                            }
                                        }
                                    });
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut self.simple_extra.watermark_size)
                                            .range(12..=72)
                                            .suffix("px"),
                                    )
                                    .changed()
                                {
                                    wm_changed = true;
                                }
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut self.simple_extra.watermark_opacity)
                                            .range(10..=100)
                                            .suffix("%"),
                                    )
                                    .changed()
                                {
                                    wm_changed = true;
                                }
                                if !self.simple_extra.watermark_text.is_empty()
                                    && ui.small_button("✕").on_hover_text(if is_vi { "Xóa nhãn" } else { "Clear label" }).clicked()
                                {
                                    self.simple_extra.watermark_text.clear();
                                    wm_changed = true;
                                }
                                if wm_changed {
                                    self.sync_watermark_all();
                                    config::save_config(self.mode, &self.cfg);
                                }
                            });
                        });
                }

                ui.add_space(4.0);

                // Visual Dual-Handle Trim Timeline Controls
                let dur = self.active_duration_sec();
                let (in_s, out_s) = self.active_trim_bounds();

                ui.horizontal(|ui| {
                    let play_btn = egui::Button::new(
                        egui::RichText::new(if self.is_playing { "⏸" } else { "▶" })
                            .strong()
                            .color(egui::Color32::WHITE),
                    )
                    .fill(accent)
                    .min_size(egui::vec2(30.0, 26.0));
                    if ui.add_enabled(!self.items.is_empty(), play_btn).clicked() {
                        self.toggle_playback();
                    }
                    if ui.small_button("⏮").on_hover_text("-1 frame (←)").clicked() {
                        self.stop_playback();
                        self.playhead_sec = (self.playhead_sec - 1.0 / 30.0).max(0.0);
                        self.pending_scrub_fetch = true;
                        self.last_scrub_fetch = Instant::now();
                    }
                    if ui.small_button("⏭").on_hover_text("+1 frame (→)").clicked() {
                        self.stop_playback();
                        self.playhead_sec = (self.playhead_sec + 1.0 / 30.0).min(dur);
                        self.pending_scrub_fetch = true;
                        self.last_scrub_fetch = Instant::now();
                    }
                    let mute_btn = egui::Button::new(
                        egui::RichText::new(if self.preview_muted { "🔇" } else { "🔊" })
                            .size(12.0)
                            .color(if self.preview_muted {
                                egui::Color32::WHITE
                            } else {
                                ui.visuals().text_color()
                            }),
                    )
                    .fill(if self.preview_muted {
                        egui::Color32::from_rgb(220, 38, 38)
                    } else {
                        Self::subtle_fill(theme)
                    });
                    if ui
                        .add(mute_btn)
                        .on_hover_text(if is_vi { "Bật / Tắt tiếng xem trước" } else { "Mute / Unmute preview" })
                        .clicked()
                    {
                        self.toggle_mute();
                    }
                    ui.label(
                        egui::RichText::new(format!(
                            "{} / {}",
                            preview::format_timecode(self.playhead_sec, true),
                            preview::format_timecode(dur, true)
                        ))
                        .monospace()
                        .size(11.0),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let ll = self.simple_extra.lossless_trim || self.video_opt.lossless_trim;
                        let ll_btn = egui::Button::new(
                            egui::RichText::new(if is_vi { "⚡ -c copy" } else { "⚡ Copy" })
                                .size(11.0)
                                .color(if ll { egui::Color32::WHITE } else { ui.visuals().text_color() }),
                        )
                        .fill(if ll {
                            egui::Color32::from_rgb(22, 163, 74)
                        } else {
                            Self::subtle_fill(theme)
                        });
                        if ui.add(ll_btn).clicked() {
                            self.toggle_lossless_trim_all();
                        }

                        if (!self.simple_extra.trim_start.is_empty() || !self.simple_extra.trim_end.is_empty())
                            && ui.small_button(if is_vi { "Bỏ cắt" } else { "Reset" }).clicked()
                        {
                            self.push_undo();
                            self.set_trim_strings(String::new(), String::new());
                        }

                        if ui
                            .small_button(if is_vi { "Đặt cuối [O]" } else { "Out [O]" })
                            .clicked()
                        {
                            self.push_undo();
                            let next_out = self.playhead_sec.max(in_s + 0.1);
                            let s = if self.simple_extra.trim_start.is_empty() {
                                preview::format_timecode(in_s, true)
                            } else {
                                self.simple_extra.trim_start.clone()
                            };
                            self.set_trim_strings(s, preview::format_timecode(next_out, true));
                        }
                        if ui
                            .small_button(if is_vi { "Đặt đầu [I]" } else { "In [I]" })
                            .clicked()
                        {
                            self.push_undo();
                            let next_in = self.playhead_sec.min((out_s - 0.1).max(0.0));
                            let e = self.simple_extra.trim_end.clone();
                            self.set_trim_strings(preview::format_timecode(next_in, true), e);
                        }
                    });
                });

                // Interactive Dual-Handle Scrubber Track
                let (track_rect, track_resp) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 28.0),
                    egui::Sense::click_and_drag(),
                );
                let tp = ui.painter_at(track_rect);
                tp.rect_filled(track_rect, 6.0, egui::Color32::from_rgb(15, 23, 42));
                tp.rect_stroke(track_rect, 6.0, Self::card_stroke(theme));

                let in_x = track_rect.left() + ((in_s / dur) as f32) * track_rect.width();
                let out_x = track_rect.left() + ((out_s / dur) as f32) * track_rect.width();
                let play_x = track_rect.left() + ((self.playhead_sec / dur) as f32) * track_rect.width();

                // Active trim highlight
                let sel_rect = egui::Rect::from_min_max(
                    egui::pos2(in_x, track_rect.top() + 2.0),
                    egui::pos2(out_x.max(in_x + 4.0), track_rect.bottom() - 2.0),
                );
                tp.rect_filled(
                    sel_rect,
                    4.0,
                    egui::Color32::from_rgba_unmultiplied(59, 130, 246, 85),
                );
                tp.rect_stroke(sel_rect, 4.0, egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(96, 165, 250)));

                // Green IN handle & Amber OUT handle
                let in_handle = egui::Rect::from_center_size(
                    egui::pos2(in_x, track_rect.center().y),
                    egui::vec2(10.0, 26.0),
                );
                let out_handle = egui::Rect::from_center_size(
                    egui::pos2(out_x, track_rect.center().y),
                    egui::vec2(10.0, 26.0),
                );
                tp.rect_filled(in_handle, 3.0, egui::Color32::from_rgb(16, 185, 129));
                tp.rect_filled(out_handle, 3.0, egui::Color32::from_rgb(245, 158, 11));

                // White Playhead needle
                tp.line_segment(
                    [
                        egui::pos2(play_x, track_rect.top()),
                        egui::pos2(play_x, track_rect.bottom()),
                    ],
                    egui::Stroke::new(2.0_f32, egui::Color32::WHITE),
                );

                // Pointer interaction on timeline
                if track_resp.drag_started() || track_resp.clicked() {
                    if let Some(pos) = track_resp.interact_pointer_pos() {
                        let d_in = (pos.x - in_x).abs();
                        let d_out = (pos.x - out_x).abs();
                        if d_in <= 11.0 {
                            self.stop_playback();
                            self.push_undo();
                            self.timeline_drag = Some(TimelineDragMode::InHandle);
                        } else if d_out <= 11.0 {
                            self.stop_playback();
                            self.push_undo();
                            self.timeline_drag = Some(TimelineDragMode::OutHandle);
                        } else {
                            self.stop_playback();
                            self.timeline_drag = Some(TimelineDragMode::Playhead);
                            let pct = ((pos.x - track_rect.left()) / track_rect.width().max(1.0))
                                .clamp(0.0, 1.0) as f64;
                            self.playhead_sec = pct * dur;
                            self.pending_scrub_fetch = true;
                            self.last_scrub_fetch = Instant::now();
                        }
                    }
                }
                if track_resp.dragged() {
                    if let (Some(mode), Some(pos)) = (self.timeline_drag, track_resp.interact_pointer_pos()) {
                        let pct = ((pos.x - track_rect.left()) / track_rect.width().max(1.0))
                            .clamp(0.0, 1.0) as f64;
                        let sec = pct * dur;
                        match mode {
                            TimelineDragMode::Playhead => {
                                self.playhead_sec = sec;
                                self.pending_scrub_fetch = true;
                                self.last_scrub_fetch = Instant::now();
                            }
                            TimelineDragMode::InHandle => {
                                let clamped = sec.min((out_s - 0.1).max(0.0));
                                self.playhead_sec = clamped;
                                let end_str = self.simple_extra.trim_end.clone();
                                self.set_trim_strings(preview::format_timecode(clamped, true), end_str);
                                self.pending_scrub_fetch = true;
                                self.last_scrub_fetch = Instant::now();
                            }
                            TimelineDragMode::OutHandle => {
                                let clamped = sec.max(in_s + 0.1);
                                self.playhead_sec = clamped;
                                let start_str = if self.simple_extra.trim_start.is_empty() {
                                    preview::format_timecode(in_s, true)
                                } else {
                                    self.simple_extra.trim_start.clone()
                                };
                                self.set_trim_strings(start_str, preview::format_timecode(clamped, true));
                                self.pending_scrub_fetch = true;
                                self.last_scrub_fetch = Instant::now();
                            }
                        }
                    }
                }
                if track_resp.drag_stopped() {
                    self.timeline_drag = None;
                }

                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "IN: {} · OUT: {} · {}: {}",
                            preview::format_timecode(in_s, true),
                            preview::format_timecode(out_s, true),
                            if is_vi { "Giữ lại" } else { "Span" },
                            preview::format_timecode((out_s - in_s).max(0.0), true)
                        ))
                        .monospace()
                        .size(10.5)
                        .weak(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new("Space: Play · ←/→: Frame · I/O: Trim · Ctrl+Z/Y")
                                .monospace()
                                .size(10.0)
                                .weak(),
                        );
                    });
                });
            });
    }

    fn render_bottom_render_bar(
        &mut self,
        ui: &mut egui::Ui,
        lang: &str,
        theme: AppTheme,
        has_bg: bool,
        has_blocking_err: bool,
    ) {
        let is_vi = lang == "vi";
        egui::Frame::none()
            .fill(Self::card_fill(theme, has_bg))
            .stroke(Self::card_stroke(theme))
            .rounding(egui::Rounding::same(12.0))
            .inner_margin(egui::Margin::symmetric(12.0, 8.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let chk_cnt = self.checked_count();
                    let tot_cnt = self.items.len();
                    let can_start =
                        !self.running && chk_cnt > 0 && self.ffmpeg_found && !has_blocking_err;
                    let btn_label = if tot_cnt > 0 {
                        format!("▶  {} ({chk_cnt}/{tot_cnt})", tr(lang, "start_convert"))
                    } else {
                        format!("▶  {}", tr(lang, "start_convert"))
                    };
                    let start_btn = egui::Button::new(
                        egui::RichText::new(btn_label)
                            .strong()
                            .size(13.5)
                            .color(egui::Color32::WHITE),
                    )
                    .fill(if can_start {
                        egui::Color32::from_rgb(16, 185, 129)
                    } else {
                        egui::Color32::from_rgb(30, 95, 58)
                    })
                    .min_size(egui::vec2(205.0, 38.0));
                    if ui.add_enabled(can_start, start_btn).clicked() {
                        self.start_jobs();
                    }

                    if self.running {
                        let stop_btn = egui::Button::new(
                            egui::RichText::new(format!("■ {}", tr(lang, "stop")))
                                .strong()
                                .color(egui::Color32::WHITE),
                        )
                        .fill(egui::Color32::from_rgb(220, 38, 38))
                        .min_size(egui::vec2(86.0, 38.0));
                        if ui.add(stop_btn).clicked() {
                            self.stop_jobs();
                        }
                    }

                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            let st = if self.status_line.is_empty() {
                                tr(lang, "ready").to_string()
                            } else {
                                self.status_line.clone()
                            };
                            ui.label(egui::RichText::new(st).strong().size(11.5));
                            if !self.speed_label.is_empty() {
                                ui.weak(&self.speed_label);
                            }
                            if self.running && self.progress_pct > 2.0 {
                                if let Some(started) = self.run_started_at {
                                    let el = started.elapsed().as_secs_f64();
                                    let frac = (self.progress_pct as f64 / 100.0).clamp(0.02, 0.999);
                                    let rem = (el * (1.0 - frac) / frac).max(0.0);
                                    let eta_str = preview::format_timecode(rem, false);
                                    ui.label(
                                        egui::RichText::new(if is_vi {
                                            format!("· Còn ~{eta_str}")
                                        } else {
                                            format!("· ETA ~{eta_str}")
                                        })
                                        .monospace()
                                        .size(11.0)
                                        .weak(),
                                    );
                                }
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("Log").clicked() {
                                    self.show_logs_panel = !self.show_logs_panel;
                                }
                                if let Some(ref dir) = self.last_output_dir {
                                    if ui.small_button(if is_vi { "📂 Mở" } else { "📂 Open" }).clicked() {
                                        let _ = open::that(dir);
                                    }
                                }
                            });
                        });
                        ui.add(
                            egui::ProgressBar::new((self.progress_pct / 100.0).clamp(0.0, 1.0))
                                .text(format!("{:.0}%", self.progress_pct))
                                .desired_height(15.0)
                                .animate(self.running),
                        );
                    });
                });

                if self.show_logs_panel {
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("nle_logs_scroll")
                        .max_height(88.0)
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            for line in &self.logs {
                                ui.label(egui::RichText::new(line).monospace().size(10.0));
                            }
                        });
                }
            });
    }

    fn render_right_inspector(
        &mut self,
        ui: &mut egui::Ui,
        lang: &str,
        theme: AppTheme,
        accent: egui::Color32,
    ) {
        let is_vi = lang == "vi";

        // 1. Live Output Size Estimator Compact Strip (checked files only)
        let total_src_bytes: u64 = self.items.iter().filter(|i| i.checked).map(|i| i.size_bytes).sum();
        let src_mb = total_src_bytes as f64 / (1024.0 * 1024.0);
        let dur_opt = self
            .selected_item()
            .and_then(|i| i.media_info.as_ref())
            .and_then(|m| m.duration_sec);
        let est_mb = ffmpeg_engine::estimate_output_size_mb(
            total_src_bytes,
            dur_opt,
            self.cfg.developer_mode,
            self.simple_task,
            self.simple_quality,
            &self.simple_extra,
            &self.video_opt,
        );
        egui::Frame::none()
            .fill(Self::subtle_fill(theme))
            .stroke(Self::card_stroke(theme))
            .rounding(egui::Rounding::same(10.0))
            .inner_margin(egui::Margin::symmetric(10.0, 7.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(if is_vi { "Ước tính đầu ra:" } else { "Est. Output:" })
                            .size(11.5)
                            .weak(),
                    );
                    if src_mb > 0.01 {
                        let pct = (((src_mb - est_mb) / src_mb) * 100.0).round() as i32;
                        let delta_col = if pct >= 0 {
                            egui::Color32::from_rgb(16, 185, 129)
                        } else {
                            egui::Color32::from_rgb(245, 158, 11)
                        };
                        ui.label(
                            egui::RichText::new(format!("{src_mb:.1} MB → ~{est_mb:.1} MB"))
                                .monospace()
                                .strong()
                                .size(12.0),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(if pct >= 0 {
                                    format!("-{pct}%")
                                } else {
                                    format!("+{}%", pct.abs())
                                })
                                .monospace()
                                .strong()
                                .size(11.5)
                                .color(delta_col),
                            );
                        });
                    } else {
                        ui.weak("—");
                    }
                });
            });

        ui.add_space(6.0);

        if !self.cfg.developer_mode {
            // Simple Mode Clean 2-Tab Inspector (Zero vertical cramming!)
            ui.horizontal(|ui| {
                let half = (ui.available_width() - 6.0) * 0.5;
                let enh_cnt = [
                    self.simple_extra.strip_meta,
                    self.simple_extra.loudnorm,
                    self.simple_extra.denoise,
                    self.simple_extra.lossless_trim,
                ]
                .iter()
                .filter(|x| **x)
                .count();
                let tab1_lbl = if is_vi { "Định dạng & Xuất" } else { "Format & Export" };
                let tab2_lbl = if enh_cnt > 0 {
                    format!(
                        "{} ({enh_cnt})",
                        if is_vi { "Âm thanh & Bảo mật" } else { "Audio & Privacy" }
                    )
                } else {
                    (if is_vi { "Âm thanh & Bảo mật" } else { "Audio & Privacy" }).to_string()
                };

                for (t_id, lbl) in [
                    (SimpleInspectorTab::Format, tab1_lbl.to_string()),
                    (SimpleInspectorTab::Enhance, tab2_lbl),
                ] {
                    let active = self.simple_inspector_tab == t_id;
                    let b = egui::Button::new(
                        egui::RichText::new(lbl)
                            .strong()
                            .size(11.5)
                            .color(if active { egui::Color32::WHITE } else { ui.visuals().text_color() }),
                    )
                    .fill(if active { accent } else { Self::subtle_fill(theme) })
                    .min_size(egui::vec2(half, 28.0));
                    if ui.add(b).clicked() {
                        self.simple_inspector_tab = t_id;
                    }
                }
            });
            ui.separator();

            egui::ScrollArea::vertical()
                .id_salt("nle_simple_inspector_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| match self.simple_inspector_tab {
                    SimpleInspectorTab::Format => {
                        let tasks = [
                            (SimpleTask::VideoMp4, if is_vi { "🎬 Video MP4" } else { "🎬 Convert MP4" }),
                            (SimpleTask::ExtractAudio, if is_vi { "🎵 Tách nhạc" } else { "🎵 Extract Audio" }),
                            (SimpleTask::ReplaceBgm, if is_vi { "🎼 Thay nhạc nền" } else { "🎼 Mix / BGM" }),
                            (SimpleTask::MakeGif, if is_vi { "🎞 Tạo GIF mượt" } else { "🎞 Crisp GIF" }),
                            (SimpleTask::CompressChat, if is_vi { "💬 Nén gửi Chat" } else { "💬 Chat 720p" }),
                            (SimpleTask::TargetSize, if is_vi { "🎯 Nén theo MB" } else { "🎯 Target MB" }),
                            (SimpleTask::CompressImage, if is_vi { "🖼 WebP / AVIF" } else { "🖼 WebP / AVIF" }),
                            (SimpleTask::MuteVideo, if is_vi { "🔇 Tắt tiếng" } else { "🔇 Mute Video" }),
                            (SimpleTask::CaptureThumb, if is_vi { "📷 Chụp ảnh bìa" } else { "📷 Thumbnail" }),
                            (SimpleTask::MergeVideos, if is_vi { "🔗 Ghép video" } else { "🔗 Merge Files" }),
                            (SimpleTask::SplitVideo, if is_vi { "✂ Chia đoạn" } else { "✂ Auto-Split" }),
                        ];
                        let half = (ui.available_width() - 6.0) * 0.5;
                        egui::Grid::new("rust_simple_task_grid")
                            .num_columns(2)
                            .spacing([6.0, 6.0])
                            .show(ui, |ui| {
                                for (idx, (task_id, lbl)) in tasks.iter().enumerate() {
                                    let active = self.simple_task == *task_id;
                                    let btn = egui::Button::new(
                                        egui::RichText::new(*lbl)
                                            .size(11.5)
                                            .strong()
                                            .color(if active {
                                                egui::Color32::WHITE
                                            } else {
                                                ui.visuals().text_color()
                                            }),
                                    )
                                    .fill(if active { accent } else { Self::subtle_fill(theme) })
                                    .min_size(egui::vec2(half, 32.0));
                                    if ui.add(btn).clicked() {
                                        self.push_undo();
                                        self.simple_task = *task_id;
                                    }
                                    if idx % 2 == 1 {
                                        ui.end_row();
                                    }
                                }
                            });

                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);

                        // Quality Selector
                        if !matches!(
                            self.simple_task,
                            SimpleTask::TargetSize
                                | SimpleTask::MuteVideo
                                | SimpleTask::CaptureThumb
                                | SimpleTask::MergeVideos
                                | SimpleTask::CompressImage
                                | SimpleTask::ReplaceBgm
                                | SimpleTask::SplitVideo
                        ) {
                            ui.label(egui::RichText::new(tr(lang, "quality")).strong().size(12.0));
                            ui.add_space(3.0);
                            egui::Grid::new("rust_qual_grid")
                                .num_columns(2)
                                .spacing([6.0, 6.0])
                                .show(ui, |ui| {
                                    for (i, (q, k)) in [
                                        (SimpleQuality::Light, "q_light"),
                                        (SimpleQuality::Balanced, "q_balanced"),
                                        (SimpleQuality::High, "q_high"),
                                        (SimpleQuality::LosslessCopy, "q_copy"),
                                    ]
                                    .iter()
                                    .enumerate()
                                    {
                                        let active = self.simple_quality == *q;
                                        let b = egui::Button::new(
                                            egui::RichText::new(tr(lang, k))
                                                .size(11.5)
                                                .color(if active {
                                                    egui::Color32::WHITE
                                                } else {
                                                    ui.visuals().text_color()
                                                }),
                                        )
                                        .fill(if active { accent } else { Self::subtle_fill(theme) })
                                        .min_size(egui::vec2(half, 28.0));
                                        if ui.add(b).clicked() {
                                            self.push_undo();
                                            self.simple_quality = *q;
                                        }
                                        if i % 2 == 1 {
                                            ui.end_row();
                                        }
                                    }
                                });
                        }

                        // Contextual Inputs
                        if self.simple_task == SimpleTask::TargetSize {
                            ui.label(egui::RichText::new(tr(lang, "target_mb")).strong().size(12.0));
                            ui.horizontal(|ui| {
                                for mb in [8u32, 10, 25, 50] {
                                    if ui
                                        .selectable_label(self.simple_extra.target_mb == mb, format!("{mb} MB"))
                                        .clicked()
                                    {
                                        self.simple_extra.target_mb = mb;
                                    }
                                }
                                ui.add(egui::DragValue::new(&mut self.simple_extra.target_mb).range(1..=4000));
                            });
                        } else if self.simple_task == SimpleTask::CompressImage {
                            ui.horizontal(|ui| {
                                for fmt in ["webp", "avif", "jpg", "png"] {
                                    if ui
                                        .selectable_label(
                                            self.simple_extra.image_format == fmt,
                                            fmt.to_uppercase(),
                                        )
                                        .clicked()
                                    {
                                        self.simple_extra.image_format = fmt.to_string();
                                    }
                                }
                            });
                            ui.add(
                                egui::Slider::new(&mut self.simple_extra.image_quality, 20..=100)
                                    .text(if is_vi { "Chất lượng ảnh %" } else { "Quality %" }),
                            );
                        } else if self.simple_task == SimpleTask::ReplaceBgm {
                            ui.horizontal(|ui| {
                                if ui.button(if is_vi { "Chọn nhạc nền..." } else { "Pick BGM..." }).clicked() {
                                    if let Some(p) = rfd::FileDialog::new()
                                        .add_filter("Audio", &["mp3", "wav", "m4a", "aac", "flac", "ogg"])
                                        .pick_file()
                                    {
                                        self.simple_extra.bgm_path = p.to_string_lossy().into_owned();
                                    }
                                }
                                ui.label(
                                    egui::RichText::new(
                                        Path::new(&self.simple_extra.bgm_path)
                                            .file_name()
                                            .and_then(|s| s.to_str())
                                            .unwrap_or("—"),
                                    )
                                    .weak()
                                    .size(11.0),
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.radio_value(
                                    &mut self.simple_extra.bgm_mix,
                                    false,
                                    if is_vi { "Thay nhạc gốc" } else { "Replace" },
                                );
                                ui.radio_value(
                                    &mut self.simple_extra.bgm_mix,
                                    true,
                                    if is_vi { "Trộn nhạc nền" } else { "Mix" },
                                );
                            });
                            if self.simple_extra.bgm_mix {
                                ui.add(
                                    egui::Slider::new(&mut self.simple_extra.bgm_vol_pct, 10..=150)
                                        .text(if is_vi { "Âm lượng %" } else { "BGM %" }),
                                );
                            }
                        } else if self.simple_task == SimpleTask::CaptureThumb {
                            ui.horizontal(|ui| {
                                ui.label(if is_vi { "Thời điểm:" } else { "Timestamp:" });
                                ui.text_edit_singleline(&mut self.simple_extra.thumb_time);
                            });
                        } else if self.simple_task == SimpleTask::SplitVideo {
                            ui.label(
                                egui::RichText::new(if is_vi {
                                    "Chia nhỏ không giảm chất lượng (-f segment -c copy)"
                                } else {
                                    "Lossless Auto-Split (-f segment -c copy)"
                                })
                                .strong()
                                .size(11.5),
                            );
                            ui.horizontal(|ui| {
                                for sec in [30u32, 60, 120, 300] {
                                    if ui
                                        .selectable_label(self.simple_extra.split_segment_sec == sec, format!("{sec}s"))
                                        .clicked()
                                    {
                                        self.simple_extra.split_segment_sec = sec;
                                    }
                                }
                                ui.add(
                                    egui::DragValue::new(&mut self.simple_extra.split_segment_sec)
                                        .range(5..=3600)
                                        .suffix("s"),
                                );
                            });
                        } else if self.simple_task == SimpleTask::VideoMp4 {
                            ui.add_space(4.0);
                            if ui
                                .checkbox(
                                    &mut self.simple_extra.reframe_9x16_blur,
                                    if is_vi {
                                        "📱 Dọc 9:16 nền mờ điện ảnh (TikTok/Reels)"
                                    } else {
                                        "📱 9:16 Cinematic Blurred Pillar-Box"
                                    },
                                )
                                .changed()
                                && self.simple_extra.reframe_9x16_blur
                            {
                                self.simple_extra.lossless_trim = false;
                            }
                        }
                    }
                    SimpleInspectorTab::Enhance => {
                        ui.label(
                            egui::RichText::new(if is_vi {
                                "Xử lý 1 chạm (Âm thanh & Bảo mật)"
                            } else {
                                "1-Click Audio & Privacy Tools"
                            })
                            .strong()
                            .size(12.0),
                        );
                        ui.add_space(4.0);

                        if ui
                            .checkbox(
                                &mut self.simple_extra.strip_meta,
                                if is_vi {
                                    "🛡 Xóa sạch dữ liệu ẩn (-map_metadata -1)\nQuét sạch GPS, tên máy, ngày giờ"
                                } else {
                                    "🛡 Strip Hidden Metadata (-map_metadata -1)"
                                },
                            )
                            .changed()
                        {
                            self.video_opt.strip_meta = self.simple_extra.strip_meta;
                        }
                        ui.add_space(4.0);
                        if ui
                            .checkbox(
                                &mut self.simple_extra.loudnorm,
                                if is_vi {
                                    "🔊 Cân bằng âm lượng (loudnorm)\nĐều âm lượng chuẩn -16 LUFS"
                                } else {
                                    "🔊 Normalize Volume (loudnorm)"
                                },
                            )
                            .changed()
                        {
                            self.video_opt.loudnorm = self.simple_extra.loudnorm;
                            if self.simple_extra.loudnorm {
                                self.simple_extra.lossless_trim = false;
                                self.video_opt.lossless_trim = false;
                            }
                        }
                        ui.add_space(4.0);
                        if ui
                            .checkbox(
                                &mut self.simple_extra.denoise,
                                if is_vi {
                                    "🎙 Lọc ồn nền cơ bản (afftdn)\nGiảm tiếng rè, tiếng quạt gió"
                                } else {
                                    "🎙 Background Denoise (afftdn)"
                                },
                            )
                            .changed()
                        {
                            self.video_opt.denoise = self.simple_extra.denoise;
                            if self.simple_extra.denoise {
                                self.simple_extra.lossless_trim = false;
                                self.video_opt.lossless_trim = false;
                            }
                        }
                        ui.add_space(4.0);
                        if ui
                            .checkbox(
                                &mut self.simple_extra.lossless_trim,
                                if is_vi {
                                    "⚡ Cắt siêu tốc không giảm chất lượng (-c copy)"
                                } else {
                                    "⚡ Lossless Stream-Copy Trim (-c copy)"
                                },
                            )
                            .changed()
                        {
                            self.video_opt.lossless_trim = self.simple_extra.lossless_trim;
                            if self.simple_extra.lossless_trim {
                                self.simple_extra.loudnorm = false;
                                self.simple_extra.denoise = false;
                                self.video_opt.loudnorm = false;
                                self.video_opt.denoise = false;
                            }
                        }

                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(if is_vi { "🎨 Chỉnh màu nhanh" } else { "🎨 Color Grading" })
                                    .strong()
                                    .size(11.5),
                            );
                            let eq_active = self.simple_extra.brightness.abs() > 0.01
                                || (self.simple_extra.contrast - 1.0).abs() > 0.01
                                || (self.simple_extra.saturation - 1.0).abs() > 0.01;
                            if eq_active && ui.small_button("Reset").clicked() {
                                self.simple_extra.brightness = 0.0;
                                self.simple_extra.contrast = 1.0;
                                self.simple_extra.saturation = 1.0;
                                self.video_opt.brightness = 0.0;
                                self.video_opt.contrast = 1.0;
                                self.video_opt.saturation = 1.0;
                            }
                        });
                        if ui
                            .add(
                                egui::Slider::new(&mut self.simple_extra.brightness, -0.4..=0.4)
                                    .text(if is_vi { "Độ sáng" } else { "Bright" }),
                            )
                            .changed()
                        {
                            self.video_opt.brightness = self.simple_extra.brightness;
                        }
                        if ui
                            .add(
                                egui::Slider::new(&mut self.simple_extra.contrast, 0.5..=1.8)
                                    .text(if is_vi { "Tương phản" } else { "Contrast" }),
                            )
                            .changed()
                        {
                            self.video_opt.contrast = self.simple_extra.contrast;
                        }
                        if ui
                            .add(
                                egui::Slider::new(&mut self.simple_extra.saturation, 0.0..=2.0)
                                    .text(if is_vi { "Bão hòa" } else { "Saturate" }),
                            )
                            .changed()
                        {
                            self.video_opt.saturation = self.simple_extra.saturation;
                        }

                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(if is_vi { "🏷 Chữ đóng dấu (Watermark)" } else { "🏷 Text Watermark" })
                                .strong()
                                .size(11.5),
                        );
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut self.simple_extra.watermark_text)
                                    .desired_width(ui.available_width())
                                    .hint_text(if is_vi { "Nhập chữ gắn nhãn..." } else { "Type watermark label..." }),
                            )
                            .changed()
                        {
                            self.sync_watermark_all();
                        }
                    }
                });
        } else {
            // Developer Mode Compact Tabbed Inspector
            ui.horizontal_wrapped(|ui| {
                for (tab, lbl) in [
                    (DevTab::Video, "Video"),
                    (DevTab::Audio, "Audio"),
                    (DevTab::Gif, "GIF"),
                    (DevTab::Merge, if is_vi { "Ghép" } else { "Merge" }),
                    (DevTab::SubWm, "Sub/WM"),
                    (DevTab::Custom, "CLI"),
                ] {
                    let active = self.dev_tab == tab;
                    let b = egui::Button::new(
                        egui::RichText::new(lbl)
                            .size(11.5)
                            .strong()
                            .color(if active { egui::Color32::WHITE } else { ui.visuals().text_color() }),
                    )
                    .fill(if active { accent } else { Self::subtle_fill(theme) });
                    if ui.add(b).clicked() {
                        self.dev_tab = tab;
                    }
                }
            });
            ui.separator();

            egui::ScrollArea::vertical()
                .id_salt("nle_dev_inspector_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    match self.dev_tab {
                        DevTab::Video => {
                            egui::Grid::new("dev_vid_grid").num_columns(2).spacing([6.0, 6.0]).show(ui, |ui| {
                                ui.label("Format:");
                                egui::ComboBox::from_id_salt("dv_fmt")
                                    .selected_text(&self.video_opt.format)
                                    .show_ui(ui, |ui| {
                                        for f in ["mp4", "mkv", "mov", "webm", "avi", "ts", "flv"] {
                                            ui.selectable_value(&mut self.video_opt.format, f.into(), f);
                                        }
                                    });
                                ui.end_row();

                                ui.label("Video Codec:");
                                egui::ComboBox::from_id_salt("dv_vc")
                                    .selected_text(&self.video_opt.vcodec)
                                    .show_ui(ui, |ui| {
                                        for c in ["libx264", "libx265", "libvpx-vp9", "libsvtav1", "prores_ks", "auto", "copy"] {
                                            ui.selectable_value(&mut self.video_opt.vcodec, c.into(), c);
                                        }
                                    });
                                ui.end_row();

                                ui.label("Audio Codec:");
                                egui::ComboBox::from_id_salt("dv_ac")
                                    .selected_text(&self.video_opt.acodec)
                                    .show_ui(ui, |ui| {
                                        for c in ["aac", "libopus", "libmp3lame", "flac", "auto", "copy", "none"] {
                                            ui.selectable_value(&mut self.video_opt.acodec, c.into(), c);
                                        }
                                    });
                                ui.end_row();

                                ui.label("GPU Accel:");
                                let gpu_labels = ["Auto", "CPU", "NVENC", "QSV", "AMF"];
                                egui::ComboBox::from_id_salt("dv_gpu")
                                    .selected_text(gpu_labels[self.video_opt.gpu_mode.min(4)])
                                    .show_ui(ui, |ui| {
                                        for (i, l) in gpu_labels.iter().enumerate() {
                                            ui.selectable_value(&mut self.video_opt.gpu_mode, i, *l);
                                        }
                                    });
                                ui.end_row();

                                ui.label("Preset:");
                                egui::ComboBox::from_id_salt("dv_preset")
                                    .selected_text(&self.video_opt.preset)
                                    .show_ui(ui, |ui| {
                                        for p in ["ultrafast", "veryfast", "fast", "medium", "slow", "veryslow"] {
                                            ui.selectable_value(&mut self.video_opt.preset, p.into(), p);
                                        }
                                    });
                                ui.end_row();

                                ui.label("CRF:");
                                ui.add(egui::Slider::new(&mut self.video_opt.crf, 12..=36));
                                ui.end_row();

                                ui.label("V.Bitrate:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.video_opt.vbitrate)
                                        .hint_text("auto (CRF) or 3500k"),
                                );
                                ui.end_row();

                                ui.label("A.Bitrate:");
                                egui::ComboBox::from_id_salt("dv_abr")
                                    .selected_text(&self.video_opt.abitrate)
                                    .show_ui(ui, |ui| {
                                        for b in ["96k", "128k", "192k", "256k", "320k"] {
                                            ui.selectable_value(&mut self.video_opt.abitrate, b.into(), b);
                                        }
                                    });
                                ui.end_row();

                                ui.label("Resolution:");
                                let res_labels = ["Gốc", "4K", "1440p", "1080p", "720p", "480p", "360p", "Custom"];
                                egui::ComboBox::from_id_salt("dv_res")
                                    .selected_text(res_labels[self.video_opt.resolution.min(7)])
                                    .show_ui(ui, |ui| {
                                        for (i, l) in res_labels.iter().enumerate() {
                                            ui.selectable_value(&mut self.video_opt.resolution, i, *l);
                                        }
                                    });
                                ui.end_row();

                                if self.video_opt.resolution == 7 {
                                    ui.label("Custom WxH:");
                                    ui.text_edit_singleline(&mut self.video_opt.custom_res);
                                    ui.end_row();
                                }

                                ui.label("FPS:");
                                ui.add(egui::TextEdit::singleline(&mut self.video_opt.fps).hint_text("orig or 30/60"));
                                ui.end_row();

                                ui.label("Crop:");
                                ui.add(egui::TextEdit::singleline(&mut self.video_opt.crop).hint_text("w:h:x:y"));
                                ui.end_row();
                            });
                            ui.add_space(4.0);
                            ui.checkbox(&mut self.video_opt.yuv420p, "Pixel Format yuv420p (Max Compat)");
                            ui.checkbox(&mut self.video_opt.faststart, "MP4 Faststart (+moov atom)");
                            ui.checkbox(&mut self.video_opt.keep_subs, "Keep Subtitles (0:s?)");
                            ui.checkbox(&mut self.video_opt.strip_meta, "Strip Metadata (-map_metadata -1)");
                            ui.checkbox(&mut self.video_opt.loudnorm, "Loudnorm (-16 LUFS)");
                            ui.checkbox(&mut self.video_opt.denoise, "Denoise (afftdn)");
                            ui.checkbox(&mut self.video_opt.lossless_trim, "Lossless Trim (-c copy)");
                        }
                        DevTab::Audio => {
                            egui::Grid::new("dev_aud_grid").num_columns(2).spacing([6.0, 6.0]).show(ui, |ui| {
                                ui.label("Format:");
                                egui::ComboBox::from_id_salt("da_fmt")
                                    .selected_text(&self.audio_opt.format)
                                    .show_ui(ui, |ui| {
                                        for f in ["mp3", "aac", "m4a", "flac", "wav", "opus", "ogg"] {
                                            ui.selectable_value(&mut self.audio_opt.format, f.into(), f);
                                        }
                                    });
                                ui.end_row();
                                ui.label("Bitrate:");
                                egui::ComboBox::from_id_salt("da_br")
                                    .selected_text(&self.audio_opt.bitrate)
                                    .show_ui(ui, |ui| {
                                        for b in ["96k", "128k", "192k", "256k", "320k"] {
                                            ui.selectable_value(&mut self.audio_opt.bitrate, b.into(), b);
                                        }
                                    });
                                ui.end_row();
                                ui.label("Sample Rate:");
                                let sr_lbl = if self.audio_opt.sample_rate.is_empty() {
                                    "Original"
                                } else {
                                    self.audio_opt.sample_rate.as_str()
                                };
                                egui::ComboBox::from_id_salt("da_sr")
                                    .selected_text(sr_lbl)
                                    .show_ui(ui, |ui| {
                                        for (val, lbl) in [("", "Original"), ("44100", "44100 Hz"), ("48000", "48000 Hz"), ("96000", "96000 Hz")] {
                                            ui.selectable_value(&mut self.audio_opt.sample_rate, val.into(), lbl);
                                        }
                                    });
                                ui.end_row();
                                ui.label("Channels:");
                                let ch_labels = ["Original", "Mono (1ch)", "Stereo (2ch)", "5.1 Surround"];
                                egui::ComboBox::from_id_salt("da_ch")
                                    .selected_text(ch_labels[self.audio_opt.channels.min(3)])
                                    .show_ui(ui, |ui| {
                                        for (i, l) in ch_labels.iter().enumerate() {
                                            ui.selectable_value(&mut self.audio_opt.channels, i, *l);
                                        }
                                    });
                                ui.end_row();
                                ui.label("Volume %:");
                                ui.add(egui::Slider::new(&mut self.audio_opt.volume_pct, 20..=250));
                                ui.end_row();
                                ui.label("Fade In / Out (s):");
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut self.audio_opt.fade_in_sec).range(0..=30).prefix("In "));
                                    ui.add(egui::DragValue::new(&mut self.audio_opt.fade_out_sec).range(0..=30).prefix("Out "));
                                });
                                ui.end_row();
                            });
                            ui.checkbox(&mut self.audio_opt.loudnorm, "Loudnorm (-16 LUFS)");
                            ui.checkbox(&mut self.audio_opt.denoise, "Denoise (afftdn)");
                            ui.checkbox(&mut self.audio_opt.strip_meta, "Strip Metadata");
                        }
                        DevTab::Gif => {
                            ui.horizontal(|ui| {
                                ui.radio_value(&mut self.gif_opt.mode, 0, "GIF");
                                ui.radio_value(&mut self.gif_opt.mode, 1, "Frames");
                                ui.radio_value(&mut self.gif_opt.mode, 2, if is_vi { "1 Ảnh" } else { "Single" });
                            });
                            ui.horizontal(|ui| {
                                ui.label(if is_vi { "Bắt đầu:" } else { "Start:" });
                                ui.add(egui::TextEdit::singleline(&mut self.gif_opt.start).hint_text("00:00:00"));
                            });
                            if self.gif_opt.mode != 2 {
                                ui.add(egui::Slider::new(&mut self.gif_opt.fps, 5..=30).text("FPS"));
                                ui.add(egui::Slider::new(&mut self.gif_opt.duration, 1..=30).text("Duration s"));
                            }
                            ui.add(egui::Slider::new(&mut self.gif_opt.width, 200..=1280).text("Width px"));
                            if self.gif_opt.mode == 0 {
                                ui.checkbox(&mut self.gif_opt.hq_palette, "HQ Anti-Banding Palette + Dither");
                            } else {
                                ui.horizontal(|ui| {
                                    ui.label("Image:");
                                    for fmt in ["png", "jpg", "webp"] {
                                        ui.selectable_value(&mut self.gif_opt.image_format, fmt.into(), fmt.to_uppercase());
                                    }
                                });
                            }
                        }
                        DevTab::Merge => {
                            ui.label(if is_vi {
                                "Ghép tất cả tệp theo thứ tự trong Kho Media."
                            } else {
                                "Concatenates all files in Media Pool order."
                            });
                            ui.horizontal(|ui| {
                                ui.label("Format:");
                                egui::ComboBox::from_id_salt("dm_fmt")
                                    .selected_text(&self.merge_opt.format)
                                    .show_ui(ui, |ui| {
                                        for f in ["mp4", "mkv", "mov", "mp3", "m4a", "wav", "flac"] {
                                            ui.selectable_value(&mut self.merge_opt.format, f.into(), f);
                                        }
                                    });
                            });
                            ui.checkbox(
                                &mut self.merge_opt.reencode,
                                if is_vi { "Re-encode (An toàn nếu khác định dạng)" } else { "Re-encode (Safe for mixed formats)" },
                            );
                        }
                        DevTab::SubWm => {
                            ui.horizontal(|ui| {
                                ui.radio_value(&mut self.sub_opt.sub_mode, 0, "Off");
                                ui.radio_value(&mut self.sub_opt.sub_mode, 1, "Hardsub");
                                ui.radio_value(&mut self.sub_opt.sub_mode, 2, "Softsub");
                            });
                            if self.sub_opt.sub_mode > 0 {
                                ui.horizontal(|ui| {
                                    if ui.small_button("Chọn .srt/.ass").clicked() {
                                        if let Some(p) = rfd::FileDialog::new()
                                            .add_filter("Subtitle", &["srt", "ass", "vtt"])
                                            .pick_file()
                                        {
                                            self.sub_opt.sub_path = p.to_string_lossy().into_owned();
                                        }
                                    }
                                    ui.text_edit_singleline(&mut self.sub_opt.sub_path);
                                });
                                if self.sub_opt.sub_mode == 1 {
                                    ui.add(egui::Slider::new(&mut self.sub_opt.sub_size, 12..=48).text("Sub Size"));
                                }
                            }
                            ui.separator();
                            ui.checkbox(&mut self.sub_opt.txt_enabled, "Text Watermark");
                            if self.sub_opt.txt_enabled {
                                let mut sub_wm_changed = false;
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(&mut self.sub_opt.txt_content)
                                            .hint_text(if is_vi { "Nhập chữ gắn nhãn..." } else { "Type watermark text..." }),
                                    )
                                    .changed()
                                {
                                    sub_wm_changed = true;
                                }
                                let pos_lbls = ["Top-L", "Top-R", "Bot-L", "Bot-R", "Center"];
                                ui.horizontal(|ui| {
                                    egui::ComboBox::from_id_salt("sw_tpos")
                                        .selected_text(pos_lbls[self.sub_opt.txt_pos.min(4)])
                                        .show_ui(ui, |ui| {
                                            for (i, l) in pos_lbls.iter().enumerate() {
                                                if ui.selectable_value(&mut self.sub_opt.txt_pos, i, *l).changed() {
                                                    sub_wm_changed = true;
                                                }
                                            }
                                        });
                                    egui::ComboBox::from_id_salt("sw_tcol")
                                        .selected_text(&self.sub_opt.txt_color)
                                        .show_ui(ui, |ui| {
                                            for c in ["white", "yellow", "cyan", "green", "black", "red"] {
                                                if ui.selectable_value(&mut self.sub_opt.txt_color, c.into(), c).changed() {
                                                    sub_wm_changed = true;
                                                }
                                            }
                                        });
                                });
                                if ui.add(egui::Slider::new(&mut self.sub_opt.txt_size, 14..=72).text("Font px")).changed() {
                                    sub_wm_changed = true;
                                }
                                if sub_wm_changed {
                                    self.simple_extra.watermark_text = self.sub_opt.txt_content.clone();
                                    self.simple_extra.watermark_pos = self.sub_opt.txt_pos;
                                    self.simple_extra.watermark_size = self.sub_opt.txt_size;
                                    self.simple_extra.watermark_color = self.sub_opt.txt_color.clone();
                                    self.sync_watermark_all();
                                }
                            }
                            ui.checkbox(&mut self.sub_opt.img_enabled, "Image Logo Watermark");
                            if self.sub_opt.img_enabled {
                                ui.horizontal(|ui| {
                                    if ui.small_button("Logo PNG").clicked() {
                                        if let Some(p) = rfd::FileDialog::new()
                                            .add_filter("Image", &["png", "jpg", "webp"])
                                            .pick_file()
                                        {
                                            self.sub_opt.img_path = p.to_string_lossy().into_owned();
                                        }
                                    }
                                    ui.text_edit_singleline(&mut self.sub_opt.img_path);
                                });
                                let pos_lbls = ["Top-L", "Top-R", "Bot-L", "Bot-R", "Center"];
                                egui::ComboBox::from_id_salt("sw_ipos")
                                    .selected_text(pos_lbls[self.sub_opt.img_pos.min(4)])
                                    .show_ui(ui, |ui| {
                                        for (i, l) in pos_lbls.iter().enumerate() {
                                            ui.selectable_value(&mut self.sub_opt.img_pos, i, *l);
                                        }
                                    });
                                ui.add(egui::Slider::new(&mut self.sub_opt.img_width, 40..=640).text("Logo px"));
                                ui.add(egui::Slider::new(&mut self.sub_opt.img_opacity, 10..=100).text("Opacity %"));
                            }
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label("Format:");
                                egui::ComboBox::from_id_salt("sw_fmt")
                                    .selected_text(&self.sub_opt.format)
                                    .show_ui(ui, |ui| {
                                        for f in ["mp4", "mkv", "mov"] {
                                            ui.selectable_value(&mut self.sub_opt.format, f.into(), f);
                                        }
                                    });
                                ui.add(egui::DragValue::new(&mut self.sub_opt.crf).range(14..=32).prefix("CRF "));
                            });
                        }
                        DevTab::Custom => {
                            ui.label("FFmpeg Template ({in} / {out}):");
                            ui.add(
                                egui::TextEdit::multiline(&mut self.custom_args)
                                    .code_editor()
                                    .desired_rows(4)
                                    .desired_width(ui.available_width()),
                            );
                            ui.horizontal(|ui| {
                                ui.label("Ext:");
                                ui.text_edit_singleline(&mut self.custom_ext);
                            });
                        }
                    }

                    ui.add_space(8.0);
                    ui.separator();
                    let cmd = self.build_preview_command();
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("FFmpeg CLI:").strong().size(11.0));
                        if ui.small_button("Copy").clicked() {
                            ui.output_mut(|o| o.copied_text = cmd.clone());
                            self.show_toast("✓ Copied CLI");
                        }
                    });
                    egui::Frame::none()
                        .fill(Self::subtle_fill(theme))
                        .rounding(egui::Rounding::same(6.0))
                        .inner_margin(egui::Margin::same(6.0))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(cmd).monospace().size(10.0));
                        });
                });
        }
    }

    fn render_media_info_modal(&mut self, ctx: &egui::Context, lang: &str) {
        let Some(idx) = self.inspected_item_idx else {
            return;
        };
        let Some(item) = self.items.get(idx).cloned() else {
            self.inspected_item_idx = None;
            return;
        };
        let is_vi = lang == "vi";
        let mut open = true;
        egui::Window::new(if is_vi {
            "ℹ Thông tin chi tiết Media (FFprobe)"
        } else {
            "ℹ Detailed Media Info (FFprobe)"
        })
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_width(500.0)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            let name = item
                .path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("file");
            let mb = item.size_bytes as f64 / (1024.0 * 1024.0);
            egui::Grid::new("media_info_tbl")
                .num_columns(2)
                .striped(true)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    ui.strong(if is_vi { "Tên tệp" } else { "File Name" });
                    ui.label(name);
                    ui.end_row();
                    ui.strong(if is_vi { "Dung lượng" } else { "Size" });
                    ui.label(format!("{mb:.2} MB ({} bytes)", item.size_bytes));
                    ui.end_row();
                    if let Some(ref m) = item.media_info {
                        ui.strong("Container");
                        ui.label(&m.container_format);
                        ui.end_row();
                        ui.strong(if is_vi { "Thời lượng" } else { "Duration" });
                        ui.label(
                            m.duration_sec
                                .map(|d| preview::format_timecode(d, true))
                                .unwrap_or_else(|| "—".into()),
                        );
                        ui.end_row();
                        ui.strong(if is_vi { "Độ phân giải" } else { "Resolution" });
                        let res_txt = match (m.width, m.height) {
                            (Some(w), Some(h)) if w > 0 && h > 0 => format!("{w} × {h} px"),
                            _ => "—".to_string(),
                        };
                        ui.label(res_txt);
                        ui.end_row();
                        ui.strong("Video Codec / FPS / PixFmt");
                        let pf = if m.pix_fmt.is_empty() { "—" } else { m.pix_fmt.as_str() };
                        ui.label(format!("{} · {} · {pf}", m.vcodec.to_uppercase(), m.fps));
                        ui.end_row();
                        ui.strong("Bitrate");
                        let tbr = m
                            .bitrate_kbps
                            .map(|b| format!("{b} kbps"))
                            .unwrap_or_else(|| "—".into());
                        ui.label(tbr);
                        ui.end_row();
                        ui.strong("Audio Codec / Bitrate");
                        let abr = m
                            .audio_bitrate_kbps
                            .map(|b| format!("{b} kbps"))
                            .unwrap_or_else(|| "—".into());
                        ui.label(format!("{} · {abr}", m.acodec.to_uppercase()));
                        ui.end_row();
                        ui.strong("Sample Rate / Channels");
                        let sr = m
                            .sample_rate_hz
                            .map(|v| format!("{v} Hz"))
                            .unwrap_or_else(|| "—".into());
                        let ch = m
                            .channels
                            .map(|c| format!("{c} ch"))
                            .unwrap_or_else(|| "—".into());
                        ui.label(format!("{sr} · {ch}"));
                        ui.end_row();
                    }
                });
            ui.add_space(10.0);
            if ui.button(if is_vi { "Đóng" } else { "Close" }).clicked() {
                self.inspected_item_idx = None;
            }
        });
        if !open {
            self.inspected_item_idx = None;
        }
    }

    fn render_settings_modal(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let lang = self.draft_cfg.lang.clone();
        let is_vi = lang == "vi";
        let theme = self.draft_cfg.theme;
        let accent = Self::accent_color(theme);
        let mut close_discard = false;
        let mut save_and_close = false;

        egui::Window::new(format!("⚙ {} — v{APP_VERSION}", tr(&lang, "settings")))
            .collapsible(false)
            .resizable(true)
            .default_size([840.0, 560.0])
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (t_id, lbl) in [
                        (SettingsTab::General, tr(&lang, "tab_general")),
                        (SettingsTab::Appearance, if is_vi { "Giao diện & Demo" } else { "Appearance & Demo" }),
                        (SettingsTab::System, if is_vi { "FFmpeg, Eco CPU & Khay" } else { "FFmpeg, Eco & Tray" }),
                        (SettingsTab::About, if is_vi { "Cập nhật & Tác giả" } else { "Updates & Author" }),
                    ] {
                        let active = self.settings_tab == t_id;
                        let b = egui::Button::new(
                            egui::RichText::new(lbl)
                                .strong()
                                .color(if active { egui::Color32::WHITE } else { ui.visuals().text_color() }),
                        )
                        .fill(if active { accent } else { Self::subtle_fill(theme) });
                        if ui.add(b).clicked() {
                            self.settings_tab = t_id;
                        }
                    }
                });
                ui.separator();

                let max_body_h = (ctx.screen_rect().height() - 185.0).clamp(220.0, 420.0);
                egui::ScrollArea::vertical()
                    .id_salt("settings_body_scroll")
                    .max_height(max_body_h)
                    .show(ui, |ui| match self.settings_tab {
                        SettingsTab::General => {
                            ui.horizontal(|ui| {
                                ui.strong(tr(&lang, "language"));
                                egui::ComboBox::from_id_salt("st_lang")
                                    .selected_text(
                                        LANGUAGES
                                            .iter()
                                            .find(|(c, _)| *c == self.draft_cfg.lang)
                                            .map(|(_, l)| *l)
                                            .unwrap_or("Tiếng Việt"),
                                    )
                                    .show_ui(ui, |ui| {
                                        for (code, label) in LANGUAGES {
                                            ui.selectable_value(
                                                &mut self.draft_cfg.lang,
                                                (*code).to_string(),
                                                *label,
                                            );
                                        }
                                    });
                            });
                            ui.add_space(6.0);
                            ui.checkbox(
                                &mut self.draft_cfg.developer_mode,
                                format!("{} (Full FFmpeg Pro Controls)", tr(&lang, "dev_mode")),
                            );
                            ui.checkbox(&mut self.draft_cfg.overwrite, tr(&lang, "overwrite"));
                            ui.checkbox(&mut self.draft_cfg.open_folder_done, tr(&lang, "open_folder_done"));
                            ui.checkbox(&mut self.draft_cfg.play_sound, tr(&lang, "play_sound"));
                            ui.checkbox(&mut self.draft_cfg.shutdown_done, tr(&lang, "shutdown_done"));
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.strong(if is_vi { "GPU mặc định:" } else { "Default GPU:" });
                                let gpu_opts = ["Auto", "CPU", "NVENC", "QSV", "AMF"];
                                egui::ComboBox::from_id_salt("st_gpu")
                                    .selected_text(gpu_opts[self.draft_cfg.default_gpu_accel.min(4)])
                                    .show_ui(ui, |ui| {
                                        for (i, lbl) in gpu_opts.iter().enumerate() {
                                            ui.selectable_value(&mut self.draft_cfg.default_gpu_accel, i, *lbl);
                                        }
                                    });
                            });
                            ui.horizontal(|ui| {
                                ui.strong(if is_vi { "Khôi phục hàng đợi:" } else { "Queue Resume:" });
                                ui.radio_value(&mut self.draft_cfg.resume_policy, ResumePolicy::Auto, "Auto");
                                ui.radio_value(&mut self.draft_cfg.resume_policy, ResumePolicy::Ask, if is_vi { "Hỏi" } else { "Ask" });
                                ui.radio_value(&mut self.draft_cfg.resume_policy, ResumePolicy::Off, "Off");
                            });
                        }
                        SettingsTab::Appearance => {
                            ui.columns(2, |cols| {
                                // Left: Controls
                                cols[0].strong(tr(&lang, "theme"));
                                cols[0].horizontal_wrapped(|ui| {
                                    for (th, lbl) in [
                                        (AppTheme::Dark, "Tối (Dark)"),
                                        (AppTheme::Light, "Sáng (Light)"),
                                        (AppTheme::Ocean, "Đại dương"),
                                        (AppTheme::Sakura, "Anh đào"),
                                    ] {
                                        ui.radio_value(&mut self.draft_cfg.theme, th, lbl);
                                    }
                                });
                                cols[0].add_space(8.0);
                                cols[0].strong(tr(&lang, "wallpaper"));
                                cols[0].horizontal(|ui| {
                                    if ui.button(tr(&lang, "choose_wallpaper")).clicked() {
                                        if let Some(p) = rfd::FileDialog::new()
                                            .add_filter("Image", &["png", "jpg", "jpeg", "webp"])
                                            .pick_file()
                                        {
                                            self.draft_cfg.bg_image_path = p.to_string_lossy().into_owned();
                                        }
                                    }
                                    if !self.draft_cfg.bg_image_path.is_empty()
                                        && ui.button(tr(&lang, "clear_wallpaper")).clicked()
                                    {
                                        self.draft_cfg.bg_image_path.clear();
                                    }
                                });
                                cols[0].add_space(6.0);
                                cols[0].add(
                                    egui::Slider::new(&mut self.draft_cfg.bg_dim_opacity, 0.0..=0.85)
                                        .text(if is_vi { "Độ tối lớp phủ" } else { "Overlay Dim" }),
                                );
                                cols[0].add(
                                    egui::Slider::new(&mut self.draft_cfg.bg_blur_px, 0.0..=24.0)
                                        .text(if is_vi { "Độ mờ nền (Blur)" } else { "Blur px" }),
                                );

                                // Right: Live Before / After Demo Preview Card
                                cols[1].strong(if is_vi {
                                    "Demo Trước & Sau thay đổi (Trực tiếp)"
                                } else {
                                    "Live Before / After Demo"
                                });
                                let (rect, resp) = cols[1].allocate_exact_size(
                                    egui::vec2(cols[1].available_width(), 190.0),
                                    egui::Sense::click_and_drag(),
                                );
                                if resp.dragged() || resp.clicked() {
                                    if let Some(pos) = resp.interact_pointer_pos() {
                                        self.settings_demo_split =
                                            ((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.12, 0.88);
                                    }
                                }
                                let p = cols[1].painter_at(rect);
                                let after_bg = match self.draft_cfg.theme {
                                    AppTheme::Dark => egui::Color32::from_rgb(12, 17, 27),
                                    AppTheme::Ocean => egui::Color32::from_rgb(227, 241, 245),
                                    AppTheme::Sakura => egui::Color32::from_rgb(249, 237, 242),
                                    AppTheme::Light => egui::Color32::from_rgb(238, 242, 247),
                                };
                                p.rect_filled(rect, 10.0, after_bg);
                                if let Some(ref tex) = self.bg_tex {
                                    p.image(
                                        tex.id(),
                                        rect,
                                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                        egui::Color32::WHITE,
                                    );
                                    let dim = (self.draft_cfg.bg_dim_opacity * 255.0) as u8;
                                    p.rect_filled(
                                        rect,
                                        10.0,
                                        egui::Color32::from_rgba_unmultiplied(8, 12, 22, dim),
                                    );
                                }
                                // BEFORE half
                                let split_x = rect.left() + rect.width() * self.settings_demo_split;
                                let left_r = egui::Rect::from_min_max(rect.min, egui::pos2(split_x, rect.max.y));
                                p.rect_filled(left_r, 0.0, egui::Color32::from_rgb(238, 242, 247));
                                p.line_segment(
                                    [egui::pos2(split_x, rect.top()), egui::pos2(split_x, rect.bottom())],
                                    egui::Stroke::new(2.0_f32, egui::Color32::WHITE),
                                );
                                p.circle_filled(egui::pos2(split_x, rect.center().y), 10.0, egui::Color32::WHITE);
                                p.text(
                                    egui::pos2(split_x, rect.center().y),
                                    egui::Align2::CENTER_CENTER,
                                    "↔",
                                    egui::FontId::proportional(10.0),
                                    egui::Color32::BLACK,
                                );
                                p.text(
                                    egui::pos2(rect.left() + 10.0, rect.top() + 14.0),
                                    egui::Align2::LEFT_CENTER,
                                    if is_vi { "TRƯỚC" } else { "BEFORE" },
                                    egui::FontId::proportional(11.0),
                                    egui::Color32::from_rgb(15, 23, 42),
                                );
                                p.text(
                                    egui::pos2(rect.right() - 10.0, rect.top() + 14.0),
                                    egui::Align2::RIGHT_CENTER,
                                    if is_vi { "SAU" } else { "AFTER" },
                                    egui::FontId::proportional(11.0),
                                    accent,
                                );
                                p.rect_stroke(rect, 10.0, Self::card_stroke(theme));
                                cols[1].weak(if is_vi {
                                    "Kéo thanh ↔ trên khung để so sánh Trước / Sau trực tiếp."
                                } else {
                                    "Drag ↔ handle to compare Before & After live."
                                });
                            });
                        }
                        SettingsTab::System => {
                            ui.weak(format!(
                                "CPU: {} ({} threads) · Auto GPU: {}",
                                self.hw.cpu_brand,
                                self.hw.logical_cores,
                                self.hw.auto_gpu.label()
                            ));
                            ui.add_space(4.0);
                            ui.strong(if is_vi {
                                "Giới hạn CPU (Eco Mode)"
                            } else {
                                "CPU Limiter (Eco Mode)"
                            });
                            ui.add(
                                egui::Slider::new(&mut self.draft_cfg.cpu_threads, 0..=16)
                                    .text(if is_vi { "Số luồng (-threads, 0=Auto)" } else { "Threads (0=Auto)" }),
                            );
                            ui.horizontal(|ui| {
                                ui.label(if is_vi { "Mức ưu tiên Windows:" } else { "Process Priority:" });
                                ui.radio_value(&mut self.draft_cfg.process_priority, 0, "Normal");
                                ui.radio_value(&mut self.draft_cfg.process_priority, 1, "Eco (Below Normal)");
                                ui.radio_value(&mut self.draft_cfg.process_priority, 2, "Low (Idle)");
                            });
                            ui.checkbox(
                                &mut self.draft_cfg.taskbar_progress,
                                if is_vi {
                                    "Hiển thị tiến độ % trên Taskbar Windows"
                                } else {
                                    "Show live render % on Windows Taskbar"
                                },
                            );
                            ui.checkbox(
                                &mut self.draft_cfg.auto_gpu_fallback,
                                if is_vi {
                                    "🛡 Tự động chuyển sang CPU nếu GPU encode lỗi"
                                } else {
                                    "🛡 Auto-fallback to CPU if GPU encoder fails"
                                },
                            );
                            ui.checkbox(
                                &mut self.draft_cfg.minimize_to_tray,
                                if is_vi { "Chạy ngầm Khay hệ thống" } else { "Background System Tray" },
                            );
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label("FFmpeg:");
                                ui.text_edit_singleline(&mut self.draft_cfg.ffmpeg_path);
                                if ui.button(tr(&lang, "ffmpeg_browse")).clicked() {
                                    self.pick_ffmpeg_exe(true);
                                }
                                if ui.button(tr(&lang, "ffmpeg_rescan")).clicked() {
                                    self.trigger_rescan_ffmpeg(Some(String::new()));
                                }
                                ui.hyperlink_to("ffmpeg.org", FFMPEG_OFFICIAL_URL);
                            });
                            ui.horizontal(|ui| {
                                ui.label(tr(&lang, "out_dir_label"));
                                ui.text_edit_singleline(&mut self.draft_cfg.default_out_dir);
                                if ui.button(tr(&lang, "browse_folder")).clicked() {
                                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                        self.draft_cfg.default_out_dir = dir.to_string_lossy().into_owned();
                                    }
                                }
                                if !self.draft_cfg.default_out_dir.is_empty() && ui.small_button("✕").clicked() {
                                    self.draft_cfg.default_out_dir.clear();
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(tr(&lang, "suffix"));
                                ui.text_edit_singleline(&mut self.draft_cfg.suffix);
                            });
                        }
                        SettingsTab::About => {
                            ui.strong(format!("FFmpeg Studio v{APP_VERSION} — {AUTHOR_NAME}"));
                            ui.label(AUTHOR_AFFILIATION);
                            ui.label(LICENSE_LINE);
                            ui.horizontal_wrapped(|ui| {
                                ui.hyperlink_to(AUTHOR_SCHOOL_DOMAIN, AUTHOR_SCHOOL_URL);
                                ui.hyperlink_to(AUTHOR_GITHUB, AUTHOR_GITHUB_URL);
                                ui.hyperlink_to(format!("Gmail: {AUTHOR_EMAIL}"), format!("mailto:{AUTHOR_EMAIL}"));
                                ui.hyperlink_to(format!("Telegram: {AUTHOR_TELEGRAM}"), AUTHOR_TELEGRAM_URL);
                                ui.hyperlink_to(format!("PayPal: {AUTHOR_PAYPAL}"), AUTHOR_PAYPAL_URL);
                            });
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.checkbox(
                                    &mut self.draft_cfg.auto_check_updates,
                                    if is_vi {
                                        "Tự kiểm tra cập nhật GitHub Releases"
                                    } else {
                                        "Auto-check GitHub Releases"
                                    },
                                );
                                if ui
                                    .add_enabled(
                                        !self.checking_update,
                                        egui::Button::new(if is_vi { "Kiểm tra bản mới" } else { "Check Now" }),
                                    )
                                    .clicked()
                                {
                                    self.checking_update = true;
                                    self.update_rx = Some(hardware::spawn_update_checker());
                                }
                            });
                            if let Some(ref info) = self.update_info {
                                if info.checked && info.update_available {
                                    ui.horizontal(|ui| {
                                        ui.colored_label(
                                            egui::Color32::from_rgb(16, 185, 129),
                                            format!("🎉 New release v{} available!", info.latest_version),
                                        );
                                        ui.hyperlink_to("Download", &info.release_url);
                                    });
                                } else if info.checked {
                                    ui.weak(format!(
                                        "v{APP_VERSION} — {}",
                                        if info.message.is_empty() { "Up to date" } else { &info.message }
                                    ));
                                }
                            }
                        }
                    });

                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(tr(&lang, "reset_defaults")).clicked() {
                        let ff = self.draft_cfg.ffmpeg_path.clone();
                        self.draft_cfg = AppConfig::default();
                        self.draft_cfg.ffmpeg_path = ff;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let save_btn = egui::Button::new(
                            egui::RichText::new(format!("💾 {}", tr(&lang, "save_settings")))
                                .strong()
                                .color(egui::Color32::WHITE),
                        )
                        .fill(egui::Color32::from_rgb(22, 163, 74))
                        .min_size(egui::vec2(140.0, 34.0));
                        if ui.add(save_btn).clicked() {
                            save_and_close = true;
                        }
                        if ui.button(tr(&lang, "cancel")).clicked() {
                            close_discard = true;
                        }
                    });
                });
            });

        if save_and_close {
            self.cfg = self.draft_cfg.clone();
            self.video_opt.gpu_mode = self.cfg.default_gpu_accel;
            config::save_config(self.mode, &self.cfg);
            self.show_settings = false;
            self.show_toast("✓ Saved settings");
        } else if close_discard {
            self.draft_cfg = self.cfg.clone();
            self.show_settings = false;
        }
    }

    fn render_command_palette(&mut self, ctx: &egui::Context, lang: &str, theme: AppTheme, accent: egui::Color32) {
        if !self.show_cmd_palette {
            return;
        }
        let is_vi = lang == "vi";
        let mut open = true;
        let mut picked: Option<&'static str> = None;

        egui::Window::new(if is_vi { "⌘ Bảng lệnh nhanh (Ctrl+K)" } else { "⌘ Command Palette (Ctrl+K)" })
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fixed_size([460.0, 310.0])
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 72.0))
            .show(ctx, |ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.cmd_palette_query)
                        .desired_width(ui.available_width())
                        .hint_text(if is_vi {
                            "Gõ: tiktok, discord, 9:16, split, label, auto-crop, dark..."
                        } else {
                            "Type: tiktok, discord, 9:16, split, label, auto-crop, dark..."
                        }),
                );
                edit.request_focus();
                ui.add_space(4.0);
                let q = self.cmd_palette_query.trim().to_ascii_lowercase();

                let commands: &[(&'static str, &str, &str)] = &[
                    ("tiktok_blur", "📱 TikTok 9:16 Nền mờ điện ảnh", "tiktok 9:16 blur vertical reels"),
                    ("discord_9mb", "💬 Nén Discord < 10 MB (9 MB)", "discord mb target compress"),
                    ("split_60s", "✂ Chia nhỏ video mỗi 60s (Lossless)", "split segment cut 60s"),
                    ("label_bar", "🏷 Mở thanh Gắn nhãn / Watermark", "label watermark logo text"),
                    ("auto_crop", "✨ Tự động cắt viền đen (Auto-Crop)", "crop black bars auto"),
                    ("select_all", "☑ Chọn tất cả tệp trong hàng đợi", "select all check"),
                    ("toggle_dev", "⚡ Đổi chế độ Phổ thông ↔ Pro", "pro developer simple mode"),
                    ("theme_dark", "🌙 Giao diện OLED Dark", "theme dark oled"),
                    ("theme_light", "☀ Giao diện Light", "theme light"),
                    ("open_settings", "⚙ Mở Cài đặt", "settings config ffmpeg"),
                    ("shortcuts", "⌨ Xem bảng Phím tắt (F1)", "shortcuts keys help"),
                ];

                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (id, title, tags) in commands {
                        if !q.is_empty()
                            && !title.to_ascii_lowercase().contains(&q)
                            && !tags.contains(&q)
                        {
                            continue;
                        }
                        let btn = egui::Button::new(egui::RichText::new(*title).size(12.5))
                            .fill(Self::subtle_fill(theme))
                            .min_size(egui::vec2(ui.available_width(), 30.0));
                        if ui.add(btn).clicked() {
                            picked = Some(*id);
                        }
                        ui.add_space(2.0);
                    }
                });
                let _ = accent;
            });

        if !open {
            self.show_cmd_palette = false;
        }
        if let Some(cmd) = picked {
            self.show_cmd_palette = false;
            match cmd {
                "tiktok_blur" => {
                    self.cfg.developer_mode = false;
                    self.simple_task = SimpleTask::VideoMp4;
                    self.simple_extra.reframe_9x16_blur = true;
                    self.show_toast("✓ TikTok 9:16 Blur");
                }
                "discord_9mb" => {
                    self.cfg.developer_mode = false;
                    self.simple_task = SimpleTask::TargetSize;
                    self.simple_extra.target_mb = 9;
                    self.show_toast("✓ Discord 9 MB");
                }
                "split_60s" => {
                    self.cfg.developer_mode = false;
                    self.simple_task = SimpleTask::SplitVideo;
                    self.simple_extra.split_segment_sec = 60;
                    self.show_toast("✓ Auto-Split 60s");
                }
                "label_bar" => {
                    self.show_watermark_bar = true;
                }
                "auto_crop" => {
                    self.trigger_auto_crop();
                }
                "select_all" => {
                    for it in &mut self.items {
                        it.checked = true;
                    }
                    self.show_toast("✓ Selected all files");
                }
                "toggle_dev" => {
                    self.cfg.developer_mode = !self.cfg.developer_mode;
                    self.draft_cfg.developer_mode = self.cfg.developer_mode;
                    config::save_config(self.mode, &self.cfg);
                }
                "theme_dark" => {
                    self.cfg.theme = AppTheme::Dark;
                    self.draft_cfg.theme = AppTheme::Dark;
                    config::save_config(self.mode, &self.cfg);
                }
                "theme_light" => {
                    self.cfg.theme = AppTheme::Light;
                    self.draft_cfg.theme = AppTheme::Light;
                    config::save_config(self.mode, &self.cfg);
                }
                "open_settings" => {
                    self.draft_cfg = self.cfg.clone();
                    self.show_settings = true;
                }
                "shortcuts" => {
                    self.show_shortcuts_modal = true;
                }
                _ => {}
            }
        }
    }

    fn render_shortcuts_modal(&mut self, ctx: &egui::Context, lang: &str) {
        if !self.show_shortcuts_modal {
            return;
        }
        let is_vi = lang == "vi";
        let mut open = true;
        egui::Window::new(if is_vi { "⌨ Phím tắt NLE — FFmpeg Studio v4.0" } else { "⌨ NLE Shortcuts — FFmpeg Studio v4.0" })
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                egui::Grid::new("shortcuts_grid").num_columns(2).striped(true).spacing([18.0, 6.0]).show(ui, |ui| {
                    for (k, desc) in [
                        ("Ctrl + K", if is_vi { "Mở Bảng lệnh nhanh (Command Palette)" } else { "Open Command Palette" }),
                        ("Space / K", if is_vi { "Phát / Tạm dừng xem trước" } else { "Play / Pause preview" }),
                        ("J / L", if is_vi { "Giảm / Tăng tốc độ phát (0.5x..4x)" } else { "Slower / Faster playback shuttle" }),
                        ("← / →", if is_vi { "Tiến / Lùi từng khung hình" } else { "Step -1 / +1 frame" }),
                        ("I / O", if is_vi { "Đặt điểm cắt đầu (IN) / cuối (OUT)" } else { "Mark Trim IN / OUT" }),
                        ("Ctrl + Z / Y", if is_vi { "Hoàn tác / Làm lại" } else { "Undo / Redo" }),
                        ("F1", if is_vi { "Mở / Đóng bảng phím tắt này" } else { "Toggle shortcuts cheatsheet" }),
                    ] {
                        ui.label(egui::RichText::new(k).monospace().strong());
                        ui.label(desc);
                        ui.end_row();
                    }
                });
            });
        if !open {
            self.show_shortcuts_modal = false;
        }
    }
}

impl Drop for FFmpegStudioApp {
    fn drop(&mut self) {
        self.stop_playback();
    }
}

impl eframe::App for FFmpegStudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.ensure_app_icon_texture(ctx);
        self.sync_wallpaper_texture(ctx);
        self.apply_theme(ctx);
        self.poll_background(ctx);
        self.handle_nle_shortcuts(ctx);

        let toast_active = self
            .toast_until
            .map(|until| Instant::now() < until)
            .unwrap_or(false);
        if toast_active {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        } else if self.toast_until.is_some() {
            self.toast_until = None;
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
        let is_vi = lang == "vi";
        let theme = active_cfg.theme;
        let accent = Self::accent_color(theme);
        let has_bg = self.bg_tex.is_some();

        // 1. COMPACT TOP BAR WITH QUICK UI CUSTOMIZATION CONTROLS
        egui::TopBottomPanel::top("nle_top_bar")
            .frame(
                egui::Frame::none()
                    .fill(Self::card_fill(theme, false))
                    .stroke(Self::card_stroke(theme))
                    .inner_margin(egui::Margin::symmetric(14.0, 7.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some(ref icon_tex) = self.app_icon_tex {
                        ui.add(
                            egui::Image::new(icon_tex)
                                .fit_to_exact_size(egui::vec2(26.0, 26.0))
                                .rounding(egui::Rounding::same(6.0)),
                        );
                    }
                    ui.label(
                        egui::RichText::new(format!("FFmpeg Studio v{APP_VERSION}"))
                            .strong()
                            .size(15.0),
                    );
                    egui::Frame::none()
                        .fill(egui::Color32::from_rgba_unmultiplied(236, 72, 153, 38))
                        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(236, 72, 153)))
                        .rounding(egui::Rounding::same(6.0))
                        .inner_margin(egui::Margin::symmetric(6.0, 1.5))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("STUDIO")
                                    .strong()
                                    .size(9.5)
                                    .color(egui::Color32::from_rgb(244, 114, 182)),
                            );
                        });
                    ui.separator();

                    // 1-Click Mode Switch right on top bar!
                    for (is_dev, lbl) in [
                        (false, if is_vi { "Phổ thông" } else { "Simple" }),
                        (true, "Pro"),
                    ] {
                        let active = self.cfg.developer_mode == is_dev;
                        let b = egui::Button::new(
                            egui::RichText::new(lbl)
                                .strong()
                                .size(11.5)
                                .color(if active { egui::Color32::WHITE } else { ui.visuals().text_color() }),
                        )
                        .fill(if active { accent } else { Self::subtle_fill(theme) });
                        if ui.add(b).clicked() {
                            self.cfg.developer_mode = is_dev;
                            self.draft_cfg.developer_mode = is_dev;
                            config::save_config(self.mode, &self.cfg);
                        }
                    }

                    // Right side: Quick UI Customization Buttons (Theme, Wallpaper, Language, Settings)
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let settings_btn = egui::Button::new(
                            egui::RichText::new(format!("⚙ {}", tr(&lang, "settings")))
                                .strong()
                                .size(12.0)
                                .color(egui::Color32::WHITE),
                        )
                        .fill(accent);
                        if ui.add(settings_btn).clicked() {
                            self.draft_cfg = self.cfg.clone();
                            self.show_settings = true;
                        }

                        if ui
                            .button(egui::RichText::new("?").strong().size(11.5))
                            .on_hover_text(if is_vi { "Phím tắt NLE (F1)" } else { "NLE Shortcuts (F1)" })
                            .clicked()
                        {
                            self.show_shortcuts_modal = !self.show_shortcuts_modal;
                        }

                        if ui
                            .button(egui::RichText::new("⌘ Ctrl+K").monospace().size(11.0))
                            .on_hover_text(if is_vi { "Bảng lệnh nhanh (Ctrl+K)" } else { "Command Palette (Ctrl+K)" })
                            .clicked()
                        {
                            self.show_cmd_palette = true;
                            self.cmd_palette_query.clear();
                        }

                        // Quick Language Picker
                        egui::ComboBox::from_id_salt("top_quick_lang")
                            .width(56.0)
                            .selected_text(self.cfg.lang.to_uppercase())
                            .show_ui(ui, |ui| {
                                for (code, label) in LANGUAGES {
                                    if ui
                                        .selectable_value(&mut self.cfg.lang, (*code).to_string(), *label)
                                        .changed()
                                    {
                                        self.draft_cfg.lang = self.cfg.lang.clone();
                                        config::save_config(self.mode, &self.cfg);
                                    }
                                }
                            });

                        // Quick Wallpaper Picker / Clear
                        let wp_lbl = if self.cfg.bg_image_path.is_empty() {
                            if is_vi { "🖼 Hình nền" } else { "🖼 Wallpaper" }
                        } else {
                            if is_vi { "🖼 Đổi nền" } else { "🖼 BG On" }
                        };
                        let wp_resp = ui
                            .button(egui::RichText::new(wp_lbl).size(11.5))
                            .on_hover_text(if is_vi {
                                "Chọn nhanh ảnh nền (Nhấp chuột phải để tắt nền)"
                            } else {
                                "Pick wallpaper (Right-click to clear)"
                            });
                        if wp_resp.secondary_clicked() && !self.cfg.bg_image_path.is_empty() {
                            self.cfg.bg_image_path.clear();
                            self.draft_cfg.bg_image_path.clear();
                            config::save_config(self.mode, &self.cfg);
                            self.show_toast(if is_vi { "✓ Đã tắt hình nền" } else { "✓ Cleared wallpaper" });
                        } else if wp_resp.clicked() {
                            if let Some(p) = rfd::FileDialog::new()
                                .add_filter("Image", &["png", "jpg", "jpeg", "webp"])
                                .pick_file()
                            {
                                let s = p.to_string_lossy().into_owned();
                                self.cfg.bg_image_path = s.clone();
                                self.draft_cfg.bg_image_path = s;
                                config::save_config(self.mode, &self.cfg);
                            }
                        }

                        // Quick Theme Switcher right on Top Bar!
                        let cur_th_lbl = match self.cfg.theme {
                            AppTheme::Dark => if is_vi { "🌙 Tối" } else { "🌙 Dark" },
                            AppTheme::Light => if is_vi { "☀ Sáng" } else { "☀ Light" },
                            AppTheme::Ocean => if is_vi { "🌊 Biển" } else { "🌊 Ocean" },
                            AppTheme::Sakura => if is_vi { "🌸 Đào" } else { "🌸 Sakura" },
                        };
                        egui::ComboBox::from_id_salt("top_quick_theme")
                            .width(86.0)
                            .selected_text(cur_th_lbl)
                            .show_ui(ui, |ui| {
                                for (th, lbl) in [
                                    (AppTheme::Dark, if is_vi { "🌙 Tối (Dark)" } else { "🌙 Dark" }),
                                    (AppTheme::Light, if is_vi { "☀ Sáng (Light)" } else { "☀ Light" }),
                                    (AppTheme::Ocean, if is_vi { "🌊 Đại dương" } else { "🌊 Ocean" }),
                                    (AppTheme::Sakura, if is_vi { "🌸 Anh đào" } else { "🌸 Sakura" }),
                                ] {
                                    if ui.selectable_value(&mut self.cfg.theme, th, lbl).changed() {
                                        self.draft_cfg.theme = th;
                                        config::save_config(self.mode, &self.cfg);
                                    }
                                }
                            });

                        let edition = match self.mode {
                            RuntimeMode::Portable => "Portable",
                            RuntimeMode::Installed => "Installed",
                        };
                        ui.weak(format!("{edition} · {}", self.effective_gpu().label()));
                    });
                });
            });

        // 2. SLIM QUIET FOOTER
        egui::TopBottomPanel::bottom("nle_footer")
            .frame(
                egui::Frame::none()
                    .fill(Self::card_fill(theme, false))
                    .stroke(Self::card_stroke(theme))
                    .inner_margin(egui::Margin::symmetric(14.0, 5.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(COPYRIGHT_LINE).size(10.5).weak());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.hyperlink_to(
                            egui::RichText::new(format!("PayPal: {AUTHOR_PAYPAL}")).size(10.5),
                            AUTHOR_PAYPAL_URL,
                        );
                        ui.weak("·");
                        ui.hyperlink_to(
                            egui::RichText::new(format!("Telegram: {AUTHOR_TELEGRAM}")).size(10.5),
                            AUTHOR_TELEGRAM_URL,
                        );
                        ui.weak("·");
                        ui.hyperlink_to(
                            egui::RichText::new(AUTHOR_GITHUB).size(10.5),
                            AUTHOR_GITHUB_REPO_URL,
                        );
                        ui.weak("·");
                        ui.hyperlink_to(
                            egui::RichText::new(AUTHOR_SCHOOL_DOMAIN).size(10.5),
                            AUTHOR_SCHOOL_URL,
                        );
                    });
                });
            });

        // 3. LEFT PANE (Media Pool | Presets & .json) — Zero vertical stacking!
        egui::SidePanel::left("nle_left_pane")
            .exact_width(265.0)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(Self::card_fill(theme, has_bg))
                    .stroke(Self::card_stroke(theme))
                    .inner_margin(egui::Margin::same(10.0)),
            )
            .show(ctx, |ui| {
                self.render_left_pane(ui, &lang, theme, accent);
            });

        // 4. RIGHT PANE (Live Size Estimator + Compact Tabbed Export Inspector)
        egui::SidePanel::right("nle_right_pane")
            .exact_width(320.0)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(Self::card_fill(theme, has_bg))
                    .stroke(Self::card_stroke(theme))
                    .inner_margin(egui::Margin::same(10.0)),
            )
            .show(ctx, |ui| {
                self.render_right_inspector(ui, &lang, theme, accent);
            });

        // 5. CENTER PANEL (Pinned Bottom Render Bar FIRST, then Cinema Preview Monitor above it!)
        let has_blocking_err = self
            .compute_validation_issues()
            .iter()
            .any(|i| i.severity == ValidationSeverity::Error);

        egui::CentralPanel::default()
            .frame(egui::Frame::none().inner_margin(egui::Margin::same(8.0)))
            .show(ctx, |ui| {
                self.paint_wallpaper(ui);

                // Dock Render Bar FIRST at the bottom so it is NEVER pushed off-screen or covered!
                egui::TopBottomPanel::bottom("nle_render_bar_dock")
                    .frame(egui::Frame::none().inner_margin(egui::Margin {
                        left: 0.0,
                        right: 0.0,
                        top: 6.0,
                        bottom: 0.0,
                    }))
                    .show_inside(ui, |ui| {
                        self.render_bottom_render_bar(ui, &lang, theme, has_bg, has_blocking_err);
                    });

                // Fill the exact remaining space above the Render Bar with the Preview Monitor & Timeline
                egui::CentralPanel::default()
                    .frame(egui::Frame::none())
                    .show_inside(ui, |ui| {
                        self.render_center_nle_monitor(ui, &lang, theme, accent, has_bg);
                    });
            });

        // Modals & Toast
        self.render_media_info_modal(ctx, &lang);
        self.render_settings_modal(ctx);
        self.render_command_palette(ctx, &lang, theme, accent);
        self.render_shortcuts_modal(ctx, &lang);

        if toast_active && !self.toast_msg.is_empty() {
            egui::Area::new(egui::Id::new("nle_toast"))
                .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-18.0, -40.0))
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(egui::Color32::from_rgb(22, 163, 74))
                        .rounding(egui::Rounding::same(10.0))
                        .inner_margin(egui::Margin::symmetric(14.0, 8.0))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(&self.toast_msg)
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            );
                        });
                });
        }
    }
}
