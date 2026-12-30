use crate::catalog::split_channel_quality;
use crate::model::{fmt_hhmm, QualityFilter, StreamItem, StreamType};
use crate::ui::theme::{paint_monogram, progress_bar_slim, quality_badge, ThemePalette};
use crate::ui::{MainTab, WelingtonIptvApp};
use chrono::Utc;
use egui::{Color32, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke, Ui, Vec2};

pub fn render_top_nav(app: &mut WelingtonIptvApp, ui: &mut Ui, pal: ThemePalette) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("▶ WELINGTON IPTV").strong().size(15.5).color(pal.accent));
        ui.add_space(6.0);

        let prof = app.config.active_profile();
        let prof_badge = if prof.is_kids {
            format!("👶 {}", prof.name)
        } else {
            format!("👤 {}", prof.name)
        };
        if ui
            .small_button(RichText::new(prof_badge).color(pal.text_secondary))
            .on_hover_text("Trocar ou gerenciar perfis")
            .clicked()
        {
            app.settings_tab = crate::ui::settings::SettingsSection::AccountSync;
            app.show_settings_dialog = true;
        }

        ui.separator();

        for (tab, label) in [
            (MainTab::Live, "📺 Ao Vivo"),
            (MainTab::EpgGuide, "📅 Guia TV"),
            (MainTab::Vod, "🎬 Filmes"),
            (MainTab::Series, "🎞 Séries"),
            (MainTab::Favorites, "★ Favoritos"),
            (MainTab::ContinueWatching, "⏯ Continuar"),
        ] {
            let selected = app.active_tab == tab
                && app.selected_vod_item.is_none()
                && app.selected_series_item.is_none()
                && app.global_search_query.trim().is_empty();
            if ui.selectable_label(selected, label).clicked() {
                app.active_tab = tab;
                app.selected_vod_item = None;
                app.selected_series_item = None;
                app.global_search_query.clear();
                app.reload_catalog_lists();
            }
        }

        ui.separator();

        // Global search ("Tudo")
        let search_resp = ui.add(
            egui::TextEdit::singleline(&mut app.global_search_query)
                .desired_width(185.0)
                .hint_text("🔍 Buscar Tudo..."),
        );
        if search_resp.changed() {
            app.refresh_global_search();
        }
        if search_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            let q = app.global_search_query.clone();
            app.config.push_recent_search(&q);
        }
        if !app.global_search_query.is_empty() && ui.small_button("✕").clicked() {
            app.global_search_query.clear();
            app.global_search_results.clear();
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button("⚙ Config")
                .on_hover_text("Configurações (5 seções)")
                .clicked()
            {
                app.show_settings_dialog = true;
            }

            let top_label = if app.mini_always_on_top {
                "📌 Sair Mini"
            } else {
                "📌 Mini-Topo"
            };
            if ui
                .button(top_label)
                .on_hover_text("Alternar janela compacta Sempre no Topo (tecla T)")
                .clicked()
            {
                app.toggle_mini_always_on_top(ui.ctx());
            }

            if ui
                .add_enabled(!app.is_syncing, egui::Button::new("🔄 Sync"))
                .on_hover_text("Sincronizar catálogo agora")
                .clicked()
            {
                app.trigger_catalog_sync(false);
            }

            // Account expiry warning pill (<= 7 days)
            if let Some(acc) = &app.account_info {
                if let Some(days) = acc.days_until_expiry(Utc::now().timestamp()) {
                    if days <= 7 {
                        let txt = if days < 0 {
                            "⚠ Conta expirada!".to_string()
                        } else {
                            format!("⚠ Vence em {days}d")
                        };
                        ui.label(RichText::new(txt).color(pal.gold).strong().size(12.0));
                    }
                }
            }

            // Update available pill
            if let Some(upd) = &app.available_update {
                if ui
                    .button(
                        RichText::new(format!("⬆ v{}", upd.version))
                            .color(pal.green)
                            .strong(),
                    )
                    .clicked()
                {
                    app.show_update_dialog = true;
                }
            }
        });
    });

    // Recent searches quick chips when search bar is focused or non-empty
    let recents = app.config.active_profile().recent_searches.clone();
    if !recents.is_empty() && !app.global_search_query.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Recentes:").size(11.5).color(pal.text_muted));
            for q in recents {
                if ui.small_button(&q).clicked() {
                    app.global_search_query = q;
                    app.refresh_global_search();
                }
            }
            if ui.small_button("Limpar").clicked() {
                app.config.clear_recent_searches();
            }
        });
    }
}

