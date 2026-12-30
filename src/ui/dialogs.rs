use crate::catalog::{network_display_name, NETWORK_FAMILIES};
use crate::model::{fmt_hhmm, Credentials, EpgProgram, StreamItem};
use crate::ui::theme::ThemePalette;
use crate::ui::WelingtonIptvApp;
use chrono::Utc;
use egui::{Align2, Color32, RichText, Rounding, Stroke, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinDialogMode {
    Configure,
    UnlockSession,
}

/// Renders all interactive popups/modals with bounded fixed sizes so no egui window
/// can ever expand uncontrollably on Windows.
pub fn render_all_dialogs(app: &mut WelingtonIptvApp, ctx: &egui::Context, pal: ThemePalette) {
    render_full_day_epg_dialog(app, ctx, pal);
    render_reminder_choice_dialog(app, ctx, pal);
    render_reminders_manager_dialog(app, ctx, pal);
    render_due_reminder_alert(app, ctx, pal);
    render_pin_dialog(app, ctx, pal);
    render_new_profile_dialog(app, ctx, pal);
    render_rename_profile_dialog(app, ctx, pal);
    render_pairing_dialog(app, ctx, pal);
    render_crash_logs_dialog(app, ctx, pal);
    render_subtitles_dialog(app, ctx, pal);
    render_sleep_dialog(app, ctx, pal);
    render_affiliates_dialog(app, ctx, pal);
    render_update_dialog(app, ctx, pal);
}

fn bounded_win_size(ctx: &egui::Context, target_w: f32, target_h: f32) -> Vec2 {
    let screen = ctx.screen_rect().size();
    Vec2::new(
        (screen.x - 64.0).clamp(360.0, target_w),
        (screen.y - 64.0).clamp(240.0, target_h),
    )
}

fn render_full_day_epg_dialog(app: &mut WelingtonIptvApp, ctx: &egui::Context, pal: ThemePalette) {
    let Some(ch) = app.epg_dialog_channel.clone() else {
        return;
    };
    let size = bounded_win_size(ctx, 640.0, 500.0);
    let mut open = true;
    let now_ms = Utc::now().timestamp_millis();
    let mut play_catchup: Option<EpgProgram> = None;
    let mut schedule_rem: Option<EpgProgram> = None;

    egui::Window::new(format!("Guia 24h — {}", ch.name))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(size)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            if app.epg_dialog_loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Buscando grade completa do servidor e EPG externo...");
                });
                return;
            }
            if app.epg_dialog_programs.is_empty() {
                ui.label(RichText::new("Nenhuma programação disponível para este canal.").color(pal.text_muted));
                return;
            }
            egui::ScrollArea::vertical()
                .max_height(size.y - 54.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(size.x - 32.0);
                    for prog in &app.epg_dialog_programs {
                        let is_live = prog.is_live_at(now_ms);
                        let is_past = prog.is_past_at(now_ms);
                        let can_replay = is_past && (ch.tv_archive || prog.has_archive);

                        egui::Frame::none()
                            .fill(if is_live { pal.bg_selected } else { pal.bg_card })
                            .stroke(Stroke::new(1.0_f32, if is_live { pal.accent } else { pal.border }))
                            .rounding(Rounding::same(6.0))
                            .inner_margin(egui::Margin::symmetric(10.0, 7.0))
                            .show(ui, |ui| {
                                ui.set_width(size.x - 56.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(prog.time_range_str())
                                            .monospace()
                                            .color(if is_live { pal.accent } else { pal.text_muted }),
                                    );
                                    if is_live {
                                        ui.label(RichText::new("AO VIVO").color(pal.live_red).strong());
                                    }
                                    ui.label(RichText::new(&prog.title).strong().color(pal.text_primary));
                                    if can_replay && ui.small_button("↺ Assistir Replay").clicked() {
                                        play_catchup = Some(prog.clone());
                                    } else if !is_past && !is_live && ui.small_button("Lembrar").clicked() {
                                        schedule_rem = Some(prog.clone());
                                    }
                                });
                                if !prog.description.is_empty() {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&prog.description).size(12.0).color(pal.text_secondary),
                                        )
                                        .wrap(),
                                    );
                                }
                            });
                        ui.add_space(4.0);
                    }
                });
        });

    if !open {
        app.epg_dialog_channel = None;
    }
    if let Some(prog) = play_catchup {
        app.epg_dialog_channel = None;
        app.play_catchup_program(ch, prog);
    } else if let Some(prog) = schedule_rem {
        app.pending_reminder_choice = Some((ch, prog));
    }
}

