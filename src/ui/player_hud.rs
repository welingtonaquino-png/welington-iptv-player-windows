use crate::catalog::{normalize_search_text, split_channel_quality};
use crate::model::{fmt_hhmm, AudioNormMode, EpgProgram, StreamItem, StreamType};
use crate::ui::theme::{
    format_duration_ms, paint_horizontal_gradient, paint_monogram, paint_vertical_gradient,
    progress_bar_slim, quality_badge_colors, short_codec_label, ThemePalette,
};
use crate::ui::WelingtonIptvApp;
use chrono::{Local, TimeZone, Utc};
use egui::{
    Align2, Area, Color32, CursorIcon, FontId, Id, Order, Pos2, Rect, RichText, Rounding, Sense,
    Stroke, Ui, Vec2,
};

/// Renders the Windowed / OS Fullscreen / Borderless Floating Mini-PiP (`T`) GPU Player:
/// - **Movies & Series:** Clean Netflix-style cinema player (smooth gradients, interactive red
///   scrubber bar, ZERO -10s/+10s clutter, and "VOCÊ ESTÁ ASSISTINDO" pause overlay with full
///   metadata + "Voltar para Episódios").
/// - **Live TV:** Clean SKY-style cinema HUD + horizontal EPG Grid Mini-Guide (`◀`).
pub fn render_fullscreen_player(app: &mut WelingtonIptvApp, ui: &mut Ui, pal: ThemePalette) {
    let screen = ui.max_rect();
    ui.painter().rect_filled(screen, Rounding::ZERO, Color32::BLACK);

    // 1. Live OpenGL libmpv video across the entire window
    if app.mpv.is_available() {
        app.mpv.paint_video_in_rect(ui, screen);
    }

    // Background interaction:
    // - Mini-PiP: drag moves the borderless floating window; double-click restores normal window.
    // - Normal player: double-click toggles OS monitor Fullscreen (`F`); single click toggles HUD
    //   (or resumes playback if clicking empty right side while paused in Netflix mode).
    let sense = if app.mini_always_on_top {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let bg_resp = ui.interact(screen, Id::new("fs_video_bg"), sense);
    if app.mini_always_on_top && bg_resp.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if bg_resp.double_clicked() {
        if app.mini_always_on_top {
            app.toggle_mini_always_on_top(ui.ctx());
        } else {
            app.toggle_os_fullscreen(ui.ctx());
        }
    } else if bg_resp.clicked() {
        if app.fs_show_mini_guide
            || app.fs_show_episode_drawer
            || app.fs_show_audio_menu
            || app.fs_show_more_menu
        {
            app.fs_show_mini_guide = false;
            app.fs_show_episode_drawer = false;
            app.fs_show_audio_menu = false;
            app.fs_show_more_menu = false;
        } else if app.stats.paused {
            app.mpv.toggle_pause();
            app.fs_hud_visible = true;
            app.touch_hud_timer();
        } else {
            app.fs_hud_visible = !app.fs_hud_visible;
            if app.fs_hud_visible {
                app.touch_hud_timer();
            }
        }
    }

    let pointer_moved = ui.input(|i| i.pointer.delta().length_sq() > 9.0);
    if pointer_moved {
        app.fs_hud_visible = true;
        app.touch_hud_timer();
    }

    let scroll_y = ui.input(|i| i.raw_scroll_delta.y);
    if scroll_y.abs() > 1.0
        && !app.fs_show_mini_guide
        && !app.fs_show_episode_drawer
        && !app.fs_show_audio_menu
        && !app.fs_show_more_menu
    {
        let delta = if scroll_y > 0.0 { 5.0 } else { -5.0 };
        app.adjust_volume(delta);
        app.touch_hud_timer();
    }

    let Some(pb) = app.playback.clone() else {
        return;
    };
    let ctx = ui.ctx().clone();

    // Compact Borderless Mini-PiP HUD (sleek hover bar so you can work cleanly!)
    if app.mini_always_on_top {
        if app.fs_hud_visible || app.stats.paused {
            Area::new(Id::new("pip_compact_bar"))
                .order(Order::Foreground)
                .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -8.0))
                .show(&ctx, |ui| {
                    egui::Frame::none()
                        .fill(pal.hud_bg)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(egui::Margin::symmetric(10.0, 5.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if ui
                                    .small_button(if app.stats.paused { "▶" } else { "||" })
                                    .clicked()
                                {
                                    app.mpv.toggle_pause();
                                }
                                if ui
                                    .small_button(if app.config.data.settings.muted {
                                        "Mudo"
                                    } else {
                                        "Som"
                                    })
                                    .clicked()
                                {
                                    app.toggle_mute();
                                }
                                let mut vol = app.config.data.settings.volume;
                                if ui
                                    .add_sized(
                                        Vec2::new(70.0, 14.0),
                                        egui::Slider::new(&mut vol, 0.0..=150.0).show_value(false),
                                    )
                                    .changed()
                                {
                                    app.set_volume(vol);
                                }
                                if ui.small_button("Restaurar (T)").clicked() {
                                    app.toggle_mini_always_on_top(&ctx);
                                }
                                if ui.small_button("✕").clicked() {
                                    app.toggle_mini_always_on_top(&ctx);
                                }
                            });
                        });
                });
        }
        return;
    }

    let is_live = pb.item.stream_type == StreamType::Live && !pb.is_catchup;
    let is_netflix_vod = !is_live;
    let any_drawer_open = app.fs_show_mini_guide
        || app.fs_show_episode_drawer
        || app.fs_show_audio_menu
        || app.fs_show_more_menu;

    // 2. Cinema Gradients (top & bottom soft vignette when HUD is visible, or left-to-right when paused)
    let hud_shown = app.fs_hud_visible || app.stats.paused;
    if is_netflix_vod && app.stats.paused && !any_drawer_open {
        // Netflix Pause Cinema Scrim: darker left side for crisp reading, clear right side
        paint_horizontal_gradient(
            ui.painter(),
            screen,
            Color32::from_rgba_unmultiplied(6, 8, 14, 218),
            Color32::from_rgba_unmultiplied(6, 8, 14, 52),
        );
    }
    if hud_shown {
        let top_h = 88.0_f32.min(screen.height() * 0.25);
        let top_rect = Rect::from_min_size(screen.min, Vec2::new(screen.width(), top_h));
        paint_vertical_gradient(
            ui.painter(),
            top_rect,
            Color32::from_rgba_unmultiplied(4, 6, 12, 205),
            Color32::TRANSPARENT,
        );

        let bot_h = if is_live { 155.0 } else { 132.0 };
        let bot_rect = Rect::from_min_max(
            Pos2::new(screen.left(), (screen.bottom() - bot_h).max(screen.top())),
            screen.max,
        );
        paint_vertical_gradient(
            ui.painter(),
            bot_rect,
            Color32::TRANSPARENT,
            Color32::from_rgba_unmultiplied(4, 6, 12, 232),
        );
    }

    // 3. Netflix-Style Pause Information Overlay ("VOCÊ ESTÁ ASSISTINDO") for Movies & Series
    if is_netflix_vod && app.stats.paused && !any_drawer_open {
        render_netflix_pause_overlay(app, &ctx, pal, &pb, screen);
    }

    // 4. Digit zapping OSD (top-right, Live TV)
    if !app.digit_buffer.is_empty() {
        Area::new(Id::new("fs_digit_osd"))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_TOP, Vec2::new(-28.0, 24.0))
            .show(&ctx, |ui| {
                egui::Frame::none()
                    .fill(pal.hud_bg)
                    .stroke(Stroke::new(1.5_f32, pal.accent))
                    .rounding(Rounding::same(10.0))
                    .inner_margin(egui::Margin::symmetric(18.0, 10.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("CH {}", app.digit_buffer))
                                .size(28.0)
                                .strong()
                                .monospace()
                                .color(Color32::WHITE),
                        );
                    });
            });
    }

    // 5. Reconnect / Buffering / Error Status Banner
    if let Some(banner) = &pb.status_banner {
        Area::new(Id::new("fs_status_banner"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 22.0))
            .show(&ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(12, 18, 32, 232))
                    .stroke(Stroke::new(1.2_f32, pal.gold))
                    .rounding(Rounding::same(10.0))
                    .inner_margin(egui::Margin::symmetric(16.0, 9.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new(banner).color(pal.gold).strong());
                            if ui.button("Reconectar agora").clicked() {
                                app.manual_reconnect();
                            }
                            if is_live && ui.button("TS / HLS").clicked() {
                                app.toggle_live_protocol();
                            }
                        });
                    });
            });
    }

    // 6. Technical Stream Info HUD ('I')
    if app.fs_show_tech_info {
        let st = &app.stats;
        Area::new(Id::new("fs_tech_info"))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_TOP, Vec2::new(-22.0, 68.0))
            .show(&ctx, |ui| {
                egui::Frame::none()
                    .fill(pal.hud_bg)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding::same(10.0))
                    .inner_margin(egui::Margin::same(12.0))
                    .show(ui, |ui| {
                        ui.label(RichText::new("Info Técnica (I)").strong().color(pal.accent));
                        let proto = if pb.is_catchup {
                            "Catch-up Replay"
                        } else if pb.item.stream_type != StreamType::Live {
                            "VOD / Série"
                        } else if pb.using_hls {
                            "HLS (.m3u8)"
                        } else {
                            "MPEG-TS (.ts)"
                        };
                        let res = if st.width > 0 && st.height > 0 {
                            format!("{}x{}", st.width, st.height)
                        } else {
                            "Detectando...".to_string()
                        };
                        let fps = if st.fps > 0.1 {
                            format!("{:.1} fps", st.fps)
                        } else {
                            "-".to_string()
                        };
                        let br = if st.bitrate_kbps > 0 {
                            format!("{} kbps", st.bitrate_kbps)
                        } else {
                            "-".to_string()
                        };
                        let vc = short_codec_label(&st.video_codec);
                        ui.label(
                            RichText::new(format!(
                                "Resolução: {res} ({fps})\n\
                                 Vídeo: {} | Decod: {}\n\
                                 Áudio: {} ({})\n\
                                 Bitrate: {br} | Cache: {:.1}s\n\
                                 Protocolo: {proto} | Vel: {:.2}x",
                                if vc.is_empty() { "-" } else { &vc },
                                if st.hwdec_current.is_empty() { "sw" } else { &st.hwdec_current },
                                if st.audio_codec.is_empty() { "-" } else { &st.audio_codec },
                                if st.audio_channels.is_empty() { "-" } else { &st.audio_channels },
                                st.cache_sec,
                                st.speed
                            ))
                            .monospace()
                            .size(11.5)
                            .color(pal.text_primary),
                        );
                    });
            });
    }

    // 7. Next Episode 10s Auto-Countdown Card
    if let Some((next_idx, remaining_sec)) = app.next_episode_countdown {
        if let Some(series) = &pb.series_info {
            if let Some(next_ep) = series.episodes.get(next_idx) {
                Area::new(Id::new("fs_next_ep_card"))
                    .order(Order::Foreground)
                    .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-24.0, -120.0))
                    .show(&ctx, |ui| {
                        egui::Frame::none()
                            .fill(Color32::from_rgba_unmultiplied(12, 16, 26, 238))
                            .stroke(Stroke::new(1.3_f32, pal.accent))
                            .rounding(Rounding::same(12.0))
                            .inner_margin(egui::Margin::same(14.0))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("Próximo episódio em {remaining_sec}s"))
                                        .strong()
                                        .color(pal.accent),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "T{} E{:02} — {}",
                                        next_ep.season, next_ep.episode_num, next_ep.title
                                    ))
                                    .color(Color32::WHITE),
                                );
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("▶ Assistir Agora").color(Color32::WHITE),
                                            )
                                            .fill(Color32::from_rgb(229, 9, 20)),
                                        )
                                        .clicked()
                                    {
                                        app.play_next_episode_now();
                                    }
                                    if ui.button("Cancelar").clicked() {
                                        app.next_episode_countdown = None;
                                    }
                                });
                            });
                    });
            }
        }
    }

    // 8. SKY Mini-Guide with Horizontal EPG Grid (Live TV)
    if app.fs_show_mini_guide && pb.item.stream_type == StreamType::Live {
        render_sky_epg_mini_guide(app, &ctx, pal, &pb.item.stream_id, screen);
    }

    // 9. Side Episode Drawer (Series)
    if app.fs_show_episode_drawer {
        if let Some(series) = pb.series_info.clone() {
            render_episode_drawer(app, &ctx, pal, &series, pb.episode_index.unwrap_or(0));
        }
    }

    // 10. Audio & Subtitles Popup Overlay
    if app.fs_show_audio_menu {
        render_audio_sub_overlay(app, &ctx, pal);
    }

    // 11. "Mais" Options + Speed + Image EQ + DVR Popup Overlay
    if app.fs_show_more_menu {
        render_more_menu_overlay(app, &ctx, pal, &pb);
    }

    // 12. Top & Bottom Controls
    if hud_shown {
        render_top_cinema_bar(app, &ctx, pal, &pb, screen, is_live);

        if is_live {
            render_live_sky_bottom_bar(app, &ctx, pal, &pb, screen);
        } else {
            render_netflix_bottom_bar(app, &ctx, pal, &pb, screen);
        }
    }
}

