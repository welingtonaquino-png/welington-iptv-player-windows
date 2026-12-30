use crate::catalog::monogram_spec;
use crate::model::{AppTheme, FontScale};
use egui::{Color32, Context, FontId, Pos2, Rect, Rounding, Stroke, TextStyle, Ui, Vec2, Visuals};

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
                bg_root: Color32::from_rgb(9, 13, 22),
                bg_panel: Color32::from_rgb(14, 20, 34),
                bg_card: Color32::from_rgb(20, 29, 48),
                bg_card_hover: Color32::from_rgb(28, 41, 68),
                bg_selected: Color32::from_rgb(16, 56, 94),
                border: Color32::from_rgba_unmultiplied(148, 178, 220, 34),
                accent: Color32::from_rgb(14, 165, 233),
                accent_soft: Color32::from_rgba_unmultiplied(14, 165, 233, 44),
                text_primary: Color32::from_rgb(241, 245, 249),
                text_secondary: Color32::from_rgb(186, 200, 222),
                text_muted: Color32::from_rgb(120, 140, 170),
                live_red: Color32::from_rgb(229, 36, 46),
                gold: Color32::from_rgb(251, 191, 36),
                green: Color32::from_rgb(34, 197, 94),
                hud_bg: Color32::from_rgba_unmultiplied(9, 13, 22, 228),
            },
            AppTheme::AmoledBlack => Self {
                bg_root: Color32::from_rgb(0, 0, 0),
                bg_panel: Color32::from_rgb(10, 11, 14),
                bg_card: Color32::from_rgb(18, 20, 26),
                bg_card_hover: Color32::from_rgb(28, 32, 42),
                bg_selected: Color32::from_rgb(18, 52, 84),
                border: Color32::from_rgba_unmultiplied(180, 192, 212, 32),
                accent: Color32::from_rgb(56, 189, 248),
                accent_soft: Color32::from_rgba_unmultiplied(56, 189, 248, 42),
                text_primary: Color32::from_rgb(248, 250, 252),
                text_secondary: Color32::from_rgb(180, 188, 202),
                text_muted: Color32::from_rgb(115, 122, 136),
                live_red: Color32::from_rgb(229, 36, 46),
                gold: Color32::from_rgb(251, 191, 36),
                green: Color32::from_rgb(34, 197, 94),
                hud_bg: Color32::from_rgba_unmultiplied(4, 5, 8, 230),
            },
            AppTheme::CinemaRed => Self {
                bg_root: Color32::from_rgb(12, 10, 12),
                bg_panel: Color32::from_rgb(20, 16, 19),
                bg_card: Color32::from_rgb(30, 23, 27),
                bg_card_hover: Color32::from_rgb(44, 32, 38),
                bg_selected: Color32::from_rgb(108, 18, 26),
                border: Color32::from_rgba_unmultiplied(210, 140, 152, 34),
                accent: Color32::from_rgb(229, 9, 20),
                accent_soft: Color32::from_rgba_unmultiplied(229, 9, 20, 46),
                text_primary: Color32::from_rgb(250, 245, 246),
                text_secondary: Color32::from_rgb(212, 188, 194),
                text_muted: Color32::from_rgb(148, 122, 130),
                live_red: Color32::from_rgb(229, 9, 20),
                gold: Color32::from_rgb(251, 191, 36),
                green: Color32::from_rgb(34, 197, 94),
                hud_bg: Color32::from_rgba_unmultiplied(14, 10, 12, 230),
            },
            AppTheme::CinemaDark => Self {
                bg_root: Color32::from_rgb(14, 16, 22),
                bg_panel: Color32::from_rgb(21, 24, 33),
                bg_card: Color32::from_rgb(29, 34, 46),
                bg_card_hover: Color32::from_rgb(40, 47, 64),
                bg_selected: Color32::from_rgb(72, 48, 124),
                border: Color32::from_rgba_unmultiplied(166, 174, 212, 34),
                accent: Color32::from_rgb(168, 85, 247),
                accent_soft: Color32::from_rgba_unmultiplied(168, 85, 247, 46),
                text_primary: Color32::from_rgb(243, 244, 246),
                text_secondary: Color32::from_rgb(192, 198, 212),
                text_muted: Color32::from_rgb(130, 138, 158),
                live_red: Color32::from_rgb(229, 36, 46),
                gold: Color32::from_rgb(251, 191, 36),
                green: Color32::from_rgb(34, 197, 94),
                hud_bg: Color32::from_rgba_unmultiplied(12, 14, 20, 228),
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
    visuals.selection.bg_fill = pal.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0_f32, pal.accent);
    visuals.window_stroke = Stroke::new(1.0_f32, pal.border);
    visuals.window_rounding = Rounding::same(12.0);
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: Vec2::new(0.0, 8.0),
        blur: 20.0,
        spread: 0.0,
        color: Color32::from_black_alpha(135),
    };
    visuals.window_shadow = visuals.popup_shadow;

    visuals.widgets.noninteractive.bg_fill = pal.bg_card;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, pal.border);
    visuals.widgets.noninteractive.rounding = Rounding::same(7.0);

    visuals.widgets.inactive.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 13);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 11);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 18));
    visuals.widgets.inactive.rounding = Rounding::same(7.0);

    visuals.widgets.hovered.bg_fill = pal.bg_card_hover;
    visuals.widgets.hovered.weak_bg_fill = pal.bg_card_hover;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.1_f32, Color32::WHITE);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 160));
    visuals.widgets.hovered.rounding = Rounding::same(7.0);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = pal.accent;
    visuals.widgets.active.weak_bg_fill = pal.accent;
    visuals.widgets.active.fg_stroke = Stroke::new(1.3_f32, Color32::WHITE);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, pal.accent);
    visuals.widgets.active.rounding = Rounding::same(7.0);
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = pal.bg_card_hover;
    visuals.widgets.open.weak_bg_fill = pal.bg_card_hover;
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, pal.accent);
    visuals.widgets.open.rounding = Rounding::same(7.0);

    let mut style = (*ctx.style()).clone();
    style.visuals = visuals;
    let f = scale.factor();
    style.text_styles.insert(TextStyle::Small, FontId::proportional(11.5 * f));
    style.text_styles.insert(TextStyle::Body, FontId::proportional(13.8 * f));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(13.0 * f));
    style.text_styles.insert(TextStyle::Heading, FontId::proportional(19.0 * f));
    style.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.5 * f));
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(11.0, 5.5);
    style.spacing.scroll = egui::style::ScrollStyle::floating();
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

