use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CropAspect {
    Free,
    Ratio1x1,
    Ratio16x9,
    Ratio9x16,
    Ratio4x3,
}

impl CropAspect {
    pub fn label(self, is_vi: bool) -> &'static str {
        match self {
            Self::Free => {
                if is_vi {
                    "Tự do"
                } else {
                    "Free"
                }
            }
            Self::Ratio1x1 => "1:1",
            Self::Ratio16x9 => "16:9",
            Self::Ratio9x16 => "9:16",
            Self::Ratio4x3 => "4:3",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CropRectNorm {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Default for CropRectNorm {
    fn default() -> Self {
        Self {
            x: 0.1,
            y: 0.1,
            w: 0.8,
            h: 0.8,
        }
    }
}

pub fn compute_aspect_crop(aspect: CropAspect, nat_w: u32, nat_h: u32) -> CropRectNorm {
    let target = match aspect {
        CropAspect::Free => return CropRectNorm::default(),
        CropAspect::Ratio1x1 => 1.0_f32,
        CropAspect::Ratio16x9 => 16.0 / 9.0,
        CropAspect::Ratio9x16 => 9.0 / 16.0,
        CropAspect::Ratio4x3 => 4.0 / 3.0,
    };
    let mw = (nat_w.max(1)) as f32;
    let mh = (nat_h.max(1)) as f32;
    let media_aspect = mw / mh;

    let (w, h) = if media_aspect > target {
        let h = 0.92_f32;
        let w = (h * (target / media_aspect)).min(0.98);
        (w, h)
    } else {
        let w = 0.92_f32;
        let h = (w * (media_aspect / target)).min(0.98);
        (w, h)
    };
    CropRectNorm {
        x: ((1.0 - w) * 0.5).clamp(0.0, 0.95),
        y: ((1.0 - h) * 0.5).clamp(0.0, 0.95),
        w: w.clamp(0.05, 1.0),
        h: h.clamp(0.05, 1.0),
    }
}

/// Converts a normalized crop rectangle into an even-pixel FFmpeg `crop=w:h:x:y` string.
pub fn crop_rect_to_ffmpeg(rect: CropRectNorm, nat_w: u32, nat_h: u32) -> String {
    if nat_w < 16 || nat_h < 16 {
        return String::new();
    }
    if rect.x <= 0.01 && rect.y <= 0.01 && rect.w >= 0.98 && rect.h >= 0.98 {
        return String::new();
    }
    let mut w = ((rect.w.clamp(0.05, 1.0) * nat_w as f32).round() as u32) & !1;
    let mut h = ((rect.h.clamp(0.05, 1.0) * nat_h as f32).round() as u32) & !1;
    w = w.clamp(16, nat_w & !1);
    h = h.clamp(16, nat_h & !1);
    let max_x = nat_w.saturating_sub(w);
    let max_y = nat_h.saturating_sub(h);
    let x = ((rect.x.clamp(0.0, 1.0) * nat_w as f32).round() as u32).min(max_x) & !1;
    let y = ((rect.y.clamp(0.0, 1.0) * nat_h as f32).round() as u32).min(max_y) & !1;
    format!("{w}:{h}:{x}:{y}")
}

pub fn format_timecode(sec: f64, with_centis: bool) -> String {
    let clamped = if sec.is_finite() && sec > 0.0 { sec } else { 0.0 };
    let total_cs = (clamped * 100.0).round() as u64;
    let cs = total_cs % 100;
    let total_s = total_cs / 100;
    let s = total_s % 60;
    let total_m = total_s / 60;
    let m = total_m % 60;
    let h = total_m / 60;
    if with_centis {
        format!("{h:02}:{m:02}:{s:02}.{cs:02}")
    } else {
        format!("{h:02}:{m:02}:{s:02}")
    }
}

pub fn parse_timecode(raw: &str) -> Option<f64> {
    let s = raw.trim().replace(',', ".");
    if s.is_empty() {
        return None;
    }
    let parts: Vec<&str> = s.split(':').collect();
    match parts.len() {
        1 => parts[0].parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0),
        2 => {
            let m = parts[0].parse::<f64>().ok()?;
            let sec = parts[1].parse::<f64>().ok()?;
            Some((m * 60.0 + sec).max(0.0))
        }
        3 => {
            let h = parts[0].parse::<f64>().ok()?;
            let m = parts[1].parse::<f64>().ok()?;
            let sec = parts[2].parse::<f64>().ok()?;
            Some((h * 3600.0 + m * 60.0 + sec).max(0.0))
        }
        _ => None,
    }
}

pub fn generate_waveform_bars(seed: &str, count: usize) -> Vec<f32> {
    let mut hash: u64 = 2166136261;
    for b in seed.bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(16777619);
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let x = (i as f64 + 1.0) * 0.42 + (hash % 19) as f64;
        let v = (x.sin().abs() * 0.55 + (x * 2.3).cos().abs() * 0.35 + 0.1).clamp(0.12, 0.98);
        out.push(v as f32);
    }
    out
}

pub fn transform_rgba(rgba: &[u8], w: usize, h: usize, rotate_idx: usize) -> (Vec<u8>, usize, usize) {
    if rotate_idx == 0 || w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return (rgba.to_vec(), w, h);
    }
    let get_px = |x: usize, y: usize| -> [u8; 4] {
        let idx = (y * w + x) * 4;
        [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]]
    };
    match rotate_idx {
        // 1 = 90 CW
        1 => {
            let (nw, nh) = (h, w);
            let mut out = vec![0u8; nw * nh * 4];
            for y in 0..h {
                for x in 0..w {
                    let nx = h - 1 - y;
                    let ny = x;
                    let dst = (ny * nw + nx) * 4;
                    let px = get_px(x, y);
                    out[dst..dst + 4].copy_from_slice(&px);
                }
            }
            (out, nw, nh)
        }
        // 2 = 90 CCW
        2 => {
            let (nw, nh) = (h, w);
            let mut out = vec![0u8; nw * nh * 4];
            for y in 0..h {
                for x in 0..w {
                    let nx = y;
                    let ny = w - 1 - x;
                    let dst = (ny * nw + nx) * 4;
                    let px = get_px(x, y);
                    out[dst..dst + 4].copy_from_slice(&px);
                }
            }
            (out, nw, nh)
        }
        // 3 = 180
        3 => {
            let mut out = vec![0u8; w * h * 4];
            for y in 0..h {
                for x in 0..w {
                    let nx = w - 1 - x;
                    let ny = h - 1 - y;
                    let dst = (ny * w + nx) * 4;
                    let px = get_px(x, y);
                    out[dst..dst + 4].copy_from_slice(&px);
                }
            }
            (out, w, h)
        }
        // 4 = HFlip
        4 => {
            let mut out = vec![0u8; w * h * 4];
            for y in 0..h {
                for x in 0..w {
                    let nx = w - 1 - x;
                    let dst = (y * w + nx) * 4;
                    let px = get_px(x, y);
                    out[dst..dst + 4].copy_from_slice(&px);
                }
            }
            (out, w, h)
        }
        // 5 = VFlip
        5 => {
            let mut out = vec![0u8; w * h * 4];
            for y in 0..h {
                for x in 0..w {
                    let ny = h - 1 - y;
                    let dst = (ny * w + x) * 4;
                    let px = get_px(x, y);
                    out[dst..dst + 4].copy_from_slice(&px);
                }
            }
            (out, w, h)
        }
        _ => (rgba.to_vec(), w, h),
    }
}