/// Netflix-style "VOCÊ ESTÁ ASSISTINDO" Pause Overlay for Movies & Series.
fn render_netflix_pause_overlay(
    app: &mut WelingtonIptvApp,
    ctx: &egui::Context,
    pal: ThemePalette,
    pb: &crate::ui::ActivePlayback,
    screen: Rect,
) {
    let netflix_red = Color32::from_rgb(229, 9, 20);
    let panel_w = (screen.width() * 0.56).clamp(360.0, 620.0);

    // Subtle "PAUSADO" indicator at top-right
    Area::new(Id::new("nf_paused_badge"))
        .order(Order::Foreground)
        .anchor(Align2::RIGHT_TOP, Vec2::new(-28.0, 62.0))
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(Color32::from_rgba_unmultiplied(0, 0, 0, 145))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 45)))
                .rounding(Rounding::same(6.0))
                .inner_margin(egui::Margin::symmetric(12.0, 4.0))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("PAUSADO")
                            .size(11.5)
                            .strong()
                            .color(Color32::from_rgb(226, 232, 240)),
                    );
                });
        });

    Area::new(Id::new("nf_pause_info"))
        .order(Order::Foreground)
        .anchor(Align2::LEFT_CENTER, Vec2::new(44.0, -24.0))
        .show(ctx, |ui| {
            ui.set_max_width(panel_w);

            ui.label(
                RichText::new("VOCÊ ESTÁ ASSISTINDO")
                    .size(12.0)
                    .strong()
                    .color(Color32::from_rgb(203, 213, 225)),
            );
            ui.add_space(4.0);

            if let (Some(series), Some(ep_idx)) = (&pb.series_info, pb.episode_index) {
                let ep = series.episodes.get(ep_idx);
                ui.label(
                    RichText::new(&series.name)
                        .size(30.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                if let Some(ep) = ep {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "Temporada {}  •  Episódio {:02}  —  {}",
                            ep.season, ep.episode_num, ep.title
                        ))
                        .size(16.5)
                        .strong()
                        .color(Color32::from_rgb(241, 245, 249)),
                    );
                }

                let mut meta = Vec::new();
                if !series.release_date.is_empty() {
                    meta.push(series.release_date.chars().take(4).collect::<String>());
                }
                if let Some(ep) = ep {
                    if !ep.duration.is_empty() {
                        meta.push(ep.duration.clone());
                    }
                }
                if !series.genre.is_empty() {
                    meta.push(series.genre.clone());
                }
                if !series.rating.is_empty() {
                    meta.push(format!("★ {}", series.rating));
                }
                if !meta.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(meta.join("   •   "))
                            .size(13.0)
                            .color(pal.gold),
                    );
                }

                let plot = ep
                    .and_then(|e| if !e.plot.trim().is_empty() { Some(e.plot.as_str()) } else { None })
                    .unwrap_or(series.plot.as_str());
                if !plot.trim().is_empty() {
                    ui.add_space(10.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(plot)
                                .size(14.5)
                                .color(Color32::from_rgb(220, 228, 240)),
                        )
                        .wrap(),
                    );
                }

                ui.add_space(18.0);
                let has_next = ep_idx + 1 < series.episodes.len();
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("  ▶ Continuar  ")
                                    .size(14.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(netflix_red)
                            .rounding(Rounding::same(6.0))
                            .min_size(Vec2::new(136.0, 38.0)),
                        )
                        .clicked()
                    {
                        app.mpv.toggle_pause();
                        app.touch_hud_timer();
                    }

                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("← Voltar para Episódios")
                                    .size(13.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 34))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 70)))
                            .rounding(Rounding::same(6.0))
                            .min_size(Vec2::new(180.0, 38.0)),
                        )
                        .on_hover_text("Fecha o vídeo e retorna à tela de temporadas e episódios")
                        .clicked()
                    {
                        app.close_player_view(ctx);
                    }

                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Lista de Episódios").size(13.0).color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 20))
                            .rounding(Rounding::same(6.0))
                            .min_size(Vec2::new(130.0, 38.0)),
                        )
                        .clicked()
                    {
                        app.fs_show_episode_drawer = true;
                    }

                    if has_next
                        && ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Próximo Episódio ▶").size(13.0).color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 20))
                                .rounding(Rounding::same(6.0))
                                .min_size(Vec2::new(145.0, 38.0)),
                            )
                            .clicked()
                    {
                        app.play_next_episode_now();
                    }
                });
            } else {
                // Movie or Catch-up Pause Info
                let title = pb
                    .vod_info
                    .as_ref()
                    .map(|v| v.title.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&pb.display_title);
                ui.label(
                    RichText::new(title)
                        .size(30.0)
                        .strong()
                        .color(Color32::WHITE),
                );

                if let Some(vod) = &pb.vod_info {
                    let mut meta = Vec::new();
                    if !vod.release_date.is_empty() {
                        meta.push(vod.release_date.chars().take(4).collect::<String>());
                    }
                    if !vod.duration.is_empty() {
                        meta.push(vod.duration.clone());
                    }
                    if !vod.genre.is_empty() {
                        meta.push(vod.genre.clone());
                    }
                    if !vod.rating.is_empty() {
                        meta.push(format!("★ {}", vod.rating));
                    }
                    if !meta.is_empty() {
                        ui.add_space(4.0);
                        ui.label(RichText::new(meta.join("   •   ")).size(13.5).color(pal.gold));
                    }
                    if !vod.plot.trim().is_empty() {
                        ui.add_space(10.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&vod.plot)
                                    .size(14.5)
                                    .color(Color32::from_rgb(220, 228, 240)),
                            )
                            .wrap(),
                        );
                    }
                    if !vod.director.is_empty() {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!("Direção: {}", vod.director))
                                .size(12.5)
                                .color(pal.text_muted),
                        );
                    }
                    if !vod.cast.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("Elenco: {}", vod.cast))
                                    .size(12.0)
                                    .color(pal.text_muted),
                            )
                            .wrap(),
                        );
                    }
                } else if !pb.subtitle_info.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(&pb.subtitle_info)
                            .size(14.5)
                            .color(pal.text_secondary),
                    );
                }

                ui.add_space(18.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("  ▶ Continuar  ")
                                    .size(14.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(netflix_red)
                            .rounding(Rounding::same(6.0))
                            .min_size(Vec2::new(136.0, 38.0)),
                        )
                        .clicked()
                    {
                        app.mpv.toggle_pause();
                        app.touch_hud_timer();
                    }
                    let back_lbl = if pb.is_catchup {
                        "← Voltar à TV"
                    } else {
                        "← Voltar aos Detalhes"
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(back_lbl)
                                    .size(13.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 34))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 70)))
                            .rounding(Rounding::same(6.0))
                            .min_size(Vec2::new(170.0, 38.0)),
                        )
                        .clicked()
                    {
                        app.close_player_view(ctx);
                    }
                });
            }
        });
}

