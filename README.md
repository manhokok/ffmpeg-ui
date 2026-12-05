<div align="center">

# 🎬 FFmpeg Studio

**100% Open Source Native Windows Video, Audio & GIF Studio — Built with Rust**

[![Latest Release](https://img.shields.io/github/v/release/manhokok/ffmpeg-ui?style=for-the-badge&color=blue)](https://github.com/manhokok/ffmpeg-ui/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/manhokok/ffmpeg-ui/total?style=for-the-badge&color=brightgreen)](https://github.com/manhokok/ffmpeg-ui/releases)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust-orange?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-Windows-0078D6?style=for-the-badge&logo=windows&logoColor=white)](#installation)
[![License: MIT](https://img.shields.io/badge/License-MIT-green?style=for-the-badge)](#license)

*Harness the full power of FFmpeg through a fast, lightweight, and intuitive Windows interface — simple by default, deep when you need it.*

[Why FFmpeg Studio?](#-why-ffmpeg-studio) • [Key Features](#-key-features) • [Developer Mode](#-developer-mode) • [Installation](#-installation) • [Support](#-author--support)

</div>

---

## 🎯 Why FFmpeg Studio?

**FFmpeg** is the gold standard for multimedia processing, yet its command-line interface remains a steep barrier for everyday users. **FFmpeg Studio (Rust Edition)** bridges that gap:

- **Zero Friction, Dual-Layer UX:** Clean and approachable out of the box for everyday tasks. Need full granular control? Toggle **Developer Mode** in Settings to unlock advanced encoding pipelines.
- **Native Rust Performance:** Engineered in **Rust** for instant startup, minimal memory footprint, and smooth execution on Windows — distributed as both an **Installer** and a **Portable** `.exe`.
- **Automatic Setup:** No more manual `PATH` headaches. Automatically locates `ffmpeg.exe` on your machine or installs it in one click without requiring Administrator privileges.
- **100% Open Source:** Free, transparent, and community-driven under the MIT License.

---

## 🛠️ Key Features

| Category | Capabilities |
| :--- | :--- |
| **Deep FFmpeg Auto-Discovery** | Automatically scans app folders, `PATH`, `where.exe`, Windows Registry `PATH`, **WinGet**, **Scoop**, **Chocolatey**, and standard Windows directories (`C:\ffmpeg\bin`, `Program Files`). |
| **1-Click FFmpeg Auto-Install** | Detects missing `ffmpeg.exe` and offers **1-Click Auto-Install** (official `gyan.dev` Windows Essentials or `winget` without admin rights), **Auto-Scan**, **Browse**, or **Manual Download**. |
| **Real-Time Progress Engine** | Accurate Windows `stderr` (`\r`) parsing for smooth progress bars and live encoding speed (`speed=2.4x`) without UI stuttering. |
| **Target File Size Compression** | Automatically calculates bitrates to hit exact MB limits: **8 MB** (Discord), **25 MB** (Email/Zalo), **50 MB** (Telegram), or any custom MB target. |
| **Quick Utilities** | **Quick Trim** (Start → End), **Mute / Remove Audio** (instant lossless stream copy), and **Capture Thumbnail** (JPG export). |
| **Batch Queue Management** | **Add Folder** support, queue reordering (**↑ / ↓**), and built-in **ffprobe Media Inspector**. |
| **Full Transparency** | Inspect generated arguments via **Live Command Preview** and troubleshoot with the built-in **Log Drawer**. |
| **6-Language Localization** | Native UI support for **English**, **Tiếng Việt**, **中文**, **日本語**, **한국어**, and **Español**. |
| **UI Personalization** | Set a **Custom Photo Wallpaper** with an automatic readability overlay to keep controls crisp and legible. |

---

## 🧑‍💻 Developer Mode

Keep the interface clutter-free by default, or enable **Developer Mode** in *Settings* to unlock the complete pro toolkit:

- **Video Pro:** Fine-tune codecs, CRF/bitrates, frame rates, scaling, and encoding presets.
- **Audio Pro:** Format conversion, bitrate control, and real **Fade In / Fade Out** audio filters.
- **GIF & Frames:** High-quality palette-optimized GIF generation and frame sequence extraction.
- **Merge:** Concatenate multiple media files using either lossless **Stream Copy** or **Re-encode** mode.
- **Subtitles & Watermark:** Dedicated file pickers for burning/muxing subtitles and overlaying watermarks.
- **Custom CLI:** Pass raw FFmpeg flags directly for specialized workflows.

---

## 📦 Installation

Download the latest release from the [Releases](https://github.com/manhokok/ffmpeg-ui/releases) page:

1. **Installer (`.exe`):** Standard Windows setup with Start Menu and Desktop shortcuts.
2. **Portable (`.exe`):** Standalone executable — extract and run immediately with zero installation.

### Building from Source

Requires the [Rust Toolchain](https://www.rust-lang.org/tools/install) (`rustc` & `cargo`):

```
git clone [https://github.com/manhokok/ffmpeg-ui.git](https://github.com/manhokok/ffmpeg-ui.git)
cd ffmpeg-ui
cargo build --release
```

## 👤 Author & Support

<div align="center">
  <img src="assets/lic-logo.png" alt="Ly Thai To College (LIC) Logo" width="280" />
  <br />
  <br />
  <img src="https://img.shields.io/badge/Student%20at-Ly%20Thai%20To%20College%20(LIC)-0B1D3A?style=for-the-badge&logo=academia&logoColor=D4AF37" alt="Ly Thai To College - LIC" />
  <p>
    Created and maintained with passion by <b>ManhLuu</b> — Information Technology student at <b>Ly Thai To College (Trường Cao đẳng Lý Thái Tổ - LIC)</b>.
    <br />
    <i>If FFmpeg Studio saves you time, consider giving this repo a ⭐ <b>Star</b> or supporting ongoing development!</i>
  </p>
</div>

- **GitHub:** [https://github.com/manhokok](https://github.com/manhokok)
- **Repository:** [https://github.com/manhokok/ffmpeg-ui](https://github.com/manhokok/ffmpeg-ui)
- **Email:** [yanagifumimitsu@gmail.com](mailto:yanagifumimitsu@gmail.com)
- **Telegram:** [@FumiMitsu](https://t.me/FumiMitsu)
- **Support via PayPal:** [@yanagifumimitsu](https://paypal.me/yanagifumimitsu)