pub fn render_live_3zone(app: &mut WelingtonIptvApp, ui: &mut Ui, pal: ThemePalette) {
    let total_w = ui.available_width();
    let total_h = ui.available_height();
    let cat_w = (total_w * 0.19).clamp(185.0, 250.0);
    let preview_w = (total_w * 0.36).clamp(320.0, 480.0);
    let list_w = (total_w - cat_w - preview_w - 20.0).max(260.0);

    let mut select_cat: Option<String> = None;
    let mut toggle_pin: Option<String> = None;
    let mut toggle_hide: Option<String> = None;
    let mut preview_ch: Option<StreamItem> = None;
    let mut fullscreen_ch: Option<StreamItem> = None;
    let mut fav_ch: Option<StreamItem> = None;
    let mut epg_ch: Option<StreamItem> = None;

    ui.horizontal_top(|ui| {
        // ===== ZONE 1: Categories =====
        ui.allocate_ui_with_layout(
            Vec2::new(cat_w, total_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("CATEGORIAS").strong().size(12.0).color(pal.text_muted));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.checkbox(&mut app.show_hidden_categories, "Ocultas")
                            .on_hover_text("Exibir categorias ocultas");
                    });
                });
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .id_salt("live_cats_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let sel_all = app.selected_live_cat == "ALL";
                        if ui
                            .selectable_label(sel_all, format!("📡 Todos os Canais ({})", app.live_total_count))
                            .clicked()
                        {
                            select_cat = Some("ALL".to_string());
                        }
                        let sel_rec = app.selected_live_cat == "RECENTS";
                        if ui.selectable_label(sel_rec, "🕒 Recentes (Últimos 10)").clicked() {
                            select_cat = Some("RECENTS".to_string());
                        }
                        ui.separator();

                        for cat in &app.live_categories {
                            let prefix = if cat.is_pinned {
                                "📌 "
                            } else if cat.is_hidden {
                                "🙈 "
                            } else {
                                ""
                            };
                            let label = format!("{prefix}{} ({})", cat.name, cat.item_count);
                            let resp = ui.selectable_label(app.selected_live_cat == cat.id, label);
                            if resp.clicked() {
                                select_cat = Some(cat.id.clone());
                            }
                            resp.context_menu(|ui| {
                                if ui
                                    .button(if cat.is_pinned {
                                        "Desafixar do topo"
                                    } else {
                                        "📌 Fixar no topo"
                                    })
                                    .clicked()
                                {
                                    toggle_pin = Some(cat.id.clone());
                                    ui.close_menu();
                                }
                                if ui
                                    .button(if cat.is_hidden {
                                        "👁 Reexibir categoria"
                                    } else {
                                        "🙈 Ocultar categoria"
                                    })
                                    .clicked()
                                {
                                    toggle_hide = Some(cat.id.clone());
                                    ui.close_menu();
                                }
                            });
                        }
                    });
            },
        );

        ui.separator();

        // ===== ZONE 2: Virtualized Channel List =====
        ui.allocate_ui_with_layout(
            Vec2::new(list_w, total_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                // Quality Filter & Sort Toolbar
                ui.horizontal_wrapped(|ui| {
                    for &qf in QualityFilter::all() {
                        let active = app.config.data.settings.quality_filter == qf;
                        if ui.selectable_label(active, qf.label()).clicked() {
                            app.config.data.settings.quality_filter = qf;
                            app.config.save();
                            app.reload_live_streams();
                        }
                    }
                    ui.separator();
                    let sort_lbl = format!("↕ {}", app.config.data.settings.sort_mode.label());
                    if ui.small_button(sort_lbl).clicked() {
                        app.config.data.settings.sort_mode = app.config.data.settings.sort_mode.next();
                        app.config.save();
                        app.reload_live_streams();
                    }
                    if ui
                        .small_button("📡 Afiliadas")
                        .on_hover_text("Escolher afiliada única (Globo, SBT, Record, Band...)")
                        .clicked()
                    {
                        app.show_affiliates_dialog = true;
                    }
                });
                ui.add_space(4.0);

                if app.live_streams.is_empty() {
                    ui.add_space(32.0);
                    ui.label(RichText::new("Nenhum canal encontrado com os filtros atuais.").color(pal.text_muted));
                } else {
                    let row_h = 56.0f32;
                    let now_ms = Utc::now().timestamp_millis();
                    let active_id = app
                        .playback
                        .as_ref()
                        .map(|p| p.item.stream_id.clone())
                        .unwrap_or_default();

                    egui::ScrollArea::vertical()
                        .id_salt("live_channels_scroll")
                        .auto_shrink([false, false])
                        .show_rows(ui, row_h, app.live_streams.len(), |ui, range| {
                            for idx in range {
                                let ch = &app.live_streams[idx];
                                let (rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width() - 4.0, row_h - 4.0),
                                    Sense::click(),
                                );
                                let is_playing = ch.stream_id == active_id;
                                let bg = if is_playing {
                                    pal.bg_selected
                                } else if resp.hovered() {
                                    pal.bg_card_hover
                                } else {
                                    pal.bg_card
                                };
                                ui.painter().rect_filled(rect, Rounding::same(8.0), bg);
                                if is_playing {
                                    ui.painter().rect_stroke(rect, Rounding::same(8.0), Stroke::new(1.2_f32, pal.accent));
                                }

                                // Channel number
                                ui.painter().text(
                                    Pos2::new(rect.left() + 10.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    format!("{:03}", idx + 1),
                                    FontId::monospace(12.0),
                                    if is_playing { pal.accent } else { pal.text_muted },
                                );

                                // Logo
                                let logo_rect = Rect::from_min_size(
                                    Pos2::new(rect.left() + 40.0, rect.center().y - 18.0),
                                    Vec2::splat(36.0),
                                );
                                if let Some(tex) = app.artwork.get_or_request(
                                    &ch.key(),
                                    &ch.icon_url,
                                    &ch.name,
                                    StreamType::Live,
                                    96,
                                ) {
                                    ui.painter().image(
                                        tex.id(),
                                        logo_rect,
                                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                } else {
                                    paint_monogram(ui, logo_rect, &ch.name, false, 6.0);
                                }

                                // Name + catchup + quality + live EPG snippet
                                let (clean_name, q_tag) = split_channel_quality(&ch.name);
                                let title_str = format!(
                                    "{}{}{}",
                                    if is_playing { "● " } else { "" },
                                    if ch.tv_archive { "↺ " } else { "" },
                                    clean_name
                                );
                                let text_left = logo_rect.right() + 10.0;
                                let text_clip = Rect::from_min_max(
                                    Pos2::new(text_left, rect.top() + 3.0),
                                    Pos2::new(rect.right() - 78.0, rect.bottom() - 3.0),
                                );
                                ui.painter().with_clip_rect(text_clip).text(
                                    Pos2::new(text_left, rect.top() + 17.0),
                                    egui::Align2::LEFT_CENTER,
                                    title_str,
                                    FontId::proportional(13.5),
                                    pal.text_primary,
                                );

                                // EPG now line
                                let epg_line = app
                                    .xmltv
                                    .get_now_next(&ch.name, &ch.epg_channel_id)
                                    .and_then(|e| e.now)
                                    .map(|p| {
                                        let pct = (p.progress_at(now_ms) * 100.0) as i32;
                                        format!("{} ({pct}%)", p.title)
                                    })
                                    .unwrap_or_else(|| "Clique 1x: Prévia • 2x: Tela Cheia".to_string());
                                ui.painter().with_clip_rect(text_clip).text(
                                    Pos2::new(text_left, rect.bottom() - 14.0),
                                    egui::Align2::LEFT_CENTER,
                                    epg_line,
                                    FontId::proportional(11.5),
                                    pal.text_muted,
                                );

                                // Quality badge & Fav indicator on right
                                if let Some(tag) = q_tag {
                                    let q_rect = Rect::from_min_size(
                                        Pos2::new(rect.right() - 70.0, rect.center().y - 9.0),
                                        Vec2::new(36.0, 18.0),
                                    );
                                    ui.painter().rect_filled(
                                        q_rect,
                                        Rounding::same(4.0),
                                        Color32::from_rgba_unmultiplied(14, 165, 233, 38),
                                    );
                                    ui.painter().text(
                                        q_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        tag,
                                        FontId::proportional(10.0),
                                        pal.accent,
                                    );
                                }
                                if ch.is_favorite {
                                    ui.painter().text(
                                        Pos2::new(rect.right() - 18.0, rect.center().y),
                                        egui::Align2::CENTER_CENTER,
                                        "★",
                                        FontId::proportional(15.0),
                                        pal.gold,
                                    );
                                }

                                if resp.double_clicked() {
                                    fullscreen_ch = Some(ch.clone());
                                } else if resp.clicked() {
                                    preview_ch = Some(ch.clone());
                                }

                                resp.context_menu(|ui| {
                                    if ui.button("⛶ Assistir em Tela Cheia").clicked() {
                                        fullscreen_ch = Some(ch.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button("📅 Guia 24h / Catch-up / Lembretes").clicked() {
                                        epg_ch = Some(ch.clone());
                                        ui.close_menu();
                                    }
                                    if ui
                                        .button(if ch.is_favorite {
                                            "☆ Remover dos Favoritos"
                                        } else {
                                            "★ Adicionar aos Favoritos"
                                        })
                                        .clicked()
                                    {
                                        fav_ch = Some(ch.clone());
                                        ui.close_menu();
                                    }
                                });
                            }
                        });
                }
            },
        );

        ui.separator();

        // ===== ZONE 3: Mini-Player GPU Preview + Live EPG Panel =====
        ui.allocate_ui_with_layout(
            Vec2::new(preview_w, total_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                let video_h = (preview_w * 9.0 / 16.0).min(total_h * 0.48);
                let (video_rect, video_resp) =
                    ui.allocate_exact_size(Vec2::new(preview_w - 6.0, video_h), Sense::click());
                ui.painter().rect_filled(video_rect, Rounding::same(8.0), Color32::BLACK);

                if app.playback.is_some() && app.mpv.is_available() {
                    app.mpv.paint_video_in_rect(ui, video_rect);
                } else {
                    ui.painter().text(
                        video_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        if app.mpv.is_available() {
                            "Selecione um canal para pré-visualizar"
                        } else {
                            "libmpv-2.dll não encontrada"
                        },
                        FontId::proportional(13.5),
                        pal.text_muted,
                    );
                }
                ui.painter().rect_stroke(video_rect, Rounding::same(8.0), Stroke::new(1.0_f32, pal.border));

                if video_resp.double_clicked() && app.playback.is_some() {
                    app.enter_fullscreen(ui.ctx());
                }

                ui.add_space(10.0);

                if let Some(pb) = app.playback.clone() {
                    let ch = &pb.item;
                    ui.horizontal(|ui| {
                        let (_, qtag) = split_channel_quality(&ch.name);
                        ui.label(RichText::new(&ch.name).strong().size(16.0).color(pal.text_primary));
                        if let Some(t) = qtag {
                            quality_badge(ui, t);
                        }
                        if ch.tv_archive {
                            ui.label(RichText::new("↺ Catch-up").color(pal.accent).size(12.0));
                        }
                    });

                    if let Some(status) = &pb.status_banner {
                        ui.label(RichText::new(status).color(pal.gold).size(12.0));
                    }

                    ui.add_space(6.0);
                    let epg = app.current_epg_for_channel(ch);
                    let now_ms = Utc::now().timestamp_millis();
                    if let Some(now_p) = &epg.now {
                        ui.label(
                            RichText::new(format!("AGORA: {}", now_p.title))
                                .strong()
                                .color(pal.accent),
                        );
                        ui.label(RichText::new(now_p.time_range_str()).size(12.0).color(pal.text_muted));
                        let (bar_r, _) =
                            ui.allocate_exact_size(Vec2::new(preview_w - 16.0, 5.0), Sense::hover());
                        progress_bar_slim(ui, bar_r, now_p.progress_at(now_ms), pal.accent);
                        if !now_p.description.is_empty() {
                            ui.add_space(4.0);
                            ui.label(RichText::new(&now_p.description).size(12.0).color(pal.text_secondary));
                        }
                    } else {
                        ui.label(RichText::new("Sem informações de EPG no momento.").size(12.0).color(pal.text_muted));
                    }
                    if let Some(next_p) = &epg.next {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "A SEGUIR ({}): {}",
                                fmt_hhmm(next_p.start_ms),
                                next_p.title
                            ))
                            .size(12.5)
                            .color(pal.text_secondary),
                        );
                    }

                    ui.add_space(12.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("⛶ Tela Cheia (F)").strong().color(Color32::WHITE))
                                    .fill(pal.accent),
                            )
                            .clicked()
                        {
                            app.enter_fullscreen(ui.ctx());
                        }
                        if ui.button("📅 Guia 24h / Replay").clicked() {
                            epg_ch = Some(ch.clone());
                        }
                        if ui
                            .button(if ch.is_favorite { "★ Favorito" } else { "☆ Favoritar" })
                            .clicked()
                        {
                            fav_ch = Some(ch.clone());
                        }
                        let proto = if pb.using_hls { "HLS → TS" } else { "TS → HLS" };
                        if ui.button(proto).clicked() {
                            app.toggle_live_protocol();
                        }
                        if ui.button("🔄 Reconectar").clicked() {
                            app.manual_reconnect();
                        }
                        if ui.button("⏹ Parar").clicked() {
                            app.stop_playback();
                        }
                    });
                } else {
                    ui.label(
                        RichText::new("Dicas de Atalhos no Windows:")
                            .strong()
                            .color(pal.text_secondary),
                    );
                    ui.label(
                        RichText::new(
                            "• Clique 1x: Prévia no Mini-Player\n\
                             • Clique 2x ou F: Tela Cheia Instantânea (0ms)\n\
                             • Tecla ← na tela cheia: Mini-Guia transparente\n\
                             • Tecla T: Janela Mini Sempre no Topo\n\
                             • Tecla 0: Canal Anterior (Recall) • 1–9: Número\n\
                             • Tecla I: Informações Técnicas do Stream",
                        )
                        .size(12.0)
                        .color(pal.text_muted),
                    );
                }
            },
        );
    });

    if let Some(cid) = select_cat {
        app.selected_live_cat = cid;
        app.reload_live_streams();
    }
    if let Some(cid) = toggle_pin {
        app.db.toggle_pin_category(&cid, StreamType::Live);
        app.reload_catalog_lists();
    }
    if let Some(cid) = toggle_hide {
        app.db.toggle_hide_category(&cid, StreamType::Live);
        app.reload_catalog_lists();
    }
    if let Some(ch) = fullscreen_ch {
        app.play_live_channel(ch, true);
    } else if let Some(ch) = preview_ch {
        app.play_live_channel(ch, false);
    }
    if let Some(ch) = fav_ch {
        app.db.toggle_favorite(&ch.stream_id, StreamType::Live);
        app.reload_live_streams();
        if let Some(pb) = &mut app.playback {
            if pb.item.stream_id == ch.stream_id {
                pb.item.is_favorite = !pb.item.is_favorite;
            }
        }
    }
    if let Some(ch) = epg_ch {
        app.open_full_day_epg(ch);
    }
}