/// Clean translucent top bar over the top cinema gradient.
fn render_top_cinema_bar(
    app: &mut WelingtonIptvApp,
    ctx: &egui::Context,
    pal: ThemePalette,
    pb: &crate::ui::ActivePlayback,
    screen: Rect,
    is_live: bool,
) {
    let top_w = (screen.width() - 36.0).max(320.0);
    Area::new(Id::new("fs_top_bar"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 14.0))
        .show(ctx, |ui| {
            ui.set_width(top_w);
            ui.horizontal(|ui| {
                let back_text = if pb.series_info.is_some() {
                    "← Episódios"
                } else {
                    "← Voltar"
                };
                if ui
                    .add(
                        egui::Button::new(RichText::new(back_text).strong().color(Color32::WHITE))
                            .fill(Color32::from_rgba_unmultiplied(0, 0, 0, 115))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 40)))
                            .rounding(Rounding::same(8.0)),
                    )
                    .on_hover_text("Fechar player e voltar (Esc)")
                    .clicked()
                {
                    app.close_player_view(ctx);
                }

                if is_live {
                    let mg_fill = if app.fs_show_mini_guide {
                        pal.accent
                    } else {
                        Color32::from_rgba_unmultiplied(0, 0, 0, 115)
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Mini-Guia EPG (◀)").strong().color(Color32::WHITE),
                            )
                            .fill(mg_fill)
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 40)))
                            .rounding(Rounding::same(8.0)),
                        )
                        .clicked()
                    {
                        app.fs_show_mini_guide = !app.fs_show_mini_guide;
                    }
                } else {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(&pb.display_title)
                            .size(14.5)
                            .strong()
                            .color(Color32::from_rgba_unmultiplied(255, 255, 255, 225)),
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Mini-PiP (T)").size(12.5).color(Color32::WHITE))
                                .fill(Color32::from_rgba_unmultiplied(0, 0, 0, 115))
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 35)))
                                .rounding(Rounding::same(8.0)),
                        )
                        .clicked()
                    {
                        app.toggle_mini_always_on_top(ctx);
                    }

                    if app.is_recording
                        && ui
                            .add(
                                egui::Button::new(RichText::new("REC ■").strong().color(Color32::WHITE))
                                    .fill(pal.live_red)
                                    .rounding(Rounding::same(8.0)),
                            )
                            .clicked()
                    {
                        app.toggle_recording();
                    }

                    if let Some(end_ms) = app.sleep_timer_end_ms {
                        let rem_min = ((end_ms - Utc::now().timestamp_millis()) / 60_000).max(0);
                        ui.label(RichText::new(format!("Sleep: {rem_min}m")).color(pal.gold).strong());
                    }

                    if app.stats.width > 0 && app.stats.height > 0 {
                        let codec = short_codec_label(&app.stats.video_codec);
                        let fps_s = if app.stats.fps > 1.0 {
                            format!(" • {:.0}fps", app.stats.fps)
                        } else {
                            String::new()
                        };
                        let c_s = if !codec.is_empty() {
                            format!(" • {codec}")
                        } else {
                            String::new()
                        };
                        egui::Frame::none()
                            .fill(Color32::from_rgba_unmultiplied(0, 0, 0, 115))
                            .rounding(Rounding::same(6.0))
                            .inner_margin(egui::Margin::symmetric(8.0, 3.0))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("{}p{fps_s}{c_s}", app.stats.height))
                                        .size(11.0)
                                        .strong()
                                        .color(pal.green),
                                );
                            });
                    }
                });
            });
        });
}

