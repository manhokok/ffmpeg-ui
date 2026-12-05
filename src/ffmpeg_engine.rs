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
const CREATE_NO_WINDOW: u32 = 0x08000000;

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
}

impl Default for SimpleExtraOptions {
    fn default() -> Self {
        Self {
            target_mb: 25,
            trim_start: String::new(),
            trim_end: String::new(),
            thumb_time: "00:00:02".to_string(),
            overwrite: true,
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
    pub trim_start: String,
    pub trim_end: String,
    pub crop: String,
    pub yuv420p: bool,
    pub faststart: bool,
    pub strip_meta: bool,
    pub keep_subs: bool,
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
            trim_start: String::new(),
            trim_end: String::new(),
            crop: String::new(),
            yuv420p: true,
            faststart: true,
            strip_meta: false,
            keep_subs: false,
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
    if codec == "copy" {
        args.extend(["-c:v".into(), "copy".into()]);
        return;
    }

    let enc = if gpu != GpuAccel::Cpu && (codec == "libx264" || codec == "libx265") {
        let base = if codec == "libx264" { "h264" } else { "hevc" };
        let suf = match gpu {
            GpuAccel::Nvenc => "nvenc",
            GpuAccel::Qsv => "qsv",
            GpuAccel::Amf => "amf",
            GpuAccel::Cpu => "",
        };
        format!("{base}_{suf}")
    } else {
        codec.to_string()
    };

    args.extend(["-c:v".into(), enc.clone()]);
    if !vbitrate.trim().is_empty() {
        let br = vbitrate.trim().to_string();
        args.extend(["-b:v".into(), br.clone(), "-maxrate".into(), br.clone(), "-bufsize".into(), format!("{br}")]);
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
            "-qp_b".into(),
            q,
        ]);
    } else if enc == "prores_ks" {
        args.extend(["-profile:v".into(), "3".into()]);
    }

