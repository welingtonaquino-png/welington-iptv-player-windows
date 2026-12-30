pub mod details;
pub mod dialogs;
pub mod epg_guide;
pub mod home;
pub mod login;
pub mod player_hud;
pub mod settings;
pub mod theme;

use crate::artwork::ArtworkCache;
use crate::catalog::apply_quality_filter;
use crate::config::ConfigStore;
use crate::crash_log::CrashLogManager;
use crate::db::IptvDatabase;
use crate::model::{
    AccountInfo, Category, Credentials, EpgNowNext, EpgProgram, EpgReminder, SeriesInfo,
    StreamItem, StreamType, UpdateInfo, VodInfo,
};
use crate::pairing::{
    build_export_json, pull_from_remote_pair_url, render_qr_color_image, PairingPayload,
    QrPairingServer,
};
use crate::player::mpv_engine::{MpvEngine, PlaybackStats, PlayerEvent};
use crate::player::reconnect::ReconnectPolicy;
use crate::player::tracks::{
    pick_audio_track, pick_subtitle_track, MediaTrack, SubtitleDecision,
};
use crate::portable::PortablePaths;
use crate::subtitles::{
    download_subtitle_to_cache, resolve_opensubtitles_v1_download, search_online_subtitles,
    OnlineSubtitleHit,
};
use crate::ui::dialogs::PinDialogMode;
use crate::ui::login::LoginTab;
use crate::ui::settings::SettingsSection;
use crate::ui::theme::{apply_egui_theme, install_windows_native_fonts};
use crate::updater::{check_github_update, download_and_stage_portable_update};
use crate::xmltv::XmltvEngine;
use crate::xtream::XtreamClient;
use chrono::{Local, Utc};
use egui::{
    Align2, Area, Color32, Context, Id, Key, Order, RichText, Rounding, Stroke, TextureHandle,
    TextureOptions, Vec2,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainTab {
    Live,
    EpgGuide,
    Vod,
    Series,
    Favorites,
    ContinueWatching,
}

#[derive(Debug, Clone)]
pub struct ActivePlayback {
    pub item: StreamItem,
    pub display_title: String,
    pub subtitle_info: String,
    pub current_url: String,
    pub fallback_url: Option<String>,
    pub is_catchup: bool,
    pub using_hls: bool,
    pub vod_info: Option<VodInfo>,
    pub series_info: Option<SeriesInfo>,
    pub episode_index: Option<usize>,
    pub manual_audio_override: bool,
    pub manual_sub_override: bool,
    pub tracks_auto_applied: bool,
    pub reconnect: ReconnectPolicy,
    pub reconnect_due_ms: Option<i64>,
    pub status_banner: Option<String>,
    pub last_checkpoint_ms: i64,
}

enum BgEvent {
    SyncProgress(String),
    SyncDone {
        account: Option<AccountInfo>,
        result: Result<(usize, usize, usize, Option<String>), String>,
        silent: bool,
    },
    VodInfoLoaded(String, VodInfo),
    SeriesInfoLoaded(String, Result<SeriesInfo, String>),
    ShortEpgLoaded(String, EpgNowNext),
    FullDayEpgLoaded(String, Vec<EpgProgram>),
    OnlineSubsLoaded(Result<Vec<OnlineSubtitleHit>, String>),
    ExternalSubDownloaded(Result<PathBuf, String>),
    UpdateChecked {
        manual: bool,
        result: Result<Option<UpdateInfo>, String>,
    },
    UpdateStaged(Result<PathBuf, String>),
    PairingPullDone(Result<PairingPayload, String>),
}

pub struct WelingtonIptvApp {
    pub paths: PortablePaths,
    pub config: ConfigStore,
    pub db: IptvDatabase,
    pub xmltv: XmltvEngine,
    pub artwork: ArtworkCache,
    pub mpv: MpvEngine,
    pub crash_logs: CrashLogManager,
    bg_tx: Sender<BgEvent>,
    bg_rx: Receiver<BgEvent>,

    // Navigation & Login state
    pub show_login_screen: bool,
    pub login_tab: LoginTab,
    pub login_server: String,
    pub login_user: String,
    pub login_pass: String,
    pub login_show_pass: bool,
    pub login_m3u_url: String,
    pub login_error: Option<String>,
    pub is_syncing: bool,
    pub sync_status_text: String,
    pub account_info: Option<AccountInfo>,

    pub active_tab: MainTab,
    pub show_hidden_categories: bool,
    pub parental_session_unlocked: bool,
    pub theater_mode: bool,
    pub focus_search_requested: bool,
    pub cat_filter_query: String,
    pub tab_filter_query: String,

    // Catalog lists
    pub live_total_count: usize,
    pub live_categories: Vec<Category>,
    pub vod_categories: Vec<Category>,
    pub series_categories: Vec<Category>,
    pub selected_live_cat: String,
    pub selected_vod_cat: String,
    pub selected_series_cat: String,
    pub live_streams: Vec<StreamItem>,
    pub vod_streams: Vec<StreamItem>,
    pub series_streams: Vec<StreamItem>,
    pub global_search_query: String,
    pub global_search_results: Vec<StreamItem>,

    // On-demand Xtream short EPG fallback cache (for PPV/sports channels missing in XMLTV)
    short_epg_cache: HashMap<String, EpgNowNext>,
    short_epg_requested: std::collections::HashSet<String>,

    // Detail screens
    pub selected_vod_item: Option<StreamItem>,
    pub selected_vod_info: Option<VodInfo>,
    pub selected_series_item: Option<StreamItem>,
    pub selected_series_info: Option<SeriesInfo>,
    pub selected_series_error: Option<String>,
    pub selected_season: i32,

    // Playback & Player View / OS Fullscreen state
    pub playback: Option<ActivePlayback>,
    pub stats: PlaybackStats,
    pub cached_tracks: Vec<MediaTrack>,
    /// True when the full-window player screen is active (inside normal window OR OS fullscreen)
    pub is_player_view: bool,
    /// True ONLY when the OS window itself is in monitor-wide Fullscreen (`F` / button / double-click)
    pub is_os_fullscreen: bool,
    pub mini_always_on_top: bool,
    pub is_recording: bool,
    pub current_recording_path: Option<PathBuf>,
    was_minimized_muted: bool,
    pub fs_hud_visible: bool,
    pub fs_hud_last_touch: Instant,
    pub fs_show_mini_guide: bool,
    pub mini_guide_filter: String,
    pub mini_guide_only_favs: bool,
    pub fs_show_episode_drawer: bool,
    pub fs_show_audio_menu: bool,
    pub fs_show_more_menu: bool,
    pub fs_show_tech_info: bool,
    pub previous_channel_id: Option<String>,
    pub digit_buffer: String,
    pub digit_last_input: Instant,
    pub next_episode_countdown: Option<(usize, i32)>,
    pub next_ep_tick: Instant,
    pub sleep_timer_end_ms: Option<i64>,
    pub sleep_close_app: bool,

    // Periodic timers
    last_stats_poll: Instant,
    last_reminder_check: Instant,
    last_bg_epg_check: Instant,

    // Dialog states
    pub show_settings_dialog: bool,
    pub settings_tab: SettingsSection,
    pub epg_dialog_channel: Option<StreamItem>,
    pub epg_dialog_programs: Vec<EpgProgram>,
    pub epg_dialog_loading: bool,
    pub pending_reminder_choice: Option<(StreamItem, EpgProgram)>,
    pub show_reminders_dialog: bool,
    pub active_reminder_alert: Option<EpgReminder>,
    pub show_pin_dialog: bool,
    pub pin_dialog_mode: PinDialogMode,
    pub pin_input: String,
    pub show_new_profile_dialog: bool,
    pub new_prof_name: String,
    pub new_prof_is_kids: bool,
    pub new_prof_family_clone: bool,
    pub new_prof_is_m3u: bool,
    pub new_prof_server: String,
    pub new_prof_user: String,
    pub new_prof_pass: String,
    pub rename_profile_target: Option<(String, String)>,
    pub show_pairing_dialog: bool,
    pub pairing_server: Option<QrPairingServer>,
    pub pairing_qr_tex: Option<TextureHandle>,
    pub pairing_pull_url: String,
    pub show_crash_logs_dialog: bool,
    pub selected_crash_log_text: String,
    pub show_subtitles_dialog: bool,
    pub sub_url_or_path: String,
    pub sub_search_query: String,
    pub sub_search_lang: String,
    pub sub_searching: bool,
    pub sub_search_error: Option<String>,
    pub sub_search_results: Vec<OnlineSubtitleHit>,
    pub show_sleep_dialog: bool,
    pub show_affiliates_dialog: bool,
    pub affiliate_picker_family: String,
    pub available_update: Option<UpdateInfo>,
    pub show_update_dialog: bool,
    pub update_downloading: bool,
    pub staged_update_script: Option<PathBuf>,

    // Toast notification
    toast_text: Option<(String, Instant)>,
    egui_ctx: Context,
}

impl WelingtonIptvApp {
    pub fn new(cc: &eframe::CreationContext<'_>, paths: PortablePaths) -> Self {
        install_windows_native_fonts(&cc.egui_ctx);

        let config = ConfigStore::load(&paths);
        let active_id = config.data.active_profile_id.clone();
        let db = IptvDatabase::open(&paths.db_file_for_profile(&active_id))
            .unwrap_or_else(|_| IptvDatabase::open_in_memory().unwrap());
        let xmltv = XmltvEngine::new(paths.epg_cache_dir.clone());
        let artwork = ArtworkCache::new(
            paths.image_cache_dir.clone(),
            config.data.settings.accept_invalid_tls_for_iptv,
            Some(cc.egui_ctx.clone()),
        );
        let mpv = MpvEngine::init(&paths.exe_dir, &config.data.settings, &cc.egui_ctx);
        let crash_logs = CrashLogManager::new(paths.crash_logs_dir.clone());
        let (bg_tx, bg_rx) = mpsc::channel();

        let creds = config.active_credentials();
        let has_creds = creds.is_valid();
        let (lc, vc, sc) = db.catalog_counts();
        let show_login_screen = !has_creds || (lc + vc + sc == 0);

        let login_server = if !creds.is_m3u() { creds.server_url.clone() } else { String::new() };
        let login_user = if !creds.is_m3u() { creds.username.clone() } else { String::new() };
        let login_pass = if !creds.is_m3u() { creds.password.clone() } else { String::new() };
        let login_m3u_url = if creds.is_m3u() { creds.server_url.clone() } else { String::new() };

        let mut app = Self {
            paths,
            config,
            db,
            xmltv,
            artwork,
            mpv,
            crash_logs,
            bg_tx,
            bg_rx,
            show_login_screen,
            login_tab: if creds.is_m3u() { LoginTab::M3u } else { LoginTab::Xtream },
            login_server,
            login_user,
            login_pass,
            login_show_pass: false,
            login_m3u_url,
            login_error: None,
            is_syncing: false,
            sync_status_text: String::new(),
            account_info: None,
            active_tab: MainTab::Live,
            show_hidden_categories: false,
            parental_session_unlocked: false,
            theater_mode: false,
            focus_search_requested: false,
            cat_filter_query: String::new(),
            tab_filter_query: String::new(),
            live_total_count: 0,
            live_categories: Vec::new(),
            vod_categories: Vec::new(),
            series_categories: Vec::new(),
            selected_live_cat: "ALL".to_string(),
            selected_vod_cat: "ALL".to_string(),
            selected_series_cat: "ALL".to_string(),
            live_streams: Vec::new(),
            vod_streams: Vec::new(),
            series_streams: Vec::new(),
            global_search_query: String::new(),
            global_search_results: Vec::new(),
            short_epg_cache: HashMap::new(),
            short_epg_requested: std::collections::HashSet::new(),
            selected_vod_item: None,
            selected_vod_info: None,
            selected_series_item: None,
            selected_series_info: None,
            selected_series_error: None,
            selected_season: 1,
            playback: None,
            stats: PlaybackStats::default(),
            cached_tracks: Vec::new(),
            is_player_view: false,
            is_os_fullscreen: false,
            mini_always_on_top: false,
            is_recording: false,
            current_recording_path: None,
            was_minimized_muted: false,
            fs_hud_visible: true,
            fs_hud_last_touch: Instant::now(),
            fs_show_mini_guide: false,
            mini_guide_filter: String::new(),
            mini_guide_only_favs: false,
            fs_show_episode_drawer: false,
            fs_show_audio_menu: false,
            fs_show_more_menu: false,
            fs_show_tech_info: false,
            previous_channel_id: None,
            digit_buffer: String::new(),
            digit_last_input: Instant::now(),
            next_episode_countdown: None,
            next_ep_tick: Instant::now(),
            sleep_timer_end_ms: None,
            sleep_close_app: false,
            last_stats_poll: Instant::now(),
            last_reminder_check: Instant::now(),
            last_bg_epg_check: Instant::now(),
            show_settings_dialog: false,
            settings_tab: SettingsSection::PlayerAudio,
            epg_dialog_channel: None,
            epg_dialog_programs: Vec::new(),
            epg_dialog_loading: false,
            pending_reminder_choice: None,
            show_reminders_dialog: false,
            active_reminder_alert: None,
            show_pin_dialog: false,
            pin_dialog_mode: PinDialogMode::Configure,
            pin_input: String::new(),
            show_new_profile_dialog: false,
            new_prof_name: String::new(),
            new_prof_is_kids: false,
            new_prof_family_clone: true,
            new_prof_is_m3u: false,
            new_prof_server: String::new(),
            new_prof_user: String::new(),
            new_prof_pass: String::new(),
            rename_profile_target: None,
            show_pairing_dialog: false,
            pairing_server: None,
            pairing_qr_tex: None,
            pairing_pull_url: String::new(),
            show_crash_logs_dialog: false,
            selected_crash_log_text: String::new(),
            show_subtitles_dialog: false,
            sub_url_or_path: String::new(),
            sub_search_query: String::new(),
            sub_search_lang: "pt".to_string(),
            sub_searching: false,
            sub_search_error: None,
            sub_search_results: Vec::new(),
            show_sleep_dialog: false,
            show_affiliates_dialog: false,
            affiliate_picker_family: "globo".to_string(),
            available_update: None,
            show_update_dialog: false,
            update_downloading: false,
            staged_update_script: None,
            toast_text: None,
            egui_ctx: cc.egui_ctx.clone(),
        };

        app.reload_catalog_lists();

        if app.config.data.settings.external_epg_enabled {
            app.refresh_epg_if_needed(false);
        }
        app.check_for_updates_async(false);

        if has_creds && !app.show_login_screen {
            let last_sync = app.config.active_profile().last_sync_ms;
            let now_ms = Utc::now().timestamp_millis();
            if app.config.data.settings.silent_catalog_sync_24h
                && (now_ms - last_sync) > 24 * 3_600_000
            {
                app.trigger_catalog_sync(true);
            }
            if app.config.data.settings.auto_start_last_channel {
                let last_ch = app.config.active_profile().last_channel_id.clone();
                if !last_ch.is_empty() {
                    if let Some(ch) = app.db.get_stream_by_id(&last_ch, StreamType::Live) {
                        app.play_live_channel(ch, false);
                    }
                }
            }
        }

        if app.config.data.settings.always_on_top {
            cc.egui_ctx
                .send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        }

        app
    }

    pub fn select_main_tab(&mut self, tab: MainTab) {
        self.active_tab = tab;
        self.selected_vod_item = None;
        self.selected_series_item = None;
        self.selected_series_error = None;
        self.global_search_query.clear();
        self.tab_filter_query.clear();
        self.cat_filter_query.clear();
        self.reload_catalog_lists();
    }

    pub fn should_hide_adult(&self) -> bool {
        let prof = self.config.active_profile();
        (prof.is_kids || prof.has_parental_pin()) && !self.parental_session_unlocked
    }

    pub fn show_toast(&mut self, msg: &str) {
        self.toast_text = Some((msg.to_string(), Instant::now()));
    }

    pub fn touch_hud_timer(&mut self) {
        self.fs_hud_last_touch = Instant::now();
    }

    pub fn reload_catalog_lists(&mut self) {
        let hide = self.should_hide_adult();
        let inc_hidden = self.show_hidden_categories;
        self.live_categories = self.db.get_categories(StreamType::Live, hide, inc_hidden);
        self.vod_categories = self.db.get_categories(StreamType::Vod, hide, inc_hidden);
        self.series_categories = self.db.get_categories(StreamType::Series, hide, inc_hidden);
        self.live_total_count = self.db.catalog_counts().0;
        self.reload_live_streams();

        let sort = self.config.data.settings.sort_mode;
        let empty = HashMap::new();
        self.vod_streams = self.db.get_streams(
            StreamType::Vod,
            Some(&self.selected_vod_cat),
            "",
            hide,
            sort,
            &empty,
            15_000,
        );
        self.series_streams = self.db.get_streams(
            StreamType::Series,
            Some(&self.selected_series_cat),
            "",
            hide,
            sort,
            &empty,
            15_000,
        );
    }

    pub fn reload_live_streams(&mut self) {
        let hide = self.should_hide_adult();
        let raw = if self.selected_live_cat == "RECENTS" {
            self.db.get_recent_channels(hide)
        } else {
            let aff = self.config.active_profile().preferred_affiliates.clone();
            self.db.get_streams(
                StreamType::Live,
                Some(&self.selected_live_cat),
                "",
                hide,
                self.config.data.settings.sort_mode,
                &aff,
                25_000,
            )
        };
        self.live_streams = apply_quality_filter(raw, self.config.data.settings.quality_filter);
    }

    pub fn refresh_global_search(&mut self) {
        let q = self.global_search_query.trim();
        if q.len() < 2 {
            self.global_search_results.clear();
            return;
        }
        self.global_search_results = self.db.search_global(q, self.should_hide_adult(), 300);
    }

    pub fn switch_profile(&mut self, profile_id: &str) {
        if !self.config.switch_profile(profile_id) {
            return;
        }
        self.stop_playback();
        self.parental_session_unlocked = false;
        self.selected_vod_item = None;
        self.selected_series_item = None;
        self.selected_series_error = None;
        self.selected_live_cat = "ALL".to_string();
        self.selected_vod_cat = "ALL".to_string();
        self.selected_series_cat = "ALL".to_string();
        self.short_epg_cache.clear();
        self.short_epg_requested.clear();
        self.account_info = None;
        self.db = IptvDatabase::open(&self.paths.db_file_for_profile(profile_id))
            .unwrap_or_else(|_| IptvDatabase::open_in_memory().unwrap());

        let creds = self.config.active_credentials();
        self.login_server = if !creds.is_m3u() { creds.server_url.clone() } else { String::new() };
        self.login_user = if !creds.is_m3u() { creds.username.clone() } else { String::new() };
        self.login_pass = if !creds.is_m3u() { creds.password.clone() } else { String::new() };
        self.login_m3u_url = if creds.is_m3u() { creds.server_url.clone() } else { String::new() };

        self.reload_catalog_lists();
        let (lc, vc, sc) = self.db.catalog_counts();
        self.show_login_screen = !creds.is_valid() || (lc + vc + sc == 0);
        let pname = self.config.active_profile().name.clone();
        self.show_toast(&format!("Perfil ativo: {pname}"));
    }

    pub fn start_login_and_sync(&mut self, creds: Credentials) {
        self.login_error = None;
        self.config.set_active_credentials(&creds);
        self.trigger_catalog_sync(false);
    }

    pub fn trigger_catalog_sync(&mut self, silent: bool) {
        if self.is_syncing {
            return;
        }
        let creds = self.config.active_credentials();
        if !creds.is_valid() {
            self.login_error = Some("Informe servidor, usuário e senha (ou link M3U).".to_string());
            return;
        }
        self.is_syncing = true;
        self.sync_status_text = "Conectando ao servidor IPTV...".to_string();
        let tx = self.bg_tx.clone();
        let db_path = self.paths.db_file_for_profile(&self.config.data.active_profile_id);
        let accept_tls = self.config.data.settings.accept_invalid_tls_for_iptv;
        let ctx = self.egui_ctx.clone();

        std::thread::Builder::new()
            .name("catalog-sync".to_string())
            .spawn(move || {
                let client = XtreamClient::new(accept_tls);
                let account = match client.authenticate(&creds) {
                    Ok(acc) => Some(acc),
                    Err(e) => {
                        let _ = tx.send(BgEvent::SyncDone {
                            account: None,
                            result: Err(e),
                            silent,
                        });
                        ctx.request_repaint();
                        return;
                    }
                };
                let mut db = match IptvDatabase::open(&db_path) {
                    Ok(d) => d,
                    Err(e) => {
                        let _ = tx.send(BgEvent::SyncDone {
                            account,
                            result: Err(format!("Erro ao abrir SQLite: {e}")),
                            silent,
                        });
                        ctx.request_repaint();
                        return;
                    }
                };
                let res = client.sync_catalog(&creds, &mut db, |msg| {
                    let _ = tx.send(BgEvent::SyncProgress(msg.to_string()));
                    ctx.request_repaint();
                });
                let _ = tx.send(BgEvent::SyncDone {
                    account,
                    result: res,
                    silent,
                });
                ctx.request_repaint();
            })
            .ok();
    }

    pub fn refresh_epg_now(&mut self) {
        self.refresh_epg_if_needed(true);
        self.show_toast("Atualizando guia EPG em segundo plano...");
    }

    fn refresh_epg_if_needed(&mut self, force: bool) {
        let mut urls = Vec::new();
        let custom = self.config.active_profile().custom_epg_url.trim().to_string();
        if !custom.is_empty() {
            urls.push(custom);
        }
        let creds = self.config.active_credentials();
        if creds.is_valid() && !creds.is_m3u() {
            let xt_xmltv = creds.xmltv_url();
            if !xt_xmltv.is_empty() {
                urls.push(xt_xmltv);
            }
        }
        self.xmltv.refresh_async(
            urls,
            force,
            self.config.data.settings.accept_invalid_tls_for_iptv,
        );
    }

    pub fn current_epg_for_channel(&self, ch: &StreamItem) -> EpgNowNext {
        if let Some(epg) = self.xmltv.get_now_next(&ch.name, &ch.epg_channel_id) {
            return epg;
        }
        self.short_epg_cache
            .get(&ch.stream_id)
            .cloned()
            .unwrap_or_default()
    }

    pub fn ensure_short_epg_fallback(&mut self, ch: &StreamItem) {
        if self.xmltv.get_now_next(&ch.name, &ch.epg_channel_id).is_some() {
            return;
        }
        if self.short_epg_requested.contains(&ch.stream_id) {
            return;
        }
        let creds = self.config.active_credentials();
        if creds.is_m3u() || !creds.is_valid() {
            return;
        }
        self.short_epg_requested.insert(ch.stream_id.clone());
        let sid = ch.stream_id.clone();
        let tx = self.bg_tx.clone();
        let accept_tls = self.config.data.settings.accept_invalid_tls_for_iptv;
        let ctx = self.egui_ctx.clone();
        std::thread::spawn(move || {
            let mut client = XtreamClient::new(accept_tls);
            if let Some(epg) = client.fetch_short_epg(&creds, &sid) {
                let _ = tx.send(BgEvent::ShortEpgLoaded(sid, epg));
                ctx.request_repaint();
            }
        });
    }

    pub fn open_full_day_epg(&mut self, ch: StreamItem) {
        self.epg_dialog_channel = Some(ch.clone());
        self.epg_dialog_programs = self.xmltv.get_full_day(&ch.name, &ch.epg_channel_id, true);
        self.epg_dialog_loading = true;
        let creds = self.config.active_credentials();
        let tx = self.bg_tx.clone();
        let accept_tls = self.config.data.settings.accept_invalid_tls_for_iptv;
        let xmltv = self.xmltv.clone();
        let ctx = self.egui_ctx.clone();

        std::thread::spawn(move || {
            let client = XtreamClient::new(accept_tls);
            let mut progs = client.fetch_full_day_epg(&creds, &ch.stream_id, ch.tv_archive);
            if progs.is_empty() {
                progs = xmltv.get_full_day(&ch.name, &ch.epg_channel_id, true);
            }
            let _ = tx.send(BgEvent::FullDayEpgLoaded(ch.stream_id, progs));
            ctx.request_repaint();
        });
    }

    pub fn open_catalog_item(&mut self, item: StreamItem) {
        match item.stream_type {
            StreamType::Live => self.play_live_channel(item, true),
            StreamType::Vod => self.open_vod_details(item),
            StreamType::Series => self.open_series_details(item),
        }
    }

    pub fn open_vod_details(&mut self, item: StreamItem) {
        self.selected_series_item = None;
        self.selected_series_error = None;
        self.selected_vod_item = Some(item.clone());
        self.selected_vod_info = None;
        let creds = self.config.active_credentials();
        let tx = self.bg_tx.clone();
        let accept_tls = self.config.data.settings.accept_invalid_tls_for_iptv;
        let ctx = self.egui_ctx.clone();
        std::thread::spawn(move || {
            let client = XtreamClient::new(accept_tls);
            let info = client.fetch_vod_info(&creds, &item);
            let _ = tx.send(BgEvent::VodInfoLoaded(item.stream_id, info));
            ctx.request_repaint();
        });
    }

    pub fn open_series_details(&mut self, item: StreamItem) {
        self.selected_vod_item = None;
        self.selected_series_item = Some(item.clone());
        self.selected_series_info = None;
        self.selected_series_error = None;
        self.selected_season = 1;
        let creds = self.config.active_credentials();
        let tx = self.bg_tx.clone();
        let accept_tls = self.config.data.settings.accept_invalid_tls_for_iptv;
        let ctx = self.egui_ctx.clone();
        std::thread::spawn(move || {
            let client = XtreamClient::new(accept_tls);
            let res = client.fetch_series_info(&creds, &item);
            let _ = tx.send(BgEvent::SeriesInfoLoaded(item.stream_id, res));
            ctx.request_repaint();
        });
    }

    pub fn play_live_channel(&mut self, ch: StreamItem, open_player: bool) {
        if let Some(cur) = &self.playback {
            if cur.item.stream_type == StreamType::Live && cur.item.stream_id != ch.stream_id {
                self.previous_channel_id = Some(cur.item.stream_id.clone());
            }
        }
        self.save_current_watch_checkpoint();
        self.is_recording = false;
        self.current_recording_path = None;
        self.ensure_short_epg_fallback(&ch);

        let creds = self.config.active_credentials();
        let use_hls = self.config.data.settings.prefer_hls_live;
        let url = creds.build_stream_url(&ch, use_hls);
        self.db.record_recent_channel(&ch.stream_id);
        self.config.active_profile_mut().last_channel_id = ch.stream_id.clone();
        self.config.save();

        self.next_episode_countdown = None;
        self.playback = Some(ActivePlayback {
            display_title: ch.name.clone(),
            subtitle_info: String::new(),
            item: ch,
            current_url: url.clone(),
            fallback_url: None,
            is_catchup: false,
            using_hls: use_hls,
            vod_info: None,
            series_info: None,
            episode_index: None,
            manual_audio_override: false,
            manual_sub_override: false,
            tracks_auto_applied: false,
            reconnect: ReconnectPolicy::new(),
            reconnect_due_ms: None,
            status_banner: Some("Conectando ao canal...".to_string()),
            last_checkpoint_ms: Utc::now().timestamp_millis(),
        });
        self.mpv.load_url(&url, 0, false, &self.config.data.settings);
        if open_player {
            self.open_player_view(&self.egui_ctx.clone(), self.is_os_fullscreen);
        }
    }

    pub fn play_catchup_program(&mut self, ch: StreamItem, prog: EpgProgram) {
        self.save_current_watch_checkpoint();
        self.is_recording = false;
        self.current_recording_path = None;
        let creds = self.config.active_credentials();
        let use_hls = self.config.data.settings.prefer_hls_live;
        let url = creds.build_timeshift_url(&ch.stream_id, prog.start_ms, prog.end_ms, use_hls);
        let fallback = creds.build_timeshift_fallback_url(&ch.stream_id, prog.start_ms, prog.end_ms);

        self.next_episode_countdown = None;
        self.playback = Some(ActivePlayback {
            display_title: format!("{} — {}", ch.name, prog.title),
            subtitle_info: format!("Catch-up ({})", prog.time_range_str()),
            item: ch,
            current_url: url.clone(),
            fallback_url: if fallback.is_empty() { None } else { Some(fallback) },
            is_catchup: true,
            using_hls: use_hls,
            vod_info: None,
            series_info: None,
            episode_index: None,
            manual_audio_override: false,
            manual_sub_override: false,
            tracks_auto_applied: false,
            reconnect: ReconnectPolicy::new(),
            reconnect_due_ms: None,
            status_banner: Some("Abrindo gravação Catch-up...".to_string()),
            last_checkpoint_ms: Utc::now().timestamp_millis(),
        });
        self.mpv.load_url(&url, 0, true, &self.config.data.settings);
        self.open_player_view(&self.egui_ctx.clone(), false);
    }

    pub fn play_vod_movie(&mut self, item: StreamItem, start_pos_ms: i64) {
        self.save_current_watch_checkpoint();
        self.is_recording = false;
        self.current_recording_path = None;
        let creds = self.config.active_credentials();
        let url = creds.build_vod_url(&item.stream_id, &item.container_extension);
        let vod_info = self
            .selected_vod_info
            .as_ref()
            .filter(|v| v.stream_id == item.stream_id)
            .cloned();
        self.next_episode_countdown = None;
        self.playback = Some(ActivePlayback {
            display_title: item.name.clone(),
            subtitle_info: "Filme".to_string(),
            item,
            current_url: url.clone(),
            fallback_url: None,
            is_catchup: false,
            using_hls: false,
            vod_info,
            series_info: None,
            episode_index: None,
            manual_audio_override: false,
            manual_sub_override: false,
            tracks_auto_applied: false,
            reconnect: ReconnectPolicy::new(),
            reconnect_due_ms: None,
            status_banner: Some("Carregando filme...".to_string()),
            last_checkpoint_ms: Utc::now().timestamp_millis(),
        });
        self.mpv.load_url(&url, start_pos_ms, true, &self.config.data.settings);
        // Desktop PC: open Netflix-style player inside the current window (NEVER force OS fullscreen!)
        self.open_player_view(&self.egui_ctx.clone(), false);
    }

    pub fn play_series_episode(
        &mut self,
        series_item: StreamItem,
        series_info: SeriesInfo,
        ep_index: usize,
        from_start: bool,
    ) {
        let Some(ep) = series_info.episodes.get(ep_index).cloned() else {
            return;
        };
        self.save_current_watch_checkpoint();
        self.is_recording = false;
        self.current_recording_path = None;
        let creds = self.config.active_credentials();
        let url = creds.build_episode_url(&ep.id, &ep.container_extension);
        let start_ms = if from_start {
            0
        } else {
            self.db.get_saved_position_ms(&ep.id, StreamType::Series)
        };
        self.next_episode_countdown = None;
        let label = format!("T{} E{:02} — {}", ep.season, ep.episode_num, ep.title);
        self.playback = Some(ActivePlayback {
            display_title: format!("{} — T{} E{:02}", series_info.name, ep.season, ep.episode_num),
            subtitle_info: label,
            item: series_item,
            current_url: url.clone(),
            fallback_url: None,
            is_catchup: false,
            using_hls: false,
            vod_info: None,
            series_info: Some(series_info),
            episode_index: Some(ep_index),
            manual_audio_override: false,
            manual_sub_override: false,
            tracks_auto_applied: false,
            reconnect: ReconnectPolicy::new(),
            reconnect_due_ms: None,
            status_banner: Some("Carregando episódio...".to_string()),
            last_checkpoint_ms: Utc::now().timestamp_millis(),
        });
        self.mpv.load_url(&url, start_ms, true, &self.config.data.settings);
        // Desktop PC: open Netflix-style player inside the current window (NEVER force OS fullscreen!)
        self.open_player_view(&self.egui_ctx.clone(), false);
    }

    pub fn play_next_episode_now(&mut self) {
        self.next_episode_countdown = None;
        let Some(pb) = self.playback.clone() else {
            return;
        };
        let (Some(series), Some(idx)) = (pb.series_info, pb.episode_index) else {
            return;
        };
        let next_idx = idx + 1;
        if next_idx < series.episodes.len() {
            self.play_series_episode(pb.item, series, next_idx, true);
        }
    }

    pub fn stop_playback(&mut self) {
        self.save_current_watch_checkpoint();
        if self.is_recording {
            self.mpv.stop_recording();
            self.is_recording = false;
            self.current_recording_path = None;
        }
        self.mpv.stop();
        self.playback = None;
        self.next_episode_countdown = None;
        self.is_player_view = false;
        if self.is_os_fullscreen {
            self.is_os_fullscreen = false;
            self.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        self.fs_show_mini_guide = false;
        self.fs_show_episode_drawer = false;
        self.fs_show_audio_menu = false;
        self.fs_show_more_menu = false;
    }

    pub fn toggle_recording(&mut self) {
        if self.is_recording {
            self.mpv.stop_recording();
            self.is_recording = false;
            if let Some(p) = self.current_recording_path.take() {
                self.show_toast(&format!(
                    "Gravação salva em: {}",
                    p.file_name().and_then(|n| n.to_str()).unwrap_or("gravacoes")
                ));
            }
            return;
        }
        let Some(pb) = &self.playback else {
            self.show_toast("Inicie um canal ou vídeo antes de gravar.");
            return;
        };
        let safe_name: String = pb
            .display_title
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .take(36)
            .collect();
        let ts = Local::now().format("%Y%m%d_%H%M%S");
        let path = self.paths.recordings_dir.join(format!("{safe_name}_{ts}.ts"));
        let _ = std::fs::create_dir_all(&self.paths.recordings_dir);
        self.mpv.start_recording(&path);
        self.is_recording = true;
        self.current_recording_path = Some(path);
        self.show_toast("Gravação DVR iniciada em ./data/gravacoes/");
    }

    pub fn take_screenshot(&mut self) {
        let Some(pb) = &self.playback else {
            self.show_toast("Nenhum vídeo ativo para capturar.");
            return;
        };
        let safe_name: String = pb
            .display_title
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .take(30)
            .collect();
        let ts = Local::now().format("%Y%m%d_%H%M%S");
        let _ = std::fs::create_dir_all(&self.paths.screenshots_dir);
        let path = self.paths.screenshots_dir.join(format!("{safe_name}_{ts}.png"));
        self.mpv.save_screenshot(&path);
        self.show_toast("Captura salva em ./data/screenshots/");
    }

    pub fn export_backup_json(&mut self) {
        let sync_data = self.db.export_sync_json();
        let backup = serde_json::json!({
            "app": "WelingtonIPTV-Windows",
            "version": crate::model::APP_VERSION,
            "exportedAt": Utc::now().to_rfc3339(),
            "config": self.config.data,
            "activeProfileSyncData": sync_data
        });
        let Ok(pretty) = serde_json::to_string_pretty(&backup) else {
            return;
        };

        let target = pick_backup_save_path(&self.paths.data_dir);
        if let Some(path) = target {
            match std::fs::write(&path, pretty.as_bytes()) {
                Ok(()) => self.show_toast(&format!("Backup salvo em {}", path.display())),
                Err(e) => self.show_toast(&format!("Erro ao salvar backup: {e}")),
            }
        }
    }

    pub fn import_backup_json(&mut self) {
        let Some(path) = pick_backup_open_path(&self.paths.data_dir) else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            self.show_toast("Não foi possível ler o arquivo de backup.");
            return;
        };
        let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) else {
            self.show_toast("Arquivo de backup JSON inválido.");
            return;
        };
        let mut msg = Vec::new();
        if let Some(sync_val) = val.get("activeProfileSyncData") {
            let n = self.db.import_sync_json(sync_val);
            msg.push(format!("{n} favoritos/históricos"));
        }
        if let Some(cfg_val) = val.get("config") {
            if let Ok(parsed) = serde_json::from_value::<crate::config::AppConfigData>(cfg_val.clone()) {
                self.config.data.settings = parsed.settings;
                self.config.save();
                msg.push("configurações".to_string());
            }
        }
        self.reload_catalog_lists();
        self.show_toast(&format!("Backup restaurado: {}", msg.join(" e ")));
    }

    /// Opens the full-window player screen. Only enters OS monitor fullscreen when `os_fullscreen` is true.
    pub fn open_player_view(&mut self, ctx: &Context, os_fullscreen: bool) {
        self.is_player_view = true;
        self.fs_hud_visible = true;
        self.touch_hud_timer();
        if os_fullscreen && !self.mini_always_on_top {
            self.is_os_fullscreen = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
    }

    /// Toggles real monitor-wide OS fullscreen without closing the player (triggered by `F`, button, or double-click).
    pub fn toggle_os_fullscreen(&mut self, ctx: &Context) {
        if self.mini_always_on_top {
            self.toggle_mini_always_on_top(ctx);
        }
        if !self.is_player_view {
            if self.playback.is_some() {
                self.open_player_view(ctx, true);
            }
            return;
        }
        self.is_os_fullscreen = !self.is_os_fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.is_os_fullscreen));
        self.fs_hud_visible = true;
        self.touch_hud_timer();
    }

    /// Exits OS monitor fullscreen while keeping the player open inside the normal app window.
    pub fn exit_os_fullscreen_only(&mut self, ctx: &Context) {
        if self.is_os_fullscreen {
            self.is_os_fullscreen = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            self.fs_hud_visible = true;
            self.touch_hud_timer();
        }
    }

    /// Closes the player view, returning to Series Episodes / Movie Details (stopping VOD/Series)
    /// or to the Live TV 3-zone preview (keeping the live channel playing seamlessly).
    pub fn close_player_view(&mut self, ctx: &Context) {
        self.is_player_view = false;
        self.fs_show_mini_guide = false;
        self.fs_show_episode_drawer = false;
        self.fs_show_audio_menu = false;
        self.fs_show_more_menu = false;
        if self.is_os_fullscreen {
            self.is_os_fullscreen = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        let is_live = self
            .playback
            .as_ref()
            .map(|p| p.item.stream_type == StreamType::Live && !p.is_catchup)
            .unwrap_or(false);
        if !is_live {
            self.save_current_watch_checkpoint();
            self.mpv.stop();
            self.playback = None;
            self.next_episode_countdown = None;
        }
    }

    pub fn toggle_mini_always_on_top(&mut self, ctx: &Context) {
        self.mini_always_on_top = !self.mini_always_on_top;
        self.config.data.settings.always_on_top = self.mini_always_on_top;
        self.config.save();
        if self.mini_always_on_top {
            self.is_os_fullscreen = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(500.0, 282.0)));
            if self.playback.is_some() {
                self.is_player_view = true;
            }
            self.show_toast("Mini-PiP sem bordas ativado — arraste pelo vídeo (tecla T para restaurar)");
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                self.config.data.settings.window_width.max(1180.0),
                self.config.data.settings.window_height.max(720.0),
            )));
            let is_live = self
                .playback
                .as_ref()
                .map(|p| p.item.stream_type == StreamType::Live && !p.is_catchup)
                .unwrap_or(false);
            if is_live {
                self.is_player_view = false;
            }
        }
    }

    pub fn toggle_live_protocol(&mut self) {
        let Some(pb) = self.playback.as_mut() else {
            return;
        };
        if pb.item.stream_type != StreamType::Live || pb.is_catchup {
            return;
        }
        pb.using_hls = !pb.using_hls;
        let creds = self.config.active_credentials();
        let url = creds.build_stream_url(&pb.item, pb.using_hls);
        pb.current_url = url.clone();
        pb.reconnect.reset();
        pb.reconnect_due_ms = None;
        let label = if pb.using_hls { "HLS (.m3u8)" } else { "MPEG-TS (.ts)" };
        pb.status_banner = Some(format!("Trocando para {label}..."));
        self.mpv.load_url(&url, 0, false, &self.config.data.settings);
    }

    pub fn manual_reconnect(&mut self) {
        let Some(pb) = self.playback.as_mut() else {
            return;
        };
        pb.reconnect.reset();
        pb.reconnect_due_ms = None;
        let url = pb.current_url.clone();
        let is_vod = pb.item.stream_type != StreamType::Live || pb.is_catchup;
        let resume_pos = if is_vod { self.stats.position_ms } else { 0 };
        pb.status_banner = Some("Reconectando manualmente...".to_string());
        self.mpv.load_url(&url, resume_pos, is_vod, &self.config.data.settings);
    }

    pub fn zap_channel(&mut self, delta: isize) {
        if self.live_streams.is_empty() {
            return;
        }
        let cur_id = self
            .playback
            .as_ref()
            .map(|p| p.item.stream_id.clone())
            .unwrap_or_default();
        let cur_idx = self
            .live_streams
            .iter()
            .position(|c| c.stream_id == cur_id)
            .unwrap_or(0) as isize;
        let len = self.live_streams.len() as isize;
        let next_idx = (cur_idx + delta).rem_euclid(len) as usize;
        let ch = self.live_streams[next_idx].clone();
        self.play_live_channel(ch, self.is_player_view);
    }

    pub fn recall_previous_channel(&mut self) {
        let Some(prev_id) = self.previous_channel_id.clone() else {
            self.show_toast("Nenhum canal anterior registrado.");
            return;
        };
        if let Some(ch) = self.db.get_stream_by_id(&prev_id, StreamType::Live) {
            self.play_live_channel(ch, self.is_player_view);
        }
    }

    pub fn set_volume(&mut self, vol: f32) {
        let v = vol.clamp(0.0, 150.0);
        self.config.data.settings.volume = v;
        if v > 0.0 {
            self.config.data.settings.muted = false;
            self.mpv.set_muted(false);
        }
        self.mpv.set_volume(v);
        self.config.save();
    }

    pub fn adjust_volume(&mut self, delta: f32) {
        let next = self.config.data.settings.volume + delta;
        self.set_volume(next);
        self.show_toast(&format!("Volume: {:.0}%", self.config.data.settings.volume));
    }

    pub fn toggle_mute(&mut self) {
        self.config.data.settings.muted = !self.config.data.settings.muted;
        self.mpv.set_muted(self.config.data.settings.muted);
        self.config.save();
    }

    pub fn cycle_aspect_mode(&mut self) {
        self.config.data.settings.aspect_mode = self.config.data.settings.aspect_mode.next();
        self.mpv.set_aspect_mode(self.config.data.settings.aspect_mode);
        self.config.save();
        self.show_toast(&format!(
            "Formato: {}",
            self.config.data.settings.aspect_mode.label()
        ));
    }

    pub fn open_subtitle_dialog(&mut self) {
        if let Some(pb) = &self.playback {
            self.sub_search_query = pb.display_title.clone();
        }
        self.sub_search_error = None;
        self.show_subtitles_dialog = true;
    }

    pub fn load_external_subtitle(&mut self, path_or_url: &str) {
        if path_or_url.starts_with("http://") || path_or_url.starts_with("https://") {
            let dir = self.paths.subs_cache_dir.clone();
            let url = path_or_url.to_string();
            let accept_tls = self.config.data.settings.accept_invalid_tls_for_iptv;
            let tx = self.bg_tx.clone();
            let ctx = self.egui_ctx.clone();
            std::thread::spawn(move || {
                let res = download_subtitle_to_cache(&dir, &url, accept_tls);
                let _ = tx.send(BgEvent::ExternalSubDownloaded(res));
                ctx.request_repaint();
            });
            self.show_toast("Baixando legenda externa...");
        } else {
            self.mpv.add_external_subtitle(path_or_url);
            if let Some(pb) = &mut self.playback {
                pb.manual_sub_override = true;
            }
            self.show_toast("Legenda carregada!");
        }
    }

    pub fn start_online_subtitle_search(&mut self) {
        self.sub_searching = true;
        self.sub_search_error = None;
        self.sub_search_results.clear();
        let query = self.sub_search_query.clone();
        let lang = self.sub_search_lang.clone();
        let api_key = self.config.data.settings.opensubtitles_api_key.clone();
        let tx = self.bg_tx.clone();
        let ctx = self.egui_ctx.clone();
        std::thread::spawn(move || {
            let res = search_online_subtitles(&query, &lang, &api_key);
            let _ = tx.send(BgEvent::OnlineSubsLoaded(res));
            ctx.request_repaint();
        });
    }

    pub fn apply_online_subtitle(&mut self, hit: OnlineSubtitleHit) {
        let dir = self.paths.subs_cache_dir.clone();
        let api_key = self.config.data.settings.opensubtitles_api_key.clone();
        let accept_tls = self.config.data.settings.accept_invalid_tls_for_iptv;
        let tx = self.bg_tx.clone();
        let ctx = self.egui_ctx.clone();
        std::thread::spawn(move || {
            let url_res = if let Some(fid) = hit.file_id {
                resolve_opensubtitles_v1_download(fid, &api_key)
            } else {
                Ok(hit.download_url)
            };
            let res = url_res.and_then(|u| download_subtitle_to_cache(&dir, &u, accept_tls));
            let _ = tx.send(BgEvent::ExternalSubDownloaded(res));
            ctx.request_repaint();
        });
        self.show_toast("Baixando legenda selecionada...");
    }

    pub fn launch_external_player(&mut self, url: &str) {
        let custom = self.config.data.settings.external_player_path.trim().to_string();
        let launched = if !custom.is_empty() {
            std::process::Command::new(&custom).arg(url).spawn().is_ok()
        } else {
            #[cfg(windows)]
            {
                let candidates = [
                    r"C:\Program Files\VideoLAN\VLC\vlc.exe",
                    r"C:\Program Files (x86)\VideoLAN\VLC\vlc.exe",
                    "mpv.exe",
                ];
                candidates
                    .iter()
                    .any(|p| std::process::Command::new(p).arg(url).spawn().is_ok())
            }
            #[cfg(not(windows))]
            {
                ["vlc", "mpv"]
                    .iter()
                    .any(|p| std::process::Command::new(p).arg(url).spawn().is_ok())
            }
        };
        if launched {
            self.mpv.set_paused(true);
            self.show_toast("Aberto no player externo!");
        } else {
            self.show_toast("Configure o caminho de vlc.exe ou mpv.exe em Config -> Player & Áudio.");
        }
    }

    pub fn ensure_pairing_server_started(&mut self) {
        if self.pairing_server.is_some() {
            return;
        }
        let creds = self.config.active_credentials();
        let export_json = if creds.is_valid() {
            Some(build_export_json(&creds, self.db.export_sync_json()))
        } else {
            None
        };
        let logs = self.crash_logs.export_all_bundle();
        if let Ok(srv) = QrPairingServer::start(export_json, logs) {
            if let Some(img) = render_qr_color_image(&srv.pair_url(), 5) {
                self.pairing_qr_tex = Some(self.egui_ctx.load_texture(
                    "pairing_qr_code",
                    img,
                    TextureOptions::NEAREST,
                ));
            }
            self.pairing_server = Some(srv);
        }
    }

    pub fn start_pull_from_pairing_url(&mut self) {
        let url = self.pairing_pull_url.clone();
        let tx = self.bg_tx.clone();
        let ctx = self.egui_ctx.clone();
        std::thread::spawn(move || {
            let res = pull_from_remote_pair_url(&url);
            let _ = tx.send(BgEvent::PairingPullDone(res));
            ctx.request_repaint();
        });
        self.show_toast("Conectando ao dispositivo na rede Wi-Fi...");
    }

    pub fn check_for_updates_async(&mut self, manual: bool) {
        let bucket = self.config.data.settings.ota_rollout_bucket;
        let tx = self.bg_tx.clone();
        let ctx = self.egui_ctx.clone();
        std::thread::spawn(move || {
            let res = check_github_update(bucket, manual);
            let _ = tx.send(BgEvent::UpdateChecked { manual, result: res });
            ctx.request_repaint();
        });
    }

    pub fn start_download_update(&mut self, info: UpdateInfo) {
        self.update_downloading = true;
        let updates_dir = self.paths.updates_dir.clone();
        let exe_dir = self.paths.exe_dir.clone();
        let tx = self.bg_tx.clone();
        let ctx = self.egui_ctx.clone();
        std::thread::spawn(move || {
            let res = download_and_stage_portable_update(&info, &updates_dir, &exe_dir);
            let _ = tx.send(BgEvent::UpdateStaged(res));
            ctx.request_repaint();
        });
    }

    fn handle_dropped_files(&mut self, ctx: &Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for f in dropped {
            let Some(path) = f.path else {
                continue;
            };
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let path_str = path.to_string_lossy().into_owned();
            match ext.as_str() {
                "srt" | "ass" | "vtt" | "sub" => {
                    if self.playback.is_some() {
                        self.load_external_subtitle(&path_str);
                    } else {
                        self.show_toast("Inicie um vídeo antes de arrastar uma legenda.");
                    }
                }
                "m3u" | "m3u8" => {
                    let creds = Credentials::for_m3u(&path_str);
                    self.start_login_and_sync(creds);
                    self.show_toast("Importando playlist M3U arrastada...");
                }
                _ => {}
            }
        }
    }

    fn save_current_watch_checkpoint(&mut self) {
        let Some(pb) = &self.playback else {
            return;
        };
        if pb.is_catchup || pb.item.stream_type == StreamType::Live {
            return;
        }
        let pos = self.stats.position_ms;
        let dur = self.stats.duration_ms;
        if pos < 10_000 || dur < 30_000 {
            return;
        }
        if let (Some(series), Some(idx)) = (&pb.series_info, pb.episode_index) {
            if let Some(ep) = series.episodes.get(idx) {
                let lbl = format!("T{} E{:02}", ep.season, ep.episode_num);
                self.db.save_watch_progress(
                    &ep.id,
                    StreamType::Series,
                    pos,
                    dur,
                    &series.series_id,
                    &lbl,
                );
            }
        } else if pb.item.stream_type == StreamType::Vod {
            self.db.save_watch_progress(
                &pb.item.stream_id,
                StreamType::Vod,
                pos,
                dur,
                "",
                "",
            );
        }
    }

    fn apply_preferred_tracks_once(&mut self) {
        let Some(pb) = self.playback.as_mut() else {
            return;
        };
        if pb.tracks_auto_applied {
            return;
        }
        let tracks = self.mpv.list_tracks();
        if tracks.is_empty() {
            return;
        }
        self.cached_tracks = tracks.clone();
        pb.tracks_auto_applied = true;

        if !pb.manual_audio_override {
            if let Some(aid) = pick_audio_track(&tracks, &self.config.data.settings.preferred_audio_lang) {
                self.mpv.set_audio_track(aid);
            }
        }
        if !pb.manual_sub_override {
            let refreshed = self.mpv.list_tracks();
            let audio_t: Vec<_> = refreshed.iter().filter(|t| t.track_type == "audio").cloned().collect();
            let sub_t: Vec<_> = refreshed.iter().filter(|t| t.track_type == "sub").cloned().collect();
            match pick_subtitle_track(&sub_t, &audio_t, &self.config.data.settings.preferred_subtitle_lang) {
                SubtitleDecision::Disable => self.mpv.set_subtitle_track(None),
                SubtitleDecision::Select(sid) => self.mpv.set_subtitle_track(Some(sid)),
                SubtitleDecision::KeepCurrent => {}
            }
        }
    }

    fn handle_playback_error_or_freeze(&mut self, reason: &str) {
        let creds = self.config.active_credentials();
        let initial_hls = self.config.data.settings.prefer_hls_live;
        let Some(pb) = self.playback.as_mut() else {
            return;
        };

        if pb.is_catchup {
            if let Some(fb) = pb.fallback_url.take() {
                pb.current_url = fb.clone();
                pb.status_banner = Some("Tentando URL alternativa de Catch-up...".to_string());
                self.mpv.load_url(&fb, self.stats.position_ms, true, &self.config.data.settings);
                return;
            }
        }

        let is_live = pb.item.stream_type == StreamType::Live && !pb.is_catchup;
        if let Some(step) = pb.reconnect.next_step(is_live, initial_hls) {
            pb.using_hls = step.use_hls;
            if is_live {
                pb.current_url = creds.build_stream_url(&pb.item, step.use_hls);
            }
            let proto = if step.switched_protocol {
                if step.use_hls { " (alternando p/ HLS)" } else { " (alternando p/ TS)" }
            } else {
                ""
            };
            pb.status_banner = Some(format!(
                "{reason} | Reconectando ({}/{}) em {:.1}s{proto}...",
                step.attempt,
                step.max_attempts,
                step.delay_ms as f64 / 1000.0
            ));
            pb.reconnect_due_ms = Some(Utc::now().timestamp_millis() + step.delay_ms as i64);
        } else {
            pb.status_banner = Some(format!(
                "{reason} | Falha após tentativas automáticas. Clique em Reconectar."
            ));
            pb.reconnect_due_ms = None;
        }
    }

    fn process_background_events(&mut self) {
        while let Ok(ev) = self.bg_rx.try_recv() {
            match ev {
                BgEvent::SyncProgress(msg) => {
                    self.sync_status_text = msg;
                }
                BgEvent::SyncDone { account, result, silent } => {
                    self.is_syncing = false;
                    if let Some(acc) = account {
                        self.account_info = Some(acc);
                    }
                    match result {
                        Ok((lc, vc, sc, m3u_epg)) => {
                            self.config.active_profile_mut().last_sync_ms =
                                Utc::now().timestamp_millis();
                            if let Some(epg_u) = m3u_epg {
                                if self.config.active_profile().custom_epg_url.is_empty() {
                                    self.config.active_profile_mut().custom_epg_url = epg_u;
                                }
                            }
                            self.config.save();
                            self.show_login_screen = false;
                            self.login_error = None;
                            self.reload_catalog_lists();
                            if self.config.data.settings.external_epg_enabled {
                                self.refresh_epg_if_needed(false);
                            }
                            if !silent {
                                self.show_toast(&format!(
                                    "Catálogo pronto: {lc} canais, {vc} filmes, {sc} séries!"
                                ));
                            }
                        }
                        Err(err) => {
                            if !silent {
                                self.login_error = Some(err.clone());
                                self.show_toast(&err);
                            }
                        }
                    }
                }
                BgEvent::VodInfoLoaded(id, info) => {
                    if self.selected_vod_item.as_ref().map(|i| i.stream_id.as_str()) == Some(&id) {
                        self.selected_vod_info = Some(info.clone());
                    }
                    if let Some(pb) = &mut self.playback {
                        if pb.item.stream_type == StreamType::Vod && pb.item.stream_id == id {
                            pb.vod_info = Some(info);
                        }
                    }
                }
                BgEvent::SeriesInfoLoaded(id, res) => {
                    if self.selected_series_item.as_ref().map(|i| i.stream_id.as_str()) == Some(&id) {
                        match res {
                            Ok(info) => {
                                self.selected_series_error = None;
                                self.selected_series_info = Some(info);
                            }
                            Err(e) => {
                                self.selected_series_error = Some(e.clone());
                                self.show_toast(&format!("Erro carregando série: {e}"));
                            }
                        }
                    }
                }
                BgEvent::ShortEpgLoaded(sid, epg) => {
                    self.short_epg_cache.insert(sid, epg);
                }
                BgEvent::FullDayEpgLoaded(ch_id, progs) => {
                    if self.epg_dialog_channel.as_ref().map(|c| c.stream_id.as_str()) == Some(&ch_id) {
                        self.epg_dialog_programs = progs;
                        self.epg_dialog_loading = false;
                    }
                }
                BgEvent::OnlineSubsLoaded(res) => {
                    self.sub_searching = false;
                    match res {
                        Ok(hits) => {
                            if hits.is_empty() {
                                self.sub_search_error = Some("Nenhuma legenda encontrada.".to_string());
                            }
                            self.sub_search_results = hits;
                        }
                        Err(e) => self.sub_search_error = Some(e),
                    }
                }
                BgEvent::ExternalSubDownloaded(res) => match res {
                    Ok(path) => {
                        self.mpv.add_external_subtitle(&path.to_string_lossy());
                        if let Some(pb) = &mut self.playback {
                            pb.manual_sub_override = true;
                        }
                        self.show_toast("Legenda externa aplicada!");
                    }
                    Err(e) => self.show_toast(&e),
                },
                BgEvent::UpdateChecked { manual, result } => match result {
                    Ok(Some(upd)) => {
                        let mandatory = upd.is_mandatory;
                        self.available_update = Some(upd);
                        if manual || mandatory {
                            self.show_update_dialog = true;
                        }
                    }
                    Ok(None) => {
                        if manual {
                            self.show_toast("Você já está na versão mais recente!");
                        }
                    }
                    Err(e) => {
                        if manual {
                            self.show_toast(&e);
                        }
                    }
                },
                BgEvent::UpdateStaged(res) => {
                    self.update_downloading = false;
                    match res {
                        Ok(script) => {
                            self.staged_update_script = Some(script);
                        }
                        Err(e) => self.show_toast(&e),
                    }
                }
                BgEvent::PairingPullDone(res) => match res {
                    Ok(payload) => self.apply_pairing_payload(payload),
                    Err(e) => self.show_toast(&e),
                },
            }
        }

        let incoming = self
            .pairing_server
            .as_ref()
            .and_then(|srv| srv.try_recv());
        if let Some(payload) = incoming {
            self.apply_pairing_payload(payload);
        }
    }

    fn apply_pairing_payload(&mut self, payload: PairingPayload) {
        let mut msg = Vec::new();
        if let Some(sync_val) = &payload.sync_data {
            let n = self.db.import_sync_json(sync_val);
            if n > 0 {
                msg.push(format!("{n} favoritos/históricos importados"));
            }
        }
        if let Some(creds) = payload.credentials {
            self.show_pairing_dialog = false;
            self.start_login_and_sync(creds);
            msg.push("conta recebida — sincronizando".to_string());
        } else {
            self.reload_catalog_lists();
        }
        if !msg.is_empty() {
            self.show_toast(&format!("Pareamento Wi-Fi: {}", msg.join(" | ")));
        }
    }

    fn poll_playback_and_timers(&mut self, ctx: &Context) {
        let now_ms = Utc::now().timestamp_millis();

        // Auto-mute on Windows minimize if enabled
        if self.config.data.settings.mute_on_minimize {
            let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
            if minimized && !self.was_minimized_muted && !self.config.data.settings.muted {
                self.was_minimized_muted = true;
                self.mpv.set_muted(true);
            } else if !minimized && self.was_minimized_muted {
                self.was_minimized_muted = false;
                self.mpv.set_muted(self.config.data.settings.muted);
            }
        }

        // 1. Drain libmpv events
        let events = self.mpv.poll_events();
        for ev in events {
            match ev {
                PlayerEvent::FileLoaded => {
                    self.apply_preferred_tracks_once();
                }
                PlayerEvent::PlaybackRestart => {
                    if let Some(pb) = &mut self.playback {
                        pb.status_banner = None;
                        pb.reconnect_due_ms = None;
                        pb.reconnect.on_playback_healthy(self.stats.position_ms, now_ms);
                    }
                    self.apply_preferred_tracks_once();
                }
                PlayerEvent::EndFile { eof, error } => {
                    if error {
                        self.handle_playback_error_or_freeze("Queda de sinal");
                    } else if eof {
                        let is_live = self
                            .playback
                            .as_ref()
                            .map(|p| p.item.stream_type == StreamType::Live && !p.is_catchup)
                            .unwrap_or(false);
                        if is_live {
                            self.handle_playback_error_or_freeze("Stream interrompido");
                        } else {
                            self.handle_vod_or_episode_completed();
                        }
                    }
                }
            }
        }

        // 2. Poll playback stats every 300ms while active
        if self.playback.is_some() && self.last_stats_poll.elapsed() >= Duration::from_millis(300) {
            self.last_stats_poll = Instant::now();
            self.stats = self.mpv.poll_stats();

            let reconnect_url = self.playback.as_ref().and_then(|pb| {
                pb.reconnect_due_ms
                    .filter(|&due| now_ms >= due)
                    .map(|_| {
                        (
                            pb.current_url.clone(),
                            pb.item.stream_type != StreamType::Live || pb.is_catchup,
                        )
                    })
            });
            if let Some((url, is_vod)) = reconnect_url {
                if let Some(pb) = &mut self.playback {
                    pb.reconnect_due_ms = None;
                }
                let pos = if is_vod { self.stats.position_ms } else { 0 };
                self.mpv.load_url(&url, pos, is_vod, &self.config.data.settings);
            } else if self.stats.playing && !self.stats.paused {
                let mut frozen = false;
                if let Some(pb) = &mut self.playback {
                    if pb.status_banner.is_some() && self.stats.width > 0 {
                        pb.status_banner = None;
                    }
                    pb.reconnect.record_position_sample(self.stats.position_ms, now_ms);
                    if pb.reconnect.is_frozen(now_ms) && pb.reconnect_due_ms.is_none() {
                        frozen = true;
                    }
                }
                if frozen {
                    self.handle_playback_error_or_freeze("Congelamento detectado (14s)");
                }
            }

            let should_checkpoint = self
                .playback
                .as_ref()
                .map(|pb| {
                    !pb.is_catchup
                        && pb.item.stream_type != StreamType::Live
                        && now_ms - pb.last_checkpoint_ms >= 15_000
                })
                .unwrap_or(false);
            if should_checkpoint && self.stats.playing {
                self.save_current_watch_checkpoint();
                if let Some(pb) = &mut self.playback {
                    pb.last_checkpoint_ms = now_ms;
                }
            }

            // Keep HUD visible while paused so Netflix-style pause info overlay stays on screen
            if self.is_player_view
                && self.fs_hud_visible
                && !self.stats.paused
                && !self.fs_show_mini_guide
                && !self.fs_show_episode_drawer
                && !self.fs_show_audio_menu
                && !self.fs_show_more_menu
                && self.fs_hud_last_touch.elapsed() >= Duration::from_secs(4)
            {
                self.fs_hud_visible = false;
            }

            ctx.request_repaint_after(Duration::from_millis(300));
        }

        // 3. Next Episode 10s countdown tick
        if let Some((next_idx, secs)) = self.next_episode_countdown {
            if self.next_ep_tick.elapsed() >= Duration::from_secs(1) {
                self.next_ep_tick = Instant::now();
                if secs <= 1 {
                    self.play_next_episode_now();
                } else {
                    self.next_episode_countdown = Some((next_idx, secs - 1));
                }
            }
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        // 4. Digit zapping commit after 1.3s pause
        if !self.digit_buffer.is_empty() && self.digit_last_input.elapsed() >= Duration::from_millis(1300) {
            let num_str = std::mem::take(&mut self.digit_buffer);
            if let Ok(num) = num_str.parse::<usize>() {
                if num == 0 {
                    self.recall_previous_channel();
                } else if num >= 1 && num <= self.live_streams.len() {
                    let ch = self.live_streams[num - 1].clone();
                    self.play_live_channel(ch, self.is_player_view);
                } else {
                    self.show_toast(&format!("Canal {num} não encontrado nesta lista."));
                }
            }
        }

        // 5. Sleep timer enforcement
        if let Some(end_ms) = self.sleep_timer_end_ms {
            if now_ms >= end_ms {
                self.sleep_timer_end_ms = None;
                self.stop_playback();
                if self.sleep_close_app {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                } else {
                    self.show_toast("Sleep Timer concluído — reprodução pausada.");
                }
            }
        }

        // 6. Persistent EPG reminders check every 5s
        if self.last_reminder_check.elapsed() >= Duration::from_secs(5) {
            self.last_reminder_check = Instant::now();
            let due = self.db.pop_due_reminders(now_ms);
            for rem in due {
                if rem.auto_switch {
                    if let Some(ch) = self.db.get_stream_by_id(&rem.stream_id, StreamType::Live) {
                        self.play_live_channel(ch, true);
                        self.show_toast(&format!(
                            "Troca automática: {} ({})",
                            rem.program_title, rem.channel_name
                        ));
                    }
                } else {
                    self.active_reminder_alert = Some(rem);
                }
            }
        }

        // 7. Background 12h EPG refresh timer
        if self.config.data.settings.background_epg_sync_enabled
            && self.config.data.settings.external_epg_enabled
            && self.last_bg_epg_check.elapsed() >= Duration::from_secs(12 * 3600)
        {
            self.last_bg_epg_check = Instant::now();
            self.refresh_epg_if_needed(true);
        }
    }

    fn handle_vod_or_episode_completed(&mut self) {
        let Some(pb) = self.playback.clone() else {
            return;
        };
        if pb.is_catchup {
            self.show_toast("Replay Catch-up finalizado.");
            return;
        }
        if let (Some(series), Some(idx)) = (&pb.series_info, pb.episode_index) {
            if let Some(ep) = series.episodes.get(idx) {
                let next_idx = idx + 1;
                let has_next = next_idx < series.episodes.len();
                let next_label = series
                    .episodes
                    .get(next_idx)
                    .map(|n| format!("Próx: T{} E{:02}", n.season, n.episode_num))
                    .unwrap_or_default();
                self.db.on_series_episode_completed(
                    &series.series_id,
                    &ep.id,
                    has_next,
                    &next_label,
                );
                if has_next && self.config.data.settings.auto_play_next_episode {
                    self.next_episode_countdown = Some((next_idx, 10));
                    self.next_ep_tick = Instant::now();
                }
            }
        } else if pb.item.stream_type == StreamType::Vod {
            self.db.remove_watch_history(&pb.item.stream_id, StreamType::Vod);
            self.show_toast("Filme concluído!");
        }
    }

    fn handle_keyboard_shortcuts(&mut self, ctx: &Context) {
        if self.show_login_screen {
            return;
        }

        // Ctrl+F focuses global search even from anywhere
        let ctrl_f = ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::F));
        if ctrl_f && !self.is_player_view {
            self.focus_search_requested = true;
            return;
        }

        // Ctrl+1..6 switches main tabs
        let ctrl_tab = ctx.input(|i| {
            if !i.modifiers.ctrl {
                return None;
            }
            if i.key_pressed(Key::Num1) {
                Some(MainTab::Live)
            } else if i.key_pressed(Key::Num2) {
                Some(MainTab::EpgGuide)
            } else if i.key_pressed(Key::Num3) {
                Some(MainTab::Vod)
            } else if i.key_pressed(Key::Num4) {
                Some(MainTab::Series)
            } else if i.key_pressed(Key::Num5) {
                Some(MainTab::Favorites)
            } else if i.key_pressed(Key::Num6) {
                Some(MainTab::ContinueWatching)
            } else {
                None
            }
        });
        if let Some(t) = ctrl_tab {
            if !self.is_player_view {
                self.select_main_tab(t);
            }
            return;
        }

        if ctx.wants_keyboard_input() {
            return;
        }

        let mut digit_pressed: Option<char> = None;
        let mut toggle_fs = false;
        let mut toggle_theater = false;
        let mut escape = false;
        let mut play_pause = false;
        let mut zap_up = false;
        let mut zap_down = false;
        let mut left_arrow = false;
        let mut right_arrow = false;
        let mut toggle_mute = false;
        let mut toggle_mini = false;
        let mut toggle_info = false;
        let mut reconnect = false;
        let mut open_sleep = false;
        let mut screenshot = false;

        ctx.input(|i| {
            if i.key_pressed(Key::F) {
                toggle_fs = true;
            }
            if i.key_pressed(Key::W) {
                toggle_theater = true;
            }
            if i.key_pressed(Key::Escape) {
                escape = true;
            }
            if i.key_pressed(Key::Space) || i.key_pressed(Key::K) {
                play_pause = true;
            }
            if i.key_pressed(Key::PageUp) || (self.is_player_view && i.key_pressed(Key::ArrowUp)) {
                zap_up = true;
            }
            if i.key_pressed(Key::PageDown) || (self.is_player_view && i.key_pressed(Key::ArrowDown)) {
                zap_down = true;
            }
            if self.is_player_view && i.key_pressed(Key::ArrowLeft) {
                left_arrow = true;
            }
            if self.is_player_view && i.key_pressed(Key::ArrowRight) {
                right_arrow = true;
            }
            if i.key_pressed(Key::M) {
                toggle_mute = true;
            }
            if i.key_pressed(Key::T) {
                toggle_mini = true;
            }
            if i.key_pressed(Key::I) {
                toggle_info = true;
            }
            if i.key_pressed(Key::R) {
                reconnect = true;
            }
            if i.key_pressed(Key::S) {
                open_sleep = true;
            }
            if i.key_pressed(Key::F12) {
                screenshot = true;
            }
            for (k, ch) in [
                (Key::Num0, '0'),
                (Key::Num1, '1'),
                (Key::Num2, '2'),
                (Key::Num3, '3'),
                (Key::Num4, '4'),
                (Key::Num5, '5'),
                (Key::Num6, '6'),
                (Key::Num7, '7'),
                (Key::Num8, '8'),
                (Key::Num9, '9'),
            ] {
                if i.key_pressed(k) {
                    digit_pressed = Some(ch);
                }
            }
        });

        if escape {
            if self.fs_show_mini_guide
                || self.fs_show_episode_drawer
                || self.fs_show_audio_menu
                || self.fs_show_more_menu
            {
                self.fs_show_mini_guide = false;
                self.fs_show_episode_drawer = false;
                self.fs_show_audio_menu = false;
                self.fs_show_more_menu = false;
            } else if self.mini_always_on_top {
                self.toggle_mini_always_on_top(ctx);
            } else if self.is_os_fullscreen {
                // First Esc exits OS monitor fullscreen, keeping video playing in the window!
                self.exit_os_fullscreen_only(ctx);
            } else if self.is_player_view {
                self.close_player_view(ctx);
            } else if self.selected_vod_item.is_some() || self.selected_series_item.is_some() {
                self.selected_vod_item = None;
                self.selected_series_item = None;
                self.selected_series_error = None;
            }
        }
        if toggle_fs && self.playback.is_some() {
            self.toggle_os_fullscreen(ctx);
        }
        if toggle_theater && !self.is_player_view && self.active_tab == MainTab::Live {
            self.theater_mode = !self.theater_mode;
        }
        if play_pause && self.playback.is_some() {
            self.mpv.toggle_pause();
            self.fs_hud_visible = true;
            self.touch_hud_timer();
        }
        if toggle_mute {
            self.toggle_mute();
        }
        if toggle_mini {
            self.toggle_mini_always_on_top(ctx);
        }
        if toggle_info && self.playback.is_some() {
            self.fs_show_tech_info = !self.fs_show_tech_info;
        }
        if reconnect && self.playback.is_some() {
            self.manual_reconnect();
        }
        if open_sleep {
            self.show_sleep_dialog = true;
        }
        if screenshot && self.playback.is_some() {
            self.take_screenshot();
        }

        let is_live = self
            .playback
            .as_ref()
            .map(|p| p.item.stream_type == StreamType::Live && !p.is_catchup)
            .unwrap_or(false);

        if zap_up && is_live {
            self.zap_channel(-1);
        }
        if zap_down && is_live {
            self.zap_channel(1);
        }
        if left_arrow {
            if is_live {
                self.fs_show_mini_guide = !self.fs_show_mini_guide;
            } else {
                self.mpv.seek_relative_sec(-10.0);
                self.fs_hud_visible = true;
                self.touch_hud_timer();
            }
        }
        if right_arrow && !is_live && self.playback.is_some() {
            self.mpv.seek_relative_sec(10.0);
            self.fs_hud_visible = true;
            self.touch_hud_timer();
        }
        if let Some(d) = digit_pressed {
            if self.playback.is_some() && is_live && self.digit_buffer.len() < 4 {
                self.digit_buffer.push(d);
                self.digit_last_input = Instant::now();
            }
        }
    }
}