/// Movies or Series tab with Continue Watching inline shelf + Category sidebar + Virtualized Poster Grid.
pub fn render_poster_catalog(
    app: &mut WelingtonIptvApp,
    ui: &mut Ui,
    pal: ThemePalette,
    stream_type: StreamType,
) {
    let total_w = ui.available_width();
    let total_h = ui.available_height();
    let cat_w = (total_w * 0.19).clamp(185.0, 250.0);

    let mut select_cat: Option<String> = None;
    let mut toggle_pin: Option<String> = None;
    let mut toggle_hide: Option<String> = None;
    let mut open_item: Option<StreamItem> = None;
    let mut remove_continue: Option<(String, StreamType)> = None;

    ui.horizontal_top(|ui| {
        // Categories column
        ui.allocate_ui_with_layout(
            Vec2::new(cat_w, total_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.label(RichText::new("CATEGORIAS").strong().size(12.0).color(pal.text_muted));
                ui.add_space(4.0);
                let cats = if stream_type == StreamType::Vod {
                    &app.vod_categories
                } else {
                    &app.series_categories
                };
                let active_cat = if stream_type == StreamType::Vod {
                    &app.selected_vod_cat
                } else {
                    &app.selected_series_cat
                };
                egui::ScrollArea::vertical()
                    .id_salt(("cats_scroll", stream_type.as_str()))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if ui.selectable_label(active_cat == "ALL", "📚 Todas as Categorias").clicked() {
                            select_cat = Some("ALL".to_string());
                        }
                        ui.separator();
                        for cat in cats {
                            let prefix = if cat.is_pinned { "📌 " } else { "" };
                            let resp = ui.selectable_label(
                                active_cat == &cat.id,
                                format!("{prefix}{} ({})", cat.name, cat.item_count),
                            );
                            if resp.clicked() {
                                select_cat = Some(cat.id.clone());
                            }
                            resp.context_menu(|ui| {
                                if ui.button(if cat.is_pinned { "Desafixar" } else { "📌 Fixar no topo" }).clicked() {
                                    toggle_pin = Some(cat.id.clone());
                                    ui.close_menu();
                                }
                                if ui.button("🙈 Ocultar").clicked() {
                                    toggle_hide = Some(cat.id.clone());
                                    ui.close_menu();
                                }
                            });
                        }
                    });
            },
        );

        ui.separator();

        // Main right content: Continue Watching Shelf + Poster Grid
        ui.vertical(|ui| {
            // Inline Continue Watching shelf (for Movies or Series)
            let shelf = app
                .db
                .get_continue_watching(Some(stream_type), app.should_hide_adult(), 16);
            if !shelf.is_empty() {
                ui.label(
                    RichText::new(if stream_type == StreamType::Vod {
                        "⏯ Continuar Assistindo — Filmes"
                    } else {
                        "⏯ Continuar Assistindo — Séries"
                    })
                    .strong()
                    .size(14.5)
                    .color(pal.accent),
                );
                ui.add_space(4.0);
                egui::ScrollArea::horizontal()
                    .id_salt(("continue_shelf", stream_type.as_str()))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for entry in &shelf {
                                let (rect, resp) =
                                    ui.allocate_exact_size(Vec2::new(136.0, 210.0), Sense::click());
                                let p = ui.painter();
                                p.rect_filled(
                                    rect,
                                    Rounding::same(8.0),
                                    if resp.hovered() { pal.bg_card_hover } else { pal.bg_card },
                                );
                                let img_r = Rect::from_min_size(rect.min, Vec2::new(136.0, 162.0));
                                if let Some(tex) = app.artwork.get_or_request(
                                    &entry.item.key(),
                                    &entry.item.icon_url,
                                    &entry.item.name,
                                    entry.item.stream_type,
                                    240,
                                ) {
                                    p.image(
                                        tex.id(),
                                        img_r,
                                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                } else {
                                    paint_monogram(ui, img_r, &entry.item.name, true, 8.0);
                                }
                                let bar_r = Rect::from_min_size(
                                    Pos2::new(rect.left() + 6.0, img_r.bottom() - 8.0),
                                    Vec2::new(rect.width() - 12.0, 4.0),
                                );
                                progress_bar_slim(ui, bar_r, entry.progress_ratio(), pal.accent);

                                p.with_clip_rect(rect.shrink(4.0)).text(
                                    Pos2::new(rect.left() + 6.0, rect.bottom() - 30.0),
                                    egui::Align2::LEFT_CENTER,
                                    &entry.item.name,
                                    FontId::proportional(11.5),
                                    pal.text_primary,
                                );
                                if !entry.subtitle_label.is_empty() {
                                    p.with_clip_rect(rect.shrink(4.0)).text(
                                        Pos2::new(rect.left() + 6.0, rect.bottom() - 14.0),
                                        egui::Align2::LEFT_CENTER,
                                        &entry.subtitle_label,
                                        FontId::proportional(10.5),
                                        pal.accent,
                                    );
                                }
                                if resp.clicked() {
                                    open_item = Some(entry.item.clone());
                                }
                                resp.context_menu(|ui| {
                                    if ui.button("✕ Remover de Continuar Assistindo").clicked() {
                                        remove_continue =
                                            Some((entry.item.stream_id.clone(), entry.item.stream_type));
                                        ui.close_menu();
                                    }
                                });
                            }
                        });
                    });
                ui.add_space(6.0);
                ui.separator();
            }

            // Sort bar
            ui.horizontal(|ui| {
                let count = if stream_type == StreamType::Vod {
                    app.vod_streams.len()
                } else {
                    app.series_streams.len()
                };
                ui.label(
                    RichText::new(format!("{count} títulos"))
                        .size(12.5)
                        .color(pal.text_muted),
                );
                let sort_lbl = format!("↕ {}", app.config.data.settings.sort_mode.label());
                if ui.small_button(sort_lbl).clicked() {
                    app.config.data.settings.sort_mode = app.config.data.settings.sort_mode.next();
                    app.config.save();
                    app.reload_catalog_lists();
                }
            });
            ui.add_space(4.0);

            let items = if stream_type == StreamType::Vod {
                app.vod_streams.clone()
            } else {
                app.series_streams.clone()
            };
            if let Some(clicked) = render_virtual_poster_grid(app, ui, pal, &items, stream_type.as_str()) {
                open_item = Some(clicked);
            }
        });
    });

    if let Some(cid) = select_cat {
        if stream_type == StreamType::Vod {
            app.selected_vod_cat = cid;
        } else {
            app.selected_series_cat = cid;
        }
        app.reload_catalog_lists();
    }
    if let Some(cid) = toggle_pin {
        app.db.toggle_pin_category(&cid, stream_type);
        app.reload_catalog_lists();
    }
    if let Some(cid) = toggle_hide {
        app.db.toggle_hide_category(&cid, stream_type);
        app.reload_catalog_lists();
    }
    if let Some((sid, st)) = remove_continue {
        app.db.remove_watch_history(&sid, st);
    }
    if let Some(item) = open_item {
        app.open_catalog_item(item);
    }
}

