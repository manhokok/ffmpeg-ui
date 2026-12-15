use crate::config::AppTheme;
use eframe::egui;

/// FFmpeg Studio v4.0 OLED Studio Design System Palette.
/// Grounded in high-contrast OLED dark canvas (#0B101B) + elevated slate cards (#131B2E),
/// semantic signal colors (Emerald IN / Amber OUT / Rose Stop / Electric Blue Primary),
/// and refined Light, Ocean, and Sakura studio variants.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct StudioPalette {
    pub canvas_bg: egui::Color32,
    pub card_bg: egui::Color32,
    pub subtle_bg: egui::Color32,
    pub elevated_bg: egui::Color32,
    pub border: egui::Color32,
    pub accent: egui::Color32,
    pub accent_soft: egui::Color32,
    pub text_primary: egui::Color32,
    pub text_muted: egui::Color32,
    pub success: egui::Color32,
    pub warning: egui::Color32,
    pub danger: egui::Color32,
    pub pink_highlight: egui::Color32,
}

impl StudioPalette {
    pub fn for_theme(theme: AppTheme, has_bg: bool) -> Self {
        let card_alpha = if has_bg { 218 } else { 255 };
        match theme {
            AppTheme::Dark => Self {
                canvas_bg: egui::Color32::from_rgb(11, 16, 27),
                card_bg: egui::Color32::from_rgba_unmultiplied(19, 27, 46, card_alpha),
                subtle_bg: egui::Color32::from_rgb(26, 36, 58),
                elevated_bg: egui::Color32::from_rgb(33, 46, 74),
                border: egui::Color32::from_rgba_unmultiplied(148, 163, 184, 38),
                accent: egui::Color32::from_rgb(59, 130, 246),
                accent_soft: egui::Color32::from_rgba_unmultiplied(59, 130, 246, 42),
                text_primary: egui::Color32::from_rgb(241, 245, 249),
                text_muted: egui::Color32::from_rgb(148, 163, 184),
                success: egui::Color32::from_rgb(16, 185, 129),
                warning: egui::Color32::from_rgb(245, 158, 11),
                danger: egui::Color32::from_rgb(239, 68, 68),
                pink_highlight: egui::Color32::from_rgb(236, 72, 153),
            },
            AppTheme::Light => Self {
                canvas_bg: egui::Color32::from_rgb(241, 245, 249),
                card_bg: egui::Color32::from_rgba_unmultiplied(255, 255, 255, card_alpha),
                subtle_bg: egui::Color32::from_rgb(241, 245, 249),
                elevated_bg: egui::Color32::from_rgb(226, 232, 240),
                border: egui::Color32::from_rgb(203, 213, 225),
                accent: egui::Color32::from_rgb(37, 99, 235),
                accent_soft: egui::Color32::from_rgba_unmultiplied(37, 99, 235, 32),
                text_primary: egui::Color32::from_rgb(15, 23, 42),
                text_muted: egui::Color32::from_rgb(100, 116, 139),
                success: egui::Color32::from_rgb(5, 150, 105),
                warning: egui::Color32::from_rgb(217, 119, 6),
                danger: egui::Color32::from_rgb(220, 38, 38),
                pink_highlight: egui::Color32::from_rgb(219, 39, 119),
            },
            AppTheme::Ocean => Self {
                canvas_bg: egui::Color32::from_rgb(224, 242, 247),
                card_bg: egui::Color32::from_rgba_unmultiplied(246, 252, 254, card_alpha),
                subtle_bg: egui::Color32::from_rgb(219, 239, 245),
                elevated_bg: egui::Color32::from_rgb(198, 229, 238),
                border: egui::Color32::from_rgb(165, 212, 224),
                accent: egui::Color32::from_rgb(14, 116, 144),
                accent_soft: egui::Color32::from_rgba_unmultiplied(14, 116, 144, 36),
                text_primary: egui::Color32::from_rgb(12, 45, 58),
                text_muted: egui::Color32::from_rgb(66, 107, 122),
                success: egui::Color32::from_rgb(13, 148, 136),
                warning: egui::Color32::from_rgb(217, 119, 6),
                danger: egui::Color32::from_rgb(220, 38, 38),
                pink_highlight: egui::Color32::from_rgb(14, 165, 233),
            },
            AppTheme::Sakura => Self {
                canvas_bg: egui::Color32::from_rgb(252, 238, 244),
                card_bg: egui::Color32::from_rgba_unmultiplied(255, 250, 253, card_alpha),
                subtle_bg: egui::Color32::from_rgb(249, 232, 241),
                elevated_bg: egui::Color32::from_rgb(243, 214, 228),
                border: egui::Color32::from_rgb(232, 194, 214),
                accent: egui::Color32::from_rgb(190, 24, 93),
                accent_soft: egui::Color32::from_rgba_unmultiplied(190, 24, 93, 34),
                text_primary: egui::Color32::from_rgb(56, 16, 36),
                text_muted: egui::Color32::from_rgb(131, 68, 99),
                success: egui::Color32::from_rgb(5, 150, 105),
                warning: egui::Color32::from_rgb(217, 119, 6),
                danger: egui::Color32::from_rgb(220, 38, 38),
                pink_highlight: egui::Color32::from_rgb(236, 72, 153),
            },
        }
    }

