use crate::model::{
    AppTheme, AudioNormMode, FontScale, VodAudioMode, APP_VERSION,
};
use crate::player::tracks::{AUDIO_PREF_OPTIONS, SUB_PREF_OPTIONS};
use crate::portable::{clear_dir_contents, dir_size_bytes, format_bytes};
use crate::ui::theme::ThemePalette;
use crate::ui::WelingtonIptvApp;
use egui::{RichText, Rounding, Stroke, Ui, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSection {
    PlayerAudio,
    Appearance,
    AutomationEpg,
    AccountSync,
    SecuritySystem,
}

/// 5-Section Settings Modal (100% parity with Android `SettingsPanelDialog`).
pub fn render_settings_modal(app: &mut WelingtonIptvApp, ctx: &egui::Context, pal: ThemePalette) {
    if !app.show_settings_dialog {
        return;
    }

    let mut open = app.show_settings_dialog;
    egui::Window::new("⚙ Configurações — Welington IPTV Player")
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_size(Vec2::new(820.0, 560.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                // Left section navigation sidebar
                ui.vertical(|ui| {
                    ui.set_width(195.0);
                    for (sec, label) in [
                        (SettingsSection::PlayerAudio, "🎬 Player & Áudio"),
                        (SettingsSection::Appearance, "🎨 Aparência"),
                        (SettingsSection::AutomationEpg, "📅 Automação & EPG"),
                        (SettingsSection::AccountSync, "👤 Conta, Perfis & Sync"),
                        (SettingsSection::SecuritySystem, "🛡 Segurança & Sistema"),
                    ] {
                        if ui
                            .selectable_label(app.settings_tab == sec, RichText::new(label).size(14.0))
                            .clicked()
                        {
                            app.settings_tab = sec;
                        }
                    }
                });

                ui.separator();

                // Right content scroll area
                egui::ScrollArea::vertical()
                    .id_salt("settings_content_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_min_width(560.0);
                        match app.settings_tab {
                            SettingsSection::PlayerAudio => render_player_audio(app, ui, pal),
                            SettingsSection::Appearance => render_appearance(app, ui, ctx, pal),
                            SettingsSection::AutomationEpg => render_automation_epg(app, ui, pal),
                            SettingsSection::AccountSync => render_account_sync(app, ui, pal),
                            SettingsSection::SecuritySystem => render_security_system(app, ui, pal),
                        }
                    });
            });
        });
    app.show_settings_dialog = open;
}

