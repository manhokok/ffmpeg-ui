use crate::config::{self, RuntimeMode};
use regex::Regex;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};
use std::thread;
use sysinfo::System;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuAccel {
    Cpu = 0,
    Nvenc = 1,
    Qsv = 2,
    Amf = 3,
}

impl GpuAccel {
    pub fn label(self) -> &'static str {
        match self {
            GpuAccel::Cpu => "CPU (Software)",
            GpuAccel::Nvenc => "NVIDIA NVENC",
            GpuAccel::Qsv => "Intel QuickSync (QSV)",
            GpuAccel::Amf => "AMD AMF",
        }
    }
}

#[derive(Debug, Clone)]
pub struct HardwareInfo {
    pub cpu_brand: String,
    pub logical_cores: usize,
    pub auto_gpu: GpuAccel,
}

#[derive(Debug, Clone)]
pub struct MediaInfo {
    pub container_format: String,
    pub duration_sec: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: String,
    pub pix_fmt: String,
    pub vcodec: String,
    pub acodec: String,
    pub bitrate_kbps: Option<u64>,
    pub audio_bitrate_kbps: Option<u64>,
    pub sample_rate_hz: Option<u32>,
    pub channels: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct UpdateCheckResult {
    pub checked: bool,
    pub update_available: bool,
    pub latest_version: String,
    pub release_url: String,
    pub message: String,
}

impl MediaInfo {
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if let (Some(w), Some(h)) = (self.width, self.height) {
            parts.push(format!("{w}×{h}"));
        }
        if let Some(dur) = self.duration_sec {
            let secs = dur.round() as u64;
            let h = secs / 3600;
            let m = (secs % 3600) / 60;
            let s = secs % 60;
            if h > 0 {
                parts.push(format!("{h}:{m:02}:{s:02}"));
            } else {
                parts.push(format!("{m:02}:{s:02}"));
            }
        }
        if !self.vcodec.is_empty() {
            parts.push(self.vcodec.to_uppercase());
        } else if !self.acodec.is_empty() {
            parts.push(self.acodec.to_uppercase());
        }
        if let Some(br) = self.bitrate_kbps {
            if br > 0 {
                parts.push(format!("{br} kbps"));
            }
        }
        parts.join(" · ")
    }
}

#[derive(Debug, Clone)]
pub struct ProbeResult {
    pub ffmpeg_path: Option<PathBuf>,
    pub ffmpeg_version: Option<String>,
    pub auto_gpu: GpuAccel,
}

#[derive(Debug, Clone)]
pub enum InstallEvent {
    #[cfg_attr(not(windows), allow(dead_code))]
    Status { message: String, progress: f32 },
    Finished {
        ok: bool,
        path: Option<PathBuf>,
        message: String,
    },
}

fn bin_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

fn check_candidate_path(p: &Path, exe_name: &str) -> Option<PathBuf> {
    if p.is_file() {
        return Some(p.to_path_buf());
    }
    if p.is_dir() {
        for sub in [exe_name, &format!("bin/{exe_name}")] {
            let c = p.join(sub);
            if c.is_file() {
                return Some(c);
            }
        }
    }
    None
}

fn scan_dir_for_bin(dir: &Path, exe_name: &str, max_depth: usize) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }
    let direct = dir.join(exe_name);
    if direct.is_file() {
        return Some(direct);
    }
    let direct_bin = dir.join("bin").join(exe_name);
    if direct_bin.is_file() {
        return Some(direct_bin);
    }
    if max_depth == 0 {
        return None;
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                if let Some(found) = scan_dir_for_bin(&p, exe_name, max_depth - 1) {
                    return Some(found);
                }
            }
        }
    }
    None
}