    if enc == "libvpx-vp9" {
        args.extend(["-row-mt".into(), "1".into()]);
    }
    if (enc == "libx264" || enc == "libx265") && !preset.is_empty() {
        args.extend(["-preset".into(), preset.to_string()]);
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

    match task {
        SimpleTask::VideoMp4 => {
            if auto_gpu != GpuAccel::Cpu && quality != SimpleQuality::LosslessCopy {
                args.extend(["-hwaccel".into(), "auto".into()]);
            }
            if has_trim_start {
                args.extend(["-ss".into(), extra.trim_start.trim().replace(',', ".")]);
            }
            if has_trim_end {
                args.extend(["-to".into(), extra.trim_end.trim().replace(',', ".")]);
            }
            args.extend(["-i".into(), input.to_string_lossy().into_owned()]);
            let (codec, crf, preset, abr) = match quality {
                SimpleQuality::Light => ("libx264", 28, "fast", "128k"),
                SimpleQuality::Balanced => ("libx264", 23, "medium", "192k"),
                SimpleQuality::High => ("libx264", 18, "slow", "256k"),
                SimpleQuality::LosslessCopy => ("copy", 0, "", "192k"),
            };
            push_video_codec_args(&mut args, codec, auto_gpu, crf, preset, "", "mp4", true);
            if codec == "copy" {
                args.extend(["-c:a".into(), "copy".into()]);
            } else {
                args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), abr.into()]);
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
            let vf = format!(
                "fps={fps},scale={width}:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse"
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
                output.to_string_lossy().into_owned(),
            ]);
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
            args.extend([
                "-vf".into(),
                "scale='min(1280,iw)':'min(720,ih)':force_original_aspect_ratio=decrease,pad=ceil(iw/2)*2:ceil(ih/2)*2".into(),
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                "128k".into(),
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
                1.0,
            )
            .unwrap_or(60.0);
            let audio_kbps = if extra.target_mb <= 10 { 96 } else { 128 };
            let v_kbps = calculate_target_video_bitrate_kbps(extra.target_mb, est_dur, audio_kbps);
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
            args.extend([
                "-i".into(),
                input.to_string_lossy().into_owned(),
                "-c:v".into(),
                "copy".into(),
                "-an".into(),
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
                "-q:v".into(),
                "2".into(),
                output.to_string_lossy().into_owned(),
            ]);
        }
        SimpleTask::MergeVideos => {
            args.extend([
                "-f".into(),
                "concat".into(),
                "-safe".into(),
                "0".into(),
                "-i".into(),
                input.to_string_lossy().into_owned(),
                "-c".into(),
                "copy".into(),
                output.to_string_lossy().into_owned(),
            ]);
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
    if (opt.speed - 1.0).abs() > 0.001 {
        vf.push(format!("setpts=PTS/{:.4}", opt.speed));
    }

    let mut af: Vec<String> = Vec::new();
    if (opt.speed - 1.0).abs() > 0.001 {
        let mut f = opt.speed;
        while f > 2.0 {
            af.push("atempo=2".into());
            f /= 2.0;
        }
        while f < 0.5 {
            af.push("atempo=0.5".into());
            f *= 2.0;
        }
        af.push(format!("atempo={:.4}", f));
    }

    let mut args = vec![
        if overwrite { "-y" } else { "-n" }.into(),
        "-hide_banner".into(),
        "-nostdin".into(),
        "-stats".into(),
    ];
    if gpu != GpuAccel::Cpu && opt.vcodec != "copy" {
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

    let eff_vc = if opt.vcodec == "copy" && (!vf.is_empty() || !opt.fps.is_empty()) {
        "libx264"
    } else if opt.vcodec.is_empty() {
        "libx264"
    } else {
        opt.vcodec.as_str()
    };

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
    if !opt.fps.is_empty() && eff_vc != "copy" {
        args.extend(["-r".into(), opt.fps.clone()]);
    }

    match opt.acodec.as_str() {
        "none" => args.push("-an".into()),
        "copy" if af.is_empty() => args.extend(["-c:a".into(), "copy".into()]),
        other => {
            let ac = if other.is_empty() || other == "copy" {
                "aac"
            } else {
                other
            };
            args.extend(["-c:a".into(), ac.into()]);
            if !matches!(ac, "flac" | "pcm_s16le" | "pcm_s16be") {
                args.extend(["-b:a".into(), opt.abitrate.clone()]);
            }
        }
    }
    if !af.is_empty() && opt.acodec != "none" {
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
    if opt.mode == 0 {
        let mut vf = format!("fps={}", opt.fps);
        if opt.width > 0 {
            vf.push_str(&format!(",scale={}:-1:flags=lanczos", opt.width));
        }
        if opt.hq_palette {
            vf.push_str(",split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse");
        }
        args.extend(["-vf".into(), vf, "-loop".into(), "0".into()]);
    } else if opt.mode == 1 {
        let mut vf = format!("fps={}", opt.fps);
        if opt.width > 0 {
            vf.push_str(&format!(",scale={}:-1", opt.width));
        }
        args.extend(["-vf".into(), vf]);
        if opt.image_format == "jpg" {
            args.extend(["-q:v".into(), "2".into()]);
        }
    } else {
        args.extend(["-frames:v".into(), "1".into()]);
        if opt.image_format == "jpg" {
            args.extend(["-q:v".into(), "2".into()]);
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

    let audio_only = matches!(ext, "mp3" | "m4a" | "wav" | "flac");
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
        list_path.to_string_lossy().into_owned(),
    ];
    if audio_only {
        args.push("-vn".into());
    }
    if !reencode {
        args.extend(["-c".into(), "copy".into()]);
    } else if audio_only {
        let ac = audio_codec_for_ext(ext);
        args.extend(["-c:a".into(), ac.into()]);
        if !matches!(ac, "flac" | "pcm_s16le") {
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

    Some(ConversionJob {
        input: inputs[0].clone(),
        output: output.to_path_buf(),
        args,
        temp_files: vec![list_path],
        speed_factor: 1.0,
        expected_duration_sec: None,
    })
}

fn esc_ff_path(p: &str) -> String {
    p.replace('\\', "/").replace(':', "\\:")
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
            opt.sub_size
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
        let safe_txt = opt.txt_content.replace('\'', "\\'").replace(':', "\\:");
        chain.push(format!(
            "drawtext=text='{safe_txt}':fontsize={}:fontcolor={}:shadowcolor=black@0.6:shadowx=2:shadowy=2:{xy}",
            opt.txt_size, opt.txt_color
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
            if opt.format == "mp4" {
                "mov_text".into()
            } else {
                "srt".into()
            },
        ]);
    }
    if opt.format == "mp4" {
        args.extend(["-movflags".into(), "+faststart".into()]);
    }
    args.push(output.to_string_lossy().into_owned());
    args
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
    for tok in template.split_whitespace() {
        if tok == "{in}" {
            args.push(input.to_string_lossy().into_owned());
        } else if tok == "{out}" {
            args.push(output.to_string_lossy().into_owned());
        } else {
            args.push(tok.to_string());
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

pub fn spawn_batch_runner(
    ffmpeg_path: PathBuf,
    jobs: Vec<ConversionJob>,
    cancel_flag: Arc<AtomicBool>,
    active_child: Arc<Mutex<Option<Child>>>,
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
            let mut cmd = Command::new(&ffmpeg_path);
            cmd.args(&job.args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped());
            #[cfg(windows)]
            cmd.creation_flags(CREATE_NO_WINDOW);

            match cmd.spawn() {
                Ok(mut child) => {
                    let stderr = child.stderr.take();
                    {
                        if let Ok(mut guard) = active_child.lock() {
                            *guard = Some(child);
                        }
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

                    let code = {
                        let mut guard = active_child.lock().unwrap();
                        if let Some(mut ch) = guard.take() {
                            ch.wait().ok().and_then(|s| s.code()).unwrap_or(-1)
                        } else {
                            -1
                        }
                    };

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
                    });
                }
                Err(e) => {
                    fail_count += 1;
                    let _ = tx.send(RunnerEvent::Log(format!("ERROR: {e}")));
                    let _ = tx.send(RunnerEvent::JobDone {
                        job_index: idx,
                        ok: false,
                        code: -1,
                        output: job.output.clone(),
                    });
                }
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