#[derive(Debug, Clone)]
pub struct PreviewFrameResult {
    pub request_id: u64,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    pub natural_w: u32,
    pub natural_h: u32,
    pub error: Option<String>,
}

fn is_direct_image(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .as_deref(),
        Some("png" | "jpg" | "jpeg" | "webp")
    )
}

pub fn spawn_preview_frame(
    ffmpeg_path: Option<PathBuf>,
    media_path: PathBuf,
    timestamp_sec: f64,
    request_id: u64,
) -> mpsc::Receiver<PreviewFrameResult> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let res = decode_frame_sync(ffmpeg_path.as_deref(), &media_path, timestamp_sec, request_id);
        let _ = tx.send(res);
    });
    rx
}

fn decode_frame_sync(
    ffmpeg_path: Option<&Path>,
    media_path: &Path,
    timestamp_sec: f64,
    request_id: u64,
) -> PreviewFrameResult {
    if is_direct_image(media_path) {
        return match image::open(media_path) {
            Ok(img) => {
                let nat_w = img.width();
                let nat_h = img.height();
                let scaled = if nat_w > 720 || nat_h > 480 {
                    img.thumbnail(720, 480)
                } else {
                    img
                };
                let rgba = scaled.to_rgba8();
                PreviewFrameResult {
                    request_id,
                    width: rgba.width() as usize,
                    height: rgba.height() as usize,
                    rgba: rgba.into_raw(),
                    natural_w: nat_w,
                    natural_h: nat_h,
                    error: None,
                }
            }
            Err(e) => PreviewFrameResult {
                request_id,
                width: 0,
                height: 0,
                rgba: Vec::new(),
                natural_w: 0,
                natural_h: 0,
                error: Some(format!("Image decode error: {e}")),
            },
        };
    }

    let Some(ff) = ffmpeg_path else {
        return PreviewFrameResult {
            request_id,
            width: 0,
            height: 0,
            rgba: Vec::new(),
            natural_w: 0,
            natural_h: 0,
            error: Some("FFmpeg needed for live video frame preview".into()),
        };
    };

    let ts = format!("{:.2}", timestamp_sec.max(0.0));
    let mut cmd = Command::new(ff);
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-ss",
        &ts,
        "-i",
    ])
    .arg(media_path)
    .args([
        "-frames:v",
        "1",
        "-vf",
        "scale='min(720,iw)':-2",
        "-f",
        "image2pipe",
        "-vcodec",
        "png",
        "-",
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null());

    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    match cmd.output() {
        Ok(out) if out.status.success() && !out.stdout.is_empty() => {
            match image::load_from_memory(&out.stdout) {
                Ok(img) => {
                    let rgba = img.to_rgba8();
                    let w = rgba.width();
                    let h = rgba.height();
                    PreviewFrameResult {
                        request_id,
                        width: w as usize,
                        height: h as usize,
                        rgba: rgba.into_raw(),
                        // Frame was scaled to <=720px wide; leave natural dims at 0 so caller keeps probed source resolution
                        natural_w: 0,
                        natural_h: 0,
                        error: None,
                    }
                }
                Err(e) => PreviewFrameResult {
                    request_id,
                    width: 0,
                    height: 0,
                    rgba: Vec::new(),
                    natural_w: 0,
                    natural_h: 0,
                    error: Some(format!("Frame PNG decode failed: {e}")),
                },
            }
        }
        _ => PreviewFrameResult {
            request_id,
            width: 0,
            height: 0,
            rgba: Vec::new(),
            natural_w: 0,
            natural_h: 0,
            error: Some("No video frame at timestamp".into()),
        },
    }
}

