use crate::hardware::GpuAccel;
use regex::Regex;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};
use std::thread;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
#[cfg(windows)]
const IDLE_PRIORITY_CLASS: u32 = 0x0000_0040;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimpleTask {
    VideoMp4,
    ExtractAudio,
    MakeGif,
    CompressChat,
    TargetSize,
    MuteVideo,
    CaptureThumb,
    MergeVideos,
    CompressImage,
    ReplaceBgm,
    SplitVideo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimpleQuality {
    Light,
    Balanced,
    High,
    LosslessCopy,
}

#[derive(Debug, Clone)]
pub struct SimpleExtraOptions {
    pub target_mb: u32,
    pub trim_start: String,
    pub trim_end: String,
    pub thumb_time: String,
    pub overwrite: bool,
    pub lossless_trim: bool,
    pub strip_meta: bool,
    pub loudnorm: bool,
    pub denoise: bool,
    pub image_format: String,
    pub image_quality: u32,
    pub bgm_path: String,
    pub bgm_mix: bool,
    pub bgm_vol_pct: u32,
    // Visual Preview Monitor transforms synced into Simple Mode too
    pub crop: String,
    pub rotate: usize, // 0=None, 1=90CW, 2=90CCW, 3=180, 4=HFlip, 5=VFlip
    pub speed: f64,
    pub reverse: bool,
    pub watermark_text: String,
    pub watermark_pos: usize,     // 0=Top-L, 1=Top-R, 2=Bot-L, 3=Bot-R, 4=Center
    pub watermark_size: u32,
    pub watermark_color: String,
    pub watermark_opacity: u32,   // 10..=100
    // v4.0 Color Grading & Smart Reframe & Split
    pub brightness: f32,          // -0.4..=0.4 (0.0 = neutral)
    pub contrast: f32,            // 0.5..=1.8 (1.0 = neutral)
    pub saturation: f32,          // 0.0..=2.0 (1.0 = neutral)
    pub reframe_9x16_blur: bool,
    pub split_segment_sec: u32,
}

impl Default for SimpleExtraOptions {
    fn default() -> Self {
        Self {
            target_mb: 9,
            trim_start: String::new(),
            trim_end: String::new(),
            thumb_time: "00:00:02".to_string(),
            overwrite: true,
            lossless_trim: false,
            strip_meta: false,
            loudnorm: false,
            denoise: false,
            image_format: "webp".to_string(),
            image_quality: 82,
            bgm_path: String::new(),
            bgm_mix: false,
            bgm_vol_pct: 80,
            crop: String::new(),
            rotate: 0,
            speed: 1.0,
            reverse: false,
            watermark_text: String::new(),
            watermark_pos: 3,
            watermark_size: 28,
            watermark_color: "white".to_string(),
            watermark_opacity: 90,
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            reframe_9x16_blur: false,
            split_segment_sec: 60,
        }
    }
}

#[derive(Debug, Clone)]
pub struct VideoProOptions {
    pub format: String,
    pub vcodec: String,
    pub acodec: String,
    pub gpu_mode: usize, // 0=Auto, 1=CPU, 2=NVENC, 3=QSV, 4=AMF
    pub crf: u32,
    pub vbitrate: String,
    pub preset: String,
    pub resolution: usize, // 0=Orig, 1=2160, 2=1440, 3=1080, 4=720, 5=480, 6=360, 7=Custom
    pub custom_res: String,
    pub fps: String,
    pub abitrate: String,
    pub rotate: usize, // 0=None, 1=90CW, 2=90CCW, 3=180, 4=HFlip, 5=VFlip
    pub speed: f64,
    pub reverse: bool,
    pub lossless_trim: bool,
    pub trim_start: String,
    pub trim_end: String,
    pub crop: String,
    pub yuv420p: bool,
    pub faststart: bool,
    pub strip_meta: bool,
    pub keep_subs: bool,
    pub loudnorm: bool,
    pub denoise: bool,
    // v4.0 Synced Watermark & Color Grading in Video Pro
    pub watermark_text: String,
    pub watermark_pos: usize,
    pub watermark_size: u32,
    pub watermark_color: String,
    pub watermark_opacity: u32,
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
}

impl Default for VideoProOptions {
    fn default() -> Self {
        Self {
            format: "mp4".into(),
            vcodec: "libx264".into(),
            acodec: "aac".into(),
            gpu_mode: 0,
            crf: 23,
            vbitrate: String::new(),
            preset: "medium".into(),
            resolution: 0,
            custom_res: "1280x720".into(),
            fps: String::new(),
            abitrate: "192k".into(),
            rotate: 0,
            speed: 1.0,
            reverse: false,
            lossless_trim: false,
            trim_start: String::new(),
            trim_end: String::new(),
            crop: String::new(),
            yuv420p: true,
            faststart: true,
            strip_meta: false,
            keep_subs: false,
            loudnorm: false,
            denoise: false,
            watermark_text: String::new(),
            watermark_pos: 3,
            watermark_size: 28,
            watermark_color: "white".to_string(),
            watermark_opacity: 90,
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AudioProOptions {
    pub format: String,
    pub bitrate: String,
    pub sample_rate: String,
    pub channels: usize, // 0=orig, 1=mono, 2=stereo, 3=5.1
    pub volume_pct: u32,
    pub loudnorm: bool,
    pub denoise: bool,
    pub strip_meta: bool,
    pub fade_in_sec: u32,
    pub fade_out_sec: u32,
    pub trim_start: String,
    pub trim_end: String,
}

impl Default for AudioProOptions {
    fn default() -> Self {
        Self {
            format: "mp3".into(),
            bitrate: "192k".into(),
            sample_rate: String::new(),
            channels: 0,
            volume_pct: 100,
            loudnorm: false,
            denoise: false,
            strip_meta: false,
            fade_in_sec: 0,
            fade_out_sec: 0,
            trim_start: String::new(),
            trim_end: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct GifProOptions {
    pub mode: usize, // 0=GIF, 1=Frames, 2=Single capture
    pub start: String,
    pub duration: u32,
    pub fps: u32,
    pub width: u32,
    pub image_format: String,
    pub hq_palette: bool,
}

impl Default for GifProOptions {
    fn default() -> Self {
        Self {
            mode: 0,
            start: String::new(),
            duration: 5,
            fps: 12,
            width: 480,
            image_format: "png".into(),
            hq_palette: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MergeProOptions {
    pub format: String,
    pub reencode: bool,
}

impl Default for MergeProOptions {
    fn default() -> Self {
        Self {
            format: "mp4".into(),
            reencode: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SubWmOptions {
    pub sub_mode: usize, // 0=Off, 1=Hardsub, 2=Softsub
    pub sub_path: String,
    pub sub_size: u32,
    pub img_enabled: bool,
    pub img_path: String,
    pub img_pos: usize,
    pub img_width: u32,
    pub img_opacity: u32,
    pub txt_enabled: bool,
    pub txt_content: String,
    pub txt_pos: usize,
    pub txt_size: u32,
    pub txt_color: String,
    pub format: String,
    pub crf: u32,
}

impl Default for SubWmOptions {
    fn default() -> Self {
        Self {
            sub_mode: 0,
            sub_path: String::new(),
            sub_size: 24,
            img_enabled: false,
            img_path: String::new(),
            img_pos: 3,
            img_width: 160,
            img_opacity: 85,
            txt_enabled: false,
            txt_content: "ManhLuu".into(),
            txt_pos: 3,
            txt_size: 32,
            txt_color: "white".into(),
            format: "mp4".into(),
            crf: 20,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ConversionJob {
    pub input: PathBuf,
    pub output: PathBuf,
    pub args: Vec<String>,
    pub fallback_args: Option<Vec<String>>,
    pub temp_files: Vec<PathBuf>,
    pub speed_factor: f64,
    pub expected_duration_sec: Option<f64>,
}

#[derive(Debug, Clone)]
pub enum RunnerEvent {
    Progress {
        job_index: usize,
        job_percent: f32,
        overall_percent: f32,
        speed: String,
    },
    Log(String),
    JobDone {
        job_index: usize,
        ok: bool,
        code: i32,
        output: PathBuf,
        output_bytes: u64,
    },
    AllFinished {
        ok_count: usize,
        fail_count: usize,
        cancelled: bool,
    },
}

pub fn parse_time_seconds(raw: &str) -> Option<f64> {
    let clean = raw.trim().replace(',', ".");
    if clean.is_empty() {
        return None;
    }
    let parts: Vec<&str> = clean.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut total = 0.0;
    for p in parts {
        let v: f64 = p.parse().ok()?;
        total = total * 60.0 + v;
    }
    Some(total)
}

pub fn compute_expected_duration(
    probed_dur: Option<f64>,
    trim_start: &str,
    trim_end: &str,
    speed_factor: f64,
) -> Option<f64> {
    let start = parse_time_seconds(trim_start).unwrap_or(0.0);
    let end = parse_time_seconds(trim_end).or(probed_dur)?;
    let raw = (end - start).max(0.1);
    Some((raw / speed_factor.max(0.1)).max(0.1))
}

/// Calculates video bitrate (kbps) to fit comfortably within `target_mb` for a given duration.
pub fn calculate_target_video_bitrate_kbps(
    target_mb: u32,
    duration_sec: f64,
    audio_kbps: u32,
) -> u32 {
    let safe_dur = duration_sec.max(1.0);
    // Reserve ~4% container muxing overhead so output stays safely under the target MB cap
    let total_kbits = (target_mb.max(1) as f64) * 8192.0 * 0.96;
    let total_kbps = total_kbits / safe_dur;
    let video_kbps = (total_kbps - (audio_kbps as f64)).max(150.0);
    video_kbps.round() as u32
}

/// Real-time estimated output file size in MB based on source size, CRF, resolution, and trim.
pub fn estimate_output_size_mb(
    source_bytes: u64,
    duration_sec: Option<f64>,
    developer_mode: bool,
    simple_task: SimpleTask,
    simple_quality: SimpleQuality,
    simple_extra: &SimpleExtraOptions,
    video_opt: &VideoProOptions,
) -> f64 {
    let src_mb = (source_bytes as f64) / 1_048_576.0;
    if src_mb <= 0.001 {
        return 0.0;
    }
    let dur = duration_sec.unwrap_or(60.0).max(1.0);
    let trim_start = if developer_mode {
        &video_opt.trim_start
    } else {
        &simple_extra.trim_start
    };
    let trim_end = if developer_mode {
        &video_opt.trim_end
    } else {
        &simple_extra.trim_end
    };
    let eff_dur = compute_expected_duration(Some(dur), trim_start, trim_end, 1.0).unwrap_or(dur);
    let dur_ratio = (eff_dur / dur).clamp(0.02, 1.0);

    if !developer_mode {
        return match simple_task {
            SimpleTask::TargetSize => (simple_extra.target_mb as f64) * 0.95,
            SimpleTask::ExtractAudio => {
                let kbps = match simple_quality {
                    SimpleQuality::High | SimpleQuality::LosslessCopy => 850.0,
                    SimpleQuality::Light => 128.0,
                    SimpleQuality::Balanced => 192.0,
                };
                ((kbps * eff_dur) / 8192.0).max(0.05)
            }
            SimpleTask::MakeGif => ((eff_dur * 0.35) * dur_ratio).max(0.1),
            SimpleTask::CompressChat => (src_mb * dur_ratio * 0.32).max(0.1),
            SimpleTask::MuteVideo => (src_mb * dur_ratio * 0.92).max(0.1),
            SimpleTask::CaptureThumb => 0.18,
            SimpleTask::CompressImage => {
                let f = if simple_extra.image_format == "avif" { 0.22 } else { 0.32 };
                (src_mb * f).max(0.02)
            }
            SimpleTask::MergeVideos => src_mb.max(0.05),
            SimpleTask::SplitVideo => src_mb.max(0.05),
            SimpleTask::ReplaceBgm => src_mb * dur_ratio,
            SimpleTask::VideoMp4 => {
                if simple_extra.lossless_trim || simple_quality == SimpleQuality::LosslessCopy {
                    return (src_mb * dur_ratio).max(0.05);
                }
                let q = match simple_quality {
                    SimpleQuality::Light => 0.38,
                    SimpleQuality::Balanced => 0.62,
                    SimpleQuality::High => 0.95,
                    SimpleQuality::LosslessCopy => 1.0,
                };
                (src_mb * dur_ratio * q).max(0.05)
            }
        };
    }

    if video_opt.lossless_trim || video_opt.vcodec == "copy" {
        return (src_mb * dur_ratio).max(0.05);
    }
    let crf_factor = 2.0_f64.powf((23.0 - video_opt.crf as f64) / 6.0);
    let codec_factor = if video_opt.vcodec == "libx265" || video_opt.vcodec == "libvpx-vp9" {
        0.65
    } else if video_opt.vcodec == "libsvtav1" {
        0.52
    } else {
        1.0
    };
    let res_factor = match video_opt.resolution {
        4 => 0.55,
        5 => 0.35,
        6 => 0.22,
        _ => 1.0,
    };
    (src_mb * dur_ratio * 0.68 * crf_factor * codec_factor * res_factor).clamp(0.05, src_mb * 2.5)
}

pub fn format_command_preview(ffmpeg_path: &str, args: &[String]) -> String {
    let exe = if ffmpeg_path.trim().is_empty() {
        "ffmpeg"
    } else {
        ffmpeg_path.trim()
    };
    let mut out = String::new();
    if exe.contains(' ') {
        out.push_str(&format!("\"{exe}\""));
    } else {
        out.push_str(exe);
    }
    for a in args {
        out.push(' ');
        if a.contains(' ') || a.contains('\'') || a.contains(';') {
            out.push_str(&format!("\"{a}\""));
        } else {
            out.push_str(a);
        }
    }
    out
}

fn resolve_gpu(gpu_mode: usize, auto_gpu: GpuAccel) -> GpuAccel {
    match gpu_mode {
        0 => auto_gpu,
        2 => GpuAccel::Nvenc,
        3 => GpuAccel::Qsv,
        4 => GpuAccel::Amf,
        _ => GpuAccel::Cpu,
    }
}

fn double_bitrate_str(br: &str) -> String {
    let s = br.trim();
    if let Some(prefix) = s.strip_suffix(['k', 'K']) {
        if let Ok(n) = prefix.trim().parse::<u64>() {
            return format!("{}k", n.saturating_mul(2));
        }
    } else if let Some(prefix) = s.strip_suffix(['m', 'M']) {
        if let Ok(n) = prefix.trim().parse::<u64>() {
            return format!("{}M", n.saturating_mul(2));
        }
    } else if let Ok(n) = s.parse::<u64>() {
        return n.saturating_mul(2).to_string();
    }
    s.to_string()
}

fn push_video_codec_args(
    args: &mut Vec<String>,
    codec: &str,
    gpu: GpuAccel,
    crf: u32,
    preset: &str,
    vbitrate: &str,
    ext: &str,
    yuv420p: bool,
) {
    let resolved_codec = if codec.trim().is_empty() || codec.eq_ignore_ascii_case("auto") {
        auto_codecs_for_container(ext).0
    } else {
        codec.trim()
    };

    if resolved_codec == "copy" {
        args.extend(["-c:v".into(), "copy".into()]);
        return;
    }

    let enc = if gpu != GpuAccel::Cpu && (resolved_codec == "libx264" || resolved_codec == "libx265") {
        let base = if resolved_codec == "libx264" { "h264" } else { "hevc" };
        let suf = match gpu {
            GpuAccel::Nvenc => "nvenc",
            GpuAccel::Qsv => "qsv",
            GpuAccel::Amf => "amf",
            GpuAccel::Cpu => "",
        };
        format!("{base}_{suf}")
    } else {
        resolved_codec.to_string()
    };

    args.extend(["-c:v".into(), enc.clone()]);
    if !vbitrate.trim().is_empty() {
        let br = vbitrate.trim().to_string();
        let buf = double_bitrate_str(&br);
        args.extend([
            "-b:v".into(),
            br.clone(),
            "-maxrate".into(),
            br,
            "-bufsize".into(),
            buf,
        ]);
    } else if enc == "libx264" || enc == "libx265" || enc == "libsvtav1" {
        args.extend(["-crf".into(), crf.to_string()]);
    } else if enc == "libvpx-vp9" {
        args.extend(["-crf".into(), crf.to_string(), "-b:v".into(), "0".into()]);
    } else if enc.ends_with("_nvenc") {
        args.extend([
            "-rc".into(),
            "vbr".into(),
            "-cq".into(),
            crf.to_string(),
            "-b:v".into(),
            "0".into(),
        ]);
    } else if enc.ends_with("_qsv") {
        args.extend(["-global_quality".into(), crf.to_string()]);
    } else if enc.ends_with("_amf") {
        let q = crf.to_string();
        args.extend([
            "-rc".into(),
            "cqp".into(),
            "-qp_i".into(),
            q.clone(),
            "-qp_p".into(),
            q.clone(),
        ]);
        if enc == "h264_amf" {
            args.extend(["-qp_b".into(), q]);
        }
    } else if enc == "prores_ks" {
        args.extend(["-profile:v".into(), "3".into()]);
    }

    if enc == "libvpx-vp9" {
        args.extend(["-row-mt".into(), "1".into()]);
    }
    if (enc == "libx264" || enc == "libx265") && !preset.trim().is_empty() {
        args.extend(["-preset".into(), preset.trim().to_string()]);
    }
    if enc == "prores_ks" {
        args.extend(["-pix_fmt".into(), "yuv422p10le".into()]);
    } else if yuv420p {
        args.extend(["-pix_fmt".into(), "yuv420p".into()]);
    }
    if (enc.contains("265") || enc.contains("hevc")) && matches!(ext, "mp4" | "mov" | "m4v") {
        args.extend(["-tag:v".into(), "hvc1".into()]);
    }
}

fn escape_drawtext(raw: &str) -> String {
    raw.trim()
        .replace('\\', r"\\")
        .replace(':', r"\:")
        .replace('\'', r"\'")
        .replace('%', r"\%")
        .replace(',', r"\,")
        .replace(';', r"\;")
}

fn build_drawtext_filter(
    text: &str,
    pos: usize,
    size: u32,
    color: &str,
    opacity_pct: u32,
) -> String {
    let esc = escape_drawtext(text);
    let xy = match pos {
        0 => "x=24:y=24",
        1 => "x=w-tw-24:y=24",
        2 => "x=24:y=h-th-24",
        4 => "x=(w-tw)/2:y=(h-th)/2",
        _ => "x=w-tw-24:y=h-th-24",
    };
    let col = if color.trim().is_empty() {
        "white"
    } else {
        color.trim()
    };
    let alpha = (opacity_pct.clamp(10, 100) as f32) / 100.0;
    let box_alpha = (alpha * 0.45).clamp(0.08, 0.55);
    format!(
        "drawtext=text='{esc}':fontcolor={col}@{alpha:.2}:fontsize={}:{xy}:box=1:boxcolor=black@{box_alpha:.2}:boxborderw=8",
        size.clamp(12, 96)
    )
}

fn build_eq_filter(brightness: f32, contrast: f32, saturation: f32) -> Option<String> {
    if brightness.abs() < 0.01 && (contrast - 1.0).abs() < 0.01 && (saturation - 1.0).abs() < 0.01 {
        return None;
    }
    Some(format!(
        "eq=brightness={:.2}:contrast={:.2}:saturation={:.2}",
        brightness.clamp(-0.5, 0.5),
        contrast.clamp(0.5, 2.0),
        saturation.clamp(0.0, 2.0)
    ))
}

pub fn build_simple_args(
    input: &Path,
    output: &Path,
    task: SimpleTask,
    quality: SimpleQuality,
    extra: &SimpleExtraOptions,
    probed_duration: Option<f64>,
    auto_gpu: GpuAccel,
) -> Vec<String> {
    let mut args = vec![
        if extra.overwrite { "-y" } else { "-n" }.into(),
        "-hide_banner".into(),
        "-nostdin".into(),
        "-stats".into(),
    ];

    let has_trim_start = !extra.trim_start.trim().is_empty();
    let has_trim_end = !extra.trim_end.trim().is_empty();
    let safe_speed = if extra.speed.is_finite() {
        extra.speed.clamp(0.25, 4.0)
    } else {
        1.0
    };

    let mut vf_static: Vec<String> = Vec::new();
    if !extra.crop.trim().is_empty() {
        vf_static.push(format!("crop={}", extra.crop.trim()));
    }
    match extra.rotate {
        1 => vf_static.push("transpose=1".into()),
        2 => vf_static.push("transpose=2".into()),
        3 => {
            vf_static.push("hflip".into());
            vf_static.push("vflip".into());
        }
        4 => vf_static.push("hflip".into()),
        5 => vf_static.push("vflip".into()),
        _ => {}
    }

    if let Some(eq) = build_eq_filter(extra.brightness, extra.contrast, extra.saturation) {
        vf_static.push(eq);
    }

    let mut vf_preview = vf_static.clone();
    if (safe_speed - 1.0).abs() > 0.01 {
        let factor = 1.0 / safe_speed;
        vf_preview.push(format!("setpts={factor:.4}*PTS"));
    }
    if extra.reverse {
        vf_preview.push("reverse".into());
    }
    if !extra.watermark_text.trim().is_empty() {
        let draw = build_drawtext_filter(
            &extra.watermark_text,
            extra.watermark_pos,
            extra.watermark_size,
            &extra.watermark_color,
            extra.watermark_opacity,
        );
        vf_static.push(draw.clone());
        vf_preview.push(draw);
    }

    let mut af_chain: Vec<String> = Vec::new();
    if let Some(atempo) = crate::preview::build_atempo_filter(safe_speed) {
        af_chain.push(atempo);
    }
    if extra.reverse {
        af_chain.push("areverse".into());
    }
    if extra.denoise {
        af_chain.push("afftdn=nf=-25".into());
    }
    if extra.loudnorm {
        af_chain.push("loudnorm=I=-16:TP=-1.5:LRA=11".into());
    }
    let is_lossless = (extra.lossless_trim || quality == SimpleQuality::LosslessCopy)
        && af_chain.is_empty()
        && vf_preview.is_empty()
        && !extra.reframe_9x16_blur;

    match task {
        SimpleTask::VideoMp4 => {
            if auto_gpu != GpuAccel::Cpu && !is_lossless {
                args.extend(["-hwaccel".into(), "auto".into()]);
            }
            if has_trim_start {
                args.extend(["-ss".into(), extra.trim_start.trim().replace(',', ".")]);
            }
            if has_trim_end {
                args.extend(["-to".into(), extra.trim_end.trim().replace(',', ".")]);
            }
            args.extend(["-i".into(), input.to_string_lossy().into_owned()]);
            if is_lossless {
                args.extend(["-c".into(), "copy".into()]);
            } else {
                let (crf, preset, abr) = match quality {
                    SimpleQuality::Light => (28, "fast", "128k"),
                    SimpleQuality::High => (18, "slow", "256k"),
                    _ => (23, "medium", "192k"),
                };
                if extra.reframe_9x16_blur {
                    let pre = if vf_preview.is_empty() {
                        String::new()
                    } else {
                        format!("{},", vf_preview.join(","))
                    };
                    let fc = format!(
                        "[0:v]{pre}split=2[bg][fg];[bg]scale=1080:1920:force_original_aspect_ratio=increase,crop=1080:1920,boxblur=24:4[b];[fg]scale=1080:-2:force_original_aspect_ratio=decrease[f];[b][f]overlay=(W-w)/2:(H-h)/2[vout]"
                    );
                    args.extend([
                        "-filter_complex".into(),
                        fc,
                        "-map".into(),
                        "[vout]".into(),
                        "-map".into(),
                        "0:a?".into(),
                    ]);
                } else if !vf_preview.is_empty() {
                    args.extend(["-vf".into(), vf_preview.join(",")]);
                }
                push_video_codec_args(&mut args, "libx264", auto_gpu, crf, preset, "", "mp4", true);
                args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), abr.into()]);
                if !af_chain.is_empty() {
                    args.extend(["-af".into(), af_chain.join(",")]);
                }
            }
            if extra.strip_meta {
                args.extend(["-map_metadata".into(), "-1".into()]);
            }
            args.extend(["-movflags".into(), "+faststart".into()]);
            args.push(output.to_string_lossy().into_owned());
        }
        SimpleTask::ExtractAudio => {
            if has_trim_start {
                args.extend(["-ss".into(), extra.trim_start.trim().replace(',', ".")]);
            }
            if has_trim_end {
                args.extend(["-to".into(), extra.trim_end.trim().replace(',', ".")]);
            }
            args.extend([
                "-i".into(),
                input.to_string_lossy().into_owned(),
                "-vn".into(),
                "-sn".into(),
            ]);
            match quality {
                SimpleQuality::High | SimpleQuality::LosslessCopy => {
                    args.extend(["-c:a".into(), "flac".into()]);
                }
                SimpleQuality::Light => {
                    args.extend(["-c:a".into(), "libmp3lame".into(), "-b:a".into(), "128k".into()]);
                }
                SimpleQuality::Balanced => {
                    args.extend(["-c:a".into(), "libmp3lame".into(), "-b:a".into(), "192k".into()]);
                }
            }
            if !af_chain.is_empty() {
                args.extend(["-af".into(), af_chain.join(",")]);
            }
            if extra.strip_meta {
                args.extend(["-map_metadata".into(), "-1".into()]);
            }
            args.push(output.to_string_lossy().into_owned());
        }
        SimpleTask::MakeGif => {
            if has_trim_start {
                args.extend(["-ss".into(), extra.trim_start.trim().replace(',', ".")]);
            }
            if has_trim_end {
                args.extend(["-to".into(), extra.trim_end.trim().replace(',', ".")]);
            }
            let (fps, width) = match quality {
                SimpleQuality::Light => (10, 360),
                SimpleQuality::Balanced => (12, 480),
                SimpleQuality::High | SimpleQuality::LosslessCopy => (15, 640),
            };
            let prefix = if vf_preview.is_empty() {
                String::new()
            } else {
                format!("{},", vf_preview.join(","))
            };
            let vf = format!(
                "{prefix}fps={fps},scale={width}:-1:flags=lanczos,split[s0][s1];[s0]palettegen=stats_mode=diff[p];[s1][p]paletteuse=dither=bayer:bayer_scale=3"
            );
            args.extend([
                "-i".into(),
                input.to_string_lossy().into_owned(),
                "-an".into(),
                "-sn".into(),
                "-vf".into(),
                vf,
                "-loop".into(),
                "0".into(),
            ]);
            if extra.strip_meta {
                args.extend(["-map_metadata".into(), "-1".into()]);
            }
            args.push(output.to_string_lossy().into_owned());
        }
        SimpleTask::CompressChat => {
            if has_trim_start {
                args.extend(["-ss".into(), extra.trim_start.trim().replace(',', ".")]);
            }
            if has_trim_end {
                args.extend(["-to".into(), extra.trim_end.trim().replace(',', ".")]);
            }
            args.extend(["-i".into(), input.to_string_lossy().into_owned()]);
            push_video_codec_args(&mut args, "libx264", auto_gpu, 28, "fast", "", "mp4", true);
            let mut vf_parts = vf_preview.clone();
            vf_parts.push(
                "scale='min(1280,iw)':'min(720,ih)':force_original_aspect_ratio=decrease,pad=ceil(iw/2)*2:ceil(ih/2)*2"
                    .into(),
            );
            args.extend([
                "-vf".into(),
                vf_parts.join(","),
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                "128k".into(),
            ]);
            if !af_chain.is_empty() {
                args.extend(["-af".into(), af_chain.join(",")]);
            }
            if extra.strip_meta {
                args.extend(["-map_metadata".into(), "-1".into()]);
            }
            args.extend([
                "-movflags".into(),
                "+faststart".into(),
                output.to_string_lossy().into_owned(),
            ]);
        }
        SimpleTask::TargetSize => {
            if has_trim_start {
                args.extend(["-ss".into(), extra.trim_start.trim().replace(',', ".")]);
            }
            if has_trim_end {
                args.extend(["-to".into(), extra.trim_end.trim().replace(',', ".")]);
            }
            args.extend(["-i".into(), input.to_string_lossy().into_owned()]);
            let est_dur = compute_expected_duration(
                probed_duration,
                &extra.trim_start,
                &extra.trim_end,
                safe_speed,
            )
            .unwrap_or(60.0);
            let audio_kbps = if extra.target_mb <= 10 { 96 } else { 128 };
            let v_kbps = calculate_target_video_bitrate_kbps(extra.target_mb, est_dur, audio_kbps);
            if !vf_preview.is_empty() {
                args.extend(["-vf".into(), vf_preview.join(",")]);
            }
            push_video_codec_args(
                &mut args,
                "libx264",
                auto_gpu,
                26,
                "medium",
                &format!("{v_kbps}k"),
                "mp4",
                true,
            );
            args.extend([
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                format!("{audio_kbps}k"),
            ]);
            if !af_chain.is_empty() {
                args.extend(["-af".into(), af_chain.join(",")]);
            }
            if extra.strip_meta {
                args.extend(["-map_metadata".into(), "-1".into()]);
            }
            args.extend([
                "-movflags".into(),
                "+faststart".into(),
                output.to_string_lossy().into_owned(),
            ]);
        }
        SimpleTask::MuteVideo => {
            if has_trim_start {
                args.extend(["-ss".into(), extra.trim_start.trim().replace(',', ".")]);
            }
            if has_trim_end {
                args.extend(["-to".into(), extra.trim_end.trim().replace(',', ".")]);
            }
            args.extend(["-i".into(), input.to_string_lossy().into_owned()]);
            if vf_preview.is_empty() {
                args.extend(["-c:v".into(), "copy".into()]);
            } else {
                args.extend(["-vf".into(), vf_preview.join(",")]);
                push_video_codec_args(&mut args, "libx264", auto_gpu, 23, "medium", "", "mp4", true);
            }
            args.push("-an".into());
            if extra.strip_meta {
                args.extend(["-map_metadata".into(), "-1".into()]);
            }
            args.extend([
                "-movflags".into(),
                "+faststart".into(),
                output.to_string_lossy().into_owned(),
            ]);
        }
        SimpleTask::CaptureThumb => {
            let ts = if extra.thumb_time.trim().is_empty() {
                "00:00:01".to_string()
            } else {
                extra.thumb_time.trim().replace(',', ".")
            };
            args.extend([
                "-ss".into(),
                ts,
                "-i".into(),
                input.to_string_lossy().into_owned(),
                "-frames:v".into(),
                "1".into(),
            ]);
            if !vf_static.is_empty() {
                args.extend(["-vf".into(), vf_static.join(",")]);
            }
            args.extend(["-q:v".into(), "2".into()]);
            if extra.strip_meta {
                args.extend(["-map_metadata".into(), "-1".into()]);
            }
            args.push(output.to_string_lossy().into_owned());
        }
        SimpleTask::CompressImage => {
            args.extend([
                "-i".into(),
                input.to_string_lossy().into_owned(),
                "-frames:v".into(),
                "1".into(),
            ]);
            if !vf_static.is_empty() {
                args.extend(["-vf".into(), vf_static.join(",")]);
            }
            let fmt = extra.image_format.trim().to_ascii_lowercase();
            if fmt == "avif" {
                let crf = 62u32.saturating_sub(extra.image_quality / 2).clamp(12, 50);
                args.extend([
                    "-c:v".into(),
                    "libaom-av1".into(),
                    "-still-picture".into(),
                    "1".into(),
                    "-crf".into(),
                    crf.to_string(),
                ]);
            } else if fmt == "jpg" || fmt == "jpeg" {
                let q = ((100u32.saturating_sub(extra.image_quality)) / 3).clamp(2, 31);
                args.extend(["-c:v".into(), "mjpeg".into(), "-q:v".into(), q.to_string()]);
            } else if fmt == "png" {
                args.extend(["-c:v".into(), "png".into()]);
            } else if fmt == "bmp" {
                args.extend(["-c:v".into(), "bmp".into()]);
            } else {
                args.extend([
                    "-c:v".into(),
                    "libwebp".into(),
                    "-quality".into(),
                    extra.image_quality.clamp(10, 100).to_string(),
                ]);
            }
            if extra.strip_meta {
                args.extend(["-map_metadata".into(), "-1".into()]);
            }
            args.push(output.to_string_lossy().into_owned());
        }
        SimpleTask::ReplaceBgm => {
            if has_trim_start {
                args.extend(["-ss".into(), extra.trim_start.trim().replace(',', ".")]);
            }
            if has_trim_end {
                args.extend(["-to".into(), extra.trim_end.trim().replace(',', ".")]);
            }
            let bgm = if extra.bgm_path.trim().is_empty() {
                "bgm_audio.mp3".to_string()
            } else {
                extra.bgm_path.trim().to_string()
            };
            args.extend([
                "-i".into(),
                input.to_string_lossy().into_owned(),
                "-i".into(),
                bgm,
            ]);
            if extra.bgm_mix {
                let vol = (extra.bgm_vol_pct as f64) / 100.0;
                if vf_preview.is_empty() {
                    args.extend([
                        "-filter_complex".into(),
                        format!("[1:a]volume={vol:.2}[bgm];[0:a][bgm]amix=inputs=2:duration=first:dropout_transition=2[aout]"),
                        "-map".into(),
                        "0:v:0".into(),
                        "-map".into(),
                        "[aout]".into(),
                        "-c:v".into(),
                        "copy".into(),
                    ]);
                } else {
                    let vf_joined = vf_preview.join(",");
                    args.extend([
                        "-filter_complex".into(),
                        format!("[0:v]{vf_joined}[vout];[1:a]volume={vol:.2}[bgm];[0:a][bgm]amix=inputs=2:duration=first:dropout_transition=2[aout]"),
                        "-map".into(),
                        "[vout]".into(),
                        "-map".into(),
                        "[aout]".into(),
                    ]);
                    push_video_codec_args(&mut args, "libx264", auto_gpu, 23, "medium", "", "mp4", true);
                }
                args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "192k".into()]);
            } else {
                args.extend([
                    "-map".into(),
                    "0:v:0".into(),
                    "-map".into(),
                    "1:a:0".into(),
                ]);
                if vf_preview.is_empty() {
                    args.extend(["-c:v".into(), "copy".into()]);
                } else {
                    args.extend(["-vf".into(), vf_preview.join(",")]);
                    push_video_codec_args(&mut args, "libx264", auto_gpu, 23, "medium", "", "mp4", true);
                }
                args.extend([
                    "-c:a".into(),
                    "aac".into(),
                    "-b:a".into(),
                    "192k".into(),
                    "-shortest".into(),
                ]);
            }
            if extra.strip_meta {
                args.extend(["-map_metadata".into(), "-1".into()]);
            }
            args.extend([
                "-movflags".into(),
                "+faststart".into(),
                output.to_string_lossy().into_owned(),
            ]);
        }
        SimpleTask::MergeVideos => {
            return build_merge_preview_args(input, output, false, "mp4", extra.overwrite);
        }
        SimpleTask::SplitVideo => {
            let seg = extra.split_segment_sec.max(5);
            args.extend([
                "-i".into(),
                input.to_string_lossy().into_owned(),
                "-c".into(),
                "copy".into(),
                "-map".into(),
                "0".into(),
                "-f".into(),
                "segment".into(),
                "-segment_time".into(),
                seg.to_string(),
                "-reset_timestamps".into(),
                "1".into(),
            ]);
            if extra.strip_meta {
                args.extend(["-map_metadata".into(), "-1".into()]);
            }
            args.push(output.to_string_lossy().into_owned());
        }
    }

    args
}

pub fn build_video_pro_args(
    input: &Path,
    output: &Path,
    opt: &VideoProOptions,
    auto_gpu: GpuAccel,
    overwrite: bool,
) -> Vec<String> {
    let gpu = resolve_gpu(opt.gpu_mode, auto_gpu);
    let safe_speed = if opt.speed.is_finite() {
        opt.speed.clamp(0.25, 4.0)
    } else {
        1.0
    };
    let mut vf: Vec<String> = Vec::new();
    if !opt.crop.trim().is_empty() {
        vf.push(format!("crop={}", opt.crop.trim()));
    }
    match opt.rotate {
        1 => vf.push("transpose=1".into()),
        2 => vf.push("transpose=2".into()),
        3 => {
            vf.push("hflip".into());
            vf.push("vflip".into());
        }
        4 => vf.push("hflip".into()),
        5 => vf.push("vflip".into()),
        _ => {}
    }
    let res_heights = [0, 2160, 1440, 1080, 720, 480, 360];
    if opt.resolution >= 1 && opt.resolution <= 6 {
        vf.push(format!("scale=-2:{}", res_heights[opt.resolution]));
    } else if opt.resolution == 7 && !opt.custom_res.trim().is_empty() {
        let norm = opt.custom_res.trim().replace(['x', 'X'], ":");
        vf.push(format!("scale={norm}"));
    }
    if let Some(eq) = build_eq_filter(opt.brightness, opt.contrast, opt.saturation) {
        vf.push(eq);
    }
    if (safe_speed - 1.0).abs() > 0.01 {
        vf.push(format!("setpts=PTS/{safe_speed:.4}"));
    }
    if opt.reverse {
        vf.push("reverse".into());
    }
    if !opt.watermark_text.trim().is_empty() {
        vf.push(build_drawtext_filter(
            &opt.watermark_text,
            opt.watermark_pos,
            opt.watermark_size,
            &opt.watermark_color,
            opt.watermark_opacity,
        ));
    }

    let mut af: Vec<String> = Vec::new();
    if let Some(atempo) = crate::preview::build_atempo_filter(safe_speed) {
        af.push(atempo);
    }
    if opt.reverse {
        af.push("areverse".into());
    }
    if opt.denoise {
        af.push("afftdn=nf=-25".into());
    }
    if opt.loudnorm {
        af.push("loudnorm=I=-16:TP=-1.5:LRA=11".into());
    }

    let mut args = vec![
        if overwrite { "-y" } else { "-n" }.into(),
        "-hide_banner".into(),
        "-nostdin".into(),
        "-stats".into(),
    ];
    let has_fps = !opt.fps.trim().is_empty();
    if opt.lossless_trim && vf.is_empty() && af.is_empty() && !has_fps {
        if !opt.trim_start.trim().is_empty() {
            args.extend(["-ss".into(), opt.trim_start.trim().replace(',', ".")]);
        }
        if !opt.trim_end.trim().is_empty() {
            args.extend(["-to".into(), opt.trim_end.trim().replace(',', ".")]);
        }
        args.extend([
            "-i".into(),
            input.to_string_lossy().into_owned(),
            "-c".into(),
            "copy".into(),
        ]);
        if opt.strip_meta {
            args.extend(["-map_metadata".into(), "-1".into()]);
        }
        if opt.faststart && matches!(opt.format.as_str(), "mp4" | "mov" | "m4v" | "3gp") {
            args.extend(["-movflags".into(), "+faststart".into()]);
        }
        args.push(output.to_string_lossy().into_owned());
        return args;
    }

    let resolved_vc = if opt.vcodec.trim().is_empty() || opt.vcodec.eq_ignore_ascii_case("auto") {
        auto_codecs_for_container(&opt.format).0
    } else {
        opt.vcodec.trim()
    };
    let eff_vc = if resolved_vc == "copy" && (!vf.is_empty() || has_fps) {
        auto_codecs_for_container(&opt.format).0
    } else {
        resolved_vc
    };

    if gpu != GpuAccel::Cpu && eff_vc != "copy" {
        args.extend(["-hwaccel".into(), "auto".into()]);
    }
    if !opt.trim_start.trim().is_empty() {
        args.extend(["-ss".into(), opt.trim_start.trim().replace(',', ".")]);
    }
    if !opt.trim_end.trim().is_empty() {
        args.extend(["-to".into(), opt.trim_end.trim().replace(',', ".")]);
    }
    args.extend([
        "-i".into(),
        input.to_string_lossy().into_owned(),
        "-map".into(),
        "0:v:0?".into(),
    ]);
    if opt.acodec != "none" {
        args.extend(["-map".into(), "0:a?".into()]);
    }
    if opt.keep_subs && matches!(opt.format.as_str(), "mp4" | "mov" | "m4v" | "3gp" | "mkv") {
        args.extend(["-map".into(), "0:s?".into()]);
    }

    push_video_codec_args(
        &mut args,
        eff_vc,
        gpu,
        opt.crf,
        &opt.preset,
        &opt.vbitrate,
        &opt.format,
        opt.yuv420p,
    );
    if !vf.is_empty() && eff_vc != "copy" {
        args.extend(["-vf".into(), vf.join(",")]);
    }
    if has_fps && eff_vc != "copy" {
        args.extend(["-r".into(), opt.fps.trim().to_string()]);
    }

    let raw_ac = if opt.acodec.trim().is_empty() || opt.acodec.eq_ignore_ascii_case("auto") {
        auto_codecs_for_container(&opt.format).1
    } else {
        opt.acodec.trim()
    };
    match raw_ac {
        "none" => args.push("-an".into()),
        "copy" if af.is_empty() => args.extend(["-c:a".into(), "copy".into()]),
        other => {
            let ac = if other.is_empty() || other == "copy" {
                auto_codecs_for_container(&opt.format).1
            } else {
                other
            };
            args.extend(["-c:a".into(), ac.into()]);
            if !matches!(ac, "flac" | "pcm_s16le" | "pcm_s16be") {
                args.extend(["-b:a".into(), opt.abitrate.trim().to_string()]);
            }
        }
    }
    if !af.is_empty() && raw_ac != "none" {
        args.extend(["-af".into(), af.join(",")]);
    }
    if opt.faststart && matches!(opt.format.as_str(), "mp4" | "mov" | "m4v" | "3gp") {
        args.extend(["-movflags".into(), "+faststart".into()]);
    }
    if opt.strip_meta {
        args.extend(["-map_metadata".into(), "-1".into()]);
    }
    args.push(output.to_string_lossy().into_owned());
    args
}

fn audio_codec_for_ext(ext: &str) -> &'static str {
    match ext {
        "mp3" => "libmp3lame",
        "m4a" | "aac" => "aac",
        "wav" => "pcm_s16le",
        "flac" => "flac",
        "ogg" => "libvorbis",
        "opus" => "libopus",
        "wma" => "wmav2",
        "ac3" => "ac3",
        "aiff" => "pcm_s16be",
        _ => "aac",
    }
}

pub fn build_audio_pro_args(
    input: &Path,
    output: &Path,
    opt: &AudioProOptions,
    probed_duration: Option<f64>,
    overwrite: bool,
) -> Vec<String> {
    let mut args = vec![
        if overwrite { "-y" } else { "-n" }.into(),
        "-hide_banner".into(),
        "-nostdin".into(),
        "-stats".into(),
    ];
    if !opt.trim_start.trim().is_empty() {
        args.extend(["-ss".into(), opt.trim_start.trim().replace(',', ".")]);
    }
    if !opt.trim_end.trim().is_empty() {
        args.extend(["-to".into(), opt.trim_end.trim().replace(',', ".")]);
    }
    args.extend([
        "-i".into(),
        input.to_string_lossy().into_owned(),
        "-vn".into(),
        "-sn".into(),
        "-map".into(),
        "0:a:0?".into(),
    ]);
    let codec = audio_codec_for_ext(&opt.format);
    args.extend(["-c:a".into(), codec.into()]);
    if !matches!(codec, "flac" | "pcm_s16le" | "pcm_s16be") {
        args.extend(["-b:a".into(), opt.bitrate.clone()]);
    }
    if !opt.sample_rate.trim().is_empty() {
        args.extend(["-ar".into(), opt.sample_rate.trim().to_string()]);
    }
    match opt.channels {
        1 => args.extend(["-ac".into(), "1".into()]),
        2 => args.extend(["-ac".into(), "2".into()]),
        3 => args.extend(["-ac".into(), "6".into()]),
        _ => {}
    }
    let mut af = Vec::new();
    if opt.volume_pct != 100 {
        af.push(format!("volume={:.4}", opt.volume_pct as f64 / 100.0));
    }
    if opt.denoise {
        af.push("afftdn=nf=-25".into());
    }
    if opt.loudnorm {
        af.push("loudnorm=I=-16:TP=-1.5:LRA=11".into());
    }
    if opt.fade_in_sec > 0 {
        af.push(format!("afade=t=in:st=0:d={}", opt.fade_in_sec));
    }
    if opt.fade_out_sec > 0 {
        if let Some(dur) = compute_expected_duration(
            probed_duration,
            &opt.trim_start,
            &opt.trim_end,
            1.0,
        ) {
            let start_out = (dur - opt.fade_out_sec as f64).max(0.0);
            af.push(format!(
                "afade=t=out:st={:.2}:d={}",
                start_out, opt.fade_out_sec
            ));
        }
    }
    if !af.is_empty() {
        args.extend(["-af".into(), af.join(",")]);
    }
    if opt.strip_meta {
        args.extend(["-map_metadata".into(), "-1".into()]);
    }
    args.push(output.to_string_lossy().into_owned());
    args
}

pub fn build_gif_pro_args(
    input: &Path,
    output: &Path,
    opt: &GifProOptions,
    overwrite: bool,
) -> Vec<String> {
    let mut args = vec![
        if overwrite { "-y" } else { "-n" }.into(),
        "-hide_banner".into(),
        "-nostdin".into(),
        "-stats".into(),
    ];
    if !opt.start.trim().is_empty() {
        args.extend(["-ss".into(), opt.start.trim().replace(',', ".")]);
    }
    if opt.mode != 2 && opt.duration > 0 {
        args.extend(["-t".into(), opt.duration.to_string()]);
    }
    args.extend([
        "-i".into(),
        input.to_string_lossy().into_owned(),
        "-an".into(),
        "-sn".into(),
    ]);
    let img_fmt = opt.image_format.trim().to_ascii_lowercase();
    if opt.mode == 0 {
        let mut vf = format!("fps={}", opt.fps.max(1));
        if opt.width > 0 {
            vf.push_str(&format!(",scale={}:-1:flags=lanczos", opt.width));
        }
        if opt.hq_palette {
            vf.push_str(",split[s0][s1];[s0]palettegen=stats_mode=diff[p];[s1][p]paletteuse=dither=bayer:bayer_scale=3");
        }
        args.extend(["-vf".into(), vf, "-loop".into(), "0".into()]);
    } else if opt.mode == 1 {
        let mut vf = format!("fps={}", opt.fps.max(1));
        if opt.width > 0 {
            vf.push_str(&format!(",scale={}:-1", opt.width));
        }
        args.extend(["-vf".into(), vf]);
        if img_fmt == "jpg" || img_fmt == "jpeg" {
            args.extend(["-q:v".into(), "2".into()]);
        } else if img_fmt == "webp" {
            args.extend(["-c:v".into(), "libwebp".into(), "-quality".into(), "90".into()]);
        }
    } else {
        args.extend(["-frames:v".into(), "1".into()]);
        if opt.width > 0 {
            args.extend(["-vf".into(), format!("scale={}:-1", opt.width)]);
        }
        if img_fmt == "jpg" || img_fmt == "jpeg" {
            args.extend(["-q:v".into(), "2".into()]);
        } else if img_fmt == "webp" {
            args.extend(["-c:v".into(), "libwebp".into(), "-quality".into(), "90".into()]);
        }
    }
    args.push(output.to_string_lossy().into_owned());
    args
}

pub fn build_merge_preview_args(
    concat_list_path: &Path,
    output: &Path,
    reencode: bool,
    ext: &str,
    overwrite: bool,
) -> Vec<String> {
    let audio_only = matches!(ext, "mp3" | "m4a" | "wav" | "flac" | "ogg" | "opus");
    let mut args = vec![
        if overwrite { "-y" } else { "-n" }.into(),
        "-hide_banner".into(),
        "-nostdin".into(),
        "-stats".into(),
        "-f".into(),
        "concat".into(),
        "-safe".into(),
        "0".into(),
        "-i".into(),
        concat_list_path.to_string_lossy().into_owned(),
    ];
    if audio_only {
        args.push("-vn".into());
    }
    if !reencode {
        args.extend(["-c".into(), "copy".into()]);
    } else if audio_only {
        let ac = audio_codec_for_ext(ext);
        args.extend(["-c:a".into(), ac.into()]);
        if !matches!(ac, "flac" | "pcm_s16le" | "pcm_s16be") {
            args.extend(["-b:a".into(), "192k".into()]);
        }
    } else {
        args.extend([
            "-c:v".into(),
            "libx264".into(),
            "-crf".into(),
            "20".into(),
            "-preset".into(),
            "medium".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-c:a".into(),
            "aac".into(),
            "-b:a".into(),
            "192k".into(),
        ]);
        if matches!(ext, "mp4" | "mov" | "m4v") {
            args.extend(["-movflags".into(), "+faststart".into()]);
        }
    }
    args.push(output.to_string_lossy().into_owned());
    args
}

pub fn build_merge_job(
    inputs: &[PathBuf],
    output: &Path,
    reencode: bool,
    ext: &str,
    overwrite: bool,
) -> Option<ConversionJob> {
    if inputs.len() < 2 {
        return None;
    }
    let list_path = std::env::temp_dir().join(format!("ffstudio_concat_{}.txt", uuid::Uuid::new_v4()));
    let mut content = String::new();
    for p in inputs {
        let escaped = p.to_string_lossy().replace('\\', "/").replace('\'', "'\\''");
        content.push_str(&format!("file '{escaped}'\n"));
    }
    std::fs::write(&list_path, content).ok()?;

    let args = build_merge_preview_args(&list_path, output, reencode, ext, overwrite);

    Some(ConversionJob {
        input: inputs[0].clone(),
        output: output.to_path_buf(),
        args,
        fallback_args: None,
        temp_files: vec![list_path],
        speed_factor: 1.0,
        expected_duration_sec: None,
    })
}

fn esc_ff_path(p: &str) -> String {
    p.replace('\\', "/")
        .replace(':', "\\:")
        .replace('\'', "\\'")
        .replace('[', "\\[")
        .replace(']', "\\]")
        .replace(',', "\\,")
        .replace(';', "\\;")
}

pub fn build_subwm_args(
    input: &Path,
    output: &Path,
    opt: &SubWmOptions,
    overwrite: bool,
) -> Vec<String> {
    let mut args = vec![
        if overwrite { "-y" } else { "-n" }.into(),
        "-hide_banner".into(),
        "-nostdin".into(),
        "-stats".into(),
        "-i".into(),
        input.to_string_lossy().into_owned(),
    ];
    let mut idx = 1usize;
    let mut img_idx = None;
    let mut sub_idx = None;
    if opt.img_enabled && !opt.img_path.trim().is_empty() {
        args.extend(["-i".into(), opt.img_path.trim().to_string()]);
        img_idx = Some(idx);
        idx += 1;
    }
    if opt.sub_mode == 2 && !opt.sub_path.trim().is_empty() {
        args.extend(["-i".into(), opt.sub_path.trim().to_string()]);
        sub_idx = Some(idx);
    }

    let mut chain = Vec::new();
    if opt.sub_mode == 1 && !opt.sub_path.trim().is_empty() {
        chain.push(format!(
            "subtitles='{}':force_style='FontSize={}'",
            esc_ff_path(opt.sub_path.trim()),
            opt.sub_size.max(10)
        ));
    }
    if opt.txt_enabled && !opt.txt_content.trim().is_empty() {
        let xy = match opt.txt_pos {
            0 => "x=20:y=20",
            1 => "x=w-tw-20:y=20",
            2 => "x=20:y=h-th-20",
            4 => "x=(w-tw)/2:y=(h-th)/2",
            _ => "x=w-tw-20:y=h-th-20",
        };
        let safe_txt = escape_drawtext(&opt.txt_content);
        let col = if opt.txt_color.trim().is_empty() {
            "white"
        } else {
            opt.txt_color.trim()
        };
        chain.push(format!(
            "drawtext=text='{safe_txt}':fontsize={}:fontcolor={col}:shadowcolor=black@0.6:shadowx=2:shadowy=2:{xy}",
            opt.txt_size.max(10)
        ));
    }

    let need_filter =
        opt.sub_mode == 1 || img_idx.is_some() || (opt.txt_enabled && !opt.txt_content.trim().is_empty());
    if let Some(ii) = img_idx {
        let xy = match opt.img_pos {
            0 => "10:10",
            1 => "W-w-10:10",
            2 => "10:H-h-10",
            4 => "(W-w)/2:(H-h)/2",
            _ => "W-w-10:H-h-10",
        };
        let op = opt.img_opacity as f64 / 100.0;
        let base = if chain.is_empty() {
            "null".to_string()
        } else {
            chain.join(",")
        };
        let fc = format!(
            "[{ii}:v]scale={}:-1,format=rgba,colorchannelmixer=aa={op:.2}[wm];[0:v]{base}[bg];[bg][wm]overlay={xy}[v]",
            opt.img_width
        );
        args.extend(["-filter_complex".into(), fc, "-map".into(), "[v]".into()]);
    } else {
        args.extend(["-map".into(), "0:v:0?".into()]);
        if !chain.is_empty() {
            args.extend(["-vf".into(), chain.join(",")]);
        }
    }
    args.extend(["-map".into(), "0:a?".into()]);
    if let Some(si) = sub_idx {
        args.extend(["-map".into(), format!("{si}:0")]);
    }
    if need_filter {
        args.extend([
            "-c:v".into(),
            "libx264".into(),
            "-crf".into(),
            opt.crf.to_string(),
            "-preset".into(),
            "medium".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
        ]);
    } else {
        args.extend(["-c:v".into(), "copy".into()]);
    }
    args.extend(["-c:a".into(), "copy".into()]);
    if sub_idx.is_some() {
        args.extend([
            "-c:s".into(),
            if matches!(opt.format.as_str(), "mp4" | "mov") {
                "mov_text".into()
            } else {
                "srt".into()
            },
        ]);
    }
    if matches!(opt.format.as_str(), "mp4" | "mov") {
        args.extend(["-movflags".into(), "+faststart".into()]);
    }
    args.push(output.to_string_lossy().into_owned());
    args
}

fn split_cli_args(template: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) if c == q => {
                quote = None;
            }
            Some(_) => {
                cur.push(c);
            }
            None => match c {
                '"' | '\'' => {
                    quote = Some(c);
                }
                ch if ch.is_whitespace() => {
                    if !cur.is_empty() {
                        tokens.push(std::mem::take(&mut cur));
                    }
                }
                _ => cur.push(c),
            },
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

pub fn build_custom_cli_args(
    input: &Path,
    output: &Path,
    template: &str,
    overwrite: bool,
) -> Vec<String> {
    let mut args = vec![
        if overwrite { "-y" } else { "-n" }.into(),
        "-hide_banner".into(),
        "-nostdin".into(),
        "-stats".into(),
    ];
    let in_s = input.to_string_lossy();
    let out_s = output.to_string_lossy();
    for tok in split_cli_args(template) {
        if tok == "{in}" {
            args.push(in_s.clone().into_owned());
        } else if tok == "{out}" {
            args.push(out_s.clone().into_owned());
        } else if tok.contains("{in}") || tok.contains("{out}") {
            args.push(tok.replace("{in}", &in_s).replace("{out}", &out_s));
        } else {
            args.push(tok);
        }
    }
    args
}

/// Reads FFmpeg stderr splitting on BOTH `\r` and `\n` so real-time progress stats
/// update immediately on Windows (where FFmpeg separates progress frames with `\r`).
fn process_stderr_stream<R: Read>(
    mut stream: R,
    mut on_line: impl FnMut(String),
) {
    let mut buf = [0u8; 4096];
    let mut pending: Vec<u8> = Vec::with_capacity(512);
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                for &b in &buf[..n] {
                    if b == b'\r' || b == b'\n' {
                        if !pending.is_empty() {
                            let s = String::from_utf8_lossy(&pending).trim().to_string();
                            pending.clear();
                            if !s.is_empty() {
                                on_line(s);
                            }
                        }
                    } else {
                        pending.push(b);
                    }
                }
            }
            Err(_) => break,
        }
    }
    if !pending.is_empty() {
        let s = String::from_utf8_lossy(&pending).trim().to_string();
        if !s.is_empty() {
            on_line(s);
        }
    }
}

/// Inserts Eco Mode `-threads N` both globally (decoder cap) and before output (encoder cap).
pub fn apply_cpu_threads_to_args(args: &[String], cpu_threads: u32) -> Vec<String> {
    if cpu_threads == 0 || args.is_empty() || args.windows(2).any(|w| w[0] == "-threads") {
        return args.to_vec();
    }
    let tc = cpu_threads.clamp(1, 32).to_string();
    let mut out = Vec::with_capacity(args.len() + 4);
    out.push("-threads".to_string());
    out.push(tc.clone());
    let last_idx = args.len() - 1;
    out.extend(args[..last_idx].iter().cloned());
    out.push("-threads".to_string());
    out.push(tc);
    out.push(args[last_idx].clone());
    out
}

pub fn spawn_batch_runner(
    ffmpeg_path: PathBuf,
    jobs: Vec<ConversionJob>,
    cancel_flag: Arc<AtomicBool>,
    active_child: Arc<Mutex<Option<Child>>>,
    cpu_threads: u32,
    process_priority: u8,
) -> mpsc::Receiver<RunnerEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let re_dur = Regex::new(r"Duration:\s*(\d+):(\d+):(\d+(?:\.\d+)?)").unwrap();
        let re_time = Regex::new(r"time=(\d+):(\d+):(\d+(?:\.\d+)?)").unwrap();
        let re_speed = Regex::new(r"speed=\s*([\d\.]+x)").unwrap();

        let total_jobs = jobs.len().max(1) as f32;
        let mut ok_count = 0usize;
        let mut fail_count = 0usize;

        for (idx, job) in jobs.iter().enumerate() {
            if cancel_flag.load(Ordering::SeqCst) {
                break;
            }
            let _ = tx.send(RunnerEvent::Log(format!(
                ">>> [{}/{}] {}",
                idx + 1,
                jobs.len(),
                job.input.display()
            )));
            let run_once = |run_args: &[String]| -> Result<i32, std::io::Error> {
                let full_args = apply_cpu_threads_to_args(run_args, cpu_threads);
                let mut cmd = Command::new(&ffmpeg_path);
                cmd.args(&full_args)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::piped());
                #[cfg(windows)]
                {
                    let prio_flag = match process_priority {
                        1 => BELOW_NORMAL_PRIORITY_CLASS,
                        2 => IDLE_PRIORITY_CLASS,
                        _ => 0,
                    };
                    cmd.creation_flags(CREATE_NO_WINDOW | prio_flag);
                }
                #[cfg(not(windows))]
                let _ = process_priority;

                let mut child = cmd.spawn()?;
                let stderr = child.stderr.take();
                if let Ok(mut guard) = active_child.lock() {
                    *guard = Some(child);
                }

                let mut total_dur = job.expected_duration_sec.unwrap_or(0.0);
                if let Some(err_stream) = stderr {
                    process_stderr_stream(err_stream, |line| {
                        if total_dur <= 0.0 {
                            if let Some(cap) = re_dur.captures(&line) {
                                let h: f64 = cap[1].parse().unwrap_or(0.0);
                                let m: f64 = cap[2].parse().unwrap_or(0.0);
                                let s: f64 = cap[3].parse().unwrap_or(0.0);
                                total_dur =
                                    ((h * 3600.0 + m * 60.0 + s) / job.speed_factor).max(0.1);
                            }
                        }
                        if let Some(cap) = re_time.captures(&line) {
                            let h: f64 = cap[1].parse().unwrap_or(0.0);
                            let m: f64 = cap[2].parse().unwrap_or(0.0);
                            let s: f64 = cap[3].parse().unwrap_or(0.0);
                            let cur = h * 3600.0 + m * 60.0 + s;
                            let job_pct = if total_dur > 0.0 {
                                ((cur / total_dur) * 100.0).clamp(0.0, 100.0) as f32
                            } else {
                                0.0
                            };
                            let overall_pct =
                                (((idx as f32) + (job_pct / 100.0)) / total_jobs) * 100.0;
                            let spd = re_speed
                                .captures(&line)
                                .map(|c| c[1].to_string())
                                .unwrap_or_default();
                            let _ = tx.send(RunnerEvent::Progress {
                                job_index: idx,
                                job_percent: job_pct,
                                overall_percent: overall_pct.clamp(0.0, 100.0),
                                speed: spd,
                            });
                        } else {
                            let _ = tx.send(RunnerEvent::Log(line));
                        }
                    });
                }

                let exit_code = {
                    let mut guard = active_child.lock().unwrap();
                    if let Some(mut ch) = guard.take() {
                        ch.wait().ok().and_then(|s| s.code()).unwrap_or(-1)
                    } else {
                        -1
                    }
                };
                Ok(exit_code)
            };

            match run_once(&job.args) {
                Ok(mut code) => {
                    // Smart GPU Auto-Fallback: if GPU encode failed & not cancelled, retry cleanly on CPU
                    if code != 0 && !cancel_flag.load(Ordering::SeqCst) {
                        if let Some(ref fb_args) = job.fallback_args {
                            let _ = tx.send(RunnerEvent::Log(
                                "⚠ GPU encoder failed — auto-retrying on CPU (libx264/libx265)..."
                                    .to_string(),
                            ));
                            if let Ok(fb_code) = run_once(fb_args) {
                                code = fb_code;
                            }
                        }
                    }

                    for tmp in &job.temp_files {
                        let _ = std::fs::remove_file(tmp);
                    }

                    if cancel_flag.load(Ordering::SeqCst) {
                        let _ = std::fs::remove_file(&job.output);
                        break;
                    }

                    let ok = code == 0;
                    if ok {
                        ok_count += 1;
                    } else {
                        fail_count += 1;
                    }
                    let output_bytes = std::fs::metadata(&job.output).map(|m| m.len()).unwrap_or(0);
                    let overall_done = (((idx + 1) as f32) / total_jobs) * 100.0;
                    let _ = tx.send(RunnerEvent::Progress {
                        job_index: idx,
                        job_percent: if ok { 100.0 } else { 0.0 },
                        overall_percent: overall_done.clamp(0.0, 100.0),
                        speed: String::new(),
                    });
                    let _ = tx.send(RunnerEvent::JobDone {
                        job_index: idx,
                        ok,
                        code,
                        output: job.output.clone(),
                        output_bytes,
                    });
                }
                Err(e) => {
                    for tmp in &job.temp_files {
                        let _ = std::fs::remove_file(tmp);
                    }
                    fail_count += 1;
                    let _ = tx.send(RunnerEvent::Log(format!("ERROR: {e}")));
                    let _ = tx.send(RunnerEvent::JobDone {
                        job_index: idx,
                        ok: false,
                        code: -1,
                        output: job.output.clone(),
                        output_bytes: 0,
                    });
                }
            }
        }

        // Guarantee temp files for any skipped/cancelled jobs are removed too
        for job in &jobs {
            for tmp in &job.temp_files {
                let _ = std::fs::remove_file(tmp);
            }
        }

        let _ = tx.send(RunnerEvent::AllFinished {
            ok_count,
            fail_count,
            cancelled: cancel_flag.load(Ordering::SeqCst),
        });
    });
    rx
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Video,
    Audio,
    Image,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidationSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidationFix {
    SwitchExtractAudio,
    SwitchDevAudio,
    AutoFixCodecs,
    EnableMergeReencode,
    RemoveInvalidFiles,
}

#[derive(Debug, Clone)]
pub struct ValidationIssue {
    pub severity: ValidationSeverity,
    pub message: String,
    pub fix: Option<ValidationFix>,
}

pub fn detect_media_kind(path: &Path) -> MediaKind {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "flv" | "wmv" | "m4v" | "ts" | "mts" | "m2ts"
        | "3gp" | "mpg" | "mpeg" | "ogv" | "vob" | "gif" | "rmvb" | "asf" => MediaKind::Video,
        "mp3" | "wav" | "flac" | "aac" | "m4a" | "ogg" | "opus" | "wma" | "ac3" | "aiff"
        | "aif" | "alac" | "amr" | "mka" => MediaKind::Audio,
        "jpg" | "jpeg" | "png" | "webp" | "bmp" | "tif" | "tiff" | "ico" | "heic" | "heif"
        | "avif" | "svg" => MediaKind::Image,
        _ => MediaKind::Unsupported,
    }
}

pub fn auto_codecs_for_container(ext: &str) -> (&'static str, &'static str) {
    match ext {
        "webm" => ("libvpx-vp9", "libopus"),
        "avi" => ("libx264", "libmp3lame"),
        "wmv" => ("wmv2", "wmav2"),
        "ogv" => ("libtheora", "libvorbis"),
        _ => ("libx264", "aac"),
    }
}

pub fn check_container_codec_compat(
    container: &str,
    vcodec: &str,
    acodec: &str,
    vi: bool,
) -> Option<String> {
    let c = container.to_ascii_lowercase();
    let vc = vcodec.to_ascii_lowercase();
    let ac = acodec.to_ascii_lowercase();

    if c == "webm" {
        if !matches!(vc.as_str(), "copy" | "libvpx-vp9" | "libvpx" | "libsvtav1" | "libaom-av1") {
            return Some(if vi {
                format!("Định dạng .WEBM không hỗ trợ codec video \"{vc}\". Chỉ hỗ trợ VP9 (libvpx-vp9) hoặc AV1 (libsvtav1).")
            } else {
                format!(".WEBM does not support video codec \"{vc}\". Use VP9 (libvpx-vp9) or AV1 (libsvtav1).")
            });
        }
        if !matches!(ac.as_str(), "none" | "copy" | "libopus" | "libvorbis") {
            return Some(if vi {
                format!("Định dạng .WEBM không hỗ trợ codec âm thanh \"{ac}\". Hãy chọn libopus hoặc libvorbis.")
            } else {
                format!(".WEBM does not support audio codec \"{ac}\". Use libopus or libvorbis.")
            });
        }
    }

    if matches!(c.as_str(), "mp4" | "m4v" | "3gp") {
        if matches!(vc.as_str(), "prores_ks" | "wmv2" | "libtheora") {
            return Some(if vi {
                format!("Định dạng .{} không tương thích với codec video \"{vc}\". Hãy dùng H.264 / H.265 / AV1.", c.to_uppercase())
            } else {
                format!(".{} is incompatible with video codec \"{vc}\". Use H.264, H.265, or AV1.", c.to_uppercase())
            });
        }
        if matches!(ac.as_str(), "wmav2" | "pcm_s16le" | "pcm_s16be" | "libvorbis") {
            return Some(if vi {
                format!("Định dạng .{} không hỗ trợ codec âm thanh \"{ac}\". Hãy dùng AAC hoặc MP3.", c.to_uppercase())
            } else {
                format!(".{} does not support audio codec \"{ac}\". Use AAC or MP3.", c.to_uppercase())
            });
        }
    }

    if c == "flv"
        && (matches!(vc.as_str(), "libx265" | "libvpx-vp9" | "libsvtav1" | "prores_ks" | "wmv2")
            || matches!(ac.as_str(), "libopus" | "flac" | "wmav2"))
    {
        return Some(if vi {
            format!("Định dạng .FLV không hỗ trợ cặp codec ({vc} / {ac}). Hãy dùng H.264 + AAC/MP3.")
        } else {
            format!(".FLV does not support ({vc} / {ac}). Use H.264 + AAC/MP3.")
        });
    }

    if c == "avi"
        && (matches!(vc.as_str(), "libsvtav1" | "libvpx-vp9" | "prores_ks")
            || matches!(ac.as_str(), "libopus" | "flac"))
    {
        return Some(if vi {
            format!("Định dạng .AVI không tương thích với ({vc} / {ac}). Hãy dùng .MKV/.MP4 hoặc H.264 + MP3.")
        } else {
            format!(".AVI is incompatible with ({vc} / {ac}). Use .MKV/.MP4 or H.264 + MP3.")
        });
    }

    None
}

fn is_valid_crop_expr(raw: &str) -> bool {
    let s = raw.trim();
    if s.is_empty() {
        return true;
    }
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 2 && parts.len() != 4 {
        return false;
    }
    let w = parts[0].trim().parse::<u32>().ok().unwrap_or(0);
    let h = parts[1].trim().parse::<u32>().ok().unwrap_or(0);
    if w < 16 || h < 16 {
        return false;
    }
    if parts.len() == 4 {
        if parts[2].trim().parse::<u32>().is_err() || parts[3].trim().parse::<u32>().is_err() {
            return false;
        }
    }
    true
}

fn is_valid_custom_res(raw: &str) -> bool {
    let norm = raw.trim().replace(['x', 'X'], ":");
    let parts: Vec<&str> = norm.split(':').collect();
    if parts.len() != 2 {
        return false;
    }
    let valid_dim = |s: &str| -> bool {
        if let Ok(v) = s.trim().parse::<i32>() {
            v == -1 || v == -2 || v >= 16
        } else {
            false
        }
    };
    let a = valid_dim(parts[0]);
    let b = valid_dim(parts[1]);
    a && b && !(parts[0].trim().starts_with('-') && parts[1].trim().starts_with('-'))
}

#[allow(clippy::too_many_arguments)]
pub fn validate_conversion_plan(
    lang: &str,
    developer_mode: bool,
    paths: &[PathBuf],
    simple_task: SimpleTask,
    simple_extra: &SimpleExtraOptions,
    dev_tab_idx: usize, // 0=Video, 1=Audio, 2=Gif, 3=Merge, 4=SubWm, 5=Custom
    video_opt: &VideoProOptions,
    audio_opt: &AudioProOptions,
    merge_opt: &MergeProOptions,
    sub_opt: &SubWmOptions,
    custom_args: &str,
) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    if paths.is_empty() {
        return issues;
    }
    let vi = lang == "vi";

    let mut unsupported = 0usize;
    let mut audio_only = 0usize;
    let mut images = 0usize;
    let mut videos = 0usize;
    for p in paths {
        match detect_media_kind(p) {
            MediaKind::Video => videos += 1,
            MediaKind::Audio => audio_only += 1,
            MediaKind::Image => images += 1,
            MediaKind::Unsupported => unsupported += 1,
        }
    }

    if unsupported > 0 {
        issues.push(ValidationIssue {
            severity: ValidationSeverity::Error,
            message: if vi {
                format!("Có {unsupported} tệp không phải định dạng Video/Âm thanh hợp lệ (không thể chuyển đổi bằng FFmpeg).")
            } else {
                format!("{unsupported} file(s) are not supported video/audio formats and cannot be converted by FFmpeg.")
            },
            fix: Some(ValidationFix::RemoveInvalidFiles),
        });
    }

    let is_simple_video_only = !developer_mode
        && matches!(
            simple_task,
            SimpleTask::VideoMp4
                | SimpleTask::MakeGif
                | SimpleTask::CompressChat
                | SimpleTask::TargetSize
                | SimpleTask::MuteVideo
                | SimpleTask::CaptureThumb
                | SimpleTask::ReplaceBgm
                | SimpleTask::SplitVideo
        );
    let is_dev_video_only = developer_mode && matches!(dev_tab_idx, 0 | 2 | 4);
    let is_merge = (!developer_mode && simple_task == SimpleTask::MergeVideos)
        || (developer_mode && dev_tab_idx == 3);
    let allows_images = (!developer_mode && simple_task == SimpleTask::CompressImage)
        || (developer_mode && dev_tab_idx == 5);

    if (is_simple_video_only || is_dev_video_only) && audio_only > 0 {
        issues.push(ValidationIssue {
            severity: ValidationSeverity::Error,
            message: if vi {
                format!("Không thể dùng tác vụ Video cho {audio_only} tệp chỉ có âm thanh (MP3/WAV/FLAC). Hãy chuyển sang chế độ Tách / Đổi âm thanh.")
            } else {
                format!("Cannot run a Video task on {audio_only} audio-only file(s). Switch to Audio conversion mode.")
            },
            fix: Some(if developer_mode {
                ValidationFix::SwitchDevAudio
            } else {
                ValidationFix::SwitchExtractAudio
            }),
        });
    }

    if images > 0 && !allows_images {
        issues.push(ValidationIssue {
            severity: ValidationSeverity::Error,
            message: if vi {
                format!("Có {images} tệp ảnh tĩnh trong danh sách — hãy chọn tác vụ Nén ảnh WebP/AVIF hoặc xóa khỏi hàng đợi.")
            } else {
                format!("{images} static image file(s) require Compress Image (WebP/AVIF) mode or removal from the queue.")
            },
            fix: Some(ValidationFix::RemoveInvalidFiles),
        });
    }

    if !developer_mode && simple_task == SimpleTask::TargetSize && simple_extra.target_mb < 1 {
        issues.push(ValidationIssue {
            severity: ValidationSeverity::Error,
            message: if vi {
                "Dung lượng mục tiêu tối thiểu phải từ 1 MB trở lên.".into()
            } else {
                "Target size must be at least 1 MB.".into()
            },
            fix: None,
        });
    }

    if !developer_mode && simple_task == SimpleTask::ReplaceBgm {
        if simple_extra.bgm_path.trim().is_empty() {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Error,
                message: if vi {
                    "Chưa chọn tệp nhạc nền (.mp3/.wav/.m4a) để ghép vào video.".into()
                } else {
                    "Pick a background audio file (.mp3/.wav/.m4a) first.".into()
                },
                fix: None,
            });
        } else if !Path::new(simple_extra.bgm_path.trim()).is_file() {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Error,
                message: if vi {
                    "Tệp nhạc nền đã chọn không còn tồn tại trên đĩa.".into()
                } else {
                    "Selected background audio file does not exist.".into()
                },
                fix: None,
            });
        }
    }

    if !developer_mode && !is_valid_crop_expr(&simple_extra.crop) {
        issues.push(ValidationIssue {
            severity: ValidationSeverity::Error,
            message: if vi {
                "Thông số Crop không hợp lệ (dùng w:h hoặc w:h:x:y, tối thiểu 16px).".into()
            } else {
                "Invalid Crop expression (expected w:h or w:h:x:y with >= 16px).".into()
            },
            fix: None,
        });
    }

    if developer_mode && dev_tab_idx == 0 {
        let vc = if video_opt.vcodec.eq_ignore_ascii_case("auto") {
            auto_codecs_for_container(&video_opt.format).0
        } else {
            video_opt.vcodec.as_str()
        };
        let ac = if video_opt.acodec.eq_ignore_ascii_case("auto") {
            auto_codecs_for_container(&video_opt.format).1
        } else {
            video_opt.acodec.as_str()
        };
        if let Some(reason) = check_container_codec_compat(&video_opt.format, vc, ac, vi) {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Error,
                message: reason,
                fix: Some(ValidationFix::AutoFixCodecs),
            });
        }
        if video_opt.resolution == 7 && !is_valid_custom_res(&video_opt.custom_res) {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Error,
                message: if vi {
                    "Độ phân giải tùy chỉnh không hợp lệ (ví dụ: 1280x720 hoặc 1080x-2).".into()
                } else {
                    "Invalid custom resolution (e.g. 1280x720 or 1080x-2).".into()
                },
                fix: None,
            });
        }
        if !is_valid_crop_expr(&video_opt.crop) {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Error,
                message: if vi {
                    "Thông số Crop không hợp lệ (dùng w:h hoặc w:h:x:y, tối thiểu 16px).".into()
                } else {
                    "Invalid Crop expression (expected w:h or w:h:x:y with >= 16px).".into()
                },
                fix: None,
            });
        }
    }

    if is_merge {
        if paths.len() < 2 {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Error,
                message: if vi {
                    "Chức năng Ghép file yêu cầu ít nhất 2 tệp trong danh sách.".into()
                } else {
                    "Merge requires at least 2 files in the queue.".into()
                },
                fix: None,
            });
        } else {
            let merge_ext = if developer_mode {
                merge_opt.format.as_str()
            } else {
                "mp4"
            };
            let audio_merge = matches!(merge_ext, "mp3" | "m4a" | "wav" | "flac" | "ogg" | "opus");
            if !audio_merge && audio_only > 0 && videos > 0 {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Error,
                    message: if vi {
                        "Không thể ghép lẫn tệp Video và tệp chỉ có Âm thanh cùng lúc.".into()
                    } else {
                        "Cannot merge Video files and Audio-only files together.".into()
                    },
                    fix: None,
                });
            } else if !audio_merge && videos == 0 && audio_only >= 2 {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Error,
                    message: if vi {
                        "Định dạng xuất ghép đang là Video (.MP4) nhưng đầu vào toàn là Âm thanh. Hãy chọn định dạng .mp3/.m4a/.wav trong Developer Mode → Ghép file.".into()
                    } else {
                        "Merge output is Video (.MP4) while all inputs are audio-only. Choose .mp3/.m4a/.wav in Developer Mode → Merge.".into()
                    },
                    fix: None,
                });
            } else if !developer_mode || !merge_opt.reencode {
                let mut exts: Vec<String> = paths
                    .iter()
                    .filter_map(|p| {
                        p.extension()
                            .and_then(|e| e.to_str())
                            .map(|s| s.to_ascii_lowercase())
                    })
                    .collect();
                exts.sort();
                exts.dedup();
                if exts.len() > 1 {
                    issues.push(ValidationIssue {
                        severity: ValidationSeverity::Warning,
                        message: if vi {
                            "Các tệp ghép có nhiều định dạng khác nhau — chế độ Copy nhanh có thể lỗi, nên bật Encode lại.".into()
                        } else {
                            "Files to merge have mixed extensions — Fast Copy may fail; Re-encode mode is recommended.".into()
                        },
                        fix: if developer_mode {
                            Some(ValidationFix::EnableMergeReencode)
                        } else {
                            None
                        },
                    });
                }
            }
        }
    }

    // Trim checks
    let check_trim = |start_s: &str, end_s: &str| -> Option<String> {
        let s_empty = start_s.trim().is_empty();
        let e_empty = end_s.trim().is_empty();
        let st = if s_empty {
            Some(0.0)
        } else {
            parse_time_seconds(start_s)
        };
        let en = if e_empty {
            Some(0.0)
        } else {
            parse_time_seconds(end_s)
        };
        if st.is_none() || en.is_none() {
            return Some(if vi {
                "Sai định dạng thời gian cắt (dùng HH:MM:SS hoặc số giây).".into()
            } else {
                "Invalid trim timestamp format (use HH:MM:SS or seconds).".into()
            });
        }
        if !e_empty && en.unwrap() <= st.unwrap() {
            return Some(if vi {
                "Thời điểm kết thúc phải lớn hơn thời điểm bắt đầu.".into()
            } else {
                "Trim End time must be greater than Start time.".into()
            });
        }
        None
    };

    if !developer_mode
        && !matches!(
            simple_task,
            SimpleTask::MergeVideos
                | SimpleTask::CaptureThumb
                | SimpleTask::CompressImage
                | SimpleTask::SplitVideo
        )
    {
        if let Some(msg) = check_trim(&simple_extra.trim_start, &simple_extra.trim_end) {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Error,
                message: msg,
                fix: None,
            });
        }
    }

    if developer_mode && dev_tab_idx == 0 {
        if let Some(msg) = check_trim(&video_opt.trim_start, &video_opt.trim_end) {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Error,
                message: msg,
                fix: None,
            });
        }
    }

    if developer_mode && dev_tab_idx == 1 {
        if let Some(msg) = check_trim(&audio_opt.trim_start, &audio_opt.trim_end) {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Error,
                message: msg,
                fix: None,
            });
        }
    }

    if developer_mode && dev_tab_idx == 4 {
        if sub_opt.sub_mode == 0 && !sub_opt.img_enabled && !sub_opt.txt_enabled {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Error,
                message: if vi {
                    "Chưa bật phụ đề, logo ảnh hoặc watermark chữ nào.".into()
                } else {
                    "Enable at least one subtitle or watermark option.".into()
                },
                fix: None,
            });
        } else {
            if sub_opt.sub_mode > 0 {
                if sub_opt.sub_path.trim().is_empty() {
                    issues.push(ValidationIssue {
                        severity: ValidationSeverity::Error,
                        message: if vi {
                            "Đã bật phụ đề nhưng chưa chọn tệp .srt / .ass.".into()
                        } else {
                            "Subtitle mode is enabled without a subtitle file (.srt / .ass).".into()
                        },
                        fix: None,
                    });
                } else if !Path::new(sub_opt.sub_path.trim()).is_file() {
                    issues.push(ValidationIssue {
                        severity: ValidationSeverity::Error,
                        message: if vi {
                            "Tệp phụ đề đã chọn không còn tồn tại trên đĩa.".into()
                        } else {
                            "Selected subtitle file does not exist.".into()
                        },
                        fix: None,
                    });
                }
            }
            if sub_opt.img_enabled {
                if sub_opt.img_path.trim().is_empty() {
                    issues.push(ValidationIssue {
                        severity: ValidationSeverity::Error,
                        message: if vi {
                            "Đã bật Logo ảnh nhưng chưa chọn tệp ảnh PNG/JPG.".into()
                        } else {
                            "Image watermark is enabled without a logo image file.".into()
                        },
                        fix: None,
                    });
                } else if !Path::new(sub_opt.img_path.trim()).is_file() {
                    issues.push(ValidationIssue {
                        severity: ValidationSeverity::Error,
                        message: if vi {
                            "Tệp Logo ảnh đã chọn không còn tồn tại trên đĩa.".into()
                        } else {
                            "Selected logo image file does not exist.".into()
                        },
                        fix: None,
                    });
                }
            }
            if sub_opt.txt_enabled && sub_opt.txt_content.trim().is_empty() {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Error,
                    message: if vi {
                        "Đã bật Watermark chữ nhưng nội dung đang trống.".into()
                    } else {
                        "Text watermark is enabled with empty text.".into()
                    },
                    fix: None,
                });
            }
        }
    }

    if developer_mode && dev_tab_idx == 5 {
        let t = custom_args.trim();
        if t.is_empty() || !t.contains("{in}") || !t.contains("{out}") {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Error,
                message: if vi {
                    "Lệnh Custom CLI phải chứa cả biến {in} và {out}.".into()
                } else {
                    "Custom CLI template must contain both {in} and {out} placeholders.".into()
                },
                fix: None,
            });
        }
    }

    issues
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_media_kinds() {
        assert_eq!(detect_media_kind(Path::new("clip.MP4")), MediaKind::Video);
        assert_eq!(detect_media_kind(Path::new("track.mp3")), MediaKind::Audio);
        assert_eq!(detect_media_kind(Path::new("banner.png")), MediaKind::Image);
        assert_eq!(detect_media_kind(Path::new("doc.pdf")), MediaKind::Unsupported);
    }

    #[test]
    fn detects_webm_h264_mismatch() {
        assert!(check_container_codec_compat("webm", "libx264", "libopus", true).is_some());
        assert!(check_container_codec_compat("webm", "libvpx-vp9", "libopus", true).is_none());
    }

    #[test]
    fn blocks_audio_in_video_task_and_unsupported_files() {
        let extra = SimpleExtraOptions::default();
        let v = VideoProOptions::default();
        let a = AudioProOptions::default();
        let m = MergeProOptions::default();
        let s = SubWmOptions::default();

        let issues = validate_conversion_plan(
            "vi",
            false,
            &[PathBuf::from("song.mp3")],
            SimpleTask::CompressChat,
            &extra,
            0,
            &v,
            &a,
            &m,
            &s,
            "",
        );
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].severity, ValidationSeverity::Error);
        assert_eq!(issues[0].fix, Some(ValidationFix::SwitchExtractAudio));

        let pdf_issues = validate_conversion_plan(
            "vi",
            false,
            &[PathBuf::from("notes.pdf")],
            SimpleTask::VideoMp4,
            &extra,
            0,
            &v,
            &a,
            &m,
            &s,
            "",
        );
        assert_eq!(pdf_issues[0].fix, Some(ValidationFix::RemoveInvalidFiles));
    }

    #[test]
    fn validates_video_pro_trim_custom_res_crop_and_subwm_missing_paths() {
        let mut extra = SimpleExtraOptions::default();
        let mut v = VideoProOptions::default();
        let a = AudioProOptions::default();
        let m = MergeProOptions::default();
        let mut s = SubWmOptions::default();

        v.trim_start = "20".into();
        v.trim_end = "10".into();
        v.resolution = 7;
        v.custom_res = "invalid".into();
        v.crop = "badcrop".into();
        let issues = validate_conversion_plan(
            "en",
            true,
            &[PathBuf::from("clip.mp4")],
            SimpleTask::VideoMp4,
            &extra,
            0,
            &v,
            &a,
            &m,
            &s,
            "",
        );
        assert_eq!(issues.len(), 3);

        // Missing BGM file blocks ReplaceBgm
        extra.bgm_path = String::new();
        let bgm_issues = validate_conversion_plan(
            "en",
            false,
            &[PathBuf::from("clip.mp4")],
            SimpleTask::ReplaceBgm,
            &extra,
            0,
            &v,
            &a,
            &m,
            &s,
            "",
        );
        assert!(bgm_issues.iter().any(|i| i.severity == ValidationSeverity::Error));

        // SubWm enabled options with missing paths
        s.sub_mode = 1;
        s.img_enabled = true;
        s.txt_enabled = true;
        s.txt_content = "   ".into();
        let sw_issues = validate_conversion_plan(
            "en",
            true,
            &[PathBuf::from("clip.mp4")],
            SimpleTask::VideoMp4,
            &extra,
            4,
            &v,
            &a,
            &m,
            &s,
            "",
        );
        assert_eq!(sw_issues.len(), 3);
    }

    #[test]
    fn compress_image_uses_png_codec_for_png_and_applies_crop() {
        let mut extra = SimpleExtraOptions::default();
        extra.image_format = "png".into();
        extra.crop = "400:300:10:10".into();
        let args = build_simple_args(
            Path::new("photo.jpg"),
            Path::new("photo.png"),
            SimpleTask::CompressImage,
            SimpleQuality::Balanced,
            &extra,
            None,
            GpuAccel::Cpu,
        );
        assert!(args.windows(2).any(|w| w == ["-c:v", "png"]));
        assert!(!args.iter().any(|a| a == "libwebp"));
        assert!(args.windows(2).any(|w| w == ["-vf", "crop=400:300:10:10"]));
    }

    #[test]
    fn mute_video_with_vf_reencodes_instead_of_copy_and_threads_apply_before_output() {
        let mut extra = SimpleExtraOptions::default();
        extra.crop = "640:360:0:0".into();
        let args = build_simple_args(
            Path::new("in.mp4"),
            Path::new("out.mp4"),
            SimpleTask::MuteVideo,
            SimpleQuality::Balanced,
            &extra,
            Some(10.0),
            GpuAccel::Cpu,
        );
        assert!(args.iter().any(|a| a == "-vf"));
        assert!(!args.windows(2).any(|w| w == ["-c:v", "copy"]));

        let threaded = apply_cpu_threads_to_args(&args, 4);
        assert_eq!(&threaded[..2], &["-threads", "4"]);
        let out_pos = threaded.iter().position(|a| a == "out.mp4").unwrap();
        assert_eq!(&threaded[out_pos - 2..out_pos], &["-threads", "4"]);
    }

    #[test]
    fn target_size_respects_speed_factor_and_doubles_bufsize() {
        let mut extra = SimpleExtraOptions::default();
        extra.target_mb = 10;
        extra.speed = 2.0;
        extra.crop = "640:360:0:0".into();
        let args = build_simple_args(
            Path::new("in.mp4"),
            Path::new("out.mp4"),
            SimpleTask::TargetSize,
            SimpleQuality::Balanced,
            &extra,
            Some(60.0),
            GpuAccel::Cpu,
        );
        let bv_pos = args.iter().position(|a| a == "-b:v").unwrap();
        let buf_pos = args.iter().position(|a| a == "-bufsize").unwrap();
        let bv_num: u32 = args[bv_pos + 1].trim_end_matches('k').parse().unwrap();
        let buf_num: u32 = args[buf_pos + 1].trim_end_matches('k').parse().unwrap();
        // 60s at 2x speed -> 30s effective -> much higher bitrate than 60s
        assert!(bv_num > 2000);
        assert_eq!(buf_num, bv_num * 2);
        assert!(args.iter().any(|a| a == "-vf"));
    }

    #[test]
    fn video_pro_handles_auto_codecs_and_zero_speed_safely() {
        let mut opt = VideoProOptions::default();
        opt.format = "webm".into();
        opt.vcodec = "auto".into();
        opt.acodec = "auto".into();
        opt.speed = 0.0; // must clamp to 0.25 without div0/loop
        let args = build_video_pro_args(
            Path::new("in.mp4"),
            Path::new("out.webm"),
            &opt,
            GpuAccel::Cpu,
            true,
        );
        assert!(args.windows(2).any(|w| w == ["-c:v", "libvpx-vp9"]));
        assert!(args.windows(2).any(|w| w == ["-c:a", "libopus"]));
        assert!(args.iter().any(|a| a.contains("setpts=PTS/0.2500")));
    }

    #[test]
    fn target_bitrate_calculation_is_bounded() {
        let kbps = calculate_target_video_bitrate_kbps(8, 60.0, 96);
        assert!(kbps > 900 && kbps < 1050);
        assert_eq!(calculate_target_video_bitrate_kbps(1, 3600.0, 128), 150);
    }

    #[test]
    fn end_to_end_real_ffmpeg_execution_across_modes() {
        let Some(ff) = crate::hardware::find_ffmpeg("", crate::config::RuntimeMode::Portable) else {
            return;
        };
        let work = std::env::temp_dir().join(format!("ffstudio_e2e_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&work).unwrap();

        let in_mp4 = work.join("sample.mp4");
        let in_mp3 = work.join("bgm.mp3");
        let in_png = work.join("logo.png");
        let in_srt = work.join("subs.srt");

        let mk_vid = Command::new(&ff)
            .args([
                "-y", "-hide_banner", "-loglevel", "error",
                "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=24:duration=1.5",
                "-f", "lavfi", "-i", "sine=frequency=440:duration=1.5",
                "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
                "-c:a", "aac", "-shortest",
            ])
            .arg(&in_mp4)
            .status()
            .unwrap();
        assert!(mk_vid.success(), "failed to synthesize sample.mp4");

        let mk_aud = Command::new(&ff)
            .args([
                "-y", "-hide_banner", "-loglevel", "error",
                "-f", "lavfi", "-i", "sine=frequency=523:duration=1.5",
                "-c:a", "libmp3lame",
            ])
            .arg(&in_mp3)
            .status()
            .unwrap();
        assert!(mk_aud.success(), "failed to synthesize bgm.mp3");

        let mk_png = Command::new(&ff)
            .args([
                "-y", "-hide_banner", "-loglevel", "error",
                "-f", "lavfi", "-i", "color=c=red:size=128x64:d=0.1",
                "-frames:v", "1",
            ])
            .arg(&in_png)
            .status()
            .unwrap();
        assert!(mk_png.success(), "failed to synthesize logo.png");

        std::fs::write(&in_srt, "1\n00:00:00,000 --> 00:00:01,200\nHello FFmpeg Studio\n").unwrap();

        let run_ok = |label: &str, args: Vec<String>, expected_out: &Path| {
            let threaded = apply_cpu_threads_to_args(&args, 2);
            let out = Command::new(&ff).args(&threaded).output().unwrap();
            assert!(
                out.status.success(),
                "{label} failed (code {:?}): {}",
                out.status.code(),
                String::from_utf8_lossy(&out.stderr)
            );
            let sz = std::fs::metadata(expected_out).map(|m| m.len()).unwrap_or(0);
            assert!(sz > 0, "{label} produced empty output file");
        };

        // 1. Simple VideoMp4 + crop + loudnorm + watermark
        let mut s_opt = SimpleExtraOptions::default();
        s_opt.crop = "320:240:10:10".into();
        s_opt.speed = 1.5;
        s_opt.loudnorm = true;
        s_opt.watermark_text = "ManhLuu:50%!".into();
        let out_mp4 = work.join("out_simple.mp4");
        run_ok(
            "Simple VideoMp4",
            build_simple_args(&in_mp4, &out_mp4, SimpleTask::VideoMp4, SimpleQuality::Light, &s_opt, Some(1.5), GpuAccel::Cpu),
            &out_mp4,
        );

        // 2. ExtractAudio (MP3 + FLAC)
        let a_opt = SimpleExtraOptions::default();
        let out_mp3 = work.join("out_audio.mp3");
        run_ok(
            "ExtractAudio MP3",
            build_simple_args(&in_mp4, &out_mp3, SimpleTask::ExtractAudio, SimpleQuality::Balanced, &a_opt, Some(1.5), GpuAccel::Cpu),
            &out_mp3,
        );
        let out_flac = work.join("out_audio.flac");
        run_ok(
            "ExtractAudio FLAC",
            build_simple_args(&in_mp4, &out_flac, SimpleTask::ExtractAudio, SimpleQuality::High, &a_opt, Some(1.5), GpuAccel::Cpu),
            &out_flac,
        );

        // 3. MakeGif + TargetSize + MuteVideo + CaptureThumb
        let out_gif = work.join("out.gif");
        run_ok(
            "MakeGif",
            build_simple_args(&in_mp4, &out_gif, SimpleTask::MakeGif, SimpleQuality::Light, &s_opt, Some(1.5), GpuAccel::Cpu),
            &out_gif,
        );
        let out_target = work.join("out_target.mp4");
        run_ok(
            "TargetSize",
            build_simple_args(&in_mp4, &out_target, SimpleTask::TargetSize, SimpleQuality::Balanced, &s_opt, Some(1.5), GpuAccel::Cpu),
            &out_target,
        );
        let out_mute = work.join("out_mute.mp4");
        run_ok(
            "MuteVideo",
            build_simple_args(&in_mp4, &out_mute, SimpleTask::MuteVideo, SimpleQuality::Balanced, &s_opt, Some(1.5), GpuAccel::Cpu),
            &out_mute,
        );
        let mut thumb_opt = SimpleExtraOptions::default();
        thumb_opt.thumb_time = "00:00:00.50".into();
        let out_thumb = work.join("thumb.jpg");
        run_ok(
            "CaptureThumb",
            build_simple_args(&in_mp4, &out_thumb, SimpleTask::CaptureThumb, SimpleQuality::Balanced, &thumb_opt, Some(1.5), GpuAccel::Cpu),
            &out_thumb,
        );

        // 4. CompressImage PNG & WebP & JPG
        for (fmt, fname) in [("png", "img.png"), ("webp", "img.webp"), ("jpg", "img.jpg")] {
            let mut im_opt = SimpleExtraOptions::default();
            im_opt.image_format = fmt.into();
            im_opt.crop = "64:32:0:0".into();
            let out_im = work.join(fname);
            run_ok(
                &format!("CompressImage {fmt}"),
                build_simple_args(&in_png, &out_im, SimpleTask::CompressImage, SimpleQuality::Balanced, &im_opt, None, GpuAccel::Cpu),
                &out_im,
            );
        }

        // 5. ReplaceBgm (mix + crop)
        let mut bgm_opt = SimpleExtraOptions::default();
        bgm_opt.bgm_path = in_mp3.to_string_lossy().into_owned();
        bgm_opt.bgm_mix = true;
        bgm_opt.bgm_vol_pct = 75;
        bgm_opt.crop = "480:320:0:0".into();
        let out_bgm = work.join("out_bgm.mp4");
        run_ok(
            "ReplaceBgm Mix",
            build_simple_args(&in_mp4, &out_bgm, SimpleTask::ReplaceBgm, SimpleQuality::Balanced, &bgm_opt, Some(1.5), GpuAccel::Cpu),
            &out_bgm,
        );

        // 6. VideoPro (custom_res + auto codecs + reverse + speed)
        let mut vp = VideoProOptions::default();
        vp.format = "mp4".into();
        vp.vcodec = "auto".into();
        vp.acodec = "auto".into();
        vp.resolution = 7;
        vp.custom_res = "320x180".into();
        vp.preset = "ultrafast".into();
        vp.speed = 1.25;
        vp.reverse = true;
        let out_vpro = work.join("out_vpro.mp4");
        run_ok("VideoPro", build_video_pro_args(&in_mp4, &out_vpro, &vp, GpuAccel::Cpu, true), &out_vpro);

        // 7. SubWm (hardsub + drawtext + PNG overlay)
        let mut sw = SubWmOptions::default();
        sw.sub_mode = 1;
        sw.sub_path = in_srt.to_string_lossy().into_owned();
        sw.txt_enabled = true;
        sw.txt_content = "Demo: 100%".into();
        sw.img_enabled = true;
        sw.img_path = in_png.to_string_lossy().into_owned();
        let out_sw = work.join("out_subwm.mp4");
        run_ok("SubWm", build_subwm_args(&in_mp4, &out_sw, &sw, true), &out_sw);

        // 8. Merge via spawn_batch_runner & verify temp cleanup
        let out_merged = work.join("merged.mp4");
        let job = build_merge_job(&[in_mp4.clone(), in_mp4.clone()], &out_merged, false, "mp4", true).unwrap();
        let tmp_list = job.temp_files[0].clone();
        assert!(tmp_list.exists());
        let rx = spawn_batch_runner(
            ff.clone(),
            vec![job],
            Arc::new(AtomicBool::new(false)),
            Arc::new(Mutex::new(None)),
            2,
            0,
        );
        let mut finished_ok = false;
        while let Ok(ev) = rx.recv() {
            if let RunnerEvent::AllFinished { ok_count, fail_count, cancelled } = ev {
                assert_eq!(ok_count, 1);
                assert_eq!(fail_count, 0);
                assert!(!cancelled);
                finished_ok = true;
                break;
            }
        }
        assert!(finished_ok);
        assert!(out_merged.is_file());
        assert!(!tmp_list.exists(), "temp concat file must be cleaned up");

        let _ = std::fs::remove_dir_all(&work);
    }

    #[test]
    fn regression_fixes_custom_cli_quotes_mov_softsub_hevc_amf_merge_est_and_threads() {
        // 1. Custom CLI respects quoted arguments containing spaces
        let cli_args = build_custom_cli_args(
            Path::new("my clip.mp4"),
            Path::new("my out.mp4"),
            r#"-i "{in}" -vf "scale=1280:720, drawtext=text='Hello World'" -c:v libx264 "{out}""#,
            true,
        );
        assert!(cli_args.iter().any(|a| a == "my clip.mp4"));
        assert!(cli_args.iter().any(|a| a == "my out.mp4"));
        assert!(cli_args.iter().any(|a| a == "scale=1280:720, drawtext=text='Hello World'"));

        // 2. MOV softsub uses mov_text + faststart (not srt)
        let mut sw = SubWmOptions::default();
        sw.format = "mov".into();
        sw.sub_mode = 2;
        sw.sub_path = "subs.srt".into();
        let mov_args = build_subwm_args(Path::new("in.mp4"), Path::new("out.mov"), &sw, true);
        assert!(mov_args.windows(2).any(|w| w == ["-c:s", "mov_text"]));
        assert!(mov_args.windows(2).any(|w| w == ["-movflags", "+faststart"]));

        // 3. hevc_amf omits unsupported -qp_b while h264_amf includes it
        let mut vp_hevc = VideoProOptions::default();
        vp_hevc.vcodec = "libx265".into();
        vp_hevc.gpu_mode = 4; // AMF
        let hevc_amf_args = build_video_pro_args(Path::new("in.mp4"), Path::new("out.mp4"), &vp_hevc, GpuAccel::Amf, true);
        assert!(hevc_amf_args.windows(2).any(|w| w == ["-c:v", "hevc_amf"]));
        assert!(!hevc_amf_args.iter().any(|a| a == "-qp_b"));

        let mut vp_h264 = VideoProOptions::default();
        vp_h264.vcodec = "libx264".into();
        vp_h264.gpu_mode = 4; // AMF
        let h264_amf_args = build_video_pro_args(Path::new("in.mp4"), Path::new("out.mp4"), &vp_h264, GpuAccel::Amf, true);
        assert!(h264_amf_args.windows(2).any(|w| w == ["-c:v", "h264_amf"]));
        assert!(h264_amf_args.iter().any(|a| a == "-qp_b"));

        // 4. MergeVideos size estimator does not double total queue bytes
        let est = estimate_output_size_mb(
            100 * 1_048_576,
            Some(60.0),
            false,
            SimpleTask::MergeVideos,
            SimpleQuality::Balanced,
            &SimpleExtraOptions::default(),
            &VideoProOptions::default(),
        );
        assert!((est - 100.0).abs() < 0.1, "MergeVideos estimate should equal sum (~100 MB), got {est}");

        // 5. apply_cpu_threads_to_args does not duplicate -threads when already set
        let custom_threaded = vec!["-y".into(), "-threads".into(), "8".into(), "-i".into(), "in.mp4".into(), "out.mp4".into()];
        let after = apply_cpu_threads_to_args(&custom_threaded, 2);
        assert_eq!(after, custom_threaded);

        // 6. SubWm validation catches non-existent subtitle & logo files
        let mut sw_bad = SubWmOptions::default();
        sw_bad.sub_mode = 1;
        sw_bad.sub_path = "nonexistent_sub_file_12345.srt".into();
        sw_bad.img_enabled = true;
        sw_bad.img_path = "nonexistent_logo_12345.png".into();
        let issues = validate_conversion_plan(
            "en",
            true,
            &[PathBuf::from("clip.mp4")],
            SimpleTask::VideoMp4,
            &SimpleExtraOptions::default(),
            4,
            &VideoProOptions::default(),
            &AudioProOptions::default(),
            &MergeProOptions::default(),
            &sw_bad,
            "",
        );
        assert_eq!(issues.len(), 2);
    }

    #[test]
    fn v4_features_watermark_style_eq_reframe_9x16_and_split_video() {
        let mut extra = SimpleExtraOptions::default();
        extra.watermark_text = "My Brand".into();
        extra.watermark_pos = 0; // Top-Left
        extra.watermark_size = 36;
        extra.watermark_color = "yellow".into();
        extra.watermark_opacity = 75;
        extra.brightness = 0.1;
        extra.contrast = 1.2;
        extra.saturation = 1.3;
        extra.reframe_9x16_blur = true;

        let args = build_simple_args(
            Path::new("in.mp4"),
            Path::new("out.mp4"),
            SimpleTask::VideoMp4,
            SimpleQuality::Balanced,
            &extra,
            Some(30.0),
            GpuAccel::Cpu,
        );
        let fc = args.iter().find(|a| a.contains("boxblur=24:4")).expect("9:16 blur filter_complex");
        assert!(fc.contains("eq=brightness=0.10:contrast=1.20:saturation=1.30"));
        assert!(fc.contains("drawtext=text='My Brand':fontcolor=yellow@0.75:fontsize=36:x=24:y=24"));

        // SplitVideo produces lossless segment args
        extra.split_segment_sec = 45;
        let split_args = build_simple_args(
            Path::new("long.mp4"),
            Path::new("long_part%03d.mp4"),
            SimpleTask::SplitVideo,
            SimpleQuality::Balanced,
            &extra,
            Some(300.0),
            GpuAccel::Cpu,
        );
        assert!(split_args.windows(2).any(|w| w == ["-f", "segment"]));
        assert!(split_args.windows(2).any(|w| w == ["-segment_time", "45"]));
        assert!(split_args.windows(2).any(|w| w == ["-c", "copy"]));
    }
}
