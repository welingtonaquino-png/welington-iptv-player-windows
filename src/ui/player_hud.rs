use crate::model::{fmt_hhmm, AudioNormMode, StreamItem, StreamType};
use crate::ui::theme::{format_duration_ms, paint_monogram, progress_bar_slim, ThemePalette};
use crate::ui::WelingtonIptvApp;
use chrono::{Local, Utc};
use egui::{Align2, Area, Color32, Id, Order, Pos2, Rect, RichText, Rounding, Sense, Stroke, Ui, Vec2};

/// Renders Fullscreen OR Borderless Floating Mini-PiP (`T`) GPU video with SKY-style HUD,
/// transparent side Mini-Guide, Episode Drawer, Audio/Subtitles panel, DVR Record, Image EQ,
/// Deinterlace, Tech Stats HUD, Reconnect overlay, and Next-Episode 10s countdown card.
pub fn render_fullscreen_player(app: &mut WelingtonIptvApp, ui: &mut Ui, pal: ThemePalette) {
    let screen = ui.max_rect();
    ui.painter().rect_filled(screen, Rounding::ZERO, Color32::BLACK);

    // 1. Live OpenGL libmpv video across the entire window
    if app.mpv.is_available() {
        app.mpv.paint_video_in_rect(ui, screen);
    }

    // Background interaction: in Borderless Mini-PiP mode, dragging moves the window cleanly!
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
            app.exit_fullscreen(ui.ctx());
        }
    } else if bg_resp.clicked() {
        if app.fs_show_mini_guide || app.fs_show_episode_drawer || app.fs_show_audio_menu || app.fs_show_more_menu {
            app.fs_show_mini_guide = false;
            app.fs_show_episode_drawer = false;
            app.fs_show_audio_menu = false;
            app.fs_show_more_menu = false;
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

    // Compact Borderless Mini-PiP HUD (just sleek hover bar so you can work cleanly!)
    if app.mini_always_on_top {
        if app.fs_hud_visible {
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
                                if ui.small_button(if app.stats.paused { "▶" } else { "⏸" }).clicked() {
                                    app.mpv.toggle_pause();
                                }
                                if ui
                                    .small_button(if app.config.data.settings.muted { "Mudo" } else { "Som" })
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

    // 2. Digit zapping OSD (top-right)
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

    // 3. Reconnect / Buffering / Error Status Banner
    if let Some(banner) = &pb.status_banner {
        Area::new(Id::new("fs_status_banner"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 22.0))
            .show(&ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(15, 23, 42, 225))
                    .stroke(Stroke::new(1.2_f32, pal.gold))
                    .rounding(Rounding::same(10.0))
                    .inner_margin(egui::Margin::symmetric(16.0, 10.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new(banner).color(pal.gold).strong());
                            if ui.button("Reconectar agora").clicked() {
                                app.manual_reconnect();
                            }
                            if pb.item.stream_type == StreamType::Live
                                && !pb.is_catchup
                                && ui.button("TS / HLS").clicked()
                            {
                                app.toggle_live_protocol();
                            }
                        });
                    });
            });
    }

    // 4. Technical Stream Info HUD ('I')
    if app.fs_show_tech_info {
        let st = &app.stats;
        Area::new(Id::new("fs_tech_info"))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_TOP, Vec2::new(-22.0, 72.0))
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
                        ui.label(
                            RichText::new(format!(
                                "Resolução: {res} ({fps})\n\
                                 Vídeo: {} | Decod: {}\n\
                                 Áudio: {} ({})\n\
                                 Bitrate: {br} | Cache: {:.1}s\n\
                                 Protocolo: {proto} | Vel: {:.2}x",
                                if st.video_codec.is_empty() { "-" } else { &st.video_codec },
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

    // 5. Next Episode 10s Auto-Countdown Card
    if let Some((next_idx, remaining_sec)) = app.next_episode_countdown {
        if let Some(series) = &pb.series_info {
            if let Some(next_ep) = series.episodes.get(next_idx) {
                Area::new(Id::new("fs_next_ep_card"))
                    .order(Order::Foreground)
                    .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-24.0, -145.0))
                    .show(&ctx, |ui| {
                        egui::Frame::none()
                            .fill(pal.hud_bg)
                            .stroke(Stroke::new(1.5_f32, pal.accent))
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
                                            egui::Button::new(RichText::new("▶ Assistir Agora").color(Color32::WHITE))
                                                .fill(pal.accent),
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

    // 6. Transparent Side Mini-Guide Overlay
    if app.fs_show_mini_guide && pb.item.stream_type == StreamType::Live {
        render_mini_guide_overlay(app, &ctx, pal, &pb.item.stream_id);
    }

    // 7. Side Episode Drawer
    if app.fs_show_episode_drawer {
        if let Some(series) = pb.series_info.clone() {
            render_episode_drawer(app, &ctx, pal, &series, pb.episode_index.unwrap_or(0));
        }
    }

    // 8. Audio & Subtitles Popup Overlay
    if app.fs_show_audio_menu {
        render_audio_sub_overlay(app, &ctx, pal);
    }

    // 9. "Mais" Options + Image EQ + DVR Popup Overlay
    if app.fs_show_more_menu {
        render_more_menu_overlay(app, &ctx, pal, &pb);
    }

    // 10. SKY / Claro TV+ Translucent Top & Bottom Bars
    if app.fs_hud_visible {
        Area::new(Id::new("fs_top_bar"))
            .order(Order::Foreground)
            .anchor(Align2::LEFT_TOP, Vec2::new(16.0, 12.0))
            .show(&ctx, |ui| {
                egui::Frame::none()
                    .fill(pal.hud_bg)
                    .rounding(Rounding::same(10.0))
                    .inner_margin(egui::Margin::symmetric(12.0, 6.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui.button("← Voltar (Esc)").clicked() {
                                app.exit_fullscreen(&ctx);
                            }
                            if pb.item.stream_type == StreamType::Live && !pb.is_catchup {
                                if ui.button("Mini-Guia (◀)").clicked() {
                                    app.fs_show_mini_guide = !app.fs_show_mini_guide;
                                }
                            } else if pb.series_info.is_some() && ui.button("Episódios").clicked() {
                                app.fs_show_episode_drawer = !app.fs_show_episode_drawer;
                            }
                            if ui.button("Mini-PiP (T)").clicked() {
                                app.toggle_mini_always_on_top(&ctx);
                            }
                            if app.is_recording
                                && ui
                                    .add(
                                        egui::Button::new(RichText::new("REC ■").strong().color(Color32::WHITE))
                                            .fill(pal.live_red),
                                    )
                                    .clicked()
                            {
                                app.toggle_recording();
                            }
                            if let Some(end_ms) = app.sleep_timer_end_ms {
                                let rem_min = ((end_ms - Utc::now().timestamp_millis()) / 60_000).max(0);
                                ui.label(RichText::new(format!("Sleep: {rem_min}m")).color(pal.gold));
                            }
                        });
                    });
            });

        let bar_w = (screen.width() - 32.0).max(360.0);
        Area::new(Id::new("fs_sky_bottom_bar"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -14.0))
            .show(&ctx, |ui| {
                egui::Frame::none()
                    .fill(pal.hud_bg)
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 28)))
                    .rounding(Rounding::same(14.0))
                    .inner_margin(egui::Margin::symmetric(16.0, 12.0))
                    .show(ui, |ui| {
                        ui.set_width(bar_w);

                        ui.horizontal(|ui| {
                            let (logo_r, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                            if let Some(tex) = app.artwork.get_or_request(
                                &pb.item.key(),
                                &pb.item.icon_url,
                                &pb.item.name,
                                pb.item.stream_type,
                                128,
                            ) {
                                ui.painter().image(
                                    tex.id(),
                                    logo_r,
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            } else {
                                paint_monogram(ui, logo_r, &pb.item.name, false, 8.0);
                            }

                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    if pb.is_catchup {
                                        ui.label(
                                            RichText::new(" REPLAY ")
                                                .strong()
                                                .color(Color32::WHITE)
                                                .background_color(pal.accent),
                                        );
                                    } else if pb.item.stream_type == StreamType::Live {
                                        let (dot_r, _) = ui.allocate_exact_size(Vec2::new(10.0, 14.0), Sense::hover());
                                        ui.painter().circle_filled(dot_r.center(), 4.5, pal.live_red);
                                        ui.label(RichText::new("AO VIVO").strong().color(pal.live_red));
                                    }

                                    let title = if !pb.display_title.is_empty() {
                                        &pb.display_title
                                    } else {
                                        &pb.item.name
                                    };
                                    ui.label(RichText::new(title).strong().size(16.5).color(Color32::WHITE));
                                });

                                if pb.item.stream_type == StreamType::Live && !pb.is_catchup {
                                    let epg = app.current_epg_for_channel(&pb.item);
                                    let now_ms = Utc::now().timestamp_millis();
                                    ui.horizontal_wrapped(|ui| {
                                        if let Some(np) = &epg.now {
                                            ui.label(
                                                RichText::new(format!("{}  ({})", np.title, np.time_range_str()))
                                                    .color(pal.accent)
                                                    .size(13.0),
                                            );
                                            let (br, _) = ui.allocate_exact_size(Vec2::new(110.0, 5.0), Sense::hover());
                                            progress_bar_slim(ui, br, np.progress_at(now_ms), pal.accent);
                                        }
                                        if let Some(nx) = &epg.next {
                                            ui.label(
                                                RichText::new(format!("| A seguir: {} ({})", nx.title, fmt_hhmm(nx.start_ms)))
                                                    .color(pal.text_muted)
                                                    .size(12.0),
                                            );
                                        }
                                    });
                                } else if !pb.subtitle_info.is_empty() {
                                    ui.label(RichText::new(&pb.subtitle_info).color(pal.text_secondary).size(12.5));
                                }
                            });

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(Local::now().format("%H:%M").to_string())
                                        .strong()
                                        .size(16.0)
                                        .color(pal.text_secondary),
                                );
                                if ui.button(if pb.item.is_favorite { "★" } else { "☆" }).clicked() {
                                    let nf = app.db.toggle_favorite(&pb.item.stream_id, pb.item.stream_type);
                                    if let Some(cur) = &mut app.playback {
                                        cur.item.is_favorite = nf;
                                    }
                                    app.reload_catalog_lists();
                                }
                            });
                        });

                        if pb.item.stream_type != StreamType::Live || pb.is_catchup {
                            let dur = app.stats.duration_ms.max(1);
                            let mut pos_f = (app.stats.position_ms as f32 / dur as f32).clamp(0.0, 1.0);
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format_duration_ms(app.stats.position_ms))
                                        .monospace()
                                        .size(12.0),
                                );
                                let slider = egui::Slider::new(&mut pos_f, 0.0..=1.0)
                                    .show_value(false)
                                    .trailing_fill(true);
                                let resp = ui.add_sized(Vec2::new((bar_w - 230.0).max(120.0), 18.0), slider);
                                if resp.drag_stopped() || resp.changed() {
                                    app.mpv.seek_absolute_ms((pos_f * dur as f32) as i64);
                                }
                                let rem = (dur - app.stats.position_ms).max(0);
                                let ends_at = Local::now() + chrono::Duration::milliseconds(rem);
                                ui.label(
                                    RichText::new(format!(
                                        "-{} (Termina {})",
                                        format_duration_ms(rem),
                                        ends_at.format("%H:%M")
                                    ))
                                    .monospace()
                                    .size(11.5)
                                    .color(pal.text_secondary),
                                );
                            });
                        }

                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .button(if app.stats.paused { "▶ Play" } else { "⏸ Pausar" })
                                .on_hover_text("Play / Pausar (Espaço)")
                                .clicked()
                            {
                                app.mpv.toggle_pause();
                            }

                            if pb.item.stream_type == StreamType::Live && !pb.is_catchup {
                                if ui.button("CH-").clicked() {
                                    app.zap_channel(-1);
                                }
                                if ui.button("CH+").clicked() {
                                    app.zap_channel(1);
                                }
                                if ui.button("Anterior (0)").clicked() {
                                    app.recall_previous_channel();
                                }
                            } else {
                                if ui.button("-10s").clicked() {
                                    app.mpv.seek_relative_sec(-10.0);
                                }
                                if ui.button("+10s").clicked() {
                                    app.mpv.seek_relative_sec(10.0);
                                }
                                if ui.button("Pular Abertura (+85s)").clicked() {
                                    app.mpv.seek_relative_sec(85.0);
                                }
                                let spd_lbl = format!("{:.2}x", app.stats.speed);
                                if ui.button(spd_lbl).on_hover_text("Velocidade").clicked() {
                                    let next = match (app.stats.speed * 100.0) as i32 {
                                        ..=80 => 1.0,
                                        81..=110 => 1.25,
                                        111..=135 => 1.5,
                                        136..=175 => 2.0,
                                        _ => 0.75,
                                    };
                                    app.mpv.set_speed(next);
                                }
                            }

                            ui.separator();

                            let mute_lbl = if app.config.data.settings.muted || app.config.data.settings.volume <= 0.1 {
                                "Mudo"
                            } else {
                                "Som"
                            };
                            if ui.button(mute_lbl).clicked() {
                                app.toggle_mute();
                            }
                            let mut vol = app.config.data.settings.volume;
                            if ui
                                .add_sized(
                                    Vec2::new(82.0, 16.0),
                                    egui::Slider::new(&mut vol, 0.0..=150.0).show_value(false),
                                )
                                .changed()
                            {
                                app.set_volume(vol);
                            }

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Mais...").clicked() {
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
            });
    }
}

