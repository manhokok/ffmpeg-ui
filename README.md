# FFmpeg Studio v2.2.0 (Open Source Rust Edition)

**100% Open Source (MIT License)** native Windows video, audio, and GIF studio written in **Rust (`eframe` + `egui`)** by **ManhLuu**.

- **GitHub Open Source**: https://github.com/manhokok
- **Gmail**: yanagifumimitsu@gmail.com
- **Telegram**: [@FumiMitsu](https://t.me/FumiMitsu)
- **Support via PayPal**: [@yanagifumimitsu](https://paypal.me/yanagifumimitsu)

## What's New in v2.2.0
- **Deep Automatic FFmpeg Discovery**: Automatically finds `ffmpeg.exe` across app folders, `PATH`, `where.exe`, live Windows Registry `PATH`, WinGet Links/Packages (`Gyan.FFmpeg`), Scoop, Chocolatey, and standard Windows drives (`C:\ffmpeg\bin`, `Program Files`, etc.).
- **Missing FFmpeg Detection + 1-Click Auto-Install**: If `ffmpeg.exe` is missing, displays a prominent setup card with **Auto-Install FFmpeg (1-Click)** (downloads official `gyan.dev` Windows essentials or installs via `winget` without admin rights), **Auto-Scan**, **Browse `ffmpeg.exe`...**, and **Manual Download**.
- **Real-Time Windows Progress Engine**: Fixed carriage-return (`\r`) stderr parsing so progress bar and encoding speed (`speed=2.4x`) update smoothly during conversion.
- **New Practical Utilities**: Compress to Target File Size (MB — 8 MB Discord, 25 MB Email/Zalo, 50 MB Telegram, or custom MB), Quick Trim (`Start → End`), Mute / Remove Audio (instant stream copy), Capture Thumbnail (JPG), Add Folder, Queue Reorder (`↑`/`↓`), `ffprobe` Media Inspector, Live Command Preview & Log Drawer.
- **Complete Developer Mode**: Full Video Pro, Audio Pro (with real Fade In & Fade Out), GIF/Frames, Merge (Copy / Re-encode), Subtitles & Watermark file pickers, and Custom CLI.
- **6 Languages & Custom Wallpaper**: Tiếng Việt, English, 中文, 日本語, 한국어, Español + custom photo wallpaper with readability overlay.

## License
MIT License — Copyright (c) 2026 ManhLuu (`https://github.com/manhokok`).
