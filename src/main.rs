#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod ffmpeg_engine;
mod hardware;
mod i18n;
mod preview;
mod ui;

use eframe::egui;
use std::sync::Arc;

const EMBEDDED_APP_ICON_PNG: &[u8] = include_bytes!("../assets/app_icon.png");

fn load_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(EMBEDDED_APP_ICON_PNG).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

/// Loads Windows/Linux system fonts covering Vietnamese diacritics AND CJK (Chinese, Japanese, Korean)
/// so switching to any of the 6 supported languages never produces missing glyph boxes.
fn configure_multilingual_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    // Primary UI font (Vietnamese + Latin + Cyrillic + symbols)
    let primary_candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    for path in primary_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("ui_primary".to_owned(), egui::FontData::from_owned(bytes));
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                family.insert(0, "ui_primary".to_owned());
            }
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                family.push("ui_primary".to_owned());
            }
            break;
        }
    }

    // Windows symbol & emoji fallback fonts so UI icons render cleanly (no hollow boxes)
    let symbol_candidates = [
        ("ui_sym", r"C:\Windows\Fonts\seguisym.ttf"),
        ("ui_emj", r"C:\Windows\Fonts\seguiemj.ttf"),
        ("ui_linux_sym", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
    ];
    for (name, path) in symbol_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_owned(), egui::FontData::from_owned(bytes));
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                family.push(name.to_owned());
            }
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                family.push(name.to_owned());
            }
        }
    }

    // Fallback CJK fonts for Chinese (zh), Japanese (ja), and Korean (ko)
    let cjk_candidates = [
        ("cjk_zh", r"C:\Windows\Fonts\msyh.ttc"),
        ("cjk_zh_alt", r"C:\Windows\Fonts\simhei.ttf"),
        ("cjk_ja", r"C:\Windows\Fonts\meiryo.ttc"),
        ("cjk_ja_alt", r"C:\Windows\Fonts\YuGothR.ttc"),
        ("cjk_ko", r"C:\Windows\Fonts\malgun.ttf"),
        ("cjk_linux", "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"),
    ];
    for (name, path) in cjk_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_owned(), egui::FontData::from_owned(bytes));
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                family.push(name.to_owned());
            }
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                family.push(name.to_owned());
            }
        }
    }

    ctx.set_fonts(fonts);
}

fn main() -> eframe::Result<()> {
    let cli_files: Vec<std::path::PathBuf> = std::env::args_os()
        .skip(1)
        .filter(|a| a.to_string_lossy() != "--portable")
        .map(std::path::PathBuf::from)
        .filter(|p| p.exists())
        .collect();

    let mode = config::detect_runtime_mode();
    let title = match mode {
        config::RuntimeMode::Portable => "FFmpeg Studio [Portable] — ManhLuu (Open Source)",
        config::RuntimeMode::Installed => "FFmpeg Studio — ManhLuu (Open Source)",
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1320.0, 820.0])
        .with_min_inner_size([1060.0, 680.0])
        .with_drag_and_drop(true)
        .with_title(title);

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        title,
        options,
        Box::new(move |cc| {
            configure_multilingual_fonts(&cc.egui_ctx);
            Ok(Box::new(ui::FFmpegStudioApp::new(mode, cli_files)))
        }),
    )
}