fn render_player_audio(app: &mut WelingtonIptvApp, ui: &mut Ui, pal: ThemePalette) {
    ui.label(RichText::new("Player & Áudio (Motor Nativo libmpv)").strong().size(16.0).color(pal.accent));
    ui.add_space(6.0);

    let mut changed = false;
    changed |= ui
        .checkbox(
            &mut app.config.data.settings.prefer_hls_live,
            "Preferir protocolo HLS (.m3u8) na TV Ao Vivo (padrão: MPEG-TS .ts)",
        )
        .changed();
    changed |= ui
        .checkbox(
            &mut app.config.data.settings.software_video_decode,
            "Decodificação de vídeo por Software (desative para usar aceleração GPU D3D11VA/DXVA2)",
        )
        .changed();
    changed |= ui
        .checkbox(
            &mut app.config.data.settings.auto_play_next_episode,
            "Iniciar próximo episódio automaticamente (contagem regressiva 10s entre temporadas)",
        )
        .changed();
    changed |= ui
        .checkbox(
            &mut app.config.data.settings.accept_invalid_tls_for_iptv,
            "Aceitar certificados HTTPS irregulares/autoassinados de servidores IPTV (sem proxy)",
        )
        .changed();

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label("Buffer de rede (ms):");
        if ui
            .add(egui::Slider::new(&mut app.config.data.settings.buffer_ms, 500..=10000).step_by(250.0))
            .changed()
        {
            changed = true;
        }
    });

    ui.add_space(10.0);
    ui.label(RichText::new("Nivelador de Volume & Modo Noturno:").strong().color(pal.text_secondary));
    ui.horizontal_wrapped(|ui| {
        for &m in AudioNormMode::all() {
            if ui
                .selectable_label(app.config.data.settings.audio_norm == m, m.label())
                .clicked()
            {
                app.config.data.settings.audio_norm = m;
                changed = true;
            }
        }
    });

    ui.add_space(10.0);
    ui.label(RichText::new("Saída de Áudio VOD / Filmes:").strong().color(pal.text_secondary));
    ui.horizontal_wrapped(|ui| {
        for &m in VodAudioMode::all() {
            if ui
                .selectable_label(app.config.data.settings.vod_audio_mode == m, m.label())
                .clicked()
            {
                app.config.data.settings.vod_audio_mode = m;
                changed = true;
            }
        }
    });

    ui.add_space(10.0);
    ui.label(RichText::new("Idioma Preferido de Áudio:").strong().color(pal.text_secondary));
    ui.horizontal_wrapped(|ui| {
        for &(code, lbl) in AUDIO_PREF_OPTIONS {
            if ui
                .selectable_label(app.config.data.settings.preferred_audio_lang == code, lbl)
                .clicked()
            {
                app.config.data.settings.preferred_audio_lang = code.to_string();
                changed = true;
            }
        }
    });

    ui.add_space(8.0);
    ui.label(RichText::new("Idioma Preferido de Legendas:").strong().color(pal.text_secondary));
    ui.horizontal_wrapped(|ui| {
        for &(code, lbl) in SUB_PREF_OPTIONS {
            if ui
                .selectable_label(app.config.data.settings.preferred_subtitle_lang == code, lbl)
                .clicked()
            {
                app.config.data.settings.preferred_subtitle_lang = code.to_string();
                changed = true;
            }
        }
    });

    ui.add_space(10.0);
    ui.label(RichText::new("OpenSubtitles Api-Key (opcional):").size(12.5).color(pal.text_muted));
    if ui
        .add(
            egui::TextEdit::singleline(&mut app.config.data.settings.opensubtitles_api_key)
                .desired_width(360.0)
                .hint_text("Deixe vazio para usar busca pública"),
        )
        .changed()
    {
        changed = true;
    }

    ui.add_space(6.0);
    ui.label(RichText::new("Player Externo (opcional — caminho para vlc.exe ou mpv.exe):").size(12.5).color(pal.text_muted));
    if ui
        .add(
            egui::TextEdit::singleline(&mut app.config.data.settings.external_player_path)
                .desired_width(360.0)
                .hint_text("Ex: C:\\Program Files\\VideoLAN\\VLC\\vlc.exe"),
        )
        .changed()
    {
        changed = true;
    }

    if changed {
        app.config.save();
        let is_vod = app
            .playback
            .as_ref()
            .map(|p| p.item.stream_type != crate::model::StreamType::Live)
            .unwrap_or(false);
        app.mpv.apply_settings(&app.config.data.settings, is_vod);
    }
}

fn render_appearance(app: &mut WelingtonIptvApp, ui: &mut Ui, ctx: &egui::Context, pal: ThemePalette) {
    ui.label(RichText::new("Aparência & Janela").strong().size(16.0).color(pal.accent));
    ui.add_space(8.0);

    ui.label(RichText::new("Tema Visual:").strong().color(pal.text_secondary));
    ui.horizontal_wrapped(|ui| {
        for &t in AppTheme::all() {
            if ui
                .selectable_label(app.config.data.settings.theme == t, t.label())
                .clicked()
            {
                app.config.data.settings.theme = t;
                app.config.save();
            }
        }
    });

    ui.add_space(12.0);
    ui.label(RichText::new("Tamanho da Fonte:").strong().color(pal.text_secondary));
    ui.horizontal_wrapped(|ui| {
        for &fs in FontScale::all() {
            if ui
                .selectable_label(app.config.data.settings.font_scale == fs, fs.label())
                .clicked()
            {
                app.config.data.settings.font_scale = fs;
                app.config.save();
            }
        }
    });

    ui.add_space(12.0);
    let mut top = app.config.data.settings.always_on_top;
    if ui
        .checkbox(&mut top, "Manter janela Sempre no Topo (modo Mini-Player / Tecla T)")
        .changed()
    {
        app.config.data.settings.always_on_top = top;
        app.config.save();
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        }));
    }
}