pub fn render_favorites_or_continue(
    app: &mut WelingtonIptvApp,
    ui: &mut Ui,
    pal: ThemePalette,
    is_continue: bool,
) {
    if is_continue {
        ui.label(RichText::new("⏯ Continuar Assistindo").heading().strong().color(pal.text_primary));
        ui.separator();
        let entries = app
            .db
            .get_continue_watching(None, app.should_hide_adult(), 60);
        if entries.is_empty() {
            ui.add_space(36.0);
            ui.label(RichText::new("Nenhum filme ou série em andamento.").color(pal.text_muted));
            return;
        }
        let items: Vec<StreamItem> = entries.iter().map(|e| e.item.clone()).collect();
        if let Some(clicked) = render_virtual_poster_grid(app, ui, pal, &items, "continue_full") {
            app.open_catalog_item(clicked);
        }
    } else {
        ui.label(RichText::new("★ Meus Favoritos").heading().strong().color(pal.text_primary));
        ui.separator();
        let favs = app.db.get_favorites(app.should_hide_adult());
        if favs.is_empty() {
            ui.add_space(36.0);
            ui.label(RichText::new("Nenhum favorito ainda. Clique com o botão direito em qualquer canal ou abra um título para favoritar.").color(pal.text_muted));
            return;
        }
        if let Some(clicked) = render_virtual_poster_grid(app, ui, pal, &favs, "favorites_grid") {
            app.open_catalog_item(clicked);
        }
    }
}