/// Netflix-style minimalist bottom bar for Movies, Series & Catch-up:
/// - Full-width interactive red scrubber bar (no awkward -10s/+10s buttons!)
/// - Clean single row: Play/Pause + Volume | Episode/Movie title | Next Ep, Episodes, Audio/Subs, Mais, Fullscreen
fn render_netflix_bottom_bar(
    app: &mut WelingtonIptvApp,
    ctx: &egui::Context,
    pal: ThemePalette,
    pb: &crate::ui::ActivePlayback,
    screen: Rect,
) {
    let bar_w = (screen.width() - 48.0).max(360.0);
    let netflix_red = Color32::from_rgb(229, 9, 20);

    Area::new(Id::new("fs_netflix_bottom_bar"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -16.0))
        .show(ctx, |ui| {
            ui.set_width(bar_w);

            // Row 1: Netflix-style full-width interactive scrubber + elapsed / remaining time
            let dur = app.stats.duration_ms.max(1);
            let pos = app.stats.position_ms.clamp(0, dur);
            let ratio = (pos as f32 / dur as f32).clamp(0.0, 1.0);
            let rem = (dur - pos).max(0);
            let ends_at = Local::now() + chrono::Duration::milliseconds(rem);

            let (scrub_outer, scrub_resp) =
                ui.allocate_exact_size(Vec2::new(bar_w, 22.0), Sense::click_and_drag());
            let hovered = scrub_resp.hovered() || scrub_resp.dragged();
            if hovered {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }

            let track_h = if hovered { 6.5 } else { 4.2 };
            let track_rect = Rect::from_center_size(
                scrub_outer.center(),
                Vec2::new(scrub_outer.width(), track_h),
            );
            let track_round = Rounding::same(track_h * 0.5);
            ui.painter().rect_filled(
                track_rect,
                track_round,
                Color32::from_rgba_unmultiplied(255, 255, 255, 58),
            );

            // Live hover preview ratio & tooltip
            let mut active_ratio = ratio;
            if let Some(pointer) = scrub_resp.interact_pointer_pos() {
                let hover_r =
                    ((pointer.x - track_rect.left()) / track_rect.width().max(1.0)).clamp(0.0, 1.0);
                // Hover preview ghost bar
                let ghost = Rect::from_min_size(
                    track_rect.min,
                    Vec2::new(track_rect.width() * hover_r, track_h),
                );
                ui.painter().rect_filled(
                    ghost,
                    track_round,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 75),
                );

                // Floating timestamp above cursor
                let hover_ms = (hover_r * dur as f32) as i64;
                let tip_pos = Pos2::new(
                    pointer.x.clamp(track_rect.left() + 34.0, track_rect.right() - 34.0),
                    track_rect.top() - 18.0,
                );
                let tip_rect = Rect::from_center_size(tip_pos, Vec2::new(64.0, 20.0));
                ui.painter().rect_filled(
                    tip_rect,
                    Rounding::same(5.0),
                    Color32::from_rgba_unmultiplied(8, 10, 16, 225),
                );
                ui.painter().text(
                    tip_rect.center(),
                    Align2::CENTER_CENTER,
                    format_duration_ms(hover_ms),
                    FontId::monospace(11.0),
                    Color32::WHITE,
                );

                if scrub_resp.clicked() || scrub_resp.dragged() {
                    active_ratio = hover_r;
                    app.mpv.seek_absolute_ms(hover_ms);
                    app.touch_hud_timer();
                }
            }

            let filled_w = (track_rect.width() * active_ratio).max(0.0);
            if filled_w > 0.5 {
                let fill_rect = Rect::from_min_size(track_rect.min, Vec2::new(filled_w, track_h));
                ui.painter().rect_filled(fill_rect, track_round, netflix_red);
            }
            let knob_x = track_rect.left() + filled_w;
            let knob_r = if hovered { 7.5 } else { 5.0 };
            ui.painter()
                .circle_filled(Pos2::new(knob_x, track_rect.center().y), knob_r, netflix_red);
            if hovered {
                ui.painter().circle_stroke(
                    Pos2::new(knob_x, track_rect.center().y),
                    knob_r,
                    Stroke::new(1.5_f32, Color32::WHITE),
                );
            }

            // Time labels directly under the scrubber
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format_duration_ms(pos))
                        .monospace()
                        .size(11.5)
                        .color(Color32::from_rgb(226, 232, 240)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "-{}  •  Termina {}",
                            format_duration_ms(rem),
                            ends_at.format("%H:%M")
                        ))
                        .monospace()
                        .size(11.5)
                        .color(Color32::from_rgb(186, 198, 218)),
                    );
                });
            });

            ui.add_space(4.0);

            // Row 2: Clean Netflix controls — ZERO -10s / +10s buttons!
            ui.horizontal(|ui| {
                // Play / Pause
                let play_txt = if app.stats.paused { "▶" } else { "||" };
                if ui
                    .add(
                        egui::Button::new(RichText::new(play_txt).size(16.0).strong().color(Color32::WHITE))
                            .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 24))
                            .rounding(Rounding::same(8.0))
                            .min_size(Vec2::new(40.0, 32.0)),
                    )
                    .on_hover_text("Play / Pausar (Espaço • setas ◀ ▶ avançam/voltam 10s)")
                    .clicked()
                {
                    app.mpv.toggle_pause();
                    app.touch_hud_timer();
                }

                // Volume
                let muted = app.config.data.settings.muted || app.config.data.settings.volume <= 0.1;
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(if muted { "Mudo" } else { "Som" })
                                .size(12.5)
                                .color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 16))
                        .rounding(Rounding::same(8.0))
                        .min_size(Vec2::new(48.0, 32.0)),
                    )
                    .on_hover_text("Alternar Mudo (M)")
                    .clicked()
                {
                    app.toggle_mute();
                }
                let mut vol = app.config.data.settings.volume;
                if ui
                    .add_sized(
                        Vec2::new(92.0, 18.0),
                        egui::Slider::new(&mut vol, 0.0..=150.0).show_value(false),
                    )
                    .changed()
                {
                    app.set_volume(vol);
                }

                ui.add_space(10.0);
                // Subtle subtitle/episode label in center-left
                let center_lbl = if !pb.subtitle_info.is_empty() && pb.subtitle_info != "Filme" {
                    &pb.subtitle_info
                } else {
                    &pb.display_title
                };
                ui.add(
                    egui::Label::new(
                        RichText::new(center_lbl)
                            .size(13.0)
                            .color(Color32::from_rgb(208, 218, 232)),
                    )
                    .truncate(),
                );

                // Right cluster: Fullscreen, Mais, Audio/Subs, Episodes, Next Ep
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let fs_lbl = if app.is_os_fullscreen {
                        "Janela (F)"
                    } else {
                        "Tela Cheia (F)"
                    };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(fs_lbl).strong().size(12.5).color(Color32::WHITE))
                                .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 24))
                                .rounding(Rounding::same(8.0))
                                .min_size(Vec2::new(0.0, 32.0)),
                        )
                        .on_hover_text("Alternar Tela Cheia do monitor (F ou clique duplo no vídeo)")
                        .clicked()
                    {
                        app.toggle_os_fullscreen(ctx);
                    }

                    if ui
                        .add(
                            egui::Button::new(RichText::new("Mais").size(12.5).color(Color32::WHITE))
                                .fill(if app.fs_show_more_menu {
                                    pal.accent
                                } else {
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 16)
                                })
                                .rounding(Rounding::same(8.0))
                                .min_size(Vec2::new(0.0, 32.0)),
                        )
                        .on_hover_text("Velocidade, Pular Abertura, Imagem, Print F12, Sleep")
                        .clicked()
                    {
                        app.fs_show_more_menu = !app.fs_show_more_menu;
                        app.fs_show_audio_menu = false;
                    }

                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Áudio e Legendas").size(12.5).color(Color32::WHITE),
                            )
                            .fill(if app.fs_show_audio_menu {
                                pal.accent
                            } else {
                                Color32::from_rgba_unmultiplied(255, 255, 255, 16)
                            })
                            .rounding(Rounding::same(8.0))
                            .min_size(Vec2::new(0.0, 32.0)),
                        )
                        .clicked()
                    {
                        app.fs_show_audio_menu = !app.fs_show_audio_menu;
                        app.fs_show_more_menu = false;
                        app.cached_tracks = app.mpv.list_tracks();
                    }

                    if let Some(series) = &pb.series_info {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Episódios").size(12.5).color(Color32::WHITE))
                                    .fill(if app.fs_show_episode_drawer {
                                        pal.accent
                                    } else {
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 16)
                                    })
                                    .rounding(Rounding::same(8.0))
                                    .min_size(Vec2::new(0.0, 32.0)),
                            )
                            .clicked()
                        {
                            app.fs_show_episode_drawer = !app.fs_show_episode_drawer;
                        }

                        let has_next = pb
                            .episode_index
                            .map(|idx| idx + 1 < series.episodes.len())
                            .unwrap_or(false);
                        if has_next
                            && ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Próximo ▶").size(12.5).color(Color32::WHITE),
                                    )
                                    .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 16))
                                    .rounding(Rounding::same(8.0))
                                    .min_size(Vec2::new(0.0, 32.0)),
                                )
                                .on_hover_text("Ir para o próximo episódio")
                                .clicked()
                        {
                            app.play_next_episode_now();
                        }
                    }
                });
            });
        });
}