fn render_reminder_choice_dialog(app: &mut WelingtonIptvApp, ctx: &egui::Context, pal: ThemePalette) {
    let Some((ch, prog)) = app.pending_reminder_choice.clone() else {
        return;
    };
    let mut close = false;
    egui::Window::new("Agendar Lembrete de Programa")
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(480.0, 170.0))
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(RichText::new(&prog.title).strong().size(15.5).color(pal.accent));
            ui.label(format!("Canal: {}  |  Horário: {}", ch.name, prog.time_range_str()));
            ui.add_space(8.0);
            ui.label("Como deseja ser avisado quando o programa começar?");
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("Apenas notificar e perguntar").clicked() {
                    let _ = app.db.upsert_epg_reminder(
                        &ch.stream_id,
                        &ch.name,
                        &prog.title,
                        prog.start_ms,
                        prog.end_ms,
                        false,
                    );
                    app.show_toast(&format!("Lembrete salvo para {} ({})", prog.title, fmt_hhmm(prog.start_ms)));
                    close = true;
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("Trocar canal automaticamente").color(Color32::WHITE))
                            .fill(pal.accent),
                    )
                    .clicked()
                {
                    let _ = app.db.upsert_epg_reminder(
                        &ch.stream_id,
                        &ch.name,
                        &prog.title,
                        prog.start_ms,
                        prog.end_ms,
                        true,
                    );
                    app.show_toast(&format!("Troca automática agendada para {}", fmt_hhmm(prog.start_ms)));
                    close = true;
                }
                if ui.button("Cancelar").clicked() {
                    close = true;
                }
            });
        });
    if close {
        app.pending_reminder_choice = None;
    }
}

fn render_reminders_manager_dialog(app: &mut WelingtonIptvApp, ctx: &egui::Context, pal: ThemePalette) {
    if !app.show_reminders_dialog {
        return;
    }
    let size = bounded_win_size(ctx, 520.0, 360.0);
    let mut open = app.show_reminders_dialog;
    let now_ms = Utc::now().timestamp_millis();
    let reminders = app.db.list_upcoming_reminders(now_ms);
    let mut del_id: Option<i64> = None;

    egui::Window::new("Lembretes Agendados")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(size)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            if reminders.is_empty() {
                ui.label(RichText::new("Nenhum lembrete futuro agendado.").color(pal.text_muted));
            } else {
                egui::ScrollArea::vertical()
                    .max_height(size.y - 54.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(size.x - 32.0);
                        for rem in &reminders {
                            egui::Frame::none()
                                .fill(pal.bg_card)
                                .rounding(Rounding::same(6.0))
                                .inner_margin(egui::Margin::same(8.0))
                                .show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(RichText::new(&rem.program_title).strong());
                                        ui.label(
                                            RichText::new(format!(
                                                "{} | {} | {}",
                                                rem.channel_name,
                                                fmt_hhmm(rem.start_ms),
                                                if rem.auto_switch { "Troca automática" } else { "Notificar" }
                                            ))
                                            .size(12.0)
                                            .color(pal.text_secondary),
                                        );
                                        if ui.small_button("Cancelar").clicked() {
                                            del_id = Some(rem.id);
                                        }
                                    });
                                });
                            ui.add_space(4.0);
                        }
                    });
            }
        });
    if let Some(id) = del_id {
        app.db.delete_epg_reminder(id);
    }
    app.show_reminders_dialog = open;
}

