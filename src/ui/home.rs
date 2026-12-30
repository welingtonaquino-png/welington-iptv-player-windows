use crate::catalog::{normalize_search_text, split_channel_quality};
use crate::model::{fmt_hhmm, QualityFilter, StreamItem, StreamType};
use crate::ui::theme::{
    paint_monogram, progress_bar_slim, quality_badge, quality_badge_colors, short_codec_label,
    ThemePalette,
};
use crate::ui::{MainTab, WelingtonIptvApp};
use chrono::Utc;
use egui::{
    Align2, Color32, CursorIcon, FontId, Id, Pos2, Rect, RichText, Rounding, Sense, Stroke, Ui,
    Vec2,
};

/// Draws a sleek desktop sidebar category row (single-line truncated name + right-aligned count + active accent bar).
fn sidebar_category_row(
    ui: &mut Ui,
    id_salt: (&str, &str),
    label: &str,
    count: Option<usize>,
    selected: bool,
    pal: ThemePalette,
) -> egui::Response {
    let w = (ui.available_width() - 2.0).max(110.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::hover());
    let resp = ui
        .interact(rect, ui.make_persistent_id(id_salt), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);

    let bg = if selected {
        pal.accent_soft
    } else if resp.hovered() {
        Color32::from_rgba_unmultiplied(255, 255, 255, 12)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, Rounding::same(6.0), bg);
    if selected {
        let bar = Rect::from_min_size(
            Pos2::new(rect.left() + 1.0, rect.top() + 5.0),
            Vec2::new(3.0, rect.height() - 10.0),
        );
        ui.painter().rect_filled(bar, Rounding::same(2.0), pal.accent);
    }

    let count_w = if count.is_some() { 44.0 } else { 8.0 };
    let text_clip = Rect::from_min_max(
        Pos2::new(rect.left() + 10.0, rect.top()),
        Pos2::new((rect.right() - count_w).max(rect.left() + 30.0), rect.bottom()),
    );
    ui.painter().with_clip_rect(text_clip).text(
        Pos2::new(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(if selected { 13.0 } else { 12.6 }),
        if selected { Color32::WHITE } else { pal.text_secondary },
    );

    if let Some(n) = count {
        ui.painter().text(
            Pos2::new(rect.right() - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            format!("{n}"),
            FontId::monospace(10.8),
            if selected { pal.accent } else { pal.text_muted },
        );
    }

    resp
}

pub fn render_top_nav(app: &mut WelingtonIptvApp, ui: &mut Ui, pal: ThemePalette) {
    ui.horizontal(|ui| {
        // Brand logo mark
        ui.label(
            RichText::new("▶ WELINGTON IPTV")
                .strong()
                .size(15.5)
                .color(pal.accent),
        );
        ui.add_space(6.0);

        // Quick Profile dropdown menu
        let prof = app.config.active_profile();
        let prof_badge = if prof.is_kids {
            format!("[Kids] {} ▾", prof.name)
        } else {
            format!("{} ▾", prof.name)
        };
        let active_id = app.config.data.active_profile_id.clone();
        let profiles: Vec<(String, String, bool)> = app
            .config
            .data
            .profiles
            .iter()
            .map(|p| (p.id.clone(), p.name.clone(), p.is_kids))
            .collect();
        let mut switch_to: Option<String> = None;

        ui.menu_button(RichText::new(prof_badge).size(12.8).color(pal.text_primary), |ui| {
            ui.set_min_width(215.0);
            ui.label(RichText::new("Trocar Perfil").strong().size(12.0).color(pal.text_muted));
            for (pid, pname, is_kids) in &profiles {
                let mark = if *pid == active_id { "✓ " } else { "   " };
                let lbl = if *is_kids {
                    format!("{mark}{pname} (Kids)")
                } else {
                    format!("{mark}{pname}")
                };
                if ui.button(lbl).clicked() {
                    if *pid != active_id {
                        switch_to = Some(pid.clone());
                    }
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui.button("+ Novo Perfil Isolado...").clicked() {
                app.show_new_profile_dialog = true;
                ui.close_menu();
            }
            if ui.button("Trocar Conta / Login").clicked() {
                app.show_login_screen = true;
                ui.close_menu();
            }
            if ui.button("Gerenciar Perfis & Backup...").clicked() {
                app.settings_tab = crate::ui::settings::SettingsSection::AccountSync;
                app.show_settings_dialog = true;
                ui.close_menu();
            }
        });
        if let Some(pid) = switch_to {
            app.switch_profile(&pid);
        }

        ui.add_space(6.0);

        // Modern Desktop Pill Tabs
        for (idx, (tab, label)) in [
            (MainTab::Live, "Ao Vivo"),
            (MainTab::EpgGuide, "Guia TV"),
            (MainTab::Vod, "Filmes"),
            (MainTab::Series, "Séries"),
            (MainTab::Favorites, "★ Favoritos"),
            (MainTab::ContinueWatching, "▶ Continuar"),
        ]
        .into_iter()
        .enumerate()
        {
            let selected = app.active_tab == tab
                && app.selected_vod_item.is_none()
                && app.selected_series_item.is_none()
                && app.global_search_query.trim().is_empty();

            let btn = egui::Button::new(
                RichText::new(label)
                    .size(13.0)
                    .strong()
                    .color(if selected { Color32::WHITE } else { pal.text_secondary }),
            )
            .fill(if selected { pal.accent_soft } else { Color32::TRANSPARENT })
            .stroke(if selected {
                Stroke::new(1.0_f32, pal.accent)
            } else {
                Stroke::NONE
            })
            .rounding(Rounding::same(8.0));

            if ui
                .add(btn)
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(format!("Atalho: Ctrl+{}", idx + 1))
                .clicked()
            {
                app.select_main_tab(tab);
            }
        }

        ui.add_space(6.0);

        // Global search ("Buscar Tudo", Ctrl+F focuses!)
        let search_id = Id::new("global_search_input");
        let search_resp = ui.add(
            egui::TextEdit::singleline(&mut app.global_search_query)
                .id(search_id)
                .desired_width(175.0)
                .hint_text("Buscar Tudo... (Ctrl+F)"),
        );
        if app.focus_search_requested {
            app.focus_search_requested = false;
            search_resp.request_focus();
        }
        if search_resp.changed() {
            app.selected_vod_item = None;
            app.selected_series_item = None;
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

        // Right utility cluster
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button("Config")
                .on_hover_text("Configurações (janela movível — arraste pela barra de título)")
                .clicked()
            {
                app.show_settings_dialog = true;
            }

            let pip_label = if app.mini_always_on_top {
                "Sair PiP"
            } else {
                "Mini-PiP"
            };
            if ui
                .button(pip_label)
                .on_hover_text("Mini-Player flutuante sem bordas Sempre no Topo (tecla T)")
                .clicked()
            {
                app.toggle_mini_always_on_top(ui.ctx());
            }

            if ui
                .add_enabled(!app.is_syncing, egui::Button::new("Sync"))
                .on_hover_text("Sincronizar catálogo agora")
                .clicked()
            {
                app.trigger_catalog_sync(false);
            }

            // Always-visible Theater Mode exit pill in the Top Nav whenever active!
            if app.theater_mode
                && app.active_tab == MainTab::Live
                && ui
                    .add(
                        egui::Button::new(
                            RichText::new("← Modo Normal (W)")
                                .strong()
                                .size(12.2)
                                .color(Color32::WHITE),
                        )
                        .fill(pal.accent)
                        .rounding(Rounding::same(8.0)),
                    )
                    .on_hover_text("Sair do Modo Teatro e restaurar a visualização em 3 colunas (tecla W)")
                    .clicked()
            {
                app.theater_mode = false;
            }

            if app.is_recording
                && ui
                    .add(
                        egui::Button::new(RichText::new("REC ■").strong().color(Color32::WHITE))
                            .fill(pal.live_red),
                    )
                    .on_hover_text("Gravando DVR — clique para parar")
                    .clicked()
            {
                app.toggle_recording();
            }

            if let Some(acc) = &app.account_info {
                if let Some(days) = acc.days_until_expiry(Utc::now().timestamp()) {
                    if days <= 7 {
                        let txt = if days < 0 {
                            "Conta expirada!".to_string()
                        } else {
                            format!("Vence em {days}d")
                        };
                        ui.label(RichText::new(txt).color(pal.gold).strong().size(12.0));
                    }
                }
            }

            if let Some(upd) = &app.available_update {
                if ui
                    .button(RichText::new(format!("↑ v{}", upd.version)).color(pal.green).strong())
                    .clicked()
                {
                    app.show_update_dialog = true;
                }
            }
        });
    });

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

    let collapsed = app.config.data.settings.categories_collapsed || app.theater_mode;
    let cat_w = if collapsed {
        36.0
    } else {
        app.config
            .data
            .settings
            .cat_panel_width
            .clamp(185.0, (total_w * 0.27).max(210.0))
    };

    let preview_w = if app.theater_mode {
        (total_w * 0.70).clamp(480.0, (total_w - 290.0).max(480.0))
    } else {
        app.config
            .data
            .settings
            .preview_panel_width
            .clamp(330.0, (total_w * 0.52).max(360.0))
    };
    let list_w = (total_w - cat_w - preview_w - 22.0).max(220.0);

    let mut select_cat: Option<String> = None;
    let mut toggle_pin: Option<String> = None;
    let mut toggle_hide: Option<String> = None;
    let mut preview_ch: Option<StreamItem> = None;
    let mut fullscreen_ch: Option<StreamItem> = None;
    let mut fav_ch: Option<StreamItem> = None;
    let mut epg_ch: Option<StreamItem> = None;
    let mut copy_url_ch: Option<StreamItem> = None;
    let mut ext_play_ch: Option<StreamItem> = None;

    ui.horizontal_top(|ui| {
        // ===== ZONE 1: Sleek Desktop Sidebar for Categories =====
        ui.allocate_ui_with_layout(
            Vec2::new(cat_w, total_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                if collapsed {
                    egui::Frame::none()
                        .fill(pal.bg_panel)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(egui::Margin::symmetric(3.0, 6.0))
                        .show(ui, |ui| {
                            if ui
                                .add_sized(Vec2::new(28.0, 28.0), egui::Button::new("▶"))
                                .on_hover_text(if app.theater_mode {
                                    "Voltar ao Modo Normal e exibir categorias (W)"
                                } else {
                                    "Expandir barra de categorias"
                                })
                                .clicked()
                            {
                                app.theater_mode = false;
                                app.config.data.settings.categories_collapsed = false;
                                app.config.save();
                            }
                        });
                } else {
                    egui::Frame::none()
                        .fill(pal.bg_panel)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(egui::Margin::same(8.0))
                        .show(ui, |ui| {
                            ui.set_min_height((total_h - 18.0).max(120.0));
                            let inner_cat_w = (cat_w - 18.0).max(140.0);
                            ui.set_width(inner_cat_w);

                            ui.horizontal(|ui| {
                                if ui
                                    .small_button("◀")
                                    .on_hover_text("Recolher barra de categorias")
                                    .clicked()
                                {
                                    app.config.data.settings.categories_collapsed = true;
                                    app.config.save();
                                }
                                ui.label(
                                    RichText::new("CATEGORIAS")
                                        .strong()
                                        .size(11.0)
                                        .color(pal.text_muted),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui
                                        .checkbox(&mut app.show_hidden_categories, "Ocultas")
                                        .changed()
                                    {
                                        app.reload_catalog_lists();
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut app.cat_filter_query)
                                    .desired_width(inner_cat_w)
                                    .hint_text("Filtrar categoria..."),
                            );
                            ui.add_space(6.0);
                            let cat_q = normalize_search_text(&app.cat_filter_query);

                            egui::ScrollArea::vertical()
                                .id_salt("live_cats_scroll")
                                .max_height((total_h - 92.0).max(120.0))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    if cat_q.is_empty() {
                                        if sidebar_category_row(
                                            ui,
                                            ("live_cat", "ALL"),
                                            "Todos os Canais",
                                            Some(app.live_total_count),
                                            app.selected_live_cat == "ALL",
                                            pal,
                                        )
                                        .clicked()
                                        {
                                            select_cat = Some("ALL".to_string());
                                        }
                                        if sidebar_category_row(
                                            ui,
                                            ("live_cat", "RECENTS"),
                                            "Recentes (Últimos 10)",
                                            None,
                                            app.selected_live_cat == "RECENTS",
                                            pal,
                                        )
                                        .clicked()
                                        {
                                            select_cat = Some("RECENTS".to_string());
                                        }
                                        ui.add_space(4.0);
                                        ui.separator();
                                        ui.add_space(4.0);
                                    }

                                    for cat in &app.live_categories {
                                        if !cat_q.is_empty()
                                            && !normalize_search_text(&cat.name).contains(&cat_q)
                                        {
                                            continue;
                                        }
                                        let prefix = if cat.is_pinned {
                                            "★ "
                                        } else if cat.is_hidden {
                                            "[Oculta] "
                                        } else {
                                            ""
                                        };
                                        let label = format!("{prefix}{}", cat.name);
                                        let resp = sidebar_category_row(
                                            ui,
                                            ("live_cat", &cat.id),
                                            &label,
                                            Some(cat.item_count),
                                            app.selected_live_cat == cat.id,
                                            pal,
                                        );
                                        if resp.clicked() {
                                            select_cat = Some(cat.id.clone());
                                        }
                                        resp.context_menu(|ui| {
                                            if ui
                                                .button(if cat.is_pinned {
                                                    "Desafixar do topo"
                                                } else {
                                                    "Fixar no topo"
                                                })
                                                .clicked()
                                            {
                                                toggle_pin = Some(cat.id.clone());
                                                ui.close_menu();
                                            }
                                            if ui
                                                .button(if cat.is_hidden {
                                                    "Reexibir categoria"
                                                } else {
                                                    "Ocultar categoria"
                                                })
                                                .clicked()
                                            {
                                                toggle_hide = Some(cat.id.clone());
                                                ui.close_menu();
                                            }
                                        });
                                    }
                                });
                        });
                }
            },
        );

        // Draggable splitter 1 (Categories | Channels)
        if !collapsed {
            let (spl_r, spl_resp) =
                ui.allocate_exact_size(Vec2::new(6.0, total_h), Sense::click_and_drag());
            let spl_resp = spl_resp.on_hover_cursor(CursorIcon::ResizeHorizontal);
            ui.painter().line_segment(
                [Pos2::new(spl_r.center().x, spl_r.top() + 8.0), Pos2::new(spl_r.center().x, spl_r.bottom() - 8.0)],
                Stroke::new(
                    if spl_resp.hovered() || spl_resp.dragged() { 2.0_f32 } else { 1.0_f32 },
                    if spl_resp.hovered() || spl_resp.dragged() { pal.accent } else { Color32::TRANSPARENT },
                ),
            );
            if spl_resp.dragged() {
                app.config.data.settings.cat_panel_width =
                    (app.config.data.settings.cat_panel_width + spl_resp.drag_delta().x).clamp(185.0, 380.0);
            }
            if spl_resp.drag_stopped() {
                app.config.save();
            }
            if spl_resp.double_clicked() {
                app.config.data.settings.cat_panel_width = 235.0;
                app.config.save();
            }
        } else {
            ui.add_space(4.0);
        }

        // ===== ZONE 2: Modern Segmented Filter Bar + Virtualized Channel Cards =====
        ui.allocate_ui_with_layout(
            Vec2::new(list_w, total_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(list_w);

                // Clean segmented filter bar inside subtle surface
                egui::Frame::none()
                    .fill(pal.bg_panel)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding::same(9.0))
                    .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                    .show(ui, |ui| {
                        ui.set_width((list_w - 18.0).max(180.0));
                        ui.horizontal_wrapped(|ui| {
                            for &qf in QualityFilter::all() {
                                let active = app.config.data.settings.quality_filter == qf;
                                let btn = egui::Button::new(
                                    RichText::new(qf.label())
                                        .size(12.2)
                                        .color(if active { Color32::WHITE } else { pal.text_secondary }),
                                )
                                .fill(if active { pal.accent_soft } else { Color32::TRANSPARENT })
                                .stroke(if active {
                                    Stroke::new(1.0_f32, pal.accent)
                                } else {
                                    Stroke::NONE
                                })
                                .rounding(Rounding::same(6.0));
                                if ui.add(btn).on_hover_cursor(CursorIcon::PointingHand).clicked() {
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
                                .small_button("Afiliadas")
                                .on_hover_text("Escolher afiliada única (Globo, SBT, Record, Band...)")
                                .clicked()
                            {
                                app.show_affiliates_dialog = true;
                            }
                        });
                    });
                ui.add_space(6.0);

                if app.live_streams.is_empty() {
                    ui.add_space(32.0);
                    ui.label(
                        RichText::new("Nenhum canal encontrado com os filtros atuais.")
                            .color(pal.text_muted),
                    );
                } else {
                    let row_h = 58.0_f32;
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
                                let (slot, _) = ui.allocate_exact_size(
                                    Vec2::new((ui.available_width() - 4.0).max(160.0), row_h),
                                    Sense::hover(),
                                );
                                let rect = Rect::from_min_max(
                                    Pos2::new(slot.left(), slot.top() + 2.0),
                                    Pos2::new(slot.right(), slot.bottom() - 2.0),
                                );
                                let resp = ui
                                    .interact(
                                        rect,
                                        ui.make_persistent_id(("live_row", &ch.stream_id, idx)),
                                        Sense::click(),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand);

                                let is_playing = ch.stream_id == active_id;
                                let bg = if is_playing {
                                    pal.bg_selected
                                } else if resp.hovered() {
                                    pal.bg_card_hover
                                } else {
                                    pal.bg_card
                                };
                                ui.painter().rect_filled(rect, Rounding::same(9.0), bg);
                                ui.painter().rect_stroke(
                                    rect,
                                    Rounding::same(9.0),
                                    Stroke::new(
                                        if is_playing { 1.2_f32 } else { 0.8_f32 },
                                        if is_playing { pal.accent } else { pal.border },
                                    ),
                                );
                                if is_playing {
                                    let bar = Rect::from_min_size(
                                        Pos2::new(rect.left() + 1.0, rect.top() + 8.0),
                                        Vec2::new(3.5, rect.height() - 16.0),
                                    );
                                    ui.painter().rect_filled(bar, Rounding::same(2.0), pal.accent);
                                }

                                // Channel number
                                ui.painter().text(
                                    Pos2::new(rect.left() + 12.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    format!("{:03}", idx + 1),
                                    FontId::monospace(11.5),
                                    if is_playing { pal.accent } else { pal.text_muted },
                                );

                                // Soft rounded logo container
                                let logo_rect = Rect::from_min_size(
                                    Pos2::new(rect.left() + 42.0, rect.center().y - 18.0),
                                    Vec2::splat(36.0),
                                );
                                if let Some(tex) = app.artwork.get_or_request(
                                    &ch.key(),
                                    &ch.icon_url,
                                    &ch.name,
                                    StreamType::Live,
                                    96,
                                ) {
                                    ui.painter().rect_filled(
                                        logo_rect,
                                        Rounding::same(7.0),
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                                    );
                                    ui.painter().image(
                                        tex.id(),
                                        logo_rect.shrink(3.0),
                                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                } else {
                                    paint_monogram(ui, logo_rect, &ch.name, false, 7.0);
                                }

                                // Live dot when playing
                                let mut text_left = logo_rect.right() + 10.0;
                                if is_playing {
                                    ui.painter().circle_filled(
                                        Pos2::new(text_left + 4.0, rect.top() + 16.0),
                                        3.8,
                                        pal.live_red,
                                    );
                                    text_left += 13.0;
                                }

                                let (clean_name, q_tag) = split_channel_quality(&ch.name);
                                let title_str = if ch.tv_archive {
                                    format!("↺ {clean_name}")
                                } else {
                                    clean_name
                                };
                                let right_reserve = if q_tag.is_some() { 78.0 } else { 30.0 };
                                let text_clip = Rect::from_min_max(
                                    Pos2::new(text_left, rect.top() + 2.0),
                                    Pos2::new(
                                        (rect.right() - right_reserve).max(text_left + 20.0),
                                        rect.bottom() - 2.0,
                                    ),
                                );
                                ui.painter().with_clip_rect(text_clip).text(
                                    Pos2::new(text_left, rect.top() + 16.0),
                                    Align2::LEFT_CENTER,
                                    title_str,
                                    FontId::proportional(13.2),
                                    Color32::WHITE,
                                );

                                // Live EPG title + slim progress bar on channel card
                                let epg_now = app.current_epg_for_channel(ch).now;
                                let epg_x = logo_rect.right() + 10.0;
                                let epg_w = (rect.right() - right_reserve - epg_x).max(40.0);
                                if let Some(prog) = epg_now {
                                    ui.painter().with_clip_rect(text_clip).text(
                                        Pos2::new(epg_x, rect.top() + 33.0),
                                        Align2::LEFT_CENTER,
                                        format!("{}  •  {}", prog.title, fmt_hhmm(prog.end_ms)),
                                        FontId::proportional(11.2),
                                        pal.text_secondary,
                                    );
                                    let bar_r = Rect::from_min_size(
                                        Pos2::new(epg_x, rect.bottom() - 7.5),
                                        Vec2::new(epg_w.min(180.0), 3.0),
                                    );
                                    progress_bar_slim(ui, bar_r, prog.progress_at(now_ms), pal.accent);
                                } else {
                                    ui.painter().with_clip_rect(text_clip).text(
                                        Pos2::new(epg_x, rect.top() + 35.0),
                                        Align2::LEFT_CENTER,
                                        "Clique 1x: Prévia  •  2x: Tela Cheia",
                                        FontId::proportional(11.0),
                                        pal.text_muted,
                                    );
                                }

                                // Color-coded quality badge (4K gold, FHD cyan, HD green, SD muted slate)
                                if let Some(tag) = q_tag {
                                    let (qbg, qfg) = quality_badge_colors(tag);
                                    let q_rect = Rect::from_min_size(
                                        Pos2::new(rect.right() - 68.0, rect.center().y - 9.0),
                                        Vec2::new(36.0, 18.0),
                                    );
                                    ui.painter().rect_filled(q_rect, Rounding::same(5.0), qbg);
                                    ui.painter().rect_stroke(
                                        q_rect,
                                        Rounding::same(5.0),
                                        Stroke::new(
                                            0.8_f32,
                                            Color32::from_rgba_unmultiplied(qfg.r(), qfg.g(), qfg.b(), 65),
                                        ),
                                    );
                                    ui.painter().text(
                                        q_rect.center(),
                                        Align2::CENTER_CENTER,
                                        tag,
                                        FontId::proportional(10.0),
                                        qfg,
                                    );
                                }
                                if ch.is_favorite {
                                    ui.painter().text(
                                        Pos2::new(rect.right() - 16.0, rect.center().y),
                                        Align2::CENTER_CENTER,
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
                                    if ui.button("Assistir em Tela Cheia (F)").clicked() {
                                        fullscreen_ch = Some(ch.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button("Abrir no Modo Teatro (W)").clicked() {
                                        app.theater_mode = true;
                                        preview_ch = Some(ch.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button("Guia 24h / Catch-up / Lembretes").clicked() {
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
                                    ui.separator();
                                    if ui.button("Copiar URL do Stream").clicked() {
                                        copy_url_ch = Some(ch.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button("Abrir no Player Externo (VLC/MPV)").clicked() {
                                        ext_play_ch = Some(ch.clone());
                                        ui.close_menu();
                                    }
                                });
                            }
                        });
                }
            },
        );

        // Draggable splitter 2 (Channels | Preview)
        if !app.theater_mode {
            let (spl_r, spl_resp) =
                ui.allocate_exact_size(Vec2::new(6.0, total_h), Sense::click_and_drag());
            let spl_resp = spl_resp.on_hover_cursor(CursorIcon::ResizeHorizontal);
            ui.painter().line_segment(
                [Pos2::new(spl_r.center().x, spl_r.top() + 8.0), Pos2::new(spl_r.center().x, spl_r.bottom() - 8.0)],
                Stroke::new(
                    if spl_resp.hovered() || spl_resp.dragged() { 2.0_f32 } else { 1.0_f32 },
                    if spl_resp.hovered() || spl_resp.dragged() { pal.accent } else { Color32::TRANSPARENT },
                ),
            );
            if spl_resp.dragged() {
                app.config.data.settings.preview_panel_width =
                    (app.config.data.settings.preview_panel_width - spl_resp.drag_delta().x)
                        .clamp(330.0, (total_w * 0.54).max(360.0));
            }
            if spl_resp.drag_stopped() {
                app.config.save();
            }
            if spl_resp.double_clicked() {
                app.config.data.settings.preview_panel_width = 450.0;
                app.config.save();
            }
        } else {
            ui.add_space(6.0);
        }

        // ===== ZONE 3: Sleek Mini-Player / Theater GPU Preview + Clean Controls + EPG Card =====
        let inner_w = (preview_w - 10.0).max(280.0);
        ui.allocate_ui_with_layout(
            Vec2::new(preview_w, total_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(inner_w);
                let max_video_h = if app.theater_mode {
                    (total_h - 140.0).max(240.0).min(total_h * 0.68)
                } else {
                    total_h * 0.45
                };
                let video_h = (inner_w * 9.0 / 16.0).min(max_video_h).max(168.0);
                let (video_rect, video_resp) =
                    ui.allocate_exact_size(Vec2::new(inner_w, video_h), Sense::click());
                ui.painter().rect_filled(video_rect, Rounding::same(10.0), Color32::BLACK);

                if app.playback.is_some() && app.mpv.is_available() {
                    app.mpv.paint_video_in_rect(ui, video_rect);
                } else {
                    ui.painter().text(
                        video_rect.center(),
                        Align2::CENTER_CENTER,
                        if app.mpv.is_available() {
                            "Selecione um canal para assistir"
                        } else {
                            "libmpv-2.dll não encontrada"
                        },
                        FontId::proportional(13.5),
                        pal.text_muted,
                    );
                }

                // Compact short-codec resolution badge overlaid cleanly at top-right of video (NEVER clips!)
                if app.playback.is_some() && app.stats.width > 0 && app.stats.height > 0 {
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
                    let badge_txt = format!("{}p{fps_s}{c_s}", app.stats.height);
                    let badge_w = (badge_txt.len() as f32 * 6.4 + 14.0).clamp(58.0, inner_w - 16.0);
                    let badge_r = Rect::from_min_size(
                        Pos2::new(video_rect.right() - badge_w - 8.0, video_rect.top() + 8.0),
                        Vec2::new(badge_w, 20.0),
                    );
                    ui.painter().rect_filled(
                        badge_r,
                        Rounding::same(5.0),
                        Color32::from_rgba_unmultiplied(6, 10, 18, 178),
                    );
                    ui.painter().text(
                        badge_r.center(),
                        Align2::CENTER_CENTER,
                        badge_txt,
                        FontId::monospace(10.5),
                        pal.green,
                    );
                }
                ui.painter().rect_stroke(
                    video_rect,
                    Rounding::same(10.0),
                    Stroke::new(1.0_f32, pal.border),
                );

                if video_resp.double_clicked() && app.playback.is_some() {
                    app.toggle_os_fullscreen(ui.ctx());
                }
                // Mouse wheel over preview video adjusts volume directly
                if video_resp.hovered() && app.playback.is_some() {
                    let sy = ui.input(|i| i.raw_scroll_delta.y);
                    if sy.abs() > 1.0 {
                        app.adjust_volume(if sy > 0.0 { 5.0 } else { -5.0 });
                    }
                }

                ui.add_space(6.0);

                // Always-visible Control Strip directly under the video (no scrolling required, including Exit Theater!)
                egui::Frame::none()
                    .fill(pal.bg_panel)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding::same(9.0))
                    .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                    .show(ui, |ui| {
                        ui.set_width((inner_w - 18.0).max(240.0));
                        ui.horizontal(|ui| {
                            if app.playback.is_some() {
                                let play_lbl = if app.stats.paused { "▶" } else { "||" };
                                if ui
                                    .small_button(play_lbl)
                                    .on_hover_text("Play / Pausar (Espaço)")
                                    .clicked()
                                {
                                    app.mpv.toggle_pause();
                                }
                                let muted = app.config.data.settings.muted
                                    || app.config.data.settings.volume <= 0.1;
                                if ui
                                    .small_button(if muted { "Mudo" } else { "Som" })
                                    .on_hover_text("Mutar (M)")
                                    .clicked()
                                {
                                    app.toggle_mute();
                                }
                                let mut vol = app.config.data.settings.volume;
                                if ui
                                    .add_sized(
                                        Vec2::new(78.0, 16.0),
                                        egui::Slider::new(&mut vol, 0.0..=150.0).show_value(false),
                                    )
                                    .changed()
                                {
                                    app.set_volume(vol);
                                }
                                ui.label(
                                    RichText::new(format!("{:.0}%", app.config.data.settings.volume))
                                        .size(11.0)
                                        .color(pal.text_muted),
                                );
                            }

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if app.playback.is_some()
                                    && ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Tela Cheia")
                                                    .strong()
                                                    .size(12.0)
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(pal.accent)
                                            .rounding(Rounding::same(6.0)),
                                        )
                                        .on_hover_text("Expandir para Tela Cheia (F ou clique duplo no vídeo)")
                                        .clicked()
                                {
                                    app.toggle_os_fullscreen(ui.ctx());
                                }

                                let theater_btn = if app.theater_mode {
                                    egui::Button::new(
                                        RichText::new("← Modo Normal (W)")
                                            .strong()
                                            .size(12.0)
                                            .color(Color32::WHITE),
                                    )
                                    .fill(pal.accent_soft)
                                    .stroke(Stroke::new(1.0_f32, pal.accent))
                                    .rounding(Rounding::same(6.0))
                                } else {
                                    egui::Button::new(RichText::new("Teatro (W)").size(12.0))
                                        .rounding(Rounding::same(6.0))
                                };
                                if ui
                                    .add(theater_btn)
                                    .on_hover_text("Alternar Modo Teatro / Modo Normal (tecla W)")
                                    .clicked()
                                {
                                    app.theater_mode = !app.theater_mode;
                                }
                            });
                        });
                    });

                ui.add_space(6.0);

                // Scrollable EPG Info Card & Clean Actions
                egui::ScrollArea::vertical()
                    .id_salt("live_preview_info_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width((inner_w - 6.0).max(240.0));
                        if let Some(pb) = app.playback.clone() {
                            let ch = &pb.item;
                            let (clean_name, qtag) = split_channel_quality(&ch.name);

                            egui::Frame::none()
                                .fill(pal.bg_card)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(10.0))
                                .inner_margin(egui::Margin::same(12.0))
                                .show(ui, |ui| {
                                    ui.set_width((inner_w - 32.0).max(210.0));

                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            RichText::new(&clean_name)
                                                .strong()
                                                .size(15.5)
                                                .color(Color32::WHITE),
                                        );
                                        if let Some(t) = qtag {
                                            quality_badge(ui, t);
                                        }
                                        if ch.tv_archive {
                                            ui.label(
                                                RichText::new("↺ Catch-up")
                                                    .color(pal.accent)
                                                    .size(11.5),
                                            );
                                        }
                                    });

                                    if let Some(status) = &pb.status_banner {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(status).color(pal.gold).size(12.0),
                                            )
                                            .wrap(),
                                        );
                                    }

                                    ui.add_space(6.0);
                                    let epg = app.current_epg_for_channel(ch);
                                    let now_ms = Utc::now().timestamp_millis();
                                    if let Some(now_p) = &epg.now {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&now_p.title)
                                                    .strong()
                                                    .size(13.8)
                                                    .color(pal.accent),
                                            )
                                            .wrap(),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "AGORA  •  {}",
                                                now_p.time_range_str()
                                            ))
                                            .size(11.5)
                                            .color(pal.text_muted),
                                        );
                                        ui.add_space(4.0);
                                        let (bar_r, _) = ui.allocate_exact_size(
                                            Vec2::new((inner_w - 42.0).max(160.0), 4.5),
                                            Sense::hover(),
                                        );
                                        progress_bar_slim(ui, bar_r, now_p.progress_at(now_ms), pal.accent);
                                        if !now_p.description.is_empty() {
                                            ui.add_space(6.0);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&now_p.description)
                                                        .size(12.0)
                                                        .color(pal.text_secondary),
                                                )
                                                .wrap(),
                                            );
                                        }
                                    } else {
                                        ui.label(
                                            RichText::new("Sem programação no guia no momento.")
                                                .size(12.0)
                                                .color(pal.text_muted),
                                        );
                                    }
                                    if let Some(next_p) = &epg.next {
                                        ui.add_space(6.0);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!(
                                                    "A SEGUIR ({})  •  {}",
                                                    fmt_hhmm(next_p.start_ms),
                                                    next_p.title
                                                ))
                                                .size(12.0)
                                                .color(pal.text_secondary),
                                            )
                                            .wrap(),
                                        );
                                    }

                                    ui.add_space(10.0);
                                    ui.separator();
                                    ui.add_space(6.0);

                                    // Clean 4-item action bar (no 9-button clutter!)
                                    ui.horizontal_wrapped(|ui| {
                                        if ui.button("Guia 24h / Replay").clicked() {
                                            epg_ch = Some(ch.clone());
                                        }
                                        if ui
                                            .button(if ch.is_favorite {
                                                "★ Favorito"
                                            } else {
                                                "☆ Favoritar"
                                            })
                                            .clicked()
                                        {
                                            fav_ch = Some(ch.clone());
                                        }
                                        if ui
                                            .button(if app.is_recording {
                                                "Parar REC ■"
                                            } else {
                                                "Gravar DVR"
                                            })
                                            .clicked()
                                        {
                                            app.toggle_recording();
                                        }
                                        ui.menu_button("Mais ▾", |ui| {
                                            ui.set_min_width(190.0);
                                            if ui.button("Captura de Tela (F12)").clicked() {
                                                app.take_screenshot();
                                                ui.close_menu();
                                            }
                                            let proto = if pb.using_hls {
                                                "Trocar para MPEG-TS (.ts)"
                                            } else {
                                                "Trocar para HLS (.m3u8)"
                                            };
                                            if ui.button(proto).clicked() {
                                                app.toggle_live_protocol();
                                                ui.close_menu();
                                            }
                                            if ui.button("Reconectar Stream (R)").clicked() {
                                                app.manual_reconnect();
                                                ui.close_menu();
                                            }
                                            if ui.button("Abrir no Player Externo").clicked() {
                                                ext_play_ch = Some(ch.clone());
                                                ui.close_menu();
                                            }
                                            ui.separator();
                                            if ui.button("Parar Reprodução").clicked() {
                                                app.stop_playback();
                                                ui.close_menu();
                                            }
                                        });
                                    });
                                });
                        } else {
                            egui::Frame::none()
                                .fill(pal.bg_card)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(10.0))
                                .inner_margin(egui::Margin::same(12.0))
                                .show(ui, |ui| {
                                    ui.set_width((inner_w - 32.0).max(210.0));
                                    ui.label(
                                        RichText::new("Atalhos Rápidos no Windows")
                                            .strong()
                                            .color(pal.text_primary),
                                    );
                                    ui.add_space(4.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(
                                                "• Clique 1x: Prévia  |  2x ou F: Tela Cheia\n\
                                                 • W: Alternar Modo Teatro / Modo Normal\n\
                                                 • ◀ (no player ao vivo): Mini-Guia SKY com EPG\n\
                                                 • T: Mini-Player PiP sem bordas (arrastável)\n\
                                                 • Roda do mouse no vídeo: Volume  |  M: Mudo\n\
                                                 • Ctrl+F: Busca Global  |  Ctrl+1..6: Abas\n\
                                                 • F12: Print  |  Arraste .srt ou .m3u na janela",
                                            )
                                            .size(12.0)
                                            .color(pal.text_muted),
                                        )
                                        .wrap(),
                                    );
                                });
                        }
                    });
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
        app.play_live_channel(ch, false);
        app.open_player_view(ui.ctx(), true);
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
    if let Some(ch) = copy_url_ch {
        let u = app
            .config
            .active_credentials()
            .build_stream_url(&ch, app.config.data.settings.prefer_hls_live);
        ui.output_mut(|o| o.copied_text = u);
        app.show_toast("URL do stream copiada!");
    }
    if let Some(ch) = ext_play_ch {
        let u = app
            .config
            .active_credentials()
            .build_stream_url(&ch, app.config.data.settings.prefer_hls_live);
        app.launch_external_player(&u);
    }
}