fn render_mini_guide_overlay(
    app: &mut WelingtonIptvApp,
    ctx: &egui::Context,
    pal: ThemePalette,
    active_id: &str,
) {
    let mut pick_cat: Option<String> = None;
    let mut pick_ch: Option<StreamItem> = None;

    Area::new(Id::new("fs_mini_guide"))
        .order(Order::Foreground)
        .anchor(Align2::LEFT_CENTER, Vec2::new(14.0, 0.0))
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(Color32::from_rgba_unmultiplied(8, 14, 28, 224))
                .stroke(Stroke::new(1.0_f32, pal.border))
                .rounding(Rounding::same(12.0))
                .inner_margin(egui::Margin::same(12.0))
                .show(ui, |ui| {
                    ui.set_width(340.0);
                    ui.set_max_height(520.0);

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Mini-Guia Ao Vivo").strong().color(pal.accent));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("✕").clicked() {
                                app.fs_show_mini_guide = false;
                            }
                        });
                    });

                    egui::ComboBox::from_id_salt("mini_guide_cat")
                        .width(310.0)
                        .selected_text(
                            app.live_categories
                                .iter()
                                .find(|c| c.id == app.selected_live_cat)
                                .map(|c| c.name.as_str())
                                .unwrap_or("Todos os Canais"),
                        )
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(app.selected_live_cat == "ALL", "Todos os Canais").clicked() {
                                pick_cat = Some("ALL".to_string());
                            }
                            for c in &app.live_categories {
                                if ui.selectable_label(app.selected_live_cat == c.id, &c.name).clicked() {
                                    pick_cat = Some(c.id.clone());
                                }
                            }
                        });
                    ui.add_space(6.0);

                    egui::ScrollArea::vertical()
                        .id_salt("mini_guide_list")
                        .max_height(430.0)
                        .show_rows(ui, 30.0, app.live_streams.len(), |ui, range| {
                            for idx in range {
                                let ch = &app.live_streams[idx];
                                let selected = ch.stream_id == active_id;
                                let label = format!(
                                    "{:03} {}{}",
                                    idx + 1,
                                    if ch.tv_archive { "↺ " } else { "" },
                                    ch.name
                                );
                                if ui.selectable_label(selected, label).clicked() {
                                    pick_ch = Some(ch.clone());
                                }
                            }
                        });
                });
        });

    if let Some(cid) = pick_cat {
        app.selected_live_cat = cid;
        app.reload_live_streams();
    }
    if let Some(ch) = pick_ch {
        app.play_live_channel(ch, true);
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
    Area::new(Id::new("fs_ep_drawer"))
        .order(Order::Foreground)
        .anchor(Align2::LEFT_CENTER, Vec2::new(14.0, 0.0))
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(pal.hud_bg)
                .stroke(Stroke::new(1.0_f32, pal.border))
                .rounding(Rounding::same(12.0))
                .inner_margin(egui::Margin::same(12.0))
                .show(ui, |ui| {
                    ui.set_width(340.0);
                    ui.set_max_height(500.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&series.name).strong().color(pal.accent));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("✕").clicked() {
                                app.fs_show_episode_drawer = false;
                            }
                        });
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(430.0).show(ui, |ui| {
                        for (idx, ep) in series.episodes.iter().enumerate() {
                            let label = format!(
                                "{}T{} E{:02} — {}",
                                if idx == active_idx { "▶ " } else { "" },
                                ep.season,
                                ep.episode_num,
                                ep.title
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
        .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-18.0, -138.0))
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(pal.hud_bg)
                .stroke(Stroke::new(1.2_f32, pal.accent))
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
                        ui.label(RichText::new("Faixas de Áudio").strong().size(12.5).color(pal.text_secondary));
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
                        ui.label(RichText::new("Nivelador de Volume").strong().size(12.5).color(pal.text_secondary));
                        ui.horizontal_wrapped(|ui| {
                            for &mode in AudioNormMode::all() {
                                if ui
                                    .selectable_label(app.config.data.settings.audio_norm == mode, mode.label())
                                    .clicked()
                                {
                                    app.config.data.settings.audio_norm = mode;
                                    app.config.save();
                                    app.mpv.set_audio_norm(mode);
                                }
                            }
                        });

                        ui.separator();

                        ui.label(RichText::new("Legendas").strong().size(12.5).color(pal.text_secondary));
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
    Area::new(Id::new("fs_more_popup"))
        .order(Order::Foreground)
        .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-18.0, -138.0))
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(pal.hud_bg)
                .stroke(Stroke::new(1.2_f32, pal.border))
                .rounding(Rounding::same(12.0))
                .inner_margin(egui::Margin::same(12.0))
                .show(ui, |ui| {
                    ui.set_width(290.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Opções & Imagem").strong().color(pal.accent));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("✕").clicked() {
                                app.fs_show_more_menu = false;
                            }
                        });
                    });
                    ui.separator();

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
                            .add(egui::Slider::new(&mut app.config.data.settings.sharpen, 0.0..=1.5).step_by(0.1))
                            .changed();
                    });
                    if eq_changed {
                        app.config.save();
                        app.mpv.apply_video_eq(&app.config.data.settings);
                    }

                    ui.separator();

                    if pb.item.stream_type == StreamType::Live && !pb.is_catchup {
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
                        if ui.button("Canal Anterior (0)").clicked() {
                            app.recall_previous_channel();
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
                    if ui.button("Mini-PiP Sempre no Topo (T)").clicked() {
                        app.toggle_mini_always_on_top(ctx);
                        app.fs_show_more_menu = false;
                    }
                    if ui.button("Abrir no Player Externo").clicked() {
                        app.launch_external_player(&pb.current_url);
                        app.fs_show_more_menu = false;
                    }
                });
        });
}