fn render_due_reminder_alert(app: &mut WelingtonIptvApp, ctx: &egui::Context, pal: ThemePalette) {
    let Some(rem) = app.active_reminder_alert.clone() else {
        return;
    };
    let mut clear = false;
    egui::Window::new("Programa Começando Agora!")
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(420.0, 140.0))
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(RichText::new(&rem.program_title).strong().size(17.0).color(pal.accent));
            ui.label(format!("Canal: {} ({})", rem.channel_name, fmt_hhmm(rem.start_ms)));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("▶ Assistir Agora").color(Color32::WHITE))
                            .fill(pal.accent),
                    )
                    .clicked()
                {
                    if let Some(ch) = app
                        .db
                        .get_stream_by_id(&rem.stream_id, crate::model::StreamType::Live)
                    {
                        app.play_live_channel(ch, true);
                    }
                    clear = true;
                }
                if ui.button("Fechar").clicked() {
                    clear = true;
                }
            });
        });
    if clear {
        app.active_reminder_alert = None;
    }
}

fn render_pin_dialog(app: &mut WelingtonIptvApp, ctx: &egui::Context, _pal: ThemePalette) {
    if !app.show_pin_dialog {
        return;
    }
    let mut open = app.show_pin_dialog;
    let mut close_now = false;
    let title = match app.pin_dialog_mode {
        PinDialogMode::Configure => "Configurar PIN de Controle Parental",
        PinDialogMode::UnlockSession => "Desbloquear Conteúdo +18",
    };
    egui::Window::new(title)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(400.0, 150.0))
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            match app.pin_dialog_mode {
                PinDialogMode::Configure => {
                    ui.label("Digite um PIN de 4 dígitos (deixe vazio e confirme para desativar):");
                }
                PinDialogMode::UnlockSession => {
                    ui.label("Informe o PIN para liberar conteúdo adulto nesta sessão:");
                }
            }
            ui.add(
                egui::TextEdit::singleline(&mut app.pin_input)
                    .password(true)
                    .desired_width(220.0),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Confirmar").clicked() {
                    let pin = app.pin_input.trim().to_string();
                    match app.pin_dialog_mode {
                        PinDialogMode::Configure => {
                            if pin.is_empty() {
                                app.config.active_profile_mut().parental_pin_hash.clear();
                                app.config.save();
                                app.parental_session_unlocked = false;
                                app.reload_catalog_lists();
                                app.show_toast("Controle Parental desativado.");
                                close_now = true;
                            } else if pin.len() >= 4 {
                                app.config.active_profile_mut().set_parental_pin(&pin);
                                app.config.save();
                                app.parental_session_unlocked = false;
                                app.reload_catalog_lists();
                                app.show_toast("PIN salvo com SHA-256!");
                                close_now = true;
                            } else {
                                app.show_toast("O PIN deve ter pelo menos 4 dígitos.");
                            }
                        }
                        PinDialogMode::UnlockSession => {
                            if app.config.active_profile().verify_parental_pin(&pin) {
                                app.parental_session_unlocked = true;
                                app.reload_catalog_lists();
                                app.show_toast("Conteúdo adulto desbloqueado nesta sessão.");
                                close_now = true;
                            } else {
                                app.show_toast("PIN incorreto!");
                            }
                        }
                    }
                    app.pin_input.clear();
                }
                if ui.button("Cancelar").clicked() {
                    close_now = true;
                }
            });
        });
    app.show_pin_dialog = open && !close_now;
}