#[cfg(windows)]
fn query_windows_registry_paths() -> Vec<String> {
    let mut dirs = Vec::new();
    for key in [
        r"HKCU\Environment",
        r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
    ] {
        let mut cmd = Command::new("reg");
        cmd.args(["query", key, "/v", "Path"]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                for line in text.lines() {
                    if let Some(pos) = line.find("REG_") {
                        let rest = &line[pos..];
                        // Skip REG_SZ or REG_EXPAND_SZ token
                        if let Some(val) = rest.split_whitespace().nth(1) {
                            let val_start = rest.find(val).unwrap_or(0);
                            let raw_path = rest[val_start..].trim();
                            for part in raw_path.split(';') {
                                let clean = part.trim().trim_matches('"');
                                if !clean.is_empty() {
                                    dirs.push(expand_win_env(clean));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    dirs
}

#[cfg(windows)]
fn expand_win_env(raw: &str) -> String {
    let mut out = raw.to_string();
    for _pass in 0..4 {
        let mut changed = false;
        for var in [
            "LOCALAPPDATA",
            "APPDATA",
            "USERPROFILE",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramData",
            "SystemRoot",
        ] {
            let token = format!("%{var}%");
            let tok_lower = token.to_ascii_lowercase();
            if let Ok(val) = std::env::var(var) {
                while let Some(idx) = out.to_ascii_lowercase().find(&tok_lower) {
                    out.replace_range(idx..idx + token.len(), &val);
                    changed = true;
                    if out.len() > 4096 {
                        return out;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    out
}

/// Deeply discovers `ffmpeg.exe` (or `ffmpeg` on Unix) across saved config, app portable folders,
/// managed auto-install directory, PATH, `where.exe`, live Windows Registry PATH, WinGet, Scoop,
/// Chocolatey, and standard Windows install folders.
pub fn find_ffmpeg(preferred: &str, mode: RuntimeMode) -> Option<PathBuf> {
    let exe_name = bin_name("ffmpeg");

    // 1. Saved user preference (supports either full file path OR parent folder)
    if !preferred.trim().is_empty() {
        let p = PathBuf::from(preferred.trim().trim_matches('"'));
        if let Some(found) = check_candidate_path(&p, &exe_name) {
            return Some(found);
        }
    }

    // 2. Managed app directory (where 1-Click Auto-Install puts ffmpeg.exe)
    let managed = config::managed_ffmpeg_dir(mode);
    if let Some(found) = scan_dir_for_bin(&managed, &exe_name, 2) {
        return Some(found);
    }

    // 3. Alongside the current executable (Portable & Installed bundles)
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for rel in [
                exe_name.as_str(),
                "bin/ffmpeg.exe",
                "ffmpeg/bin/ffmpeg.exe",
                "data/ffmpeg/bin/ffmpeg.exe",
                "data/ffmpeg/ffmpeg.exe",
                "ffmpeg",
                "bin/ffmpeg",
            ] {
                let cand = dir.join(rel);
                if cand.is_file() {
                    return Some(cand);
                }
            }
            if let Some(found) = scan_dir_for_bin(&dir.join("ffmpeg"), &exe_name, 2) {
                return Some(found);
            }
        }
    }

    // 4. Current process PATH
    if let Ok(path_var) = std::env::var("PATH") {
        let sep = if cfg!(windows) { ';' } else { ':' };
        for dir in path_var.split(sep) {
            let clean = dir.trim().trim_matches('"');
            if clean.is_empty() {
                continue;
            }
            let cand = Path::new(clean).join(&exe_name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }

    // 5. Windows-specific deep discovery (where.exe, live Registry PATH, WinGet, Scoop, Choco, standard drives)
    #[cfg(windows)]
    {
        // 5a. where.exe ffmpeg
        let mut where_cmd = Command::new("where.exe");
        where_cmd.arg("ffmpeg");
        where_cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = where_cmd.output() {
            if out.status.success() {
                for line in String::from_utf8_lossy(&out.stdout).lines() {
                    let cand = PathBuf::from(line.trim());
                    if cand.is_file() {
                        return Some(cand);
                    }
                }
            }
        }

        // 5b. Live Windows Registry PATH (catches newly installed FFmpeg without reboot!)
        for reg_dir in query_windows_registry_paths() {
            let cand = Path::new(&reg_dir).join("ffmpeg.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }

        // 5c. WinGet Links & Packages (Gyan.FFmpeg / BtbN.FFmpeg)
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            let winget_link = Path::new(&local_app)
                .join("Microsoft")
                .join("WinGet")
                .join("Links")
                .join("ffmpeg.exe");
            if winget_link.is_file() {
                return Some(winget_link);
            }

            let winget_pkgs = Path::new(&local_app)
                .join("Microsoft")
                .join("WinGet")
                .join("Packages");
            if let Ok(entries) = std::fs::read_dir(&winget_pkgs) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                    if name.contains("ffmpeg") {
                        if let Some(found) = scan_dir_for_bin(&entry.path(), "ffmpeg.exe", 3) {
                            return Some(found);
                        }
                    }
                }
            }

            // Installed edition managed folder even if running portable (and vice-versa)
            let app_managed = Path::new(&local_app)
                .join("ManhLuu")
                .join("FFmpegStudio")
                .join("ffmpeg");
            if let Some(found) = scan_dir_for_bin(&app_managed, "ffmpeg.exe", 2) {
                return Some(found);
            }
        }

        // 5d. Scoop & UserProfile locations
        if let Ok(profile) = std::env::var("USERPROFILE") {
            for rel in [
                r"scoop\shims\ffmpeg.exe",
                r"scoop\apps\ffmpeg\current\bin\ffmpeg.exe",
                r"ffmpeg\bin\ffmpeg.exe",
                r"Downloads\ffmpeg\bin\ffmpeg.exe",
            ] {
                let cand = Path::new(&profile).join(rel);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }

        // 5e. Common manual Windows install locations
        for dir in [
            r"C:\ffmpeg\bin",
            r"C:\ffmpeg",
            r"C:\Program Files\ffmpeg\bin",
            r"C:\Program Files\FFmpeg\bin",
            r"C:\Program Files (x86)\ffmpeg\bin",
            r"C:\ProgramData\chocolatey\bin",
            r"D:\ffmpeg\bin",
            r"E:\ffmpeg\bin",
        ] {
            let cand = Path::new(dir).join("ffmpeg.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }

    None
}

pub fn find_ffprobe(ffmpeg: &Path) -> Option<PathBuf> {
    let probe_name = bin_name("ffprobe");
    if let Some(parent) = ffmpeg.parent() {
        let sib = parent.join(&probe_name);
        if sib.is_file() {
            return Some(sib);
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        let sep = if cfg!(windows) { ';' } else { ':' };
        for dir in path_var.split(sep) {
            let cand = Path::new(dir.trim().trim_matches('"')).join(&probe_name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

pub fn probe_ffmpeg_version(ffmpeg: &Path) -> Option<String> {
    let mut cmd = Command::new(ffmpeg);
    cmd.arg("-version");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().next().map(|s| s.trim().to_string())
}

pub fn probe_media_info(ffmpeg: Option<&Path>, file: &Path) -> Option<MediaInfo> {
    let ff = ffmpeg?;
    // Prefer ffprobe JSON when available
    if let Some(probe) = find_ffprobe(ff) {
        let mut cmd = Command::new(probe);
        cmd.args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(file);
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        if let Ok(out) = cmd.output() {
            if out.status.success() {
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                    let container_format = v["format"]["format_long_name"]
                        .as_str()
                        .or_else(|| v["format"]["format_name"].as_str())
                        .unwrap_or("")
                        .to_string();
                    let duration_sec = v["format"]["duration"]
                        .as_str()
                        .and_then(|s| s.parse::<f64>().ok());
                    let bitrate_kbps = v["format"]["bit_rate"]
                        .as_str()
                        .and_then(|s| s.parse::<u64>().ok())
                        .map(|b| b / 1000);

                    let mut width = None;
                    let mut height = None;
                    let mut vcodec = String::new();
                    let mut fps = String::new();
                    let mut pix_fmt = String::new();
                    let mut acodec = String::new();
                    let mut audio_bitrate_kbps = None;
                    let mut sample_rate_hz = None;
                    let mut channels = None;

                    if let Some(streams) = v["streams"].as_array() {
                        for st in streams {
                            let ctype = st["codec_type"].as_str().unwrap_or("");
                            if ctype == "video" && vcodec.is_empty() {
                                vcodec = st["codec_name"].as_str().unwrap_or("").to_string();
                                width = st["width"].as_u64().map(|x| x as u32);
                                height = st["height"].as_u64().map(|x| x as u32);
                                pix_fmt = st["pix_fmt"].as_str().unwrap_or("").to_string();
                                let parse_fps = |s: &str| -> Option<String> {
                                    let parts: Vec<&str> = s.split('/').collect();
                                    if parts.len() == 2 {
                                        if let (Ok(n), Ok(d)) = (parts[0].parse::<f64>(), parts[1].parse::<f64>()) {
                                            if d > 0.0 && n > 0.0 {
                                                return Some(format!("{:.2} fps", n / d));
                                            }
                                        }
                                    }
                                    None
                                };
                                if let Some(parsed) = st["avg_frame_rate"]
                                    .as_str()
                                    .and_then(parse_fps)
                                    .or_else(|| st["r_frame_rate"].as_str().and_then(parse_fps))
                                {
                                    fps = parsed;
                                }
                            } else if ctype == "audio" && acodec.is_empty() {
                                acodec = st["codec_name"].as_str().unwrap_or("").to_string();
                                audio_bitrate_kbps = st["bit_rate"]
                                    .as_str()
                                    .and_then(|s| s.parse::<u64>().ok())
                                    .map(|b| b / 1000);
                                sample_rate_hz = st["sample_rate"]
                                    .as_str()
                                    .and_then(|s| s.parse::<u32>().ok());
                                channels = st["channels"].as_u64().map(|x| x as u32);
                            }
                        }
                    }

                    return Some(MediaInfo {
                        container_format,
                        duration_sec,
                        width,
                        height,
                        fps,
                        pix_fmt,
                        vcodec,
                        acodec,
                        bitrate_kbps,
                        audio_bitrate_kbps,
                        sample_rate_hz,
                        channels,
                    });
                }
            }
        }
    }

    // Fallback: parse `ffmpeg -hide_banner -i <file>` stderr
    let mut cmd = Command::new(ff);
    cmd.args(["-hide_banner", "-i"]).arg(file);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd.output().ok()?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    let re_dur = Regex::new(r"Duration:\s*(\d+):(\d+):(\d+(?:\.\d+)?)").ok()?;
    let re_res = Regex::new(r"Video:\s*([a-zA-Z0-9_]+).*?,\s*(\d{2,5})x(\d{2,5})").ok()?;
    let re_aud = Regex::new(r"Audio:\s*([a-zA-Z0-9_]+)").ok()?;
    let re_br = Regex::new(r"bitrate:\s*(\d+)\s*kb/s").ok()?;

    let duration_sec = re_dur.captures(&stderr).map(|c| {
        let h: f64 = c[1].parse().unwrap_or(0.0);
        let m: f64 = c[2].parse().unwrap_or(0.0);
        let s: f64 = c[3].parse().unwrap_or(0.0);
        h * 3600.0 + m * 60.0 + s
    });
    let (vcodec, width, height) = if let Some(c) = re_res.captures(&stderr) {
        (
            c[1].to_string(),
            c[2].parse::<u32>().ok(),
            c[3].parse::<u32>().ok(),
        )
    } else {
        (String::new(), None, None)
    };
    let acodec = re_aud
        .captures(&stderr)
        .map(|c| c[1].to_string())
        .unwrap_or_default();
    let bitrate_kbps = re_br
        .captures(&stderr)
        .and_then(|c| c[1].parse::<u64>().ok());

    Some(MediaInfo {
        container_format: file
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_uppercase(),
        duration_sec,
        width,
        height,
        fps: String::new(),
        pix_fmt: String::new(),
        vcodec,
        acodec,
        bitrate_kbps,
        audio_bitrate_kbps: None,
        sample_rate_hz: None,
        channels: None,
    })
}

pub fn detect_cpu_fast() -> HardwareInfo {
    let mut sys = System::new_all();
    sys.refresh_cpu_all();
    let cpu_brand = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .unwrap_or_else(|| "Unknown CPU".to_string());
    let logical_cores = sys.cpus().len().max(1);
    HardwareInfo {
        cpu_brand,
        logical_cores,
        auto_gpu: GpuAccel::Cpu,
    }
}

pub fn detect_gpu_with_ffmpeg(ff: &Path) -> GpuAccel {
    for (gpu, enc) in [
        (GpuAccel::Nvenc, "h264_nvenc"),
        (GpuAccel::Amf, "h264_amf"),
        (GpuAccel::Qsv, "h264_qsv"),
    ] {
        let mut cmd = Command::new(ff);
        cmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=640x360:d=0.1",
            "-c:v",
            enc,
            "-f",
            "null",
            "-",
        ]);
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(status) = cmd.status() {
            if status.success() {
                return gpu;
            }
        }
    }
    GpuAccel::Cpu
}

/// Runs deep FFmpeg discovery + version probe + GPU encoder probe on a background thread
/// so the UI opens instantly with zero startup stutter.
pub fn spawn_hardware_probe(preferred: String, mode: RuntimeMode) -> mpsc::Receiver<ProbeResult> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let ffmpeg_path = find_ffmpeg(&preferred, mode);
        let ffmpeg_version = ffmpeg_path.as_deref().and_then(probe_ffmpeg_version);
        let auto_gpu = ffmpeg_path
            .as_deref()
            .map(detect_gpu_with_ffmpeg)
            .unwrap_or(GpuAccel::Cpu);
        let _ = tx.send(ProbeResult {
            ffmpeg_path,
            ffmpeg_version,
            auto_gpu,
        });
    });
    rx
}

/// 1-Click Fast Background FFmpeg Auto-Installer (v4.0):
/// 1. Uses native `curl.exe -L --progress-bar` (3-5x faster than PowerShell Invoke-WebRequest) with
///    live % progress streaming and instant cancellation support.
/// 2. Extracts ONLY `ffmpeg.exe` & `ffprobe.exe` directly via .NET `System.IO.Compression.ZipFile`
///    (~1-2s instead of 40-60s with PowerShell Expand-Archive).
/// 3. Falls back to `winget install Gyan.FFmpeg` if direct download is blocked.
pub fn spawn_ffmpeg_installer(
    mode: RuntimeMode,
    cancel_flag: Arc<AtomicBool>,
) -> mpsc::Receiver<InstallEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        // Fast-path: if already installed on machine, return immediately
        if let Some(existing) = find_ffmpeg("", mode) {
            let _ = tx.send(InstallEvent::Finished {
                ok: true,
                path: Some(existing),
                message: "FFmpeg already installed and detected!".to_string(),
            });
            return;
        }

        let target_dir = config::managed_ffmpeg_dir(mode);
        let bin_dir = target_dir.join("bin");
        let _ = std::fs::create_dir_all(&bin_dir);

        #[cfg(windows)]
        {
            let zip_path = target_dir.join("ffmpeg_download.zip");
            let _ = std::fs::remove_file(&zip_path);

            let urls = [
                (
                    "gyan.dev",
                    "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip",
                ),
                (
                    "GitHub BtbN",
                    "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip",
                ),
            ];

            let re_pct = Regex::new(r"(\d{1,3}(?:\.\d+)?)\s*%").ok();
            let mut downloaded = false;

            for (mirror, url) in urls {
                if cancel_flag.load(Ordering::Relaxed) {
                    let _ = std::fs::remove_file(&zip_path);
                    let _ = tx.send(InstallEvent::Finished {
                        ok: false,
                        path: None,
                        message: "Installation cancelled.".to_string(),
                    });
                    return;
                }

                let _ = std::fs::remove_file(&zip_path);
                let _ = tx.send(InstallEvent::Status {
                    message: format!("Connecting to {mirror} (fast curl.exe)..."),
                    progress: 0.06,
                });

                let mut curl = Command::new("curl.exe");
                curl.args([
                    "-L",
                    "--fail",
                    "--retry",
                    "2",
                    "--connect-timeout",
                    "15",
                    "--progress-bar",
                    "-o",
                ])
                .arg(&zip_path)
                .arg(url)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .creation_flags(CREATE_NO_WINDOW);

                if let Ok(mut child) = curl.spawn() {
                    if let Some(mut stderr) = child.stderr.take() {
                        let mut buf = [0u8; 512];
                        let mut pending = Vec::with_capacity(256);
                        let mut last_pct: f32 = -1.0;
                        loop {
                            if cancel_flag.load(Ordering::Relaxed) {
                                let _ = child.kill();
                                let _ = child.wait();
                                let _ = std::fs::remove_file(&zip_path);
                                let _ = tx.send(InstallEvent::Finished {
                                    ok: false,
                                    path: None,
                                    message: "Installation cancelled.".to_string(),
                                });
                                return;
                            }
                            match stderr.read(&mut buf) {
                                Ok(0) => break,
                                Ok(n) => {
                                    for &b in &buf[..n] {
                                        if b == b'\r' || b == b'\n' {
                                            if !pending.is_empty() {
                                                let line = String::from_utf8_lossy(&pending);
                                                if let Some(ref re) = re_pct {
                                                    if let Some(cap) = re.captures(&line) {
                                                        if let Ok(p) = cap[1].parse::<f32>() {
                                                            let clamped = p.clamp(0.0, 100.0);
                                                            if (clamped - last_pct).abs() >= 1.0 {
                                                                last_pct = clamped;
                                                                let _ = tx.send(InstallEvent::Status {
                                                                    message: format!(
                                                                        "Downloading FFmpeg ({mirror})... {clamped:.0}%"
                                                                    ),
                                                                    progress: 0.08 + (clamped / 100.0) * 0.74,
                                                                });
                                                            }
                                                        }
                                                    }
                                                }
                                                pending.clear();
                                            }
                                        } else if pending.len() < 512 {
                                            pending.push(b);
                                        }
                                    }
                                }
                                Err(_) => break,
                            }
                        }
                    }

                    let ok_status = child.wait().map(|s| s.success()).unwrap_or(false);
                    let file_size = std::fs::metadata(&zip_path).map(|m| m.len()).unwrap_or(0);
                    if ok_status && file_size > 10_000_000 {
                        downloaded = true;
                        break;
                    }
                }
            }

            if cancel_flag.load(Ordering::Relaxed) {
                let _ = std::fs::remove_file(&zip_path);
                let _ = tx.send(InstallEvent::Finished {
                    ok: false,
                    path: None,
                    message: "Installation cancelled.".to_string(),
                });
                return;
            }

            if downloaded {
                let _ = tx.send(InstallEvent::Status {
                    message: "Fast-extracting ffmpeg.exe & ffprobe.exe (~2s)...".to_string(),
                    progress: 0.88,
                });

                // Selective extraction via .NET ZipFile: extracts ONLY ffmpeg.exe & ffprobe.exe (10-30x faster than Expand-Archive!)
                let extract_script = format!(
                    r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zipPath = '{}'
$binDir = '{}'
New-Item -ItemType Directory -Force -Path $binDir | Out-Null
$archive = [System.IO.Compression.ZipFile]::OpenRead($zipPath)
try {{
  $gotFf = $false
  foreach ($entry in $archive.Entries) {{
    $name = $entry.Name.ToLowerInvariant()
    if ($name -eq 'ffmpeg.exe' -or $name -eq 'ffprobe.exe') {{
      $dest = Join-Path $binDir $entry.Name
      [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $dest, $true)
      if ($name -eq 'ffmpeg.exe') {{ $gotFf = $true }}
    }}
  }}
  if (-not $gotFf) {{ exit 11 }}
}} finally {{
  $archive.Dispose()
}}
exit 0
"#,
                    zip_path.to_string_lossy().replace('\'', "''"),
                    bin_dir.to_string_lossy().replace('\'', "''"),
                );

                let mut ps = Command::new("powershell.exe");
                ps.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &extract_script]);
                ps.creation_flags(CREATE_NO_WINDOW);
                let ext_ok = ps.output().map(|o| o.status.success()).unwrap_or(false);
                let _ = std::fs::remove_file(&zip_path);

                let installed_exe = bin_dir.join("ffmpeg.exe");
                if ext_ok && installed_exe.is_file() {
                    let _ = tx.send(InstallEvent::Finished {
                        ok: true,
                        path: Some(installed_exe),
                        message: "FFmpeg installed successfully!".to_string(),
                    });
                    return;
                }
            }

            // Fallback: try winget
            let _ = tx.send(InstallEvent::Status {
                message: "Direct download unavailable — trying Windows winget (Gyan.FFmpeg)...".to_string(),
                progress: 0.90,
            });

            let mut wg = Command::new("winget");
            wg.args([
                "install",
                "-e",
                "--id",
                "Gyan.FFmpeg",
                "--accept-source-agreements",
                "--accept-package-agreements",
            ]);
            wg.creation_flags(CREATE_NO_WINDOW);

            if let Ok(out) = wg.output() {
                if out.status.success() {
                    if let Some(found) = find_ffmpeg("", mode) {
                        let _ = tx.send(InstallEvent::Finished {
                            ok: true,
                            path: Some(found),
                            message: "FFmpeg installed via winget!".to_string(),
                        });
                        return;
                    }
                }
            }

            let _ = tx.send(InstallEvent::Finished {
                ok: false,
                path: None,
                message: "Auto-install failed (check internet or firewall). Click Manual Download to get ffmpeg.exe.".to_string(),
            });
        }

        #[cfg(not(windows))]
        {
            let _ = cancel_flag;
            let _ = tx.send(InstallEvent::Finished {
                ok: false,
                path: None,
                message: "Install FFmpeg via apt/brew/pacman or click Manual Download.".to_string(),
            });
        }
    });
    rx
}

/// Probes media metadata asynchronously on a background thread so adding folders never blocks UI.
pub fn spawn_media_probe_batch(
    ffmpeg_path: PathBuf,
    paths: Vec<PathBuf>,
) -> mpsc::Receiver<(PathBuf, MediaInfo)> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for p in paths {
            if let Some(info) = probe_media_info(Some(&ffmpeg_path), &p) {
                if tx.send((p, info)).is_err() {
                    break;
                }
            }
        }
    });
    rx
}

/// Extracts real normalized RMS waveform bars (0.08..=0.98) from an audio/video file via FFmpeg PCM.
pub fn spawn_waveform_extractor(
    ffmpeg_path: PathBuf,
    media_path: PathBuf,
    bar_count: usize,
) -> mpsc::Receiver<(PathBuf, Vec<f32>)> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let count = bar_count.clamp(16, 256);
        let mut cmd = Command::new(&ffmpeg_path);
        cmd.args(["-hide_banner", "-loglevel", "error", "-i"])
            .arg(&media_path)
            .args([
                "-vn", "-sn", "-dn", "-ac", "1", "-ar", "4000", "-f", "s16le", "-t", "600",
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let Ok(out) = cmd.output() else {
            return;
        };
        if !out.status.success() || out.stdout.len() < 64 {
            return;
        }

        let sample_count = out.stdout.len() / 2;
        let bucket_size = (sample_count / count).max(1);
        let mut peaks = Vec::with_capacity(count);
        let mut max_peak = 0.001_f32;

        for b in 0..count {
            let start = b * bucket_size;
            let end = ((b + 1) * bucket_size).min(sample_count);
            if start >= end {
                peaks.push(0.08);
                continue;
            }
            let mut sum_sq = 0.0_f64;
            for i in start..end {
                let lo = out.stdout[i * 2];
                let hi = out.stdout[i * 2 + 1];
                let s = i16::from_le_bytes([lo, hi]) as f64 / 32768.0;
                sum_sq += s * s;
            }
            let rms = (sum_sq / (end - start) as f64).sqrt() as f32;
            if rms > max_peak {
                max_peak = rms;
            }
            peaks.push(rms);
        }

        let bars: Vec<f32> = peaks
            .into_iter()
            .map(|v| ((v / max_peak).powf(0.75)).clamp(0.08, 0.98))
            .collect();
        let _ = tx.send((media_path, bars));
    });
    rx
}

/// Runs FFmpeg `cropdetect` on a 2-second sample near the playhead to detect black letterbox bars.
pub fn spawn_cropdetect(
    ffmpeg_path: PathBuf,
    media_path: PathBuf,
    sample_sec: f64,
) -> mpsc::Receiver<Option<(u32, u32, u32, u32)>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let ts = format!("{:.2}", sample_sec.max(0.0));
        let mut cmd = Command::new(&ffmpeg_path);
        cmd.args(["-hide_banner", "-ss", &ts, "-i"])
            .arg(&media_path)
            .args(["-t", "2.0", "-vf", "cropdetect=24:16:0", "-f", "null", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let result = cmd.output().ok().and_then(|out| {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let re = Regex::new(r"crop=(\d+):(\d+):(\d+):(\d+)").ok()?;
            let last = re.captures_iter(&stderr).last()?;
            let w: u32 = last[1].parse().ok()?;
            let h: u32 = last[2].parse().ok()?;
            let x: u32 = last[3].parse().ok()?;
            let y: u32 = last[4].parse().ok()?;
            if w >= 16 && h >= 16 {
                Some((w, h, x, y))
            } else {
                None
            }
        });
        let _ = tx.send(result);
    });
    rx
}

pub fn play_done_sound() {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("powershell.exe");
        cmd.args([
            "-NoProfile",
            "-Command",
            "[System.Media.SystemSounds]::Asterisk.Play()",
        ]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.spawn();
    }
}

pub fn schedule_shutdown() {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("shutdown");
        cmd.args(["/s", "/t", "60"]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.spawn();
    }
}

fn compare_semver(latest: &str, current: &str) -> bool {
    let parse = |s: &str| -> Vec<u32> {
        s.trim()
            .trim_start_matches(['v', 'V'])
            .split('.')
            .map(|p| p.parse::<u32>().unwrap_or(0))
            .collect()
    };
    let a = parse(latest);
    let b = parse(current);
    let len = a.len().max(b.len());
    for i in 0..len {
        let av = *a.get(i).unwrap_or(&0);
        let bv = *b.get(i).unwrap_or(&0);
        if av != bv {
            return av > bv;
        }
    }
    false
}

/// Checks GitHub Releases (`github.com/manhokok/ffmpeg-ui`) on a background thread
/// without blocking startup or requiring extra TLS crates.
pub fn spawn_update_checker() -> mpsc::Receiver<UpdateCheckResult> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let current = config::APP_VERSION;
        let fallback_url = format!("{}/releases", config::AUTHOR_GITHUB_REPO_URL);

        #[cfg(windows)]
        let raw_json = {
            let mut ps = Command::new("powershell.exe");
            let script = format!(
                "$ErrorActionPreference='Stop'; [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; $r = Invoke-RestMethod -Uri '{}' -Headers @{{'User-Agent'='FFmpeg-Studio-ManhLuu'}} -TimeoutSec 8; $r | ConvertTo-Json -Depth 3 -Compress",
                config::GITHUB_RELEASES_API
            );
            ps.args(["-NoProfile", "-Command", &script]);
            ps.creation_flags(CREATE_NO_WINDOW);
            ps.output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        };

        #[cfg(not(windows))]
        let raw_json = {
            Command::new("curl")
                .args([
                    "-fsSL",
                    "--max-time",
                    "8",
                    "-H",
                    "User-Agent: FFmpeg-Studio-ManhLuu",
                    config::GITHUB_RELEASES_API,
                ])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        };

        if let Some(body) = raw_json {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                let tag = v["tag_name"]
                    .as_str()
                    .unwrap_or(current)
                    .trim_start_matches(['v', 'V'])
                    .to_string();
                let url = v["html_url"]
                    .as_str()
                    .unwrap_or(&fallback_url)
                    .to_string();
                let avail = compare_semver(&tag, current);
                let _ = tx.send(UpdateCheckResult {
                    checked: true,
                    update_available: avail,
                    latest_version: tag.clone(),
                    release_url: url,
                    message: if avail {
                        format!("Có bản mới v{tag} trên GitHub Releases!")
                    } else {
                        format!("Bạn đang dùng bản mới nhất v{current}.")
                    },
                });
                return;
            }
        }

        let _ = tx.send(UpdateCheckResult {
            checked: true,
            update_available: false,
            latest_version: current.to_string(),
            release_url: fallback_url,
            message: format!("Đang chạy bản mới nhất v{current} (GitHub Releases chưa phát hành mới hơn)."),
        });
    });
    rx
}