use std::io::Read;
use std::process::Child;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct StreamedFrame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    pub media_sec: f64,
}

/// Computes even-pixel stream dimensions fitting inside `max_w x max_h` while keeping aspect ratio.
pub fn compute_stream_dimensions(nat_w: u32, nat_h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    let nw = if nat_w >= 16 { nat_w } else { 640 };
    let nh = if nat_h >= 16 { nat_h } else { 360 };
    let scale = (max_w as f32 / nw as f32)
        .min(max_h as f32 / nh as f32)
        .min(1.0);
    let mut w = ((nw as f32 * scale).round() as u32) & !1;
    let mut h = ((nh as f32 * scale).round() as u32) & !1;
    if w < 16 {
        w = 16;
    }
    if h < 16 {
        h = 16;
    }
    (w, h)
}

/// Builds a valid FFmpeg `atempo` chain for arbitrary playback speeds (0.25x..4.0x).
pub fn build_atempo_filter(speed: f64) -> Option<String> {
    let s = speed.clamp(0.25, 4.0);
    if (s - 1.0).abs() < 0.01 {
        return None;
    }
    let mut rem = s;
    let mut chain = Vec::new();
    while rem > 2.0 + 1e-6 {
        chain.push("atempo=2.0".to_string());
        rem /= 2.0;
    }
    while rem < 0.5 - 1e-6 {
        chain.push("atempo=0.5".to_string());
        rem /= 0.5;
    }
    chain.push(format!("atempo={rem:.4}"));
    Some(chain.join(","))
}