fn render_new_profile_dialog(app: &mut WelingtonIptvApp, ctx: &egui::Context, pal: ThemePalette) {
    if !app.show_new_profile_dialog {
        return;
    }
    let mut open = app.show_new_profile_dialog;
    let mut close_now = false;
    egui::Window::new("Criar Novo Perfil Isolado")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(450.0, 340.0))
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label("Nome do Perfil:");
            ui.add(egui::TextEdit::singleline(&mut app.new_prof_name).desired_width(410.0));
            ui.add_space(6.0);
            ui.checkbox(
                &mut app.new_prof_is_kids,
                "Modo Kids (ativa bloqueio +18 automaticamente com PIN inicial 0000)",
            );
            ui.checkbox(
                &mut app.new_prof_family_clone,
                "Perfil Familiar (reutilizar servidor atual com histórico/favoritos separados)",
            );

            if !app.new_prof_family_clone {
                ui.separator();
                ui.checkbox(&mut app.new_prof_is_m3u, "Usar Playlist M3U/M3U8 em vez de Xtream");
                ui.label(if app.new_prof_is_m3u { "URL/Arquivo M3U:" } else { "Servidor Xtream:" });
                ui.add(egui::TextEdit::singleline(&mut app.new_prof_server).desired_width(410.0));
                if !app.new_prof_is_m3u {
                    ui.label("Usuário:");
                    ui.add(egui::TextEdit::singleline(&mut app.new_prof_user).desired_width(410.0));
                    ui.label("Senha:");
                    ui.add(
                        egui::TextEdit::singleline(&mut app.new_prof_pass)
                            .password(true)
                            .desired_width(410.0),
                    );
                }
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("Criar Perfil").color(Color32::WHITE))
                            .fill(pal.accent),
                    )
                    .clicked()
                {
                    let name = app.new_prof_name.trim().to_string();
                    if !name.is_empty() {
                        let creds = if app.new_prof_family_clone {
                            None
                        } else if app.new_prof_is_m3u {
                            Some(Credentials::for_m3u(app.new_prof_server.trim()))
                        } else {
                            Some(Credentials::new(
                                app.new_prof_server.trim(),
                                app.new_prof_user.trim(),
                                app.new_prof_pass.trim(),
                            ))
                        };
                        let id = app.config.create_profile(
                            &name,
                            creds.as_ref(),
                            app.new_prof_is_kids,
                            app.new_prof_family_clone,
                        );
                        app.switch_profile(&id);
                        if app.config.active_credentials().is_valid() {
                            app.trigger_catalog_sync(false);
                        }
                        app.new_prof_name.clear();
                        app.new_prof_server.clear();
                        app.new_prof_user.clear();
                        app.new_prof_pass.clear();
                        close_now = true;
                    }
                }
                if ui.button("Cancelar").clicked() {
                    close_now = true;
                }
            });
        });
    app.show_new_profile_dialog = open && !close_now;
}

fn render_rename_profile_dialog(app: &mut WelingtonIptvApp, ctx: &egui::Context, _pal: ThemePalette) {
    let Some((pid, mut name)) = app.rename_profile_target.clone() else {
        return;
    };
    let mut done = false;
    egui::Window::new("Renomear Perfil")
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(320.0, 110.0))
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.add(egui::TextEdit::singleline(&mut name).desired_width(280.0));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Salvar").clicked() {
                    app.config.rename_profile(&pid, &name);
                    done = true;
                }
                if ui.button("Cancelar").clicked() {
                    done = true;
                }
            });
        });
    if done {
        app.rename_profile_target = None;
    } else {
        app.rename_profile_target = Some((pid, name));
    }
}

