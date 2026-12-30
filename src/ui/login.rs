use crate::model::{Credentials, APP_VERSION};
use crate::ui::theme::ThemePalette;
use crate::ui::WelingtonIptvApp;
use egui::{Align, Color32, Layout, RichText, Rounding, Stroke, Ui, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginTab {
    Xtream,
    M3u,
    QrPairing,
}

pub fn render_login_screen(app: &mut WelingtonIptvApp, ui: &mut Ui, pal: ThemePalette) {
    ui.vertical_centered(|ui| {
        ui.add_space(28.0);
        ui.label(
            RichText::new("WELINGTON IPTV PLAYER")
                .size(28.0)
                .strong()
                .color(pal.accent),
        );
        ui.label(
            RichText::new(format!(
                "Windows Portable v{APP_VERSION} • Rust + libmpv • Conexão Direta (Sem Proxy)"
            ))
            .size(13.0)
            .color(pal.text_secondary),
        );
        ui.add_space(18.0);

        egui::Frame::none()
            .fill(pal.bg_panel)
            .stroke(Stroke::new(1.0_f32, pal.border))
            .rounding(Rounding::same(14.0))
            .inner_margin(egui::Margin::same(24.0))
            .show(ui, |ui| {
                ui.set_max_width(540.0);
                ui.set_min_width(460.0);

                // Profile switcher row when multiple profiles exist
                if app.config.data.profiles.len() > 1 {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Perfil:").color(pal.text_secondary));
                        let active_id = app.config.data.active_profile_id.clone();
                        let profiles: Vec<(String, String, bool)> = app
                            .config
                            .data
                            .profiles
                            .iter()
                            .map(|p| (p.id.clone(), p.name.clone(), p.is_kids))
                            .collect();
                        for (pid, pname, kids) in profiles {
                            let label = if kids { format!("👶 {pname}") } else { pname };
                            if ui.selectable_label(pid == active_id, label).clicked() && pid != active_id {
                                app.switch_profile(&pid);
                            }
                        }
                    });
                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(8.0);
                }

                // Login Mode Tabs
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(app.login_tab == LoginTab::Xtream, "🔑 Xtream Codes")
                        .clicked()
                    {
                        app.login_tab = LoginTab::Xtream;
                    }
                    if ui
                        .selectable_label(app.login_tab == LoginTab::M3u, "📄 Playlist M3U / Arquivo")
                        .clicked()
                    {
                        app.login_tab = LoginTab::M3u;
                    }
                    if ui
                        .selectable_label(app.login_tab == LoginTab::QrPairing, "📱 Parear Wi-Fi (QR)")
                        .clicked()
                    {
                        app.login_tab = LoginTab::QrPairing;
                        app.ensure_pairing_server_started();
                    }
                });
                ui.add_space(12.0);

                match app.login_tab {
                    LoginTab::Xtream => {
                        ui.label(RichText::new("URL do Servidor (HTTP ou HTTPS):").color(pal.text_secondary));
                        ui.add(
                            egui::TextEdit::singleline(&mut app.login_server)
                                .desired_width(f32::INFINITY)
                                .hint_text("http://servidor:8080 ou https://suite.lat"),
                        );
                        ui.add_space(8.0);

                        ui.label(RichText::new("Usuário:").color(pal.text_secondary));
                        ui.add(
                            egui::TextEdit::singleline(&mut app.login_user)
                                .desired_width(f32::INFINITY)
                                .hint_text("seu_usuario"),
                        );
                        ui.add_space(8.0);

                        ui.label(RichText::new("Senha:").color(pal.text_secondary));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut app.login_pass)
                                    .password(!app.login_show_pass)
                                    .desired_width(ui.available_width() - 75.0)
                                    .hint_text("sua_senha"),
                            );
                            if ui
                                .button(if app.login_show_pass { "Ocultar" } else { "Mostrar" })
                                .clicked()
                            {
                                app.login_show_pass = !app.login_show_pass;
                            }
                        });
                        ui.add_space(10.0);

                        ui.checkbox(
                            &mut app.config.data.settings.accept_invalid_tls_for_iptv,
                            "Aceitar HTTPS com certificado irregular/autoassinado (ex: servidores IPTV com cadeado vermelho)",
                        );
                        ui.add_space(14.0);

                        let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let can_submit = !app.is_syncing
                            && !app.login_server.trim().is_empty()
                            && !app.login_user.trim().is_empty()
                            && !app.login_pass.trim().is_empty();

                        if ui
                            .add_enabled(
                                can_submit,
                                egui::Button::new(
                                    RichText::new(if app.is_syncing {
                                        "Conectando e sincronizando..."
                                    } else {
                                        "▶ Entrar e Sincronizar Catálogo"
                                    })
                                    .strong()
                                    .color(Color32::WHITE),
                                )
                                .fill(pal.accent)
                                .min_size(Vec2::new(ui.available_width(), 38.0)),
                            )
                            .clicked()
                            || (can_submit && enter_pressed)
                        {
                            let mut srv = app.login_server.trim().to_string();
                            if !srv.starts_with("http://") && !srv.starts_with("https://") {
                                srv = format!("http://{srv}");
                            }
                            let creds = Credentials::new(
                                srv,
                                app.login_user.trim(),
                                app.login_pass.trim(),
                            );
                            app.start_login_and_sync(creds);
                        }
                    }

                    LoginTab::M3u => {
                        ui.label(
                            RichText::new("Link da Playlist M3U/M3U8 ou caminho de arquivo .m3u local:")
                                .color(pal.text_secondary),
                        );
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut app.login_m3u_url)
                                    .desired_width(ui.available_width() - 120.0)
                                    .hint_text("http://exemplo.com/lista.m3u8"),
                            );
                            if ui.button("📂 Arquivo...").clicked() {
                                if let Some(path) = pick_m3u_file_dialog() {
                                    app.login_m3u_url = path;
                                }
                            }
                        });
                        ui.add_space(14.0);

                        let can_submit = !app.is_syncing && !app.login_m3u_url.trim().is_empty();
                        if ui
                            .add_enabled(
                                can_submit,
                                egui::Button::new(
                                    RichText::new(if app.is_syncing {
                                        "Carregando Playlist..."
                                    } else {
                                        "▶ Carregar Playlist M3U"
                                    })
                                    .strong()
                                    .color(Color32::WHITE),
                                )
                                .fill(pal.accent)
                                .min_size(Vec2::new(ui.available_width(), 38.0)),
                            )
                            .clicked()
                        {
                            let creds = Credentials::for_m3u(app.login_m3u_url.trim());
                            app.start_login_and_sync(creds);
                        }
                    }

                    LoginTab::QrPairing => {
                        ui.label(
                            RichText::new("Receba sua conta direto do celular ou Android TV na mesma rede Wi-Fi:")
                                .color(pal.text_secondary),
                        );
                        ui.add_space(8.0);
                        if let Some(tex) = &app.pairing_qr_tex {
                            ui.vertical_centered(|ui| {
                                ui.image((tex.id(), Vec2::splat(175.0)));
                            });
                        }
                        if let Some(srv) = &app.pairing_server {
                            ui.label(
                                RichText::new(format!("Endereço local: {}", srv.pair_url()))
                                    .monospace()
                                    .size(12.0)
                                    .color(pal.accent),
                            );
                        }
                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Ou cole aqui a URL do QR exibido na sua Android TV para puxar conta + favoritos:")
                                .size(12.5)
                                .color(pal.text_secondary),
                        );
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut app.pairing_pull_url)
                                    .desired_width(ui.available_width() - 105.0)
                                    .hint_text("http://192.168.0.x:12345/pair?t=..."),
                            );
                            if ui.button("⬇ Importar").clicked() {
                                app.start_pull_from_pairing_url();
                            }
                        });
                    }
                }

                if app.is_syncing {
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new(&app.sync_status_text).color(pal.accent));
                    });
                }

                if let Some(err) = &app.login_error {
                    ui.add_space(10.0);
                    egui::Frame::none()
                        .fill(Color32::from_rgba_unmultiplied(239, 68, 68, 30))
                        .stroke(Stroke::new(1.0_f32, pal.live_red))
                        .rounding(Rounding::same(6.0))
                        .inner_margin(egui::Margin::same(8.0))
                        .show(ui, |ui| {
                            ui.label(RichText::new(err).color(Color32::from_rgb(252, 165, 165)));
                        });
                }

                // If active profile already has a local cached catalog, allow entering offline
                let (lc, vc, sc) = app.db.catalog_counts();
                if lc + vc + sc > 0 {
                    ui.add_space(10.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .button(format!("Voltar ao catálogo local ({lc} canais, {vc} filmes, {sc} séries)"))
                            .clicked()
                        {
                            app.show_login_screen = false;
                        }
                    });
                }
            });

        ui.add_space(14.0);
        if let Some(mpv_err) = app.mpv.init_error() {
            ui.label(RichText::new(format!("⚠ {mpv_err}")).color(pal.gold).size(12.0));
        } else {
            ui.label(
                RichText::new(format!(
                    "✓ Motor libmpv pronto ({}) • Modo {}",
                    app.mpv.library_path(),
                    if app.paths.is_portable_mode {
                        "Portable (./data)"
                    } else {
                        "AppData"
                    }
                ))
                .size(11.5)
                .color(pal.text_muted),
            );
        }
    });
}

#[cfg(windows)]
fn pick_m3u_file_dialog() -> Option<String> {
    rfd::FileDialog::new()
        .add_filter("Playlist M3U", &["m3u", "m3u8"])
        .pick_file()
        .map(|p| p.to_string_lossy().into_owned())
}

#[cfg(not(windows))]
fn pick_m3u_file_dialog() -> Option<String> {
    None
}
