<div align="center">

<img src="assets/app_icon.png" alt="FFmpeg Studio Logo" width="96" />

# 🎬 FFmpeg Studio v4.0

### **Zero-CLI Native Windows Video, Audio, GIF & Image Studio — Built in Rust**

*Drop a file, click once, done. Instant startup, real-time NLE preview, 1-click FFmpeg setup, and full Pro power when you need it — 100% Free & Open Source.*

[![Latest Release](https://img.shields.io/github/v/release/manhokok/ffmpeg-ui?style=for-the-badge&color=2563EB&label=Download%20v4.0)](https://github.com/manhokok/ffmpeg-ui/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/manhokok/ffmpeg-ui/total?style=for-the-badge&color=10B981)](https://github.com/manhokok/ffmpeg-ui/releases)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust-EA580C?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078D6?style=for-the-badge&logo=windows&logoColor=white)](#-instant-download)
[![License: MIT](https://img.shields.io/badge/License-MIT-16A34A?style=for-the-badge)](LICENSE)

[**⬇ Download Portable (.exe)**](https://github.com/manhokok/ffmpeg-ui/releases/latest) · [**📦 Download Installer (.msi)**](https://github.com/manhokok/ffmpeg-ui/releases/latest) · [**✨ What's New in v4.0**](#-whats-new-in-v400) · [**🧑‍💻 Pro Mode**](#-dual-layer-ux-simple-by-default-pro-on-demand)

</div>

---

## ⚡ Instant Download

Pick the edition that fits your workflow — **no Electron bloat, no ads, no watermarks, no account required**:

| Edition | Best For | Config & FFmpeg Storage | Link |
| :--- | :--- | :--- | :--- |
| **🚀 Portable (`.exe` / `.zip`)** | USB drives, zero installation, instant run | Saved right next to `.exe` (`portable.flag`) | [**Download Portable**](https://github.com/manhokok/ffmpeg-ui/releases/latest) |
| **📦 Windows Installer (`.msi`)** | Standard setup, Start Menu, Desktop & Right-click Explorer menu | Saved safely in `%APPDATA%\ManhLuu\FFmpegStudio` | [**Download Installer (.msi)**](https://github.com/manhokok/ffmpeg-ui/releases/latest) |

> **No FFmpeg installed? No problem.** Launch FFmpeg Studio and click **Auto-Install FFmpeg** — our v4.0 fast installer uses native `curl.exe` + selective `.zip` extraction to download and set up `ffmpeg.exe` & `ffprobe.exe` in seconds with live `%` progress and zero Admin rights.

---

## 🎯 Why Thousands Switch to FFmpeg Studio

Tired of memorizing cryptic FFmpeg flags, fighting bloated 300 MB Electron apps, or paying subscriptions just to compress a video for Discord or cut a clip?

- **⚡ Instant Native Rust Speed:** Starts in milliseconds, uses minimal RAM, and never freezes even when you drop a folder of 100+ media files (async background probing).
- **🎯 Hit Exact File Sizes in 1 Click:** Compress any video to **< 10 MB (Discord)**, **25 MB (Email / Zalo)**, **50 MB (Telegram)**, or any custom MB target — with live before/after size estimates and actual **MB saved %** badges.
- **🎬 Visual NLE Monitor Built In:** Scrub frames with smooth 24 FPS video + synchronized audio playback, drag **IN / OUT** trim handles, drag visual **Crop** corners, **Auto-Crop black bars**, compare **Before / After**, and see **Real Audio Waveforms**.
- **🏷 Live Watermark / Label Studio:** Click **Label** right under the preview monitor to type your own text, choose 5 corners/center, 6 colors, font size, and opacity — with instant live preview and zero forced defaults.
- **☑ Smart Batch Selection:** Drop an entire folder, then use **Select All**, **Invert**, or **per-file checkboxes** to convert only the clips you want — with live **ETA** and 1-click **Open Output Folder** on every row.
- **🛡 Smart GPU Auto-Fallback:** Auto-detects **NVIDIA NVENC**, **Intel QSV**, and **AMD AMF** for blazing hardware encoding — and automatically falls back to CPU (`libx264`/`libx265`) if a driver/format fails so your batch never crashes mid-run.

---

## ✨ What's New in v4.0.0

- **🎨 Brand-New v4 OLED Studio UI:** Crisp high-contrast dark obsidian palette (`#0B101B` / `#131B2E`), refined Light / Ocean / Sakura themes, live **Wallpaper Blur** slider, and **Command Palette (`Ctrl+K`)** + **NLE Shortcuts (`F1` / `J-K-L`)**.
- **⚡ 5–10× Faster 1-Click FFmpeg Auto-Install:** Switched from slow PowerShell `Invoke-WebRequest` + `Expand-Archive` to native `curl.exe` with live `%` progress, selective `.zip` extraction (~1–2s), and a **Cancel** button.
- **🏷 Inline Watermark / Label Studio:** Direct inline text editor under the monitor with position, color, size, opacity, persistent user label, and 2-way sync across Simple Mode, Video Pro, Sub/WM, and Live Preview.
- **☑ Per-File Checkboxes & Select All / Invert:** Choose individual files or all files in the Media Pool before converting, with accurate per-file progress, actual **output size & % saved**, and **Live ETA**.
- **📱 9:16 Cinematic Blurred Pillar-Box:** Convert horizontal 16:9 videos into vertical TikTok/Reels/Shorts with blurred background fill in 1 click.
- **✂ Lossless Auto-Split (`-f segment -c copy`):** Split long videos into `30s / 60s / 120s / 300s` clips in seconds with zero quality loss.
- **✨ 1-Click Auto-Crop Black Bars (`cropdetect`) & Real Audio Waveform:** Automatically detect and snap off letterbox bars; see true RMS audio peaks when trimming audio.
- **🎨 Quick Color Grading:** Real-time Brightness, Contrast, and Saturation sliders in both Simple & Pro modes.
- **🐛 Major Stability & Bug Fixes:** Fixed `.mov` softsub (`mov_text`), `hevc_amf` option crash, quoted Custom CLI arguments, Quick Fix image removal, `avg_frame_rate = 0/0` fallback, and non-blocking async folder probing.

---

## 🛠️ Full Feature Matrix

| Category | Capabilities |
| :--- | :--- |
| **Simple 1-Click Tasks** | Convert MP4 · Extract Audio (MP3/FLAC) · Mix/Replace BGM · Crisp Palette GIF · Chat 720p · Target MB · Compress Image (WebP/AVIF/JPG/PNG) · Mute Video · Capture Thumbnail · Merge Files · **Lossless Auto-Split** |
| **Visual NLE Monitor** | 24 FPS live video + Win32 audio playback · Dual-handle Trim Timeline (`I`/`O`) · Drag-corner Visual Crop + **Auto-Crop Black Bars** · Rotate/Flip · Speed (`0.25x–4x`) & Reverse · Before/After Split Wipe · **Inline Label/Watermark Studio** · **Real Audio Waveform** |
| **Batch & Productivity** | **Select All / Invert / Per-file checkboxes** · Drag & Drop files/folders · Async non-blocking FFprobe · **Command Palette (`Ctrl+K`)** · Undo/Redo (`Ctrl+Z`/`Y`) · JSON Preset Import/Export · Live ETA & Actual Size Saved |
| **Audio & Privacy** | Strip Hidden Metadata (`-map_metadata -1`) · Loudness Normalization (`-16 LUFS`) · Background Denoise (`afftdn`) · Lossless Stream-Copy Trim (`-c copy`) · Quick Color Grading |
| **Hardware & Eco Mode** | Auto GPU detection (**NVENC / QSV / AMF**) + **Smart GPU Auto-Fallback** · CPU Thread Limiter (`-threads`) · Windows Process Priority (Normal / Eco / Low) · Live Taskbar % Title |
| **Global & Personalization** | **6 Languages** (English, Tiếng Việt, 中文, 日本語, 한국어, Español) · **4 Themes** (OLED Dark, Light, Ocean, Sakura) · Custom Wallpaper with live Dim & **Gaussian Blur** |

---

## 🧑‍💻 Dual-Layer UX: Simple by Default, Pro on Demand

Switch seamlessly between **Simple** and **Pro** right on the top bar:

- **Video Pro:** Full control over container (`mp4/mkv/mov/webm/avi/ts/flv`), video/audio codecs (`libx264/libx265/VP9/AV1/ProRes/copy`), CRF/bitrate, presets, resolution, FPS, crop, color grading, and subtitles.
- **Audio Pro:** Format conversion (`mp3/aac/m4a/flac/wav/opus/ogg`), sample rate, channels (Mono / Stereo / 5.1), volume %, and real Fade In / Fade Out.
- **GIF & Frames:** Palette-optimized anti-banding GIFs, frame sequences, and single frame capture.
- **Merge:** Concatenate multiple clips via lossless Stream Copy or Re-encode.
- **Subtitles & Watermark:** Burn Hardsubs, mux Softsubs (`mov_text`/`srt`), overlay PNG logos with opacity, and sync text watermarks.
- **Custom CLI:** Run any FFmpeg template with `{in}` / `{out}` placeholders and full quote-aware argument parsing.

---

## 📦 Building from Source

Requires the [Rust Toolchain](https://www.rust-lang.org/tools/install) (`rustc` & `cargo`):

```powershell
git clone https://github.com/manhokok/ffmpeg-ui.git
cd ffmpeg-ui
cargo test
cargo build --release
```

To package **Portable (`.exe` + `.zip`)** and **Windows Installer (`.msi`)**:

```powershell
.\scripts\build-windows.ps1
```

---

## 👤 Author & Support

<div align="center">
  <img src="assets/lic-logo.png" alt="Ly Thai To College (LIC) Logo" width="260" />
  <br /><br />
  <img src="https://img.shields.io/badge/Student%20at-Ly%20Thai%20To%20College%20(LIC)-0B1D3A?style=for-the-badge&logo=academia&logoColor=D4AF37" alt="Ly Thai To College - LIC" />
  <p>
    Created and maintained with passion by <b>ManhLuu</b> — Information Technology student at <b>Ly Thai To College (Trường Cao đẳng Lý Thái Tổ - LIC)</b>.
    <br />
    <i>If FFmpeg Studio saves you time, please give this repo a ⭐ <b>Star</b> or support ongoing development!</i>
  </p>
</div>

- **GitHub:** [https://github.com/manhokok](https://github.com/manhokok)
- **Repository:** [https://github.com/manhokok/ffmpeg-ui](https://github.com/manhokok/ffmpeg-ui)
- **Email:** [yanagifumimitsu@gmail.com](mailto:yanagifumimitsu@gmail.com)
- **Telegram:** [@FumiMitsu](https://t.me/FumiMitsu)
- **Support via PayPal:** [@yanagifumimitsu](https://paypal.me/yanagifumimitsu)