fn render_pairing_dialog(app: &mut WelingtonIptvApp, ctx: &egui::Context, pal: ThemePalette) {
    if !app.show_pairing_dialog {
        return;
    }
    let size = bounded_win_size(ctx, 520.0, 460.0);
    let mut open = app.show_pairing_dialog;
    egui::Window::new("Pareamento Local Wi-Fi (PC <-> Android TV / Celular)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(size)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label("Escaneie o QR Code com o app Android ou celular na mesma rede Wi-Fi:");
            if let Some(tex) = &app.pairing_qr_tex {
                ui.vertical_centered(|ui| {
                    ui.image((tex.id(), Vec2::splat(190.0)));
                });
            }
            if let Some(srv) = &app.pairing_server {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("URL Parear: {}", srv.pair_url()))
                            .monospace()
                            .size(11.5)
                            .color(pal.accent),
                    )
                    .wrap(),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("URL Exportar: {}", srv.export_url()))
                            .monospace()
                            .size(11.0)
                            .color(pal.text_muted),
                    )
                    .wrap(),
                );
            }
            ui.separator();
            ui.label("Puxar conta + favoritos + histórico de uma Android TV / celular:");
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.pairing_pull_url)
                        .desired_width(350.0)
                        .hint_text("http://192.168.x.x:porta/pair?t=..."),
                );
                if ui.button("Importar").clicked() {
                    app.start_pull_from_pairing_url();
                }
            });
        });
    app.show_pairing_dialog = open;
}

fn render_crash_logs_dialog(app: &mut WelingtonIptvApp, ctx: &egui::Context, pal: ThemePalette) {
    if !app.show_crash_logs_dialog {
        return;
    }
    let size = bounded_win_size(ctx, 680.0, 450.0);
    let mut open = app.show_crash_logs_dialog;
    let logs = app.crash_logs.list_logs();
    egui::Window::new("Logs Locais de Falhas (Senhas Mascaradas)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(size)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Copiar Tudo").clicked() {
                    let bundle = app.crash_logs.export_all_bundle();
                    ui.output_mut(|o| o.copied_text = bundle);
                    app.show_toast("Logs copiados para a área de transferência!");
                }
                if ui.button("Abrir pasta").clicked() {
                    crate::ui::settings::open_folder_in_os(&app.paths.crash_logs_dir);
                }
                if ui.button("Limpar Todos").clicked() {
                    let n = app.crash_logs.clear_all();
                    app.selected_crash_log_text.clear();
                    app.show_toast(&format!("{n} arquivo(s) removido(s)."));
                }
            });
            ui.separator();
            if logs.is_empty() {
                ui.label(RichText::new("Nenhum erro fatal registrado! O app está rodando limpo.").color(pal.green));
            } else {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(205.0);
                        for item in &logs {
                            if ui
                                .button(format!("{} ({} B)", item.file_name, item.size_bytes))
                                .clicked()
                            {
                                app.selected_crash_log_text = app.crash_logs.read_log(&item.path);
                            }
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(size.y - 105.0).show(ui, |ui| {
                        if app.selected_crash_log_text.is_empty() {
                            app.selected_crash_log_text = app.crash_logs.read_log(&logs[0].path);
                        }
                        ui.add(
                            egui::Label::new(
                                RichText::new(&app.selected_crash_log_text).monospace().size(11.5),
                            )
                            .wrap(),
                        );
                    });
                });
            }
        });
    app.show_crash_logs_dialog = open;
}

