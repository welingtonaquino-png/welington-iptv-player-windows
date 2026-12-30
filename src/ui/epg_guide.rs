use crate::model::{fmt_hhmm, StreamItem};
use crate::ui::theme::{paint_monogram, ThemePalette};
use crate::ui::WelingtonIptvApp;
use chrono::{Local, TimeZone, Utc};
use egui::{Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Ui, Vec2};

/// Horizontal Timeline EPG Grid ("GUIA TV") — parity with Android `TimelineEpgAdapter`:
/// - Time ruler across a 6-hour window ([-2h, +4h] around now)
/// - Live "AGORA" vertical highlight bar
/// - Click live program -> play channel; click past program on `tv_archive` -> Catch-up Replay;
///   click future program -> schedule persistent EPG Reminder
pub fn render_epg_guide(app: &mut WelingtonIptvApp, ui: &mut Ui, pal: ThemePalette) {
    let now_ms = Utc::now().timestamp_millis();
    let base_hour_ms = (now_ms / 3_600_000) * 3_600_000 - 2 * 3_600_000;
    let total_hours = 6i64;
    let window_end_ms = base_hour_ms + total_hours * 3_600_000;

    // Header bar
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("📅 GUIA TV — Grade Horizontal")
                .strong()
                .size(16.0)
                .color(pal.text_primary),
        );
        ui.add_space(12.0);
        ui.label(
            RichText::new(format!("EPG Externo: {}", app.xmltv.status_summary()))
                .size(12.5)
                .color(pal.text_secondary),
        );
        if ui.button("🔄 Atualizar EPG").clicked() {
            app.refresh_epg_now();
        }
        if ui.button("🔔 Lembretes").clicked() {
            app.show_reminders_dialog = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new("Clique: Passado (↺ Replay) • Agora (Assistir) • Futuro (🔔 Lembrete)")
                    .size(11.5)
                    .color(pal.text_muted),
            );
        });
    });
    ui.separator();

    let channel_col_w = 230.0f32;
    let timeline_w = (ui.available_width() - channel_col_w - 24.0).max(520.0);
    let px_per_ms = timeline_w / ((window_end_ms - base_hour_ms) as f32);
    let now_x_offset = ((now_ms - base_hour_ms) as f32 * px_per_ms).clamp(0.0, timeline_w);

    // Time Ruler header
    let (ruler_rect, _) =
        ui.allocate_exact_size(Vec2::new(channel_col_w + timeline_w, 28.0), Sense::hover());
    {
        let p = ui.painter();
        p.rect_filled(ruler_rect, Rounding::same(4.0), pal.bg_card);
        p.text(
            Pos2::new(ruler_rect.left() + 10.0, ruler_rect.center().y),
            egui::Align2::LEFT_CENTER,
            "CANAL",
            FontId::proportional(11.5),
            pal.text_muted,
        );
        for h in 0..=total_hours {
            let t_ms = base_hour_ms + h * 3_600_000;
            let x = ruler_rect.left() + channel_col_w + (h as f32) * (timeline_w / total_hours as f32);
            let label = Local
                .timestamp_millis_opt(t_ms)
                .single()
                .map(|dt| dt.format("%H:%M").to_string())
                .unwrap_or_default();
            p.line_segment(
                [Pos2::new(x, ruler_rect.top()), Pos2::new(x, ruler_rect.bottom())],
                Stroke::new(1.0_f32, pal.border),
            );
            if h < total_hours {
                p.text(
                    Pos2::new(x + 6.0, ruler_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    FontId::proportional(11.5),
                    pal.text_secondary,
                );
            }
        }
        // "AGORA" marker pill on ruler
        let now_x = ruler_rect.left() + channel_col_w + now_x_offset;
        let pill = Rect::from_center_size(Pos2::new(now_x, ruler_rect.center().y), Vec2::new(50.0, 18.0));
        p.rect_filled(pill, Rounding::same(4.0), pal.live_red);
        p.text(
            pill.center(),
            egui::Align2::CENTER_CENTER,
            "AGORA",
            FontId::proportional(10.0),
            Color32::WHITE,
        );
    }

    let channels: Vec<StreamItem> = app.live_streams.clone();
    if channels.is_empty() {
        ui.add_space(40.0);
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new("Nenhum canal Ao Vivo encontrado nesta categoria.").color(pal.text_muted));
        });
        return;
    }

    let row_h = 54.0f32;
    let mut play_live: Option<StreamItem> = None;
    let mut play_catchup: Option<(StreamItem, crate::model::EpgProgram)> = None;
    let mut schedule_rem: Option<(StreamItem, crate::model::EpgProgram)> = None;
    let mut open_full_epg: Option<StreamItem> = None;

    egui::ScrollArea::vertical()
        .id_salt("epg_timeline_scroll")
        .auto_shrink([false, false])
        .show_rows(ui, row_h, channels.len(), |ui, range| {
            for idx in range {
                let ch = &channels[idx];
                let (row_rect, _) = ui.allocate_exact_size(
                    Vec2::new(channel_col_w + timeline_w, row_h - 4.0),
                    Sense::hover(),
                );
                let is_active = app
                    .playback
                    .as_ref()
                    .map(|pb| pb.item.stream_id == ch.stream_id)
                    .unwrap_or(false);

                // Left channel cell
                let ch_rect = Rect::from_min_size(row_rect.min, Vec2::new(channel_col_w - 4.0, row_rect.height()));
                let ch_resp = ui.interact(ch_rect, ui.make_persistent_id(("tl_ch", &ch.stream_id)), Sense::click());
                let ch_bg = if is_active {
                    pal.bg_selected
                } else if ch_resp.hovered() {
                    pal.bg_card_hover
                } else {
                    pal.bg_card
                };
                ui.painter().rect_filled(ch_rect, Rounding::same(6.0), ch_bg);

                let logo_rect = Rect::from_min_size(Pos2::new(ch_rect.left() + 6.0, ch_rect.center().y - 16.0), Vec2::splat(32.0));
                if let Some(tex) = app.artwork.get_or_request(&ch.key(), &ch.icon_url, &ch.name, ch.stream_type, 96) {
                    ui.painter().image(
                        tex.id(),
                        logo_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    paint_monogram(ui, logo_rect, &ch.name, false, 6.0);
                }

                let label = format!(
                    "{:03} {}{}",
                    idx + 1,
                    if ch.tv_archive { "↺ " } else { "" },
                    ch.name
                );
                ui.painter().with_clip_rect(ch_rect.shrink(4.0)).text(
                    Pos2::new(logo_rect.right() + 8.0, ch_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    FontId::proportional(12.5),
                    pal.text_primary,
                );

                if ch_resp.double_clicked() {
                    play_live = Some(ch.clone());
                } else if ch_resp.clicked() {
                    open_full_epg = Some(ch.clone());
                }

                // Timeline blocks from XMLTV engine
                let progs = app.xmltv.get_full_day(&ch.name, &ch.epg_channel_id, true);
                let track_rect = Rect::from_min_max(
                    Pos2::new(row_rect.left() + channel_col_w, row_rect.top()),
                    row_rect.max,
                );
                ui.painter().rect_filled(track_rect, Rounding::same(4.0), pal.bg_panel);

                let mut any_drawn = false;
                for (p_idx, prog) in progs.iter().enumerate() {
                    if prog.end_ms <= base_hour_ms || prog.start_ms >= window_end_ms {
                        continue;
                    }
                    any_drawn = true;
                    let x0 = track_rect.left() + ((prog.start_ms - base_hour_ms).max(0) as f32 * px_per_ms);
                    let x1 = track_rect.left()
                        + ((prog.end_ms.min(window_end_ms) - base_hour_ms).max(0) as f32 * px_per_ms);
                    if x1 - x0 < 6.0 {
                        continue;
                    }
                    let block = Rect::from_min_max(
                        Pos2::new(x0 + 1.0, track_rect.top() + 2.0),
                        Pos2::new(x1 - 1.0, track_rect.bottom() - 2.0),
                    );
                    let b_resp = ui.interact(
                        block,
                        ui.make_persistent_id(("tl_p", &ch.stream_id, p_idx)),
                        Sense::click(),
                    );
                    let is_live = prog.is_live_at(now_ms);
                    let is_past = prog.is_past_at(now_ms);
                    let fill = if is_live {
                        if b_resp.hovered() {
                            pal.accent
                        } else {
                            pal.bg_selected
                        }
                    } else if is_past {
                        if ch.tv_archive && b_resp.hovered() {
                            Color32::from_rgb(38, 60, 96)
                        } else {
                            Color32::from_rgb(20, 26, 40)
                        }
                    } else if b_resp.hovered() {
                        pal.bg_card_hover
                    } else {
                        pal.bg_card
                    };

                    let p = ui.painter();
                    p.rect_filled(block, Rounding::same(5.0), fill);
                    p.rect_stroke(
                        block,
                        Rounding::same(5.0),
                        Stroke::new(1.0_f32, if is_live { pal.accent } else { pal.border }),
                    );

                    if block.width() > 38.0 {
                        let prefix = if is_past && ch.tv_archive {
                            "↺ "
                        } else if !is_live && !is_past {
                            "🔔 "
                        } else {
                            "● "
                        };
                        let cp = p.with_clip_rect(block.shrink(4.0));
                        cp.text(
                            Pos2::new(block.left() + 6.0, block.top() + 14.0),
                            egui::Align2::LEFT_CENTER,
                            format!("{prefix}{}", prog.title),
                            FontId::proportional(12.0),
                            if is_past && !ch.tv_archive {
                                pal.text_muted
                            } else {
                                pal.text_primary
                            },
                        );
                        cp.text(
                            Pos2::new(block.left() + 6.0, block.bottom() - 12.0),
                            egui::Align2::LEFT_CENTER,
                            format!("{} - {}", fmt_hhmm(prog.start_ms), fmt_hhmm(prog.end_ms)),
                            FontId::proportional(10.5),
                            pal.text_muted,
                        );
                    }

                    if b_resp.clicked() {
                        if is_live {
                            play_live = Some(ch.clone());
                        } else if is_past && ch.tv_archive {
                            play_catchup = Some((ch.clone(), prog.clone()));
                        } else if !is_past {
                            schedule_rem = Some((ch.clone(), prog.clone()));
                        } else {
                            open_full_epg = Some(ch.clone());
                        }
                    }
                }

                if !any_drawn {
                    ui.painter().text(
                        Pos2::new(track_rect.left() + 12.0, track_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        "Sem programação no guia — clique no canal para buscar grade do servidor",
                        FontId::proportional(11.5),
                        pal.text_muted,
                    );
                }

                // Vertical AGORA indicator line across every row
                let now_x = track_rect.left() + now_x_offset;
                ui.painter().line_segment(
                    [Pos2::new(now_x, track_rect.top()), Pos2::new(now_x, track_rect.bottom())],
                    Stroke::new(1.5_f32, pal.live_red),
                );
            }
        });

    if let Some(ch) = play_live {
        app.play_live_channel(ch, true);
    } else if let Some((ch, prog)) = play_catchup {
        app.play_catchup_program(ch, prog);
    } else if let Some((ch, prog)) = schedule_rem {
        app.pending_reminder_choice = Some((ch, prog));
    } else if let Some(ch) = open_full_epg {
        app.open_full_day_epg(ch);
    }
}

use egui::RichText;
