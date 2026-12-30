use crate::model::{Episode, StreamItem, StreamType};
use crate::ui::theme::{format_duration_ms, paint_monogram, progress_bar_slim, ThemePalette};
use crate::ui::WelingtonIptvApp;
use egui::{Color32, Pos2, Rect, RichText, Rounding, Sense, Stroke, Ui, Vec2};

/// Movie Details view (poster, metadata, synopsis, Play/Resume/Restart, Favorite, Related Movies)
pub fn render_vod_details(app: &mut WelingtonIptvApp, ui: &mut Ui, pal: ThemePalette) {
    let Some(item) = app.selected_vod_item.clone() else {
        return;
    };

    ui.horizontal(|ui| {
        if ui.button("← Voltar (Esc)").clicked() {
            app.selected_vod_item = None;
            app.selected_vod_info = None;
            return;
        }
        ui.label(RichText::new(&item.name).heading().strong().color(pal.text_primary));
    });
    ui.separator();

    let saved_pos = app.db.get_saved_position_ms(&item.stream_id, StreamType::Vod);
    let info = app.selected_vod_info.clone();
    let avail_w = ui.available_width();

    egui::ScrollArea::vertical()
        .id_salt("vod_details_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width((avail_w - 16.0).max(400.0));
            ui.horizontal_top(|ui| {
                // Poster
                let poster_size = Vec2::new(220.0, 325.0);
                let (rect, _) = ui.allocate_exact_size(poster_size, Sense::hover());
                let poster_url = info
                    .as_ref()
                    .map(|i| i.poster_url.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&item.icon_url);
                if let Some(tex) = app.artwork.get_or_request(&item.key(), poster_url, &item.name, StreamType::Vod, 400) {
                    ui.painter().image(
                        tex.id(),
                        rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    paint_monogram(ui, rect, &item.name, true, 12.0);
                }

                ui.add_space(20.0);
                let text_w = (avail_w - 275.0).max(260.0);
                ui.vertical(|ui| {
                    ui.set_width(text_w);
                    ui.add(egui::Label::new(RichText::new(&item.name).size(24.0).strong().color(pal.text_primary)).wrap());
                    ui.add_space(6.0);

                    if let Some(inf) = &info {
                        let mut meta = Vec::new();
                        if !inf.release_date.is_empty() {
                            meta.push(inf.release_date.clone());
                        }
                        if !inf.duration.is_empty() {
                            meta.push(inf.duration.clone());
                        }
                        if !inf.genre.is_empty() {
                            meta.push(inf.genre.clone());
                        }
                        if !inf.rating.is_empty() {
                            meta.push(format!("★ {}", inf.rating));
                        }
                        if !meta.is_empty() {
                            ui.add(egui::Label::new(RichText::new(meta.join("  |  ")).color(pal.accent).strong()).wrap());
                        }
                        ui.add_space(10.0);
                        if !inf.plot.is_empty() {
                            ui.add(egui::Label::new(RichText::new(&inf.plot).color(pal.text_secondary).size(14.5)).wrap());
                        }
                        if !inf.director.is_empty() {
                            ui.add_space(8.0);
                            ui.add(egui::Label::new(RichText::new(format!("Direção: {}", inf.director)).color(pal.text_muted)).wrap());
                        }
                        if !inf.cast.is_empty() {
                            ui.add(egui::Label::new(RichText::new(format!("Elenco: {}", inf.cast)).color(pal.text_muted)).wrap());
                        }
                    } else {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new("Carregando detalhes do filme...").color(pal.text_muted));
                        });
                    }

                    ui.add_space(16.0);
                    ui.horizontal_wrapped(|ui| {
                        let play_label = if saved_pos > 15_000 {
                            format!("▶ Continuar ({})", format_duration_ms(saved_pos))
                        } else {
                            "▶ Assistir Agora".to_string()
                        };
                        if ui
                            .add(
                                egui::Button::new(RichText::new(play_label).strong().color(Color32::WHITE))
                                    .fill(pal.accent)
                                    .min_size(Vec2::new(180.0, 38.0)),
                            )
                            .clicked()
                        {
                            let mut play_item = item.clone();
                            if let Some(inf) = &info {
                                if !inf.container_extension.is_empty() {
                                    play_item.container_extension = inf.container_extension.clone();
                                }
                            }
                            app.play_vod_movie(play_item, saved_pos);
                        }

                        if saved_pos > 15_000 && ui.button("Do Início").clicked() {
                            app.play_vod_movie(item.clone(), 0);
                        }

                        let fav_label = if item.is_favorite {
                            "★ Nos Favoritos"
                        } else {
                            "☆ Favoritar"
                        };
                        if ui.button(fav_label).clicked() {
                            let new_fav = app.db.toggle_favorite(&item.stream_id, StreamType::Vod);
                            if let Some(cur) = &mut app.selected_vod_item {
                                cur.is_favorite = new_fav;
                            }
                            app.reload_catalog_lists();
                        }

                        if ui.button("Abrir no Player Externo").clicked() {
                            let url = app
                                .config
                                .active_credentials()
                                .build_vod_url(&item.stream_id, &item.container_extension);
                            app.launch_external_player(&url);
                        }
                    });
                });
            });

            // Related movies row
            let related = app.db.get_related_vod(&item.category_id, &item.stream_id, app.should_hide_adult(), 12);
            if !related.is_empty() {
                ui.add_space(24.0);
                ui.label(RichText::new("Títulos Relacionados").strong().size(16.0).color(pal.text_primary));
                ui.add_space(8.0);
                let mut open_rel: Option<StreamItem> = None;
                egui::ScrollArea::horizontal().id_salt("vod_related_row").show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for rel in &related {
                            let (card_rect, _) = ui.allocate_exact_size(Vec2::new(132.0, 212.0), Sense::hover());
                            let resp = ui
                                .interact(
                                    card_rect,
                                    ui.make_persistent_id(("vod_rel", &rel.stream_id)),
                                    Sense::click(),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            let p = ui.painter();
                            p.rect_filled(
                                card_rect,
                                Rounding::same(8.0),
                                if resp.hovered() { pal.bg_card_hover } else { pal.bg_card },
                            );
                            let img_r = Rect::from_min_size(card_rect.min, Vec2::new(132.0, 174.0));
                            if let Some(tex) = app.artwork.get_or_request(&rel.key(), &rel.icon_url, &rel.name, StreamType::Vod, 240) {
                                p.image(tex.id(), img_r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                            } else {
                                paint_monogram(ui, img_r, &rel.name, true, 8.0);
                            }
                            p.with_clip_rect(card_rect.shrink(4.0)).text(
                                Pos2::new(card_rect.left() + 6.0, card_rect.bottom() - 18.0),
                                egui::Align2::LEFT_CENTER,
                                &rel.name,
                                egui::FontId::proportional(11.5),
                                pal.text_primary,
                            );
                            if resp.clicked() {
                                open_rel = Some(rel.clone());
                            }
                        }
                    });
                });
                if let Some(r) = open_rel {
                    app.open_vod_details(r);
                }
            }
        });
}