pub fn render_global_search_results(app: &mut WelingtonIptvApp, ui: &mut Ui, pal: ThemePalette) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!(
                "🔍 Resultados Globais para \"{}\" ({} encontrados)",
                app.global_search_query,
                app.global_search_results.len()
            ))
            .heading()
            .strong()
            .color(pal.text_primary),
        );
    });
    ui.separator();
    let results = app.global_search_results.clone();
    if results.is_empty() {
        ui.add_space(30.0);
        ui.label(RichText::new("Nenhum resultado encontrado em TV, Filmes ou Séries.").color(pal.text_muted));
        return;
    }
    if let Some(clicked) = render_virtual_poster_grid(app, ui, pal, &results, "global_search_grid") {
        app.open_catalog_item(clicked);
    }
}

fn render_virtual_poster_grid(
    app: &mut WelingtonIptvApp,
    ui: &mut Ui,
    pal: ThemePalette,
    items: &[StreamItem],
    salt: &str,
) -> Option<StreamItem> {
    if items.is_empty() {
        ui.add_space(30.0);
        ui.label(RichText::new("Nenhum item nesta lista.").color(pal.text_muted));
        return None;
    }

    let card_w = 152.0f32;
    let card_h = 242.0f32;
    let spacing = 10.0f32;
    let avail_w = ui.available_width().max(card_w + 10.0);
    let cols = ((avail_w + spacing) / (card_w + spacing)).floor().max(1.0) as usize;
    let total_rows = items.len().div_ceil(cols);

    let mut clicked_item: Option<StreamItem> = None;

    egui::ScrollArea::vertical()
        .id_salt(("poster_grid", salt))
        .auto_shrink([false, false])
        .show_rows(ui, card_h + spacing, total_rows, |ui, row_range| {
            for row in row_range {
                ui.horizontal(|ui| {
                    let start = row * cols;
                    let end = (start + cols).min(items.len());
                    for item in &items[start..end] {
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                        let p = ui.painter();
                        p.rect_filled(
                            rect,
                            Rounding::same(10.0),
                            if resp.hovered() { pal.bg_card_hover } else { pal.bg_card },
                        );
                        if resp.hovered() {
                            p.rect_stroke(rect, Rounding::same(10.0), Stroke::new(1.5_f32, pal.accent));
                        }

                        let img_rect = Rect::from_min_size(rect.min, Vec2::new(card_w, 196.0));
                        if let Some(tex) = app.artwork.get_or_request(
                            &item.key(),
                            &item.icon_url,
                            &item.name,
                            item.stream_type,
                            260,
                        ) {
                            p.image(
                                tex.id(),
                                img_rect,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else {
                            paint_monogram(ui, img_rect, &item.name, item.stream_type != StreamType::Live, 10.0);
                        }

                        // Type badge top-left
                        let type_pill = Rect::from_min_size(
                            Pos2::new(rect.left() + 6.0, rect.top() + 6.0),
                            Vec2::new(48.0, 18.0),
                        );
                        p.rect_filled(type_pill, Rounding::same(4.0), Color32::from_rgba_unmultiplied(8, 14, 28, 200));
                        p.text(
                            type_pill.center(),
                            egui::Align2::CENTER_CENTER,
                            item.stream_type.label_pt(),
                            FontId::proportional(10.0),
                            pal.accent,
                        );

                        // Rating or Favorite badge top-right
                        if item.is_favorite {
                            p.text(
                                Pos2::new(rect.right() - 14.0, rect.top() + 14.0),
                                egui::Align2::CENTER_CENTER,
                                "★",
                                FontId::proportional(15.0),
                                pal.gold,
                            );
                        } else if !item.rating.is_empty() && item.rating != "0" {
                            let r_pill = Rect::from_min_size(
                                Pos2::new(rect.right() - 42.0, rect.top() + 6.0),
                                Vec2::new(36.0, 18.0),
                            );
                            p.rect_filled(r_pill, Rounding::same(4.0), Color32::from_rgba_unmultiplied(8, 14, 28, 205));
                            p.text(
                                r_pill.center(),
                                egui::Align2::CENTER_CENTER,
                                format!("★{}", item.rating.chars().take(3).collect::<String>()),
                                FontId::proportional(10.0),
                                pal.gold,
                            );
                        }

                        // Title at bottom
                        let title_r = Rect::from_min_max(
                            Pos2::new(rect.left() + 6.0, img_rect.bottom() + 4.0),
                            Pos2::new(rect.right() - 6.0, rect.bottom() - 4.0),
                        );
                        p.with_clip_rect(title_r).text(
                            Pos2::new(title_r.left(), title_r.center().y),
                            egui::Align2::LEFT_CENTER,
                            &item.name,
                            FontId::proportional(12.0),
                            pal.text_primary,
                        );

                        if resp.clicked() {
                            clicked_item = Some(item.clone());
                        }
                    }
                });
            }
        });

    clicked_item
}