pub struct PlaybackSession {
    stop_flag: Arc<AtomicBool>,
    muted_flag: Arc<AtomicBool>,
    ended_flag: Arc<AtomicBool>,
    latest_frame: Arc<Mutex<Option<StreamedFrame>>>,
    video_child: Arc<Mutex<Option<Child>>>,
    audio_child: Arc<Mutex<Option<Child>>>,
    start_sec: f64,
    out_sec: f64,
    speed: f64,
    started_at: Instant,
}

impl PlaybackSession {
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        ffmpeg_path: PathBuf,
        media_path: PathBuf,
        is_audio_only: bool,
        start_sec: f64,
        out_sec: f64,
        speed: f64,
        nat_w: u32,
        nat_h: u32,
        muted: bool,
    ) -> Self {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let muted_flag = Arc::new(AtomicBool::new(muted));
        let ended_flag = Arc::new(AtomicBool::new(false));
        let latest_frame: Arc<Mutex<Option<StreamedFrame>>> = Arc::new(Mutex::new(None));
        let video_child: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
        let audio_child: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));

        let safe_start = start_sec.max(0.0);
        let safe_out = out_sec.max(safe_start + 0.1);
        let safe_speed = speed.clamp(0.25, 4.0);
        let started_at = Instant::now();

        // 1. Persistent 24 FPS raw-RGBA Video Streamer Thread
        if !is_audio_only {
            let ff_v = ffmpeg_path.clone();
            let mp_v = media_path.clone();
            let stop_v = Arc::clone(&stop_flag);
            let ended_v = Arc::clone(&ended_flag);
            let slot_v = Arc::clone(&latest_frame);
            let child_v = Arc::clone(&video_child);
            let (sw, sh) = compute_stream_dimensions(nat_w, nat_h, 640, 360);

            thread::spawn(move || {
                const STREAM_FPS: f64 = 24.0;
                let vf = if (safe_speed - 1.0).abs() > 0.01 {
                    format!(
                        "setpts=PTS/{safe_speed:.4},fps={STREAM_FPS},scale={sw}:{sh}:flags=fast_bilinear"
                    )
                } else {
                    format!("fps={STREAM_FPS},scale={sw}:{sh}:flags=fast_bilinear")
                };

                let ts = format!("{safe_start:.3}");
                let mut cmd = Command::new(&ff_v);
                cmd.args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-ss",
                    &ts,
                    "-i",
                ])
                .arg(&mp_v)
                .args([
                    "-an",
                    "-sn",
                    "-dn",
                    "-vf",
                    &vf,
                    "-pix_fmt",
                    "rgba",
                    "-f",
                    "rawvideo",
                    "pipe:1",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());

                #[cfg(windows)]
                {
                    cmd.creation_flags(CREATE_NO_WINDOW);
                }

                let Ok(mut child) = cmd.spawn() else {
                    ended_v.store(true, Ordering::Relaxed);
                    return;
                };
                let Some(mut stdout) = child.stdout.take() else {
                    let _ = child.kill();
                    let _ = child.wait();
                    ended_v.store(true, Ordering::Relaxed);
                    return;
                };
                if let Ok(mut guard) = child_v.lock() {
                    *guard = Some(child);
                }

                let frame_bytes = (sw as usize) * (sh as usize) * 4;
                let mut buf = vec![0u8; frame_bytes];
                let mut frame_idx: u64 = 0;
                let stream_t0 = Instant::now();

                while !stop_v.load(Ordering::Relaxed) {
                    if stdout.read_exact(&mut buf).is_err() {
                        break;
                    }
                    let elapsed_stream = frame_idx as f64 / STREAM_FPS;
                    let media_sec = safe_start + elapsed_stream * safe_speed;
                    if media_sec > safe_out + 0.04 {
                        break;
                    }

                    // Pace cleanly to 24 FPS wall-clock so video stays in sync with audio
                    let target_t = Duration::from_secs_f64(elapsed_stream);
                    while !stop_v.load(Ordering::Relaxed) {
                        let now_el = stream_t0.elapsed();
                        if now_el >= target_t {
                            break;
                        }
                        let rem = target_t - now_el;
                        thread::sleep(rem.min(Duration::from_millis(5)));
                    }
                    if stop_v.load(Ordering::Relaxed) {
                        break;
                    }

                    if let Ok(mut lock) = slot_v.lock() {
                        *lock = Some(StreamedFrame {
                            width: sw as usize,
                            height: sh as usize,
                            rgba: buf.clone(),
                            media_sec,
                        });
                    }
                    frame_idx += 1;
                }

                if let Ok(mut guard) = child_v.lock() {
                    if let Some(mut c) = guard.take() {
                        let _ = c.kill();
                        let _ = c.wait();
                    }
                }
                if !stop_v.load(Ordering::Relaxed) {
                    ended_v.store(true, Ordering::Relaxed);
                }
            });
        }

        // 2. Persistent Synchronized Audio Streamer Thread (Win32 waveOut on Windows)
        {
            let ff_a = ffmpeg_path;
            let mp_a = media_path;
            let stop_a = Arc::clone(&stop_flag);
            let muted_a = Arc::clone(&muted_flag);
            let ended_a = Arc::clone(&ended_flag);
            let child_a = Arc::clone(&audio_child);

            thread::spawn(move || {
                run_audio_stream(
                    &ff_a,
                    &mp_a,
                    is_audio_only,
                    safe_start,
                    safe_out,
                    safe_speed,
                    stop_a,
                    muted_a,
                    ended_a,
                    child_a,
                );
            });
        }

        Self {
            stop_flag,
            muted_flag,
            ended_flag,
            latest_frame,
            video_child,
            audio_child,
            start_sec: safe_start,
            out_sec: safe_out,
            speed: safe_speed,
            started_at,
        }
    }

    pub fn set_muted(&self, muted: bool) {
        self.muted_flag.store(muted, Ordering::Relaxed);
    }

    pub fn take_latest_frame(&self) -> Option<StreamedFrame> {
        self.latest_frame.lock().ok().and_then(|mut g| g.take())
    }

    pub fn current_sec(&self) -> f64 {
        (self.start_sec + self.started_at.elapsed().as_secs_f64() * self.speed).min(self.out_sec)
    }

    pub fn is_ended(&self) -> bool {
        self.ended_flag.load(Ordering::Relaxed)
            || self.current_sec() >= self.out_sec - 0.02
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Ok(mut guard) = self.video_child.lock() {
            if let Some(mut c) = guard.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
        if let Ok(mut guard) = self.audio_child.lock() {
            if let Some(mut c) = guard.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }
}

impl Drop for PlaybackSession {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn run_audio_stream(
    ffmpeg_path: &Path,
    media_path: &Path,
    is_audio_only: bool,
    start_sec: f64,
    out_sec: f64,
    speed: f64,
    stop_flag: Arc<AtomicBool>,
    muted_flag: Arc<AtomicBool>,
    ended_flag: Arc<AtomicBool>,
    child_slot: Arc<Mutex<Option<Child>>>,
) {
    use windows_sys::Win32::Media::Audio::{
        waveOutClose, waveOutOpen, waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader,
        waveOutWrite, CALLBACK_NULL, HWAVEOUT, WAVEFORMATEX, WAVEHDR, WAVE_FORMAT_PCM,
        WAVE_MAPPER, WHDR_INQUEUE, WHDR_PREPARED,
    };

    const SAMPLE_RATE: u32 = 44_100;
    const CHANNELS: u16 = 2;
    const BITS: u16 = 16;
    const BYTES_PER_SEC: f64 = (SAMPLE_RATE as f64) * (CHANNELS as f64) * ((BITS / 8) as f64);
    const CHUNK_BYTES: usize = 8192; // ~46.4ms per buffer
    const NUM_BUFS: usize = 6;

    let ts = format!("{start_sec:.3}");
    let mut cmd = Command::new(ffmpeg_path);
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-ss",
        &ts,
        "-i",
    ])
    .arg(media_path)
    .args(["-vn", "-sn", "-dn"]);

    if let Some(af) = build_atempo_filter(speed) {
        cmd.args(["-af", &af]);
    }
    cmd.args([
        "-f",
        "s16le",
        "-ar",
        "44100",
        "-ac",
        "2",
        "pipe:1",
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .creation_flags(CREATE_NO_WINDOW);

    let Ok(mut child) = cmd.spawn() else {
        if is_audio_only {
            ended_flag.store(true, Ordering::Relaxed);
        }
        return;
    };
    let Some(mut stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return;
    };
    if let Ok(mut guard) = child_slot.lock() {
        *guard = Some(child);
    }

    let wfx = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: CHANNELS,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * (CHANNELS as u32) * ((BITS / 8) as u32),
        nBlockAlign: CHANNELS * (BITS / 8),
        wBitsPerSample: BITS,
        cbSize: 0,
    };

    let mut hwo: HWAVEOUT = 0;
    let open_res = unsafe {
        waveOutOpen(
            &mut hwo,
            WAVE_MAPPER,
            &wfx,
            0,
            0,
            CALLBACK_NULL,
        )
    };
    if open_res != 0 || hwo == 0 {
        if let Ok(mut guard) = child_slot.lock() {
            if let Some(mut c) = guard.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
        if is_audio_only {
            ended_flag.store(true, Ordering::Relaxed);
        }
        return;
    }

    // Pre-allocate pinned heap buffers + WAVEHDR descriptors
    let mut bufs: Vec<Box<[u8; CHUNK_BYTES]>> = (0..NUM_BUFS)
        .map(|_| Box::new([0u8; CHUNK_BYTES]))
        .collect();
    let mut hdrs: Vec<Box<WAVEHDR>> = (0..NUM_BUFS)
        .map(|_| Box::new(unsafe { std::mem::zeroed::<WAVEHDR>() }))
        .collect();

    let mut slot = 0usize;
    let mut bytes_queued: u64 = 0;

    while !stop_flag.load(Ordering::Relaxed) {
        let cur_media_sec = start_sec + (bytes_queued as f64 / BYTES_PER_SEC) * speed;
        if cur_media_sec >= out_sec {
            break;
        }

        // Wait until this ring slot is no longer in the Windows audio queue
        while !stop_flag.load(Ordering::Relaxed) {
            std::sync::atomic::compiler_fence(Ordering::Acquire);
            let flags = unsafe { std::ptr::addr_of!(hdrs[slot].dwFlags).read_unaligned() };
            if (flags & WHDR_INQUEUE) == 0 {
                break;
            }
            thread::sleep(Duration::from_millis(4));
        }
        if stop_flag.load(Ordering::Relaxed) {
            break;
        }

        unsafe {
            if (hdrs[slot].dwFlags & WHDR_PREPARED) != 0 {
                waveOutUnprepareHeader(hwo, &mut *hdrs[slot], std::mem::size_of::<WAVEHDR>() as u32);
            }
        }

        // Read up to CHUNK_BYTES from FFmpeg stdout
        let mut filled = 0usize;
        while filled < CHUNK_BYTES && !stop_flag.load(Ordering::Relaxed) {
            match stdout.read(&mut bufs[slot][filled..]) {
                Ok(0) => break,
                Ok(n) => filled += n,
                Err(_) => break,
            }
        }
        if filled == 0 || stop_flag.load(Ordering::Relaxed) {
            break;
        }

        if muted_flag.load(Ordering::Relaxed) {
            bufs[slot][..filled].fill(0);
        }

        hdrs[slot].lpData = bufs[slot].as_mut_ptr();
        hdrs[slot].dwBufferLength = filled as u32;
        hdrs[slot].dwFlags = 0;
        hdrs[slot].dwLoops = 0;

        unsafe {
            let prep = waveOutPrepareHeader(hwo, &mut *hdrs[slot], std::mem::size_of::<WAVEHDR>() as u32);
            if prep == 0 {
                let _ = waveOutWrite(hwo, &mut *hdrs[slot], std::mem::size_of::<WAVEHDR>() as u32);
            }
        }

        bytes_queued += filled as u64;
        slot = (slot + 1) % NUM_BUFS;
    }

    // Drain remaining audio naturally if finished normally (not stopped)
    if !stop_flag.load(Ordering::Relaxed) {
        while !stop_flag.load(Ordering::Relaxed) {
            std::sync::atomic::compiler_fence(Ordering::Acquire);
            let any_playing = hdrs.iter().any(|h| {
                let flags = unsafe { std::ptr::addr_of!(h.dwFlags).read_unaligned() };
                (flags & WHDR_INQUEUE) != 0
            });
            if !any_playing {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    unsafe {
        waveOutReset(hwo);
        for h in &mut hdrs {
            if (h.dwFlags & WHDR_PREPARED) != 0 {
                waveOutUnprepareHeader(hwo, &mut **h, std::mem::size_of::<WAVEHDR>() as u32);
            }
        }
        waveOutClose(hwo);
    }

    if let Ok(mut guard) = child_slot.lock() {
        if let Some(mut c) = guard.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
    if is_audio_only && !stop_flag.load(Ordering::Relaxed) {
        ended_flag.store(true, Ordering::Relaxed);
    }
}

#[cfg(not(windows))]
#[allow(clippy::too_many_arguments)]
fn run_audio_stream(
    _ffmpeg_path: &Path,
    _media_path: &Path,
    is_audio_only: bool,
    start_sec: f64,
    out_sec: f64,
    speed: f64,
    stop_flag: Arc<AtomicBool>,
    _muted_flag: Arc<AtomicBool>,
    ended_flag: Arc<AtomicBool>,
    _child_slot: Arc<Mutex<Option<Child>>>,
) {
    if !is_audio_only {
        return;
    }
    let dur = ((out_sec - start_sec).max(0.1) / speed.max(0.25)).min(3600.0);
    let t0 = Instant::now();
    while !stop_flag.load(Ordering::Relaxed) && t0.elapsed().as_secs_f64() < dur {
        thread::sleep(Duration::from_millis(16));
    }
    if !stop_flag.load(Ordering::Relaxed) {
        ended_flag.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_aspect_9_16_on_16_9_produces_even_vertical_crop() {
        let r = compute_aspect_crop(CropAspect::Ratio9x16, 1280, 720);
        let s = crop_rect_to_ffmpeg(r, 1280, 720);
        assert!(!s.is_empty());
        let nums: Vec<u32> = s.split(':').filter_map(|p| p.parse().ok()).collect();
        assert_eq!(nums.len(), 4);
        assert_eq!(nums[0] % 2, 0);
        assert_eq!(nums[1] % 2, 0);
        assert!(nums[0] < nums[1], "9:16 crop width should be less than height");
    }

    #[test]
    fn timecode_roundtrip() {
        assert_eq!(format_timecode(65.25, true), "00:01:05.25");
        assert!((parse_timecode("00:01:05.25").unwrap() - 65.25).abs() < 0.01);
    }

    #[test]
    fn transform_rgba_rotates_90_cw() {
        let rgba = vec![
            1, 0, 0, 255, 2, 0, 0, 255, // row 0: [1, 2]
            3, 0, 0, 255, 4, 0, 0, 255, // row 1: [3, 4]
        ];
        let (rot, nw, nh) = transform_rgba(&rgba, 2, 2, 1);
        assert_eq!((nw, nh), (2, 2));
        // After 90 CW: row 0 = [3, 1], row 1 = [4, 2]
        assert_eq!(rot[0], 3);
        assert_eq!(rot[4], 1);
        assert_eq!(rot[8], 4);
        assert_eq!(rot[12], 2);
    }

    #[test]
    fn stream_dimensions_preserve_aspect_and_even_pixels() {
        assert_eq!(compute_stream_dimensions(1920, 1080, 640, 360), (640, 360));
        let (pw, ph) = compute_stream_dimensions(1080, 1920, 640, 360);
        assert_eq!(pw % 2, 0);
        assert_eq!(ph % 2, 0);
        assert!(pw < ph && ph <= 360);
    }

    #[test]
    fn atempo_filter_chains_safely_for_extreme_speeds() {
        assert!(build_atempo_filter(1.0).is_none());
        assert_eq!(build_atempo_filter(2.0).as_deref(), Some("atempo=2.0000"));
        assert!(build_atempo_filter(0.25).unwrap().contains("atempo=0.5"));
        assert!(build_atempo_filter(4.0).unwrap().contains("atempo=2.0"));
    }
}