/// Clean SKY-style bottom cinema HUD for Live TV.
fn render_live_sky_bottom_bar(
    app: &mut WelingtonIptvApp,
    ctx: &egui::Context,
    pal: ThemePalette,
    pb: &crate::ui::ActivePlayback,
    screen: Rect,
) {
    let bar_w = (screen.width() - 48.0).max(360.0);

    Area::new(Id::new("fs_sky_bottom_bar"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -16.0))
        .show(ctx, |ui| {
            ui.set_width(bar_w);

            // Row 1: Channel identity + Live EPG Now/Next + Clock
            ui.horizontal(|ui| {
                let (logo_r, _) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
                if let Some(tex) = app.artwork.get_or_request(
                    &pb.item.key(),
                    &pb.item.icon_url,
                    &pb.item.name,
                    pb.item.stream_type,
                    128,
                ) {
                    ui.painter().rect_filled(logo_r, Rounding::same(8.0), Color32::from_rgba_unmultiplied(255, 255, 255, 22));
                    ui.painter().image(
                        tex.id(),
                        logo_r.shrink(3.0),
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    paint_monogram(ui, logo_r, &pb.item.name, false, 8.0);
                }

                ui.add_space(6.0);

                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        let (dot_r, _) = ui.allocate_exact_size(Vec2::new(10.0, 14.0), Sense::hover());
                        ui.painter().circle_filled(dot_r.center(), 4.5, pal.live_red);
                        ui.label(RichText::new("AO VIVO").strong().size(12.0).color(pal.live_red));
                        let (clean_name, qtag) = split_channel_quality(&pb.item.name);
                        ui.label(RichText::new(clean_name).strong().size(17.5).color(Color32::WHITE));
                        if let Some(tag) = qtag {
                            let (bg, fg) = quality_badge_colors(tag);
                            egui::Frame::none()
                                .fill(bg)
                                .rounding(Rounding::same(4.0))
                                .inner_margin(egui::Margin::symmetric(5.0, 1.0))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(tag).size(10.5).strong().color(fg));
                                });
                        }
                    });

                    let epg = app.current_epg_for_channel(&pb.item);
                    let now_ms = Utc::now().timestamp_millis();
                    ui.horizontal_wrapped(|ui| {
                        if let Some(np) = &epg.now {
                            ui.label(
                                RichText::new(format!("{}  ({})", np.title, np.time_range_str()))
                                    .color(pal.accent)
                                    .strong()
                                    .size(13.0),
                            );
                            let (br, _) = ui.allocate_exact_size(Vec2::new(115.0, 5.0), Sense::hover());
                            progress_bar_slim(ui, br, np.progress_at(now_ms), pal.accent);
                        } else {
                            ui.label(
                                RichText::new("Pressione ◀ para abrir o Mini-Guia SKY com grade EPG")
                                    .color(pal.text_muted)
                                    .size(12.0),
                            );
                        }
                        if let Some(nx) = &epg.next {
                            ui.label(
                                RichText::new(format!(
                                    "|  A seguir ({}): {}",
                                    fmt_hhmm(nx.start_ms),
                                    nx.title
                                ))
                                .color(Color32::from_rgb(196, 208, 226))
                                .size(12.0),
                            );
                        }
                    });
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(Local::now().format("%H:%M").to_string())
                            .strong()
                            .size(17.0)
                            .color(Color32::from_rgb(226, 232, 240)),
                    );
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(if pb.item.is_favorite { "★" } else { "☆" })
                                    .size(15.0)
                                    .color(if pb.item.is_favorite { pal.gold } else { Color32::WHITE }),
                            )
                            .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 16))
                            .rounding(Rounding::same(8.0)),
                        )
                        .clicked()
                    {
                        let nf = app.db.toggle_favorite(&pb.item.stream_id, pb.item.stream_type);
                        if let Some(cur) = &mut app.playback {
                            cur.item.is_favorite = nf;
                        }
                        app.reload_catalog_lists();
                    }
                });
            });

            ui.add_space(8.0);

            // Row 2: Clean Live TV controls
            ui.horizontal(|ui| {
                let play_txt = if app.stats.paused { "▶" } else { "||" };
                if ui
                    .add(
                        egui::Button::new(RichText::new(play_txt).size(15.0).strong().color(Color32::WHITE))
                            .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 22))
                            .rounding(Rounding::same(8.0))
                            .min_size(Vec2::new(38.0, 30.0)),
                    )
                    .on_hover_text("Play / Pausar (Espaço)")
                    .clicked()
                {
                    app.mpv.toggle_pause();
                }
                if ui.button("CH-").clicked() {
                    app.zap_channel(-1);
                }
                if ui.button("CH+").clicked() {
                    app.zap_channel(1);
                }
                if ui.button("Anterior (0)").clicked() {
                    app.recall_previous_channel();
                }

                ui.separator();

                let muted = app.config.data.settings.muted || app.config.data.settings.volume <= 0.1;
                if ui.button(if muted { "Mudo" } else { "Som" }).clicked() {
                    app.toggle_mute();
                }
                let mut vol = app.config.data.settings.volume;
                if ui
                    .add_sized(
                        Vec2::new(88.0, 16.0),
                        egui::Slider::new(&mut vol, 0.0..=150.0).show_value(false),
                    )
                    .changed()
                {
                    app.set_volume(vol);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let fs_lbl = if app.is_os_fullscreen {
                        "Janela (F)"
                    } else {
                        "Tela Cheia (F)"
                    };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(fs_lbl).strong().size(12.5).color(Color32::WHITE))
                                .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 24))
                                .rounding(Rounding::same(8.0)),
                        )
                        .clicked()
                    {
                        app.toggle_os_fullscreen(ctx);
                    }
                    if ui.button("Mais").clicked() {
                        app.fs_show_more_menu = !app.fs_show_more_menu;
                        app.fs_show_audio_menu = false;
                    }
                    if ui.button("Áudio / Legendas").clicked() {
                        app.fs_show_audio_menu = !app.fs_show_audio_menu;
                        app.fs_show_more_menu = false;
                        app.cached_tracks = app.mpv.list_tracks();
                    }
                    if ui.button(app.config.data.settings.aspect_mode.label()).clicked() {
                        app.cycle_aspect_mode();
                    }
                });
            });
        });
}