fn render_subtitles_dialog(app: &mut WelingtonIptvApp, ctx: &egui::Context, pal: ThemePalette) {
    if !app.show_subtitles_dialog {
        return;
    }
    let size = bounded_win_size(ctx, 580.0, 440.0);
    let mut open = app.show_subtitles_dialog;
    let mut close_now = false;
    egui::Window::new("Legendas Externas & Busca Online")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(size)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(RichText::new("Carregar arquivo (.srt, .ass, .vtt) ou URL (dica: você também pode arrastar e soltar na janela!):").strong());
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.sub_url_or_path)
                        .desired_width(350.0)
                        .hint_text("C:\\caminho\\legenda.srt ou https://..."),
                );
                if ui.button("Arquivo...").clicked() {
                    if let Some(p) = pick_sub_file_dialog() {
                        app.sub_url_or_path = p;
                    }
                }
                if ui.button("Aplicar").clicked() {
                    let src = app.sub_url_or_path.trim().to_string();
                    if !src.is_empty() {
                        app.load_external_subtitle(&src);
                        close_now = true;
                    }
                }
            });

            ui.add_space(10.0);
            ui.separator();
            ui.label(RichText::new("Buscar Online (OpenSubtitles):").strong());
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.sub_search_query)
                        .desired_width(300.0)
                        .hint_text("Nome do filme ou série"),
                );
                egui::ComboBox::from_id_salt("sub_search_lang")
                    .selected_text(&app.sub_search_lang)
                    .width(70.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut app.sub_search_lang, "pt".to_string(), "PT");
                        ui.selectable_value(&mut app.sub_search_lang, "en".to_string(), "EN");
                        ui.selectable_value(&mut app.sub_search_lang, "es".to_string(), "ES");
                    });
                if ui
                    .add_enabled(!app.sub_searching, egui::Button::new("Buscar"))
                    .clicked()
                {
                    app.start_online_subtitle_search();
                }
            });

            if app.sub_searching {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Pesquisando legendas...");
                });
            }
            if let Some(err) = &app.sub_search_error {
                ui.add(egui::Label::new(RichText::new(err).color(pal.gold).size(12.0)).wrap());
            }

            let hits = app.sub_search_results.clone();
            egui::ScrollArea::vertical().max_height(215.0).show(ui, |ui| {
                ui.set_width(size.x - 36.0);
                for hit in hits {
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("Aplicar").clicked() {
                            app.apply_online_subtitle(hit.clone());
                            close_now = true;
                        }
                        ui.label(format!("[{}] {}", hit.language, hit.title));
                    });
                }
            });
        });
    app.show_subtitles_dialog = open && !close_now;
}

fn render_sleep_dialog(app: &mut WelingtonIptvApp, ctx: &egui::Context, _pal: ThemePalette) {
    if !app.show_sleep_dialog {
        return;
    }
    let mut open = app.show_sleep_dialog;
    let mut close_now = false;
    egui::Window::new("Sleep Timer (Desligamento Automático)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(430.0, 175.0))
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.checkbox(
                &mut app.sleep_close_app,
                "Fechar o Welington IPTV completamente ao terminar (desmarcado = apenas parar reprodução)",
            );
            ui.add_space(6.0);
            ui.label("Ativar temporizador para:");
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for mins in [15, 30, 45, 60, 90, 120] {
                    if ui.button(format!("{mins} min")).clicked() {
                        app.sleep_timer_end_ms =
                            Some(Utc::now().timestamp_millis() + mins * 60_000);
                        app.show_toast(&format!("Sleep Timer ativado para {mins} minutos."));
                        close_now = true;
                    }
                }
                if app.sleep_timer_end_ms.is_some() && ui.button("Desativar").clicked() {
                    app.sleep_timer_end_ms = None;
                    app.show_toast("Sleep Timer desativado.");
                    close_now = true;
                }
            });
        });
    app.show_sleep_dialog = open && !close_now;
}