    pub fn stroke(&self) -> egui::Stroke {
        egui::Stroke::new(1.0_f32, self.border)
    }

    #[allow(dead_code)]
    pub fn card_frame(&self, rounding: f32, margin: f32) -> egui::Frame {
        egui::Frame::none()
            .fill(self.card_bg)
            .stroke(self.stroke())
            .rounding(egui::Rounding::same(rounding))
            .inner_margin(egui::Margin::same(margin))
    }
}

/// Applies the v4 Studio visual theme and precision spacing to `egui::Context`.
pub fn apply_studio_visuals(ctx: &egui::Context, theme: AppTheme) {
    let pal = StudioPalette::for_theme(theme, false);
    let mut visuals = match theme {
        AppTheme::Dark => egui::Visuals::dark(),
        _ => egui::Visuals::light(),
    };

    visuals.panel_fill = pal.canvas_bg;
    visuals.window_fill = pal.card_bg;
    visuals.extreme_bg_color = match theme {
        AppTheme::Dark => egui::Color32::from_rgb(7, 11, 20),
        _ => pal.subtle_bg,
    };
    visuals.faint_bg_color = pal.subtle_bg;
    visuals.override_text_color = Some(pal.text_primary);
    visuals.selection.bg_fill = pal.accent;
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
    visuals.hyperlink_color = pal.accent;

    // Crisp rounded corners & subtle hover borders
    let r = egui::Rounding::same(8.0);
    visuals.widgets.noninteractive.rounding = r;
    visuals.widgets.inactive.rounding = r;
    visuals.widgets.hovered.rounding = r;
    visuals.widgets.active.rounding = r;
    visuals.widgets.open.rounding = r;
    visuals.window_rounding = egui::Rounding::same(14.0);
    visuals.window_stroke = pal.stroke();

    visuals.widgets.inactive.bg_fill = pal.subtle_bg;
    visuals.widgets.inactive.weak_bg_fill = pal.subtle_bg;
    visuals.widgets.hovered.bg_fill = pal.elevated_bg;
    visuals.widgets.hovered.weak_bg_fill = pal.elevated_bg;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, pal.accent);
    visuals.widgets.active.bg_fill = pal.accent;
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.5_f32, egui::Color32::WHITE);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.item_spacing = egui::vec2(7.0, 6.0);
    style.spacing.interact_size.y = 28.0;
    style.spacing.slider_width = 140.0;
    ctx.set_style(style);
}

/// Converts a named watermark color string to `egui::Color32` with opacity (10..=100).
pub fn watermark_color32(name: &str, opacity_pct: u32) -> egui::Color32 {
    let a = ((opacity_pct.clamp(10, 100) as f32 / 100.0) * 255.0).round() as u8;
    match name.trim().to_ascii_lowercase().as_str() {
        "yellow" => egui::Color32::from_rgba_unmultiplied(250, 204, 21, a),
        "cyan" => egui::Color32::from_rgba_unmultiplied(34, 211, 238, a),
        "red" => egui::Color32::from_rgba_unmultiplied(248, 113, 113, a),
        "black" => egui::Color32::from_rgba_unmultiplied(15, 23, 42, a),
        "green" => egui::Color32::from_rgba_unmultiplied(52, 211, 153, a),
        _ => egui::Color32::from_rgba_unmultiplied(255, 255, 255, a),
    }
}

/// Formats a byte count nicely for UI badges (e.g. `18.4 MB` or `420 KB`).
pub fn format_bytes_short(bytes: u64) -> String {
    if bytes >= 1_073_741_824 {
        format!("{:.2} GB", bytes as f64 / 1_073_741_824.0)
    } else if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}