/// Series Hero view (cover, synopsis, season tabs, mark season watched, clickable episode cards, error retry)
pub fn render_series_details(app: &mut WelingtonIptvApp, ui: &mut Ui, pal: ThemePalette) {
    let Some(item) = app.selected_series_item.clone() else {
        return;
    };

    ui.horizontal(|ui| {
        if ui.button("← Voltar (Esc)").clicked() {
            app.selected_series_item = None;
            app.selected_series_info = None;
            app.selected_series_error = None;
            return;
        }
        ui.label(RichText::new(&item.name).heading().strong().color(pal.text_primary));
    });
    ui.separator();

    let info_opt = app.selected_series_info.clone();
    let err_opt = app.selected_series_error.clone();
    let watched_ids = app.db.get_watched_episode_ids(&item.stream_id);
    let ep_progress = app.db.get_episode_progress_map(&item.stream_id);
    let avail_w = ui.available_width();

    egui::ScrollArea::vertical()
        .id_salt("series_details_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let content_w = (avail_w - 18.0).max(420.0);
            ui.set_width(content_w);

            // Hero Header
            ui.horizontal_top(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(200.0, 290.0), Sense::hover());
                let cover = info_opt
                    .as_ref()
                    .map(|i| i.cover_url.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&item.icon_url);
                if let Some(tex) = app.artwork.get_or_request(&item.key(), cover, &item.name, StreamType::Series, 400) {
                    ui.painter().image(
                        tex.id(),
                        rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    paint_monogram(ui, rect, &item.name, true, 12.0);
                }

                ui.add_space(18.0);
                let text_w = (content_w - 236.0).max(240.0);
                ui.vertical(|ui| {
                    ui.set_width(text_w);
                    ui.add(egui::Label::new(RichText::new(&item.name).size(24.0).strong().color(pal.text_primary)).wrap());
                    if let Some(inf) = &info_opt {
                        let mut meta = Vec::new();
                        if !inf.release_date.is_empty() {
                            meta.push(inf.release_date.clone());
                        }
                        if !inf.genre.is_empty() {
                            meta.push(inf.genre.clone());
                        }
                        if !inf.rating.is_empty() {
                            meta.push(format!("★ {}", inf.rating));
                        }
                        if !meta.is_empty() {
                            ui.add(egui::Label::new(RichText::new(meta.join("  |  ")).color(pal.accent).strong()).wrap());
                        }
                        ui.add_space(8.0);
                        if !inf.plot.is_empty() {
                            ui.add(egui::Label::new(RichText::new(&inf.plot).color(pal.text_secondary).size(14.0)).wrap());
                        }
                        ui.add_space(14.0);

                        let target_idx = find_resume_or_next_episode(&inf.episodes, &watched_ids, &ep_progress);
                        ui.horizontal_wrapped(|ui| {
                            if let Some(idx) = target_idx {
                                let ep = &inf.episodes[idx];
                                let has_prog = !watched_ids.is_empty()
                                    || ep_progress.get(&ep.id).copied().unwrap_or(0.0) > 0.0;
                                let verb = if has_prog { "Continuar" } else { "Assistir" };
                                let btn_text = format!("▶ {verb} T{} E{:02}", ep.season, ep.episode_num);
                                if ui
                                    .add(
                                        egui::Button::new(RichText::new(btn_text).strong().color(Color32::WHITE))
                                            .fill(pal.accent)
                                            .min_size(Vec2::new(190.0, 38.0)),
                                    )
                                    .clicked()
                                {
                                    app.play_series_episode(item.clone(), inf.clone(), idx, false);
                                }
                            }

                            let fav_label = if item.is_favorite { "★ Favorito" } else { "☆ Favoritar" };
                            if ui.button(fav_label).clicked() {
                                let nf = app.db.toggle_favorite(&item.stream_id, StreamType::Series);
                                if let Some(cur) = &mut app.selected_series_item {
                                    cur.is_favorite = nf;
                                }
                                app.reload_catalog_lists();
                            }
                        });
                    } else if let Some(err) = &err_opt {
                        ui.add_space(10.0);
                        ui.add(egui::Label::new(RichText::new(format!("Erro ao carregar série: {err}")).color(pal.gold)).wrap());
                        ui.add_space(8.0);
                        if ui.button("Tentar novamente").clicked() {
                            app.open_series_details(item.clone());
                        }
                    } else {
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new("Carregando temporadas e episódios...").color(pal.text_muted));
                        });
                    }
                });
            });

            let Some(inf) = info_opt else {
                return;
            };

            if inf.episodes.is_empty() {
                ui.add_space(18.0);
                ui.label(RichText::new("Nenhum episódio retornado pelo servidor para esta série.").color(pal.gold));
                return;
            }

            // Seasons selector + Mark season watched button
            let mut seasons: Vec<i32> = inf.episodes.iter().map(|e| e.season).collect();
            seasons.sort_unstable();
            seasons.dedup();
            if !seasons.is_empty() && !seasons.contains(&app.selected_season) {
                app.selected_season = seasons[0];
            }

            ui.add_space(16.0);
            ui.horizontal_wrapped(|ui| {
                for s in &seasons {
                    let selected = app.selected_season == *s;
                    if ui.selectable_label(selected, format!("Temporada {s}")).clicked() {
                        app.selected_season = *s;
                    }
                }
                ui.add_space(12.0);
                if ui.small_button("✓ Marcar temporada como vista").clicked() {
                    let ep_ids: Vec<String> = inf
                        .episodes
                        .iter()
                        .filter(|e| e.season == app.selected_season)
                        .map(|e| e.id.clone())
                        .collect();
                    app.db.mark_episodes_watched(&inf.series_id, &ep_ids);
                    app.show_toast(&format!("Temporada {} marcada como vista!", app.selected_season));
                }
            });
            ui.add_space(8.0);

            // Episode list for active season (whole card clickable!)
            let mut play_idx: Option<usize> = None;
            for (global_idx, ep) in inf.episodes.iter().enumerate() {
                if ep.season != app.selected_season {
                    continue;
                }
                let watched = watched_ids.contains(&ep.id);
                let pct = ep_progress.get(&ep.id).copied().unwrap_or(0.0);

                egui::Frame::none()
                    .fill(pal.bg_card)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                    .show(ui, |ui| {
                        ui.set_width((content_w - 28.0).max(320.0));
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("▶ Assistir").color(Color32::WHITE))
                                        .fill(pal.accent),
                                )
                                .clicked()
                            {
                                play_idx = Some(global_idx);
                            }
                            ui.label(
                                RichText::new(format!("T{} E{:02}", ep.season, ep.episode_num))
                                    .strong()
                                    .color(pal.accent),
                            );
                            ui.label(RichText::new(&ep.title).strong().color(pal.text_primary));
                            if watched {
                                ui.label(RichText::new("✓ Visto").color(pal.green).strong());
                            } else if pct > 0.02 {
                                ui.label(
                                    RichText::new(format!("{}%", (pct * 100.0) as i32))
                                        .color(pal.gold)
                                        .size(12.0),
                                );
                            }
                            if !ep.duration.is_empty() {
                                ui.label(RichText::new(&ep.duration).color(pal.text_muted).size(12.0));
                            }
                        });
                        if !ep.plot.is_empty() {
                            ui.add(egui::Label::new(RichText::new(&ep.plot).size(12.5).color(pal.text_secondary)).wrap());
                        }
                        if !watched && pct > 0.01 {
                            let (bar_r, _) = ui.allocate_exact_size(Vec2::new(260.0, 4.0), Sense::hover());
                            progress_bar_slim(ui, bar_r, pct, pal.accent);
                        }
                    });
                ui.add_space(5.0);
            }

            if let Some(idx) = play_idx {
                app.play_series_episode(item, inf, idx, false);
            }
        });
}

fn find_resume_or_next_episode(
    episodes: &[Episode],
    watched_ids: &std::collections::HashSet<String>,
    progress: &std::collections::HashMap<String, f32>,
) -> Option<usize> {
    if episodes.is_empty() {
        return None;
    }
    for (idx, ep) in episodes.iter().enumerate() {
        if !watched_ids.contains(&ep.id) && progress.get(&ep.id).copied().unwrap_or(0.0) > 0.02 {
            return Some(idx);
        }
    }
    for (idx, ep) in episodes.iter().enumerate() {
        if !watched_ids.contains(&ep.id) {
            return Some(idx);
        }
    }
    Some(0)
}