fn render_automation_epg(app: &mut WelingtonIptvApp, ui: &mut Ui, pal: ThemePalette) {
    ui.label(RichText::new("Automação, Guia EPG & Lembretes").strong().size(16.0).color(pal.accent));
    ui.add_space(6.0);

    let mut save = false;
    save |= ui
        .checkbox(
            &mut app.config.data.settings.auto_start_last_channel,
            "Reproduzir último canal assistido automaticamente ao abrir",
        )
        .changed();
    save |= ui
        .checkbox(
            &mut app.config.data.settings.external_epg_enabled,
            "EPG Externo Brasileiro (fallback automático XMLTV para canais sem guia)",
        )
        .changed();
    save |= ui
        .checkbox(
            &mut app.config.data.settings.background_epg_sync_enabled,
            "Sincronizar guia EPG em segundo plano a cada 12h",
        )
        .changed();

    ui.add_space(8.0);
    ui.label(RichText::new("URL XMLTV personalizada (opcional):").size(12.5).color(pal.text_secondary));
    if ui
        .add(
            egui::TextEdit::singleline(&mut app.config.active_profile_mut().custom_epg_url)
                .desired_width(420.0)
                .hint_text("https://.../epg.xml.gz"),
        )
        .changed()
    {
        save = true;
    }

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("Status EPG: {}", app.xmltv.status_summary())).color(pal.text_muted));
        if ui.button("🔄 Atualizar EPG Agora").clicked() {
            app.refresh_epg_now();
        }
    });

    ui.add_space(12.0);
    ui.horizontal_wrapped(|ui| {
        if ui.button("🔔 Gerenciar Lembretes de EPG").clicked() {
            app.show_reminders_dialog = true;
        }
        if ui.button("💤 Configurar Sleep Timer").clicked() {
            app.show_sleep_dialog = true;
        }
        if ui.button("📡 Afiliadas Preferidas (Globo/SBT/Record/Band)").clicked() {
            app.show_affiliates_dialog = true;
        }
    });

    if save {
        app.config.save();
    }
}

fn render_account_sync(app: &mut WelingtonIptvApp, ui: &mut Ui, pal: ThemePalette) {
    ui.label(RichText::new("Conta, Multi-Perfis & Pareamento Wi-Fi").strong().size(16.0).color(pal.accent));
    ui.add_space(6.0);

    // Account info card
    egui::Frame::none()
        .fill(pal.bg_card)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::same(10.0))
        .show(ui, |ui| {
            let prof = app.config.active_profile();
            let (lc, vc, sc) = app.db.catalog_counts();
            ui.label(RichText::new(format!("Perfil ativo: {} {}", prof.name, if prof.is_kids { "(👶 Modo Kids)" } else { "" })).strong());
            ui.label(RichText::new(format!("Servidor: {}", prof.server_url)).size(12.5).color(pal.text_secondary));
            if let Some(acc) = &app.account_info {
                ui.label(
                    RichText::new(format!(
                        "Status: {} • Validade: {} • Conexões: {}/{}",
                        acc.status,
                        acc.expiry_display(),
                        acc.active_cons,
                        acc.max_connections
                    ))
                    .size(12.5)
                    .color(pal.accent),
                );
            }
            ui.label(
                RichText::new(format!("Catálogo local: {lc} canais • {vc} filmes • {sc} séries"))
                    .size(12.0)
                    .color(pal.text_muted),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(!app.is_syncing, egui::Button::new("🔄 Sincronizar Catálogo")).clicked() {
                    app.trigger_catalog_sync(false);
                }
                if ui.button("🔑 Trocar Conta / Login").clicked() {
                    app.show_settings_dialog = false;
                    app.show_login_screen = true;
                }
                if ui.button("📱 Parear Wi-Fi / Transferir via QR").clicked() {
                    app.ensure_pairing_server_started();
                    app.show_pairing_dialog = true;
                }
            });
        });

    if ui
        .checkbox(
            &mut app.config.data.settings.silent_catalog_sync_24h,
            "Sincronização silenciosa automática do catálogo a cada 24h",
        )
        .changed()
    {
        app.config.save();
    }

    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Perfis Isolados (DB, Favoritos, Histórico & PIN próprios)").strong().color(pal.text_secondary));
        if ui.button("➕ Novo Perfil").clicked() {
            app.show_new_profile_dialog = true;
        }
    });
    ui.add_space(6.0);

    let active_id = app.config.data.active_profile_id.clone();
    let profiles: Vec<(String, String, bool, bool)> = app
        .config
        .data
        .profiles
        .iter()
        .map(|p| (p.id.clone(), p.name.clone(), p.is_kids, p.is_m3u))
        .collect();
    let can_delete = profiles.len() > 1;

    let mut switch_to: Option<String> = None;
    let mut delete_id: Option<String> = None;
    for (pid, pname, is_kids, is_m3u) in profiles {
        let is_active = pid == active_id;
        egui::Frame::none()
            .fill(if is_active { pal.bg_selected } else { pal.bg_card })
            .stroke(Stroke::new(1.0_f32, if is_active { pal.accent } else { pal.border }))
            .rounding(Rounding::same(6.0))
            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let badge = if is_kids { "👶 Kids" } else if is_m3u { "📄 M3U" } else { "🔑 Xtream" };
                    ui.label(RichText::new(format!("{pname}  [{badge}]")).strong());
                    if is_active {
                        ui.label(RichText::new("ATIVO").color(pal.green).strong().size(11.5));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if can_delete && ui.small_button("🗑 Excluir").clicked() {
                            delete_id = Some(pid.clone());
                        }
                        if ui.small_button("✏ Renomear").clicked() {
                            app.rename_profile_target = Some((pid.clone(), pname.clone()));
                        }
                        if !is_active && ui.small_button("Ativar").clicked() {
                            switch_to = Some(pid.clone());
                        }
                    });
                });
            });
    }

    if let Some(pid) = switch_to {
        app.switch_profile(&pid);
    }
    if let Some(pid) = delete_id {
        if app.config.delete_profile(&pid, &app.paths) {
            let new_active = app.config.data.active_profile_id.clone();
            app.switch_profile(&new_active);
            app.show_toast("Perfil removido.");
        }
    }
}