impl eframe::App for WelingtonIptvApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        let pal = apply_egui_theme(
            ctx,
            self.config.data.settings.theme,
            self.config.data.settings.font_scale,
        );

        let newly_resolved = self.artwork.poll(ctx);
        for (key, url) in newly_resolved {
            if let Some((t_str, sid)) = key.split_once(':') {
                self.db.update_stream_icon(sid, StreamType::from_db(t_str), &url);
            }
        }

        self.handle_dropped_files(ctx);
        self.process_background_events();
        self.poll_playback_and_timers(ctx);
        self.handle_keyboard_shortcuts(ctx);

        if self.is_player_view && self.playback.is_some() {
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(Color32::BLACK))
                .show(ctx, |ui| {
                    player_hud::render_fullscreen_player(self, ui, pal);
                });
        } else if self.show_login_screen {
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(pal.bg_root))
                .show(ctx, |ui| {
                    login::render_login_screen(self, ui, pal);
                });
        } else {
            egui::TopBottomPanel::top("top_nav_bar")
                .frame(
                    egui::Frame::none()
                        .fill(pal.bg_panel)
                        .inner_margin(egui::Margin::symmetric(16.0, 9.0))
                        .stroke(Stroke::new(1.0_f32, pal.border)),
                )
                .show(ctx, |ui| {
                    home::render_top_nav(self, ui, pal);
                });

            egui::CentralPanel::default()
                .frame(
                    egui::Frame::none()
                        .fill(pal.bg_root)
                        .inner_margin(egui::Margin::same(10.0)),
                )
                .show(ctx, |ui| {
                    if self.is_syncing {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new(&self.sync_status_text).color(pal.accent));
                        });
                    }
                    // Details screens ALWAYS take priority over global search so clicking a searched
                    // Movie or Series opens its page immediately!
                    if self.selected_vod_item.is_some() {
                        details::render_vod_details(self, ui, pal);
                    } else if self.selected_series_item.is_some() {
                        details::render_series_details(self, ui, pal);
                    } else if !self.global_search_query.trim().is_empty() {
                        home::render_global_search_results(self, ui, pal);
                    } else {
                        match self.active_tab {
                            MainTab::Live => home::render_live_3zone(self, ui, pal),
                            MainTab::EpgGuide => epg_guide::render_epg_guide(self, ui, pal),
                            MainTab::Vod => home::render_poster_catalog(self, ui, pal, StreamType::Vod),
                            MainTab::Series => home::render_poster_catalog(self, ui, pal, StreamType::Series),
                            MainTab::Favorites => home::render_favorites_or_continue(self, ui, pal, false),
                            MainTab::ContinueWatching => home::render_favorites_or_continue(self, ui, pal, true),
                        }
                    }
                });
        }

        settings::render_settings_modal(self, ctx, pal);
        dialogs::render_all_dialogs(self, ctx, pal);

        if let Some((msg, at)) = &self.toast_text {
            if at.elapsed() < Duration::from_secs(4) {
                Area::new(Id::new("app_toast_banner"))
                    .order(Order::Tooltip)
                    .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -24.0))
                    .show(ctx, |ui| {
                        egui::Frame::none()
                            .fill(Color32::from_rgba_unmultiplied(15, 23, 42, 238))
                            .stroke(Stroke::new(1.2_f32, pal.accent))
                            .rounding(Rounding::same(10.0))
                            .inner_margin(egui::Margin::symmetric(16.0, 9.0))
                            .show(ui, |ui| {
                                ui.label(RichText::new(msg).color(Color32::WHITE).strong());
                            });
                    });
                ctx.request_repaint_after(Duration::from_millis(500));
            } else {
                self.toast_text = None;
            }
        }
    }

    fn on_exit(&mut self, gl: Option<&glow::Context>) {
        self.save_current_watch_checkpoint();
        if let Some(srv) = self.pairing_server.take() {
            srv.stop();
        }
        self.config.save();
        self.mpv.shutdown(gl);
    }
}

#[cfg(windows)]
fn pick_backup_save_path(default_dir: &std::path::Path) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_directory(default_dir)
        .set_file_name("welington_iptv_backup.json")
        .add_filter("Backup JSON", &["json"])
        .save_file()
}

#[cfg(not(windows))]
fn pick_backup_save_path(default_dir: &std::path::Path) -> Option<PathBuf> {
    Some(default_dir.join("welington_iptv_backup.json"))
}

#[cfg(windows)]
fn pick_backup_open_path(default_dir: &std::path::Path) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_directory(default_dir)
        .add_filter("Backup JSON", &["json"])
        .pick_file()
}

#[cfg(not(windows))]
fn pick_backup_open_path(default_dir: &std::path::Path) -> Option<PathBuf> {
    let p = default_dir.join("welington_iptv_backup.json");
    p.exists().then_some(p)
}
