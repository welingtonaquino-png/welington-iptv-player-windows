use crate::catalog::monogram_spec;
use crate::model::{AppTheme, FontScale};
use egui::{Color32, Context, FontId, Rect, Rounding, Stroke, TextStyle, Ui, Vec2, Visuals};

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub bg_root: Color32,
    pub bg_panel: Color32,
    pub bg_card: Color32,
    pub bg_card_hover: Color32,
    pub bg_selected: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub live_red: Color32,
    pub gold: Color32,
    pub green: Color32,
    pub hud_bg: Color32,
}

impl ThemePalette {
    pub fn for_theme(theme: AppTheme) -> Self {
        match theme {
            AppTheme::SkyBlue => Self {
                bg_root: Color32::from_rgb(8, 14, 28),
                bg_panel: Color32::from_rgb(13, 22, 41),
                bg_card: Color32::from_rgb(18, 30, 54),
                bg_card_hover: Color32::from_rgb(26, 43, 76),
                bg_selected: Color32::from_rgb(14, 65, 112),
                border: Color32::from_rgb(34, 52, 84),
                accent: Color32::from_rgb(14, 165, 233),
                accent_soft: Color32::from_rgba_unmultiplied(14, 165, 233, 42),
                text_primary: Color32::from_rgb(241, 245, 249),
                text_secondary: Color32::from_rgb(186, 200, 222),
                text_muted: Color32::from_rgb(120, 140, 170),
                live_red: Color32::from_rgb(239, 68, 68),
                gold: Color32::from_rgb(251, 191, 36),
                green: Color32::from_rgb(34, 197, 94),
                hud_bg: Color32::from_rgba_unmultiplied(7, 13, 26, 218),
            },
            AppTheme::AmoledBlack => Self {
                bg_root: Color32::from_rgb(0, 0, 0),
                bg_panel: Color32::from_rgb(10, 10, 12),
                bg_card: Color32::from_rgb(18, 18, 22),
                bg_card_hover: Color32::from_rgb(30, 30, 38),
                bg_selected: Color32::from_rgb(20, 58, 92),
                border: Color32::from_rgb(40, 42, 50),
                accent: Color32::from_rgb(56, 189, 248),
                accent_soft: Color32::from_rgba_unmultiplied(56, 189, 248, 40),
                text_primary: Color32::from_rgb(248, 250, 252),
                text_secondary: Color32::from_rgb(180, 188, 202),
                text_muted: Color32::from_rgb(115, 122, 136),
                live_red: Color32::from_rgb(239, 68, 68),
                gold: Color32::from_rgb(251, 191, 36),
                green: Color32::from_rgb(34, 197, 94),
                hud_bg: Color32::from_rgba_unmultiplied(0, 0, 0, 222),
            },
            AppTheme::CinemaRed => Self {
                bg_root: Color32::from_rgb(14, 10, 12),
                bg_panel: Color32::from_rgb(22, 15, 18),
                bg_card: Color32::from_rgb(32, 21, 25),
                bg_card_hover: Color32::from_rgb(48, 30, 36),
                bg_selected: Color32::from_rgb(122, 20, 30),
                border: Color32::from_rgb(66, 36, 44),
                accent: Color32::from_rgb(229, 9, 20),
                accent_soft: Color32::from_rgba_unmultiplied(229, 9, 20, 46),
                text_primary: Color32::from_rgb(250, 245, 246),
                text_secondary: Color32::from_rgb(212, 188, 194),
                text_muted: Color32::from_rgb(148, 122, 130),
                live_red: Color32::from_rgb(244, 63, 94),
                gold: Color32::from_rgb(251, 191, 36),
                green: Color32::from_rgb(34, 197, 94),
                hud_bg: Color32::from_rgba_unmultiplied(16, 10, 12, 222),
            },
            AppTheme::CinemaDark => Self {
                bg_root: Color32::from_rgb(16, 18, 24),
                bg_panel: Color32::from_rgb(23, 26, 34),
                bg_card: Color32::from_rgb(31, 35, 46),
                bg_card_hover: Color32::from_rgb(43, 49, 64),
                bg_selected: Color32::from_rgb(76, 52, 130),
                border: Color32::from_rgb(52, 58, 76),
                accent: Color32::from_rgb(168, 85, 247),
                accent_soft: Color32::from_rgba_unmultiplied(168, 85, 247, 44),
                text_primary: Color32::from_rgb(243, 244, 246),
                text_secondary: Color32::from_rgb(192, 198, 212),
                text_muted: Color32::from_rgb(130, 138, 158),
                live_red: Color32::from_rgb(239, 68, 68),
                gold: Color32::from_rgb(251, 191, 36),
                green: Color32::from_rgb(34, 197, 94),
                hud_bg: Color32::from_rgba_unmultiplied(14, 16, 22, 220),
            },
        }
    }
}