fn render_security_system(app: &mut WelingtonIptvApp, ui: &mut Ui, pal: ThemePalette) {
    ui.label(RichText::new("Segurança, Cache, Logs & Atualizações").strong().size(16.0).color(pal.accent));
    ui.add_space(6.0);

    // Parental PIN
    let has_pin = app.config.active_profile().has_parental_pin();
    let unlocked = app.parental_session_unlocked;
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!(
            "Controle Parental (+18): {}",
            if !has_pin {
                "Desativado"
            } else if unlocked {
                "Desbloqueado nesta sessão"
            } else {
                "Ativo (conteúdo adulto oculto)"
            }
        )));
        if ui.button(if has_pin { "🔐 Alterar / Desativar PIN" } else { "🔐 Configurar PIN" }).clicked() {
            app.pin_dialog_mode = crate::ui::dialogs::PinDialogMode::Configure;
            app.pin_input.clear();
            app.show_pin_dialog = true;
        }
        if has_pin {
            if unlocked {
                if ui.button("🔒 Bloquear novamente").clicked() {
                    app.parental_session_unlocked = false;
                    app.reload_catalog_lists();
                }
            } else if ui.button("🔓 Desbloquear sessão").clicked() {
                app.pin_dialog_mode = crate::ui::dialogs::PinDialogMode::UnlockSession;
                app.pin_input.clear();
                app.show_pin_dialog = true;
            }
        }
    });

    ui.add_space(10.0);
    ui.separator();

    // Cache cleanup
    let img_sz = dir_size_bytes(&app.paths.image_cache_dir);
    let sub_sz = dir_size_bytes(&app.paths.subs_cache_dir);
    let epg_sz = dir_size_bytes(&app.paths.epg_cache_dir);
    ui.label(RichText::new(format!(
        "Cache em disco: Capas/Logos {} • Legendas {} • EPG {}",
        format_bytes(img_sz),
        format_bytes(sub_sz),
        format_bytes(epg_sz)
    )).color(pal.text_secondary));
    ui.horizontal(|ui| {
        if ui.button("🧹 Limpar Cache de Capas & Legendas").clicked() {
            let f1 = clear_dir_contents(&app.paths.image_cache_dir);
            let f2 = clear_dir_contents(&app.paths.subs_cache_dir);
            app.artwork.clear_memory();
            app.show_toast(&format!("Cache limpo ({} liberados).", format_bytes(f1 + f2)));
        }
        if ui.button("🧹 Limpar Cache EPG").clicked() {
            let f = clear_dir_contents(&app.paths.epg_cache_dir);
            app.show_toast(&format!("Cache EPG limpo ({} liberados).", format_bytes(f)));
        }
    });

    ui.add_space(10.0);
    ui.separator();

    // Local Crash Logs (zero telemetry)
    let log_count = app.crash_logs.list_logs().len();
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("Logs Locais de Falhas (zero telemetria): {log_count} arquivo(s)")));
        if ui.button("📋 Ver / Exportar Logs").clicked() {
            app.show_crash_logs_dialog = true;
        }
    });

    ui.add_space(10.0);
    ui.separator();

    // Updates & System Diagnostics
    ui.label(
        RichText::new(format!(
            "Welington IPTV Player Windows Portable v{APP_VERSION}\n\
             Pasta de dados: {} ({})\n\
             Motor libmpv: {}",
            app.paths.data_dir.display(),
            if app.paths.is_portable_mode { "Modo Portable" } else { "AppData" },
            if app.mpv.is_available() {
                app.mpv.library_path()
            } else {
                app.mpv.init_error().unwrap_or("Indisponível")
            }
        ))
        .size(12.0)
        .color(pal.text_muted),
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("⬆ Verificar Atualizações no GitHub").clicked() {
            app.check_for_updates_async(true);
        }
        if app.available_update.is_some() && ui.button("⬇ Abrir Atualização").clicked() {
            app.show_update_dialog = true;
        }
    });
}