/// SKY-Style Live Mini-Guide WITH Horizontal EPG Grid (`◀` over Live TV):
/// - Left column: virtualized channels (number, logo, clean name, quality badge, favorite star)
/// - Right columns: live 2.5-hour timeline EPG grid showing what's ON NOW (with progress bar)
///   and upcoming programs, hover tooltips with synopsis, click live to tune, click future to remind.
fn render_sky_epg_mini_guide(
    app: &mut WelingtonIptvApp,
    ctx: &egui::Context,
    pal: ThemePalette,
    active_id: &str,
    screen: Rect,
) {
    let mut pick_cat: Option<String> = None;
    let mut pick_ch: Option<StreamItem> = None;
    let mut schedule_rem: Option<(StreamItem, EpgProgram)> = None;
    let mut epg_fallback_requests: Vec<StreamItem> = Vec::new();

    let panel_w = (screen.width() * 0.64).clamp(540.0, 920.0);
    let panel_h = (screen.height() - 180.0).clamp(340.0, 560.0);
    let ch_col_w = 225.0_f32;
    let grid_w = (panel_w - ch_col_w - 38.0).max(260.0);

    let now_ms = Utc::now().timestamp_millis();
    let window_start_ms = now_ms - 15 * 60_000; // -15m so current show has context
    let window_span_ms = 150 * 60_000_i64; // 2h30 window
    let window_end_ms = window_start_ms + window_span_ms;
    let px_per_ms = grid_w / (window_span_ms as f32);
    let now_x_offset = ((now_ms - window_start_ms) as f32 * px_per_ms).clamp(0.0, grid_w);

    // Filter live channels by quick search & optional Favorites-only toggle
    let filter_norm = normalize_search_text(&app.mini_guide_filter);
    let filtered_indices: Vec<usize> = app
        .live_streams
        .iter()
        .enumerate()
        .filter(|(_, ch)| {
            if app.mini_guide_only_favs && !ch.is_favorite {
                return false;
            }
            if !filter_norm.is_empty() && !normalize_search_text(&ch.name).contains(&filter_norm) {
                return false;
            }
            true
        })
        .map(|(i, _)| i)
        .collect();

    Area::new(Id::new("fs_mini_guide"))
        .order(Order::Foreground)
        .anchor(Align2::LEFT_CENTER, Vec2::new(16.0, -24.0))
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(Color32::from_rgba_unmultiplied(9, 14, 26, 238))
                .stroke(Stroke::new(1.1_f32, pal.border))
                .rounding(Rounding::same(14.0))
                .inner_margin(egui::Margin::same(14.0))
                .show(ui, |ui| {
                    ui.set_width(panel_w);
                    ui.set_max_height(panel_h);

                    // Header: Title + Category selector + Quick search + Favorites + Close
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("MINI-GUIA SKY  •  GRADE EPG")
                                .strong()
                                .size(14.0)
                                .color(pal.accent),
                        );
                        ui.add_space(6.0);

                        egui::ComboBox::from_id_salt("mini_guide_cat")
                            .width(175.0)
                            .selected_text(
                                app.live_categories
                                    .iter()
                                    .find(|c| c.id == app.selected_live_cat)
                                    .map(|c| c.name.as_str())
                                    .unwrap_or("Todos os Canais"),
                            )
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(app.selected_live_cat == "ALL", "Todos os Canais")
                                    .clicked()
                                {
                                    pick_cat = Some("ALL".to_string());
                                }
                                for c in &app.live_categories {
                                    if ui
                                        .selectable_label(app.selected_live_cat == c.id, &c.name)
                                        .clicked()
                                    {
                                        pick_cat = Some(c.id.clone());
                                    }
                                }
                            });

                        ui.add(
                            egui::TextEdit::singleline(&mut app.mini_guide_filter)
                                .desired_width(150.0)
                                .hint_text("Buscar canal..."),
                        );

                        if ui
                            .selectable_label(app.mini_guide_only_favs, "★ Favoritos")
                            .clicked()
                        {
                            app.mini_guide_only_favs = !app.mini_guide_only_favs;
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("✕").clicked() {
                                app.fs_show_mini_guide = false;
                            }
                        });
                    });

                    ui.add_space(6.0);

                    // SKY Time Ruler Header
                    let (ruler_rect, _) =
                        ui.allocate_exact_size(Vec2::new(ch_col_w + grid_w, 24.0), Sense::hover());
                    ui.painter().rect_filled(
                        ruler_rect,
                        Rounding::same(5.0),
                        Color32::from_rgba_unmultiplied(255, 255, 255, 10),
                    );
                    ui.painter().text(
                        Pos2::new(ruler_rect.left() + 10.0, ruler_rect.center().y),
                        Align2::LEFT_CENTER,
                        format!("CANAIS ({})", filtered_indices.len()),
                        FontId::proportional(11.0),
                        pal.text_muted,
                    );

                    // Draw 30-min grid marks starting from next half-hour boundary
                    let first_slot = ((window_start_ms / 1_800_000) + 1) * 1_800_000;
                    let mut slot_ms = first_slot;
                    while slot_ms < window_end_ms {
                        let x = ruler_rect.left() + ch_col_w + (slot_ms - window_start_ms) as f32 * px_per_ms;
                        if x > ruler_rect.left() + ch_col_w + 26.0 && x < ruler_rect.right() - 28.0 {
                            let lbl = Local
                                .timestamp_millis_opt(slot_ms)
                                .single()
                                .map(|d| d.format("%H:%M").to_string())
                                .unwrap_or_default();
                            ui.painter().line_segment(
                                [Pos2::new(x, ruler_rect.top() + 3.0), Pos2::new(x, ruler_rect.bottom() - 3.0)],
                                Stroke::new(1.0_f32, pal.border),
                            );
                            ui.painter().text(
                                Pos2::new(x + 5.0, ruler_rect.center().y),
                                Align2::LEFT_CENTER,
                                lbl,
                                FontId::monospace(11.0),
                                pal.text_secondary,
                            );
                        }
                        slot_ms += 1_800_000;
                    }

                    // Highlighted "AGORA" marker on ruler
                    let now_x = ruler_rect.left() + ch_col_w + now_x_offset;
                    let now_pill = Rect::from_center_size(
                        Pos2::new((now_x + 22.0).min(ruler_rect.right() - 28.0), ruler_rect.center().y),
                        Vec2::new(48.0, 17.0),
                    );
                    ui.painter().rect_filled(now_pill, Rounding::same(4.0), pal.live_red);
                    ui.painter().text(
                        now_pill.center(),
                        Align2::CENTER_CENTER,
                        "AGORA",
                        FontId::proportional(9.5),
                        Color32::WHITE,
                    );

                    ui.add_space(4.0);

                    // Virtualized Channel + Horizontal EPG Grid rows
                    let row_h = 52.0_f32;
                    let scroll_h = (panel_h - 92.0).max(180.0);

                    if filtered_indices.is_empty() {
                        ui.add_space(16.0);
                        ui.label(
                            RichText::new("Nenhum canal encontrado para este filtro.")
                                .color(pal.text_muted),
                        );
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt("sky_mini_guide_epg_scroll")
                            .max_height(scroll_h)
                            .auto_shrink([false, false])
                            .show_rows(ui, row_h, filtered_indices.len(), |ui, range| {
                                for vis_i in range {
                                    let real_idx = filtered_indices[vis_i];
                                    let ch = app.live_streams[real_idx].clone();
                                    let is_active = ch.stream_id == active_id;

                                    let (row_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(ch_col_w + grid_w, row_h - 4.0),
                                        Sense::hover(),
                                    );
                                    let ch_rect = Rect::from_min_size(
                                        row_rect.min,
                                        Vec2::new(ch_col_w - 6.0, row_rect.height()),
                                    );
                                    let ch_resp = ui.interact(
                                        ch_rect,
                                        ui.make_persistent_id(("sky_mg_ch", &ch.stream_id)),
                                        Sense::click(),
                                    );
                                    if ch_resp.hovered() {
                                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                    }
                                    if ch_resp.clicked() {
                                        pick_ch = Some(ch.clone());
                                    }

                                    let ch_bg = if is_active {
                                        pal.bg_selected
                                    } else if ch_resp.hovered() {
                                        pal.bg_card_hover
                                    } else {
                                        pal.bg_card
                                    };
                                    ui.painter().rect_filled(ch_rect, Rounding::same(6.0), ch_bg);
                                    if is_active {
                                        let bar = Rect::from_min_size(
                                            ch_rect.min,
                                            Vec2::new(3.5, ch_rect.height()),
                                        );
                                        ui.painter().rect_filled(bar, Rounding::same(2.0), pal.accent);
                                    }

                                    // Channel number + logo + name + quality tag
                                    ui.painter().text(
                                        Pos2::new(ch_rect.left() + 8.0, ch_rect.center().y),
                                        Align2::LEFT_CENTER,
                                        format!("{:03}", real_idx + 1),
                                        FontId::monospace(11.0),
                                        if is_active { pal.accent } else { pal.text_muted },
                                    );

                                    let logo_rect = Rect::from_min_size(
                                        Pos2::new(ch_rect.left() + 36.0, ch_rect.center().y - 14.0),
                                        Vec2::splat(28.0),
                                    );
                                    if let Some(tex) = app.artwork.get_or_request(
                                        &ch.key(),
                                        &ch.icon_url,
                                        &ch.name,
                                        StreamType::Live,
                                        64,
                                    ) {
                                        ui.painter().rect_filled(
                                            logo_rect,
                                            Rounding::same(5.0),
                                            Color32::from_rgba_unmultiplied(255, 255, 255, 20),
                                        );
                                        ui.painter().image(
                                            tex.id(),
                                            logo_rect.shrink(2.0),
                                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                            Color32::WHITE,
                                        );
                                    } else {
                                        paint_monogram(ui, logo_rect, &ch.name, false, 5.0);
                                    }

                                    let (clean_name, qtag) = split_channel_quality(&ch.name);
                                    let prefix = if ch.is_favorite { "★ " } else { "" };
                                    let short_name: String =
                                        format!("{prefix}{clean_name}").chars().take(18).collect();
                                    ui.painter().text(
                                        Pos2::new(logo_rect.right() + 7.0, ch_rect.center().y - 6.0),
                                        Align2::LEFT_CENTER,
                                        short_name,
                                        FontId::proportional(12.2),
                                        Color32::WHITE,
                                    );
                                    if let Some(tag) = qtag {
                                        let (_, fg) = quality_badge_colors(tag);
                                        ui.painter().text(
                                            Pos2::new(logo_rect.right() + 7.0, ch_rect.center().y + 10.0),
                                            Align2::LEFT_CENTER,
                                            if ch.tv_archive {
                                                format!("{tag} • ↺ Replay")
                                            } else {
                                                tag.to_string()
                                            },
                                            FontId::proportional(10.0),
                                            fg,
                                        );
                                    } else if ch.tv_archive {
                                        ui.painter().text(
                                            Pos2::new(logo_rect.right() + 7.0, ch_rect.center().y + 10.0),
                                            Align2::LEFT_CENTER,
                                            "↺ Replay",
                                            FontId::proportional(10.0),
                                            pal.accent,
                                        );
                                    }

                                    // Right side: SKY Horizontal EPG Grid for this channel
                                    let grid_rect = Rect::from_min_size(
                                        Pos2::new(row_rect.left() + ch_col_w, row_rect.top()),
                                        Vec2::new(grid_w, row_rect.height()),
                                    );
                                    ui.painter().rect_filled(
                                        grid_rect,
                                        Rounding::same(5.0),
                                        Color32::from_rgba_unmultiplied(14, 21, 36, 175),
                                    );

                                    // Pull full XMLTV window or fall back to Xtream short_epg cache
                                    let mut progs: Vec<EpgProgram> = app
                                        .xmltv
                                        .get_full_day(&ch.name, &ch.epg_channel_id, true)
                                        .into_iter()
                                        .filter(|p| p.end_ms > window_start_ms && p.start_ms < window_end_ms)
                                        .collect();

                                    if progs.is_empty() {
                                        let epg_nn = app.current_epg_for_channel(&ch);
                                        if let Some(np) = epg_nn.now {
                                            progs.push(np);
                                        }
                                        if let Some(nx) = epg_nn.next {
                                            progs.push(nx);
                                        }
                                        if progs.is_empty() && epg_fallback_requests.len() < 4 {
                                            epg_fallback_requests.push(ch.clone());
                                        }
                                    }

                                    if progs.is_empty() {
                                        let empty_resp = ui.interact(
                                            grid_rect,
                                            ui.make_persistent_id(("sky_mg_empty", &ch.stream_id)),
                                            Sense::click(),
                                        );
                                        if empty_resp.clicked() {
                                            pick_ch = Some(ch.clone());
                                        }
                                        ui.painter().text(
                                            Pos2::new(grid_rect.left() + 12.0, grid_rect.center().y),
                                            Align2::LEFT_CENTER,
                                            "Sem programação no guia — clique para sintonizar",
                                            FontId::proportional(11.5),
                                            pal.text_muted,
                                        );
                                    } else {
                                        for (pi, prog) in progs.iter().enumerate() {
                                            let s = prog.start_ms.max(window_start_ms);
                                            let e = prog.end_ms.min(window_end_ms);
                                            if e <= s {
                                                continue;
                                            }
                                            let x1 = grid_rect.left() + (s - window_start_ms) as f32 * px_per_ms;
                                            let x2 = grid_rect.left() + (e - window_start_ms) as f32 * px_per_ms;
                                            if x2 - x1 < 22.0 {
                                                continue;
                                            }
                                            let cell = Rect::from_min_max(
                                                Pos2::new(x1 + 1.5, grid_rect.top() + 2.0),
                                                Pos2::new(x2 - 1.5, grid_rect.bottom() - 2.0),
                                            );
                                            let is_live_prog = prog.is_live_at(now_ms);
                                            let is_future = prog.is_future_at(now_ms);

                                            let cell_resp = ui.interact(
                                                cell,
                                                ui.make_persistent_id(("sky_mg_p", &ch.stream_id, pi)),
                                                Sense::click(),
                                            );
                                            if cell_resp.hovered() {
                                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                            }

                                            let fill = if is_live_prog {
                                                if cell_resp.hovered() {
                                                    Color32::from_rgba_unmultiplied(14, 165, 233, 95)
                                                } else {
                                                    Color32::from_rgba_unmultiplied(14, 165, 233, 62)
                                                }
                                            } else if cell_resp.hovered() {
                                                pal.bg_card_hover
                                            } else {
                                                Color32::from_rgba_unmultiplied(24, 34, 56, 210)
                                            };
                                            let stroke_col = if is_live_prog {
                                                pal.accent
                                            } else {
                                                pal.border
                                            };
                                            ui.painter().rect_filled(cell, Rounding::same(5.0), fill);
                                            ui.painter().rect_stroke(
                                                cell,
                                                Rounding::same(5.0),
                                                Stroke::new(1.0_f32, stroke_col),
                                            );

                                            let max_chars = ((cell.width() - 12.0) / 6.8).max(4.0) as usize;
                                            let title_trim: String =
                                                prog.title.chars().take(max_chars).collect();
                                            ui.painter().text(
                                                Pos2::new(cell.left() + 7.0, cell.top() + 13.0),
                                                Align2::LEFT_CENTER,
                                                title_trim,
                                                FontId::proportional(11.8),
                                                if is_live_prog { Color32::WHITE } else { pal.text_primary },
                                            );
                                            if cell.width() >= 76.0 {
                                                ui.painter().text(
                                                    Pos2::new(cell.left() + 7.0, cell.top() + 28.0),
                                                    Align2::LEFT_CENTER,
                                                    prog.time_range_str(),
                                                    FontId::monospace(10.0),
                                                    if is_live_prog { pal.accent } else { pal.text_muted },
                                                );
                                            }
                                            if is_live_prog {
                                                let pb_rect = Rect::from_min_max(
                                                    Pos2::new(cell.left() + 4.0, cell.bottom() - 4.5),
                                                    Pos2::new(cell.right() - 4.0, cell.bottom() - 1.8),
                                                );
                                                progress_bar_slim(ui, pb_rect, prog.progress_at(now_ms), pal.accent);
                                            }

                                            // Tooltip with full synopsis on hover
                                            cell_resp.clone().on_hover_ui(|ui| {
                                                ui.set_max_width(300.0);
                                                ui.label(
                                                    RichText::new(&prog.title)
                                                        .strong()
                                                        .color(if is_live_prog { pal.accent } else { Color32::WHITE }),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} • {}",
                                                        prog.time_range_str(),
                                                        if is_live_prog {
                                                            "NO AR AGORA (clique para assistir)"
                                                        } else if is_future {
                                                            "Em breve (clique para agendar lembrete)"
                                                        } else {
                                                            "Encerrado"
                                                        }
                                                    ))
                                                    .size(11.5)
                                                    .color(pal.text_secondary),
                                                );
                                                if !prog.description.is_empty() {
                                                    ui.add_space(4.0);
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&prog.description)
                                                                .size(11.5)
                                                                .color(pal.text_muted),
                                                        )
                                                        .wrap(),
                                                    );
                                                }
                                            });

                                            if cell_resp.clicked() {
                                                if is_future {
                                                    schedule_rem = Some((ch.clone(), prog.clone()));
                                                } else {
                                                    pick_ch = Some(ch.clone());
                                                }
                                            }
                                        }
                                    }

                                    // Vertical "AGORA" line across every row
                                    let nx = grid_rect.left() + now_x_offset;
                                    ui.painter().line_segment(
                                        [Pos2::new(nx, grid_rect.top()), Pos2::new(nx, grid_rect.bottom())],
                                        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(239, 68, 68, 195)),
                                    );
                                }
                            });
                    }
                });
        });

    for ch in epg_fallback_requests {
        app.ensure_short_epg_fallback(&ch);
    }
    if let Some(cid) = pick_cat {
        app.selected_live_cat = cid;
        app.reload_live_streams();
    }
    if let Some(ch) = pick_ch {
        app.play_live_channel(ch, true);
    }
    if let Some((ch, prog)) = schedule_rem {
        app.pending_reminder_choice = Some((ch, prog));
    }
}