pub fn apply_egui_theme(ctx: &Context, theme: AppTheme, scale: FontScale) -> ThemePalette {
    let pal = ThemePalette::for_theme(theme);
    let mut visuals = Visuals::dark();
    visuals.panel_fill = pal.bg_panel;
    visuals.window_fill = pal.bg_panel;
    visuals.extreme_bg_color = pal.bg_root;
    visuals.faint_bg_color = pal.bg_card;
    visuals.selection.bg_fill = pal.accent;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.window_stroke = Stroke::new(1.0_f32, pal.border);
    visuals.window_rounding = Rounding::same(10.0);
    visuals.widgets.noninteractive.bg_fill = pal.bg_card;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, pal.border);
    visuals.widgets.inactive.bg_fill = pal.bg_card;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.inactive.rounding = Rounding::same(6.0);
    visuals.widgets.hovered.bg_fill = pal.bg_card_hover;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.2_f32, Color32::WHITE);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, pal.accent);
    visuals.widgets.hovered.rounding = Rounding::same(6.0);
    visuals.widgets.active.bg_fill = pal.accent;
    visuals.widgets.active.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
    visuals.widgets.active.rounding = Rounding::same(6.0);

    let mut style = (*ctx.style()).clone();
    style.visuals = visuals;
    let f = scale.factor();
    style.text_styles.insert(TextStyle::Small, FontId::proportional(11.5 * f));
    style.text_styles.insert(TextStyle::Body, FontId::proportional(14.0 * f));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(13.5 * f));
    style.text_styles.insert(TextStyle::Heading, FontId::proportional(19.0 * f));
    style.text_styles.insert(TextStyle::Monospace, FontId::monospace(13.0 * f));
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 5.0);
    ctx.set_style(style);

    pal
}

/// Loads native Windows fonts (`Segoe UI` + `Segoe UI Symbol`) when running on Windows
/// so text is razor-sharp and symbols never render as missing-glyph squares (`□`).
pub fn install_windows_native_fonts(ctx: &Context) {
    #[cfg(windows)]
    {
        let mut fonts = egui::FontDefinitions::default();
        let candidates = [
            ("win_segoe_ui", r"C:\Windows\Fonts\segoeui.ttf"),
            ("win_segoe_sym", r"C:\Windows\Fonts\seguisym.ttf"),
        ];
        let mut loaded = Vec::new();
        for (name, path) in candidates {
            if let Ok(bytes) = std::fs::read(path) {
                fonts
                    .font_data
                    .insert(name.to_string(), egui::FontData::from_owned(bytes));
                loaded.push(name.to_string());
            }
        }
        if !loaded.is_empty() {
            if let Some(prop) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                for (i, name) in loaded.iter().enumerate() {
                    prop.insert(i, name.clone());
                }
            }
            if let (Some(mono), Some(sym)) = (
                fonts.families.get_mut(&egui::FontFamily::Monospace),
                loaded.iter().find(|n| n.as_str() == "win_segoe_sym"),
            ) {
                mono.push(sym.clone());
            }
            ctx.set_fonts(fonts);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = ctx;
    }
}

pub fn paint_monogram(ui: &Ui, rect: Rect, raw_name: &str, is_poster: bool, rounding: f32) {
    let (initials, [r, g, b]) = monogram_spec(raw_name, is_poster);
    let bg = Color32::from_rgba_unmultiplied(r, g, b, if is_poster { 155 } else { 195 });
    let border = Color32::from_rgba_unmultiplied(r, g, b, 230);
    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(rounding), Color32::from_rgb(11, 19, 36));
    p.rect_filled(rect, Rounding::same(rounding), bg);
    p.rect_stroke(rect, Rounding::same(rounding), Stroke::new(1.0_f32, border));

    let font_size = (rect.width().min(rect.height()) * if is_poster { 0.28 } else { 0.40 }).clamp(10.0, 34.0);
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initials,
        FontId::proportional(font_size),
        Color32::WHITE,
    );
}

pub fn quality_badge(ui: &mut Ui, tag: &str) {
    let (bg, fg) = match tag {
        "4K" => (Color32::from_rgba_unmultiplied(251, 191, 36, 40), Color32::from_rgb(251, 191, 36)),
        "FHD" => (Color32::from_rgba_unmultiplied(56, 189, 248, 40), Color32::from_rgb(56, 189, 248)),
        "HD" => (Color32::from_rgba_unmultiplied(34, 197, 94, 40), Color32::from_rgb(74, 222, 128)),
        _ => (Color32::from_rgba_unmultiplied(148, 163, 184, 38), Color32::from_rgb(186, 196, 210)),
    };
    egui::Frame::none()
        .fill(bg)
        .rounding(Rounding::same(4.0))
        .inner_margin(egui::Margin::symmetric(5.0, 1.0))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(tag).size(10.5).strong().color(fg));
        });
}

pub fn progress_bar_slim(ui: &Ui, rect: Rect, ratio: f32, accent: Color32) {
    let p = ui.painter();
    let r = Rounding::same(rect.height() / 2.0);
    p.rect_filled(rect, r, Color32::from_rgba_unmultiplied(255, 255, 255, 40));
    let w = (rect.width() * ratio.clamp(0.0, 1.0)).max(0.0);
    if w > 0.5 {
        let fill = Rect::from_min_size(rect.min, Vec2::new(w, rect.height()));
        p.rect_filled(fill, r, accent);
    }
}

pub fn format_duration_ms(ms: i64) -> String {
    let total_sec = (ms.max(0)) / 1000;
    let h = total_sec / 3600;
    let m = (total_sec % 3600) / 60;
    let s = total_sec % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}