fn render_affiliates_dialog(app: &mut WelingtonIptvApp, ctx: &egui::Context, pal: ThemePalette) {
    if !app.show_affiliates_dialog {
        return;
    }
    let size = bounded_win_size(ctx, 540.0, 420.0);
    let mut open = app.show_affiliates_dialog;
    egui::Window::new("Afiliadas Preferidas (Rede Aberta)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(size)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new("Escolha uma afiliada regional única para ocultar duplicadas da mesma rede:")
                        .size(12.5)
                        .color(pal.text_secondary),
                )
                .wrap(),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for &fam in NETWORK_FAMILIES {
                    let cur = app
                        .config
                        .active_profile()
                        .preferred_affiliates
                        .get(fam)
                        .map(|(_, n)| format!("{} ({n})", network_display_name(fam)))
                        .unwrap_or_else(|| network_display_name(fam).to_string());
                    if ui.selectable_label(app.affiliate_picker_family == fam, cur).clicked() {
                        app.affiliate_picker_family = fam.to_string();
                    }
                }
            });
            ui.separator();

            let fam = app.affiliate_picker_family.clone();
            let matches: Vec<StreamItem> = app
                .db
                .get_live_streams_for_family(&fam, app.should_hide_adult());
            let cur_id = app
                .config
                .active_profile()
                .preferred_affiliates
                .get(&fam)
                .map(|(id, _)| id.clone())
                .unwrap_or_default();

            if ui
                .selectable_label(
                    cur_id.is_empty(),
                    format!("Mostrar todas as afiliadas ({})", network_display_name(&fam)),
                )
                .clicked()
            {
                app.config.active_profile_mut().preferred_affiliates.remove(&fam);
                app.config.save();
                app.reload_live_streams();
            }
            egui::ScrollArea::vertical().max_height(size.y - 165.0).show(ui, |ui| {
                for m in matches {
                    if ui.selectable_label(m.stream_id == cur_id, &m.name).clicked() {
                        app.config
                            .active_profile_mut()
                            .preferred_affiliates
                            .insert(fam.clone(), (m.stream_id.clone(), m.name.clone()));
                        app.config.save();
                        app.reload_live_streams();
                    }
                }
            });
        });
    app.show_affiliates_dialog = open;
}

fn render_update_dialog(app: &mut WelingtonIptvApp, ctx: &egui::Context, pal: ThemePalette) {
    if !app.show_update_dialog {
        return;
    }
    let Some(upd) = app.available_update.clone() else {
        app.show_update_dialog = false;
        return;
    };
    let mut open = app.show_update_dialog;
    let mut close_now = false;
    let title = if upd.is_mandatory {
        format!("Atualização Obrigatória — v{}", upd.version)
    } else {
        format!("Nova Versão Disponível — v{}", upd.version)
    };
    let mut win = egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(470.0, 240.0))
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO);
    if !upd.is_mandatory {
        win = win.open(&mut open);
    }
    win.show(ctx, |ui| {
        ui.add(egui::Label::new(RichText::new(&upd.notes).color(pal.text_secondary)).wrap());
        if !upd.sha256.is_empty() {
            ui.label(
                RichText::new(format!("SHA-256: {}...", upd.sha256.chars().take(24).collect::<String>()))
                    .monospace()
                    .size(11.0)
                    .color(pal.text_muted),
            );
        }
        ui.add_space(10.0);
        if app.update_downloading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Baixando e verificando SHA-256...");
            });
        } else if let Some(script) = &app.staged_update_script {
            ui.label(RichText::new("✓ Atualização baixada e validada!").color(pal.green).strong());
            if ui
                .add(
                    egui::Button::new(RichText::new("Aplicar e Reiniciar Agora").color(Color32::WHITE))
                        .fill(pal.green),
                )
                .clicked()
            {
                let script_path = script.clone();
                #[cfg(windows)]
                {
                    let _ = std::process::Command::new("cmd")
                        .args(["/C", "start", "", &script_path.to_string_lossy()])
                        .spawn();
                }
                let _ = script_path;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        } else {
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("Baixar e Validar Atualização").color(Color32::WHITE))
                            .fill(pal.accent),
                    )
                    .clicked()
                {
                    app.start_download_update(upd.clone());
                }
                if !upd.is_mandatory && ui.button("Depois").clicked() {
                    close_now = true;
                }
            });
        }
    });
    if !upd.is_mandatory {
        app.show_update_dialog = open && !close_now;
    }
}

#[cfg(windows)]
fn pick_sub_file_dialog() -> Option<String> {
    rfd::FileDialog::new()
        .add_filter("Legendas", &["srt", "ass", "vtt", "sub"])
        .pick_file()
        .map(|p| p.to_string_lossy().into_owned())
}

#[cfg(not(windows))]
fn pick_sub_file_dialog() -> Option<String> {
    None
}