pub fn quality_badge_colors(tag: &str) -> (Color32, Color32) {
    match tag {
        "4K" => (
            Color32::from_rgba_unmultiplied(251, 191, 36, 42),
            Color32::from_rgb(252, 211, 77),
        ),
        "FHD" => (
            Color32::from_rgba_unmultiplied(56, 189, 248, 36),
            Color32::from_rgb(125, 211, 252),
        ),
        "HD" => (
            Color32::from_rgba_unmultiplied(34, 197, 94, 34),
            Color32::from_rgb(110, 231, 183),
        ),
        _ => (
            Color32::from_rgba_unmultiplied(148, 163, 184, 28),
            Color32::from_rgb(156, 168, 188),
        ),
    }
}

pub fn quality_badge(ui: &mut Ui, tag: &str) {
    let (bg, fg) = quality_badge_colors(tag);
    egui::Frame::none()
        .fill(bg)
        .stroke(Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), 65)))
        .rounding(Rounding::same(4.0))
        .inner_margin(egui::Margin::symmetric(5.0, 1.0))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(tag).size(10.5).strong().color(fg));
        });
}

/// Normalizes verbose libmpv codec names (e.g. "H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10")
/// into compact desktop pills ("H.264", "HEVC", "AV1", "VP9", "MPEG2") so they never clip.
pub fn short_codec_label(raw: &str) -> String {
    let u = raw.trim().to_ascii_uppercase();
    if u.is_empty() {
        return String::new();
    }
    if u.contains("H264") || u.contains("H.264") || u.contains("AVC") {
        "H.264".to_string()
    } else if u.contains("HEVC") || u.contains("H265") || u.contains("H.265") {
        "HEVC".to_string()
    } else if u.contains("AV1") {
        "AV1".to_string()
    } else if u.contains("VP9") {
        "VP9".to_string()
    } else if u.contains("MPEG2") || u.contains("MPEG-2") {
        "MPEG2".to_string()
    } else if u.contains("MPEG4") || u.contains("MPEG-4") {
        "MPEG4".to_string()
    } else {
        u.split(['/', '(', ' '])
            .next()
            .unwrap_or("")
            .chars()
            .take(8)
            .collect()
    }
}

/// GPU-accelerated vertical gradient quad (used for Netflix-style cinema HUD overlays).
pub fn paint_vertical_gradient(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(Pos2::new(rect.left(), rect.top()), top);
    mesh.colored_vertex(Pos2::new(rect.right(), rect.top()), top);
    mesh.colored_vertex(Pos2::new(rect.right(), rect.bottom()), bottom);
    mesh.colored_vertex(Pos2::new(rect.left(), rect.bottom()), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// GPU-accelerated horizontal gradient quad (used for Netflix-style pause info overlay).
pub fn paint_horizontal_gradient(painter: &egui::Painter, rect: Rect, left: Color32, right: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(Pos2::new(rect.left(), rect.top()), left);
    mesh.colored_vertex(Pos2::new(rect.right(), rect.top()), right);
    mesh.colored_vertex(Pos2::new(rect.right(), rect.bottom()), right);
    mesh.colored_vertex(Pos2::new(rect.left(), rect.bottom()), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

pub fn progress_bar_slim(ui: &Ui, rect: Rect, ratio: f32, accent: Color32) {
    let p = ui.painter();
    let r = Rounding::same(rect.height() / 2.0);
    p.rect_filled(rect, r, Color32::from_rgba_unmultiplied(255, 255, 255, 36));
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