fn render_episode_drawer(
    app: &mut WelingtonIptvApp,
    ctx: &egui::Context,
    pal: ThemePalette,
    series: &crate::model::SeriesInfo,
    active_idx: usize,
) {
    let mut pick_idx: Option<usize> = None;
    let watched = app.db.get_watched_episode_ids(&series.series_id);

    Area::new(Id::new("fs_ep_drawer"))
        .order(Order::Foreground)
        .anchor(Align2::LEFT_CENTER, Vec2::new(16.0, -18.0))
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(Color32::from_rgba_unmultiplied(10, 14, 24, 240))
                .stroke(Stroke::new(1.0_f32, pal.border))
                .rounding(Rounding::same(12.0))
                .inner_margin(egui::Margin::same(14.0))
                .show(ui, |ui| {
                    ui.set_width(360.0);
                    ui.set_max_height(500.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&series.name).strong().size(14.5).color(pal.accent));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("✕").clicked() {
                                app.fs_show_episode_drawer = false;
                            }
                        });
                    });
                    if ui
                        .small_button("← Abrir tela completa de Episódios")
                        .clicked()
                    {
                        app.close_player_view(ctx);
                    }
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(415.0).show(ui, |ui| {
                        for (idx, ep) in series.episodes.iter().enumerate() {
                            let is_w = watched.contains(&ep.id);
                            let mark = if idx == active_idx {
                                "▶ "
                            } else if is_w {
                                "✓ "
                            } else {
                                ""
                            };
                            let label = format!(
                                "{mark}T{} E{:02} — {}",
                                ep.season, ep.episode_num, ep.title
                            );
                            if ui.selectable_label(idx == active_idx, label).clicked() {
                                pick_idx = Some(idx);
                            }
                        }
                    });
                });
        });

    if let Some(idx) = pick_idx {
        if let Some(pb) = app.playback.clone() {
            if let Some(s) = pb.series_info {
                app.play_series_episode(pb.item, s, idx, false);
                app.fs_show_episode_drawer = false;
            }
        }
    }
}