/// Movies or Series tab with Continue Watching inline shelf + Category sidebar + reliable Virtual Poster Grid.
pub fn render_poster_catalog(
    app: &mut WelingtonIptvApp,
    ui: &mut Ui,
    pal: ThemePalette,
    stream_type: StreamType,
) {
    let total_w = ui.available_width();
    let total_h = ui.available_height();
    let cat_w = if app.config.data.settings.categories_collapsed {
        36.0
    } else {
        app.config
            .data
            .settings
            .cat_panel_width
            .clamp(185.0, (total_w * 0.26).max(210.0))
    };
    let right_w = (total_w - cat_w - 14.0).max(280.0);

    let mut select_cat: Option<String> = None;
    let mut toggle_pin: Option<String> = None;
    let mut toggle_hide: Option<String> = None;
    let mut open_item: Option<StreamItem> = None;
    let mut remove_continue: Option<(String, StreamType)> = None;

    ui.horizontal_top(|ui| {
        // Sleek Desktop Categories sidebar
        ui.allocate_ui_with_layout(
            Vec2::new(cat_w, total_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                if app.config.data.settings.categories_collapsed {
                    egui::Frame::none()
                        .fill(pal.bg_panel)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(egui::Margin::symmetric(3.0, 6.0))
                        .show(ui, |ui| {
                            if ui
                                .add_sized(Vec2::new(28.0, 28.0), egui::Button::new("▶"))
                                .on_hover_text("Expandir categorias")
                                .clicked()
                            {
                                app.config.data.settings.categories_collapsed = false;
                                app.config.save();
                            }
                        });
                } else {
                    egui::Frame::none()
                        .fill(pal.bg_panel)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(egui::Margin::same(8.0))
                        .show(ui, |ui| {
                            ui.set_min_height((total_h - 18.0).max(120.0));
                            let inner_cat_w = (cat_w - 18.0).max(140.0);
                            ui.set_width(inner_cat_w);

                            ui.horizontal(|ui| {
                                if ui.small_button("◀").on_hover_text("Recolher categorias").clicked() {
                                    app.config.data.settings.categories_collapsed = true;
                                    app.config.save();
                                }
                                ui.label(
                                    RichText::new("CATEGORIAS")
                                        .strong()
                                        .size(11.0)
                                        .color(pal.text_muted),
                                );
                            });
                            ui.add_space(4.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut app.cat_filter_query)
                                    .desired_width(inner_cat_w)
                                    .hint_text("Filtrar categoria..."),
                            );
                            ui.add_space(6.0);
                            let cat_q = normalize_search_text(&app.cat_filter_query);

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
                                .max_height((total_h - 92.0).max(120.0))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    if cat_q.is_empty() {
                                        if sidebar_category_row(
                                            ui,
                                            (stream_type.as_str(), "ALL"),
                                            "Todas as Categorias",
                                            None,
                                            active_cat == "ALL",
                                            pal,
                                        )
                                        .clicked()
                                        {
                                            select_cat = Some("ALL".to_string());
                                        }
                                        ui.add_space(4.0);
                                        ui.separator();
                                        ui.add_space(4.0);
                                    }
                                    for cat in cats {
                                        if !cat_q.is_empty()
                                            && !normalize_search_text(&cat.name).contains(&cat_q)
                                        {
                                            continue;
                                        }
                                        let prefix = if cat.is_pinned { "★ " } else { "" };
                                        let label = format!("{prefix}{}", cat.name);
                                        let resp = sidebar_category_row(
                                            ui,
                                            (stream_type.as_str(), &cat.id),
                                            &label,
                                            Some(cat.item_count),
                                            active_cat == &cat.id,
                                            pal,
                                        );
                                        if resp.clicked() {
                                            select_cat = Some(cat.id.clone());
                                        }
                                        resp.context_menu(|ui| {
                                            if ui
                                                .button(if cat.is_pinned { "Desafixar" } else { "Fixar no topo" })
                                                .clicked()
                                            {
                                                toggle_pin = Some(cat.id.clone());
                                                ui.close_menu();
                                            }
                                            if ui.button("Ocultar").clicked() {
                                                toggle_hide = Some(cat.id.clone());
                                                ui.close_menu();
                                            }
                                        });
                                    }
                                });
                        });
                }
            },
        );

        ui.add_space(8.0);

        // Main right pane with EXACT allocated dimensions so clicks & scrolling never drift!
        ui.allocate_ui_with_layout(
            Vec2::new(right_w, total_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                // Inline Continue Watching shelf
                let shelf = app
                    .db
                    .get_continue_watching(Some(stream_type), app.should_hide_adult(), 16);
                if !shelf.is_empty() {
                    ui.label(
                        RichText::new(if stream_type == StreamType::Vod {
                            "▶ Continuar Assistindo — Filmes"
                        } else {
                            "▶ Continuar Assistindo — Séries"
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
                                    let (rect, _) =
                                        ui.allocate_exact_size(Vec2::new(136.0, 206.0), Sense::hover());
                                    let resp = ui
                                        .interact(
                                            rect,
                                            ui.make_persistent_id(("shelf_item", entry.item.key())),
                                            Sense::click(),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand);
                                    let p = ui.painter();
                                    p.rect_filled(
                                        rect,
                                        Rounding::same(8.0),
                                        if resp.hovered() { pal.bg_card_hover } else { pal.bg_card },
                                    );
                                    let img_r = Rect::from_min_size(rect.min, Vec2::new(136.0, 158.0));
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
                                        Pos2::new(rect.left() + 6.0, rect.bottom() - 28.0),
                                        egui::Align2::LEFT_CENTER,
                                        &entry.item.name,
                                        FontId::proportional(11.5),
                                        pal.text_primary,
                                    );
                                    if !entry.subtitle_label.is_empty() {
                                        p.with_clip_rect(rect.shrink(4.0)).text(
                                            Pos2::new(rect.left() + 6.0, rect.bottom() - 13.0),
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
                                            remove_continue = Some((
                                                entry.item.stream_id.clone(),
                                                entry.item.stream_type,
                                            ));
                                            ui.close_menu();
                                        }
                                    });
                                }
                            });
                        });
                    ui.add_space(6.0);
                    ui.separator();
                }

                // Filter & Sort Toolbar for this tab
                let mut filtered_items = if stream_type == StreamType::Vod {
                    app.vod_streams.clone()
                } else {
                    app.series_streams.clone()
                };
                let tab_q = normalize_search_text(&app.tab_filter_query);
                if !tab_q.is_empty() {
                    filtered_items.retain(|i| normalize_search_text(&i.name).contains(&tab_q));
                }

                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.tab_filter_query)
                            .desired_width(220.0)
                            .hint_text(if stream_type == StreamType::Vod {
                                "Filtrar filmes nesta aba..."
                            } else {
                                "Filtrar séries nesta aba..."
                            }),
                    );
                    if !app.tab_filter_query.is_empty() && ui.small_button("✕").clicked() {
                        app.tab_filter_query.clear();
                    }
                    ui.label(
                        RichText::new(format!("{} títulos", filtered_items.len()))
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

                if let Some(clicked) =
                    render_virtual_poster_grid(app, ui, pal, &filtered_items, stream_type.as_str())
                {
                    open_item = Some(clicked);
                }
            },
        );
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
        ui.label(RichText::new("▶ Continuar Assistindo").heading().strong().color(pal.text_primary));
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
            ui.label(
                RichText::new(
                    "Nenhum favorito ainda. Clique com o botão direito em qualquer canal ou abra um título para favoritar.",
                )
                .color(pal.text_muted),
            );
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
                "Resultados Globais para \"{}\" ({} encontrados)",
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
    let h_gap = ui.spacing().item_spacing.x;
    let avail_w = (ui.available_width() - 14.0).max(card_w + 8.0);
    let cols = ((avail_w + h_gap) / (card_w + h_gap)).floor().max(1.0) as usize;
    let total_rows = items.len().div_ceil(cols);

    let mut clicked_item: Option<StreamItem> = None;
    let mut toggle_fav_item: Option<StreamItem> = None;

    // Pass exact card_h as row_height_sans_spacing (egui adds item_spacing.y automatically!)
    egui::ScrollArea::vertical()
        .id_salt(("poster_grid", salt))
        .auto_shrink([false, false])
        .show_rows(ui, card_h, total_rows, |ui, row_range| {
            for row in row_range {
                ui.push_id(row, |ui| {
                    ui.horizontal(|ui| {
                        let start = row * cols;
                        let end = (start + cols).min(items.len());
                        for item in &items[start..end] {
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::hover());
                            let resp = ui
                                .interact(
                                    rect,
                                    ui.make_persistent_id(("card", salt, item.stream_type.as_str(), &item.stream_id)),
                                    Sense::click(),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);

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
                                paint_monogram(
                                    ui,
                                    img_rect,
                                    &item.name,
                                    item.stream_type != StreamType::Live,
                                    10.0,
                                );
                            }

                            let type_pill = Rect::from_min_size(
                                Pos2::new(rect.left() + 6.0, rect.top() + 6.0),
                                Vec2::new(48.0, 18.0),
                            );
                            p.rect_filled(
                                type_pill,
                                Rounding::same(4.0),
                                Color32::from_rgba_unmultiplied(8, 14, 28, 200),
                            );
                            p.text(
                                type_pill.center(),
                                egui::Align2::CENTER_CENTER,
                                item.stream_type.label_pt(),
                                FontId::proportional(10.0),
                                pal.accent,
                            );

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
                                p.rect_filled(
                                    r_pill,
                                    Rounding::same(4.0),
                                    Color32::from_rgba_unmultiplied(8, 14, 28, 205),
                                );
                                p.text(
                                    r_pill.center(),
                                    egui::Align2::CENTER_CENTER,
                                    format!("★{}", item.rating.chars().take(3).collect::<String>()),
                                    FontId::proportional(10.0),
                                    pal.gold,
                                );
                            }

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
                            resp.context_menu(|ui| {
                                if ui.button("Abrir").clicked() {
                                    clicked_item = Some(item.clone());
                                    ui.close_menu();
                                }
                                if ui
                                    .button(if item.is_favorite {
                                        "☆ Remover dos Favoritos"
                                    } else {
                                        "★ Adicionar aos Favoritos"
                                    })
                                    .clicked()
                                {
                                    toggle_fav_item = Some(item.clone());
                                    ui.close_menu();
                                }
                            });
                        }
                    });
                });
            }
        });

    if let Some(fav) = toggle_fav_item {
        app.db.toggle_favorite(&fav.stream_id, fav.stream_type);
        app.reload_catalog_lists();
    }

    clicked_item
}