fn render_audio_sub_overlay(app: &mut WelingtonIptvApp, ctx: &egui::Context, pal: ThemePalette) {
    Area::new(Id::new("fs_audio_sub_popup"))
        .order(Order::Foreground)
        .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-22.0, -116.0))
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(pal.hud_bg)
                .stroke(Stroke::new(1.1_f32, pal.accent))
                .rounding(Rounding::same(12.0))
                .inner_margin(egui::Margin::same(14.0))
                .show(ui, |ui| {
                    ui.set_width(370.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Áudio & Legendas").strong().color(pal.accent));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("✕").clicked() {
                                app.fs_show_audio_menu = false;
                            }
                            if ui.small_button("Atualizar").clicked() {
                                app.cached_tracks = app.mpv.list_tracks();
                            }
                        });
                    });
                    ui.separator();

                    egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                        ui.label(
                            RichText::new("Faixas de Áudio")
                                .strong()
                                .size(12.5)
                                .color(pal.text_secondary),
                        );
                        let audio_tracks: Vec<_> = app
                            .cached_tracks
                            .iter()
                            .filter(|t| t.track_type == "audio")
                            .cloned()
                            .collect();
                        if audio_tracks.is_empty() {
                            ui.label(RichText::new("Faixa padrão ativa").size(12.0).color(pal.text_muted));
                        } else {
                            for t in audio_tracks {
                                if ui.selectable_label(t.selected, t.display_label()).clicked() {
                                    app.mpv.set_audio_track(t.id);
                                    if let Some(pb) = &mut app.playback {
                                        pb.manual_audio_override = true;
                                    }
                                    app.cached_tracks = app.mpv.list_tracks();
                                }
                            }
                        }

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("Atraso Áudio: {:+.1}s", app.stats.audio_delay_sec))
                                    .size(12.0),
                            );
                            if ui.small_button("-0.5s").clicked() {
                                app.mpv.adjust_audio_delay(-0.5);
                            }
                            if ui.small_button("+0.5s").clicked() {
                                app.mpv.adjust_audio_delay(0.5);
                            }
                            if ui.small_button("0s").clicked() {
                                app.mpv.reset_audio_delay();
                            }
                        });

                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Nivelador de Volume")
                                .strong()
                                .size(12.5)
                                .color(pal.text_secondary),
                        );
                        ui.horizontal_wrapped(|ui| {
                            for &mode in AudioNormMode::all() {
                                if ui
                                    .selectable_label(
                                        app.config.data.settings.audio_norm == mode,
                                        mode.label(),
                                    )
                                    .clicked()
                                {
                                    app.config.data.settings.audio_norm = mode;
                                    app.config.save();
                                    app.mpv.set_audio_norm(mode);
                                }
                            }
                        });

                        ui.separator();

                        ui.label(
                            RichText::new("Legendas")
                                .strong()
                                .size(12.5)
                                .color(pal.text_secondary),
                        );
                        let sub_tracks: Vec<_> = app
                            .cached_tracks
                            .iter()
                            .filter(|t| t.track_type == "sub")
                            .cloned()
                            .collect();
                        let any_sub_selected = sub_tracks.iter().any(|t| t.selected);
                        if ui.selectable_label(!any_sub_selected, "Desligada").clicked() {
                            app.mpv.set_subtitle_track(None);
                            if let Some(pb) = &mut app.playback {
                                pb.manual_sub_override = true;
                            }
                            app.cached_tracks = app.mpv.list_tracks();
                        }
                        for t in sub_tracks {
                            if ui.selectable_label(t.selected, t.display_label()).clicked() {
                                app.mpv.set_subtitle_track(Some(t.id));
                                if let Some(pb) = &mut app.playback {
                                    pb.manual_sub_override = true;
                                }
                                app.cached_tracks = app.mpv.list_tracks();
                            }
                        }

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("Atraso Legenda: {:+.1}s", app.stats.sub_delay_sec))
                                    .size(12.0),
                            );
                            if ui.small_button("-0.5s").clicked() {
                                app.mpv.adjust_sub_delay(-0.5);
                            }
                            if ui.small_button("+0.5s").clicked() {
                                app.mpv.adjust_sub_delay(0.5);
                            }
                            if ui.small_button("0s").clicked() {
                                app.mpv.reset_sub_delay();
                            }
                        });

                        ui.add_space(6.0);
                        if ui.button("Buscar Legenda Online / Arquivo .srt...").clicked() {
                            app.open_subtitle_dialog();
                            app.fs_show_audio_menu = false;
                        }
                    });
                });
        });
}

fn render_more_menu_overlay(
    app: &mut WelingtonIptvApp,
    ctx: &egui::Context,
    pal: ThemePalette,
    pb: &crate::ui::ActivePlayback,
) {
    let is_live = pb.item.stream_type == StreamType::Live && !pb.is_catchup;
    Area::new(Id::new("fs_more_popup"))
        .order(Order::Foreground)
        .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-22.0, -116.0))
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(pal.hud_bg)
                .stroke(Stroke::new(1.1_f32, pal.border))
                .rounding(Rounding::same(12.0))
                .inner_margin(egui::Margin::same(12.0))
                .show(ui, |ui| {
                    ui.set_width(300.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Opções & Imagem").strong().color(pal.accent));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("✕").clicked() {
                                app.fs_show_more_menu = false;
                            }
                        });
                    });
                    ui.separator();

                    // Playback speed & aspect ratio (for VOD/Series/Catch-up)
                    if !is_live {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Velocidade:").size(12.0).color(pal.text_secondary));
                            for spd in [0.75_f64, 1.0, 1.25, 1.5, 2.0] {
                                let sel = (app.stats.speed - spd).abs() < 0.06;
                                if ui.selectable_label(sel, format!("{spd}x")).clicked() {
                                    app.mpv.set_speed(spd);
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.button("Pular Abertura (+85s)").clicked() {
                                app.mpv.seek_relative_sec(85.0);
                                app.fs_show_more_menu = false;
                            }
                            if ui
                                .button(format!("Tela: {}", app.config.data.settings.aspect_mode.label()))
                                .clicked()
                            {
                                app.cycle_aspect_mode();
                            }
                        });
                        ui.separator();
                    }

                    let mut eq_changed = false;
                    eq_changed |= ui
                        .checkbox(&mut app.config.data.settings.deinterlace, "Deinterlace (1080i)")
                        .changed();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Brilho").size(11.5));
                        eq_changed |= ui
                            .add(egui::Slider::new(&mut app.config.data.settings.brightness, -50..=50))
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Contr.").size(11.5));
                        eq_changed |= ui
                            .add(egui::Slider::new(&mut app.config.data.settings.contrast, -50..=50))
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Satur.").size(11.5));
                        eq_changed |= ui
                            .add(egui::Slider::new(&mut app.config.data.settings.saturation, -50..=50))
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Nitid.").size(11.5));
                        eq_changed |= ui
                            .add(
                                egui::Slider::new(&mut app.config.data.settings.sharpen, 0.0..=1.5)
                                    .step_by(0.1),
                            )
                            .changed();
                    });
                    if eq_changed {
                        app.config.save();
                        app.mpv.apply_video_eq(&app.config.data.settings);
                    }

                    ui.separator();

                    if is_live {
                        let proto = if pb.using_hls {
                            "Trocar para MPEG-TS (.ts)"
                        } else {
                            "Trocar para HLS (.m3u8)"
                        };
                        if ui.button(proto).clicked() {
                            app.toggle_live_protocol();
                            app.fs_show_more_menu = false;
                        }
                        if ui.button("Guia 24h / Catch-up / Lembretes").clicked() {
                            app.open_full_day_epg(pb.item.clone());
                            app.fs_show_more_menu = false;
                        }
                    }

                    if ui
                        .button(if app.is_recording {
                            "Parar Gravação (DVR)"
                        } else {
                            "Gravar Stream (DVR)"
                        })
                        .clicked()
                    {
                        app.toggle_recording();
                        app.fs_show_more_menu = false;
                    }
                    if ui.button("Captura de Tela (F12)").clicked() {
                        app.take_screenshot();
                        app.fs_show_more_menu = false;
                    }
                    if ui.button("Reconectar Stream (R)").clicked() {
                        app.manual_reconnect();
                        app.fs_show_more_menu = false;
                    }
                    if ui.button("Info Técnica (I)").clicked() {
                        app.fs_show_tech_info = !app.fs_show_tech_info;
                        app.fs_show_more_menu = false;
                    }
                    if ui.button("Sleep Timer (S)").clicked() {
                        app.show_sleep_dialog = true;
                        app.fs_show_more_menu = false;
                    }
                    if ui.button("Abrir no Player Externo").clicked() {
                        app.launch_external_player(&pb.current_url);
                        app.fs_show_more_menu = false;
                    }
                });
        });
}
