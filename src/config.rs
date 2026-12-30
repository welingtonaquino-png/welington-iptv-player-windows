use crate::crypto::{hash_pin, random_token_hex, verify_pin, PortableCrypto};
use crate::model::{
    AppTheme, AspectMode, AudioNormMode, Credentials, FontScale, QualityFilter, SortMode,
    VodAudioMode,
};
use crate::portable::PortablePaths;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileEntry {
    pub id: String,
    pub name: String,
    pub is_kids: bool,
    pub is_m3u: bool,
    /// Encrypted server / credentials fields
    pub server_url: String,
    pub username: String,
    pub password_enc: String,
    pub parental_pin_hash: String,
    pub last_sync_ms: i64,
    pub last_channel_id: String,
    pub last_category_id: String,
    pub preferred_affiliates: HashMap<String, (String, String)>,
    pub recent_searches: Vec<String>,
    pub custom_epg_url: String,
}

impl ProfileEntry {
    pub fn default_profile() -> Self {
        Self {
            id: "default".to_string(),
            name: "Principal".to_string(),
            is_kids: false,
            is_m3u: false,
            server_url: String::new(),
            username: String::new(),
            password_enc: String::new(),
            parental_pin_hash: String::new(),
            last_sync_ms: 0,
            last_channel_id: String::new(),
            last_category_id: "ALL".to_string(),
            preferred_affiliates: HashMap::new(),
            recent_searches: Vec::new(),
            custom_epg_url: String::new(),
        }
    }

    pub fn credentials(&self, crypto: &PortableCrypto) -> Credentials {
        Credentials {
            server_url: self.server_url.clone(),
            username: self.username.clone(),
            password: crypto.decrypt(&self.password_enc),
        }
    }

    pub fn set_credentials(&mut self, creds: &Credentials, crypto: &PortableCrypto) {
        self.server_url = creds.server_url.trim().to_string();
        self.username = creds.username.trim().to_string();
        self.password_enc = crypto.encrypt(creds.password.trim());
        self.is_m3u = creds.is_m3u();
    }

    pub fn has_credentials(&self, crypto: &PortableCrypto) -> bool {
        self.credentials(crypto).is_valid()
    }

    pub fn has_parental_pin(&self) -> bool {
        !self.parental_pin_hash.is_empty()
    }

    pub fn verify_parental_pin(&self, candidate: &str) -> bool {
        verify_pin(candidate, &self.parental_pin_hash)
    }

    pub fn set_parental_pin(&mut self, pin: &str) {
        self.parental_pin_hash = hash_pin(pin);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: AppTheme,
    pub font_scale: FontScale,
    pub prefer_hls_live: bool,
    pub software_video_decode: bool,
    pub buffer_ms: u32,
    pub audio_norm: AudioNormMode,
    pub vod_audio_mode: VodAudioMode,
    pub aspect_mode: AspectMode,
    pub volume: f32,
    pub muted: bool,
    pub preferred_audio_lang: String,    // "pt", "en", "es", "orig"
    pub preferred_subtitle_lang: String, // "auto_pt", "pt", "en", "es", "off"
    pub auto_play_next_episode: bool,
    pub external_epg_enabled: bool,
    pub background_epg_sync_enabled: bool,
    pub auto_start_last_channel: bool,
    pub silent_catalog_sync_24h: bool,
    pub always_on_top: bool,
    pub quality_filter: QualityFilter,
    pub sort_mode: SortMode,
    pub ota_rollout_bucket: i32,
    pub accept_invalid_tls_for_iptv: bool,
    pub opensubtitles_api_key: String,
    pub external_player_path: String,
    pub window_width: f32,
    pub window_height: f32,
    pub deinterlace: bool,
    pub brightness: i32,
    pub contrast: i32,
    pub saturation: i32,
    pub sharpen: f32,
    pub cat_panel_width: f32,
    pub preview_panel_width: f32,
    pub categories_collapsed: bool,
    pub mute_on_minimize: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        let bucket = (rand::random::<u32>() % 100) as i32;
        Self {
            theme: AppTheme::SkyBlue,
            font_scale: FontScale::Normal,
            prefer_hls_live: false,
            software_video_decode: false,
            buffer_ms: 1500,
            audio_norm: AudioNormMode::Strong,
            vod_audio_mode: VodAudioMode::Auto,
            aspect_mode: AspectMode::Fit,
            volume: 100.0,
            muted: false,
            preferred_audio_lang: "pt".to_string(),
            preferred_subtitle_lang: "auto_pt".to_string(),
            auto_play_next_episode: true,
            external_epg_enabled: true,
            background_epg_sync_enabled: true,
            auto_start_last_channel: true,
            silent_catalog_sync_24h: true,
            always_on_top: false,
            quality_filter: QualityFilter::All,
            sort_mode: SortMode::Default,
            ota_rollout_bucket: bucket,
            accept_invalid_tls_for_iptv: true,
            opensubtitles_api_key: String::new(),
            external_player_path: String::new(),
            window_width: 1280.0,
            window_height: 760.0,
            deinterlace: false,
            brightness: 0,
            contrast: 0,
            saturation: 0,
            sharpen: 0.0,
            cat_panel_width: 225.0,
            preview_panel_width: 440.0,
            categories_collapsed: false,
            mute_on_minimize: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfigData {
    pub schema_version: u32,
    pub active_profile_id: String,
    pub profiles: Vec<ProfileEntry>,
    pub settings: AppSettings,
}

impl Default for AppConfigData {
    fn default() -> Self {
        Self {
            schema_version: 2,
            active_profile_id: "default".to_string(),
            profiles: vec![ProfileEntry::default_profile()],
            settings: AppSettings::default(),
        }
    }
}

pub struct ConfigStore {
    config_path: PathBuf,
    pub crypto: PortableCrypto,
    pub data: AppConfigData,
}

impl ConfigStore {
    pub fn load(paths: &PortablePaths) -> Self {
        let crypto = PortableCrypto::load_or_create(&paths.keystore_file());
        let config_path = paths.config_file();
        let mut data: AppConfigData = fs::read_to_string(&config_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        if data.profiles.is_empty() {
            data.profiles.push(ProfileEntry::default_profile());
        }
        if !data.profiles.iter().any(|p| p.id == data.active_profile_id) {
            data.active_profile_id = data.profiles[0].id.clone();
        }
        data.settings.ota_rollout_bucket = data.settings.ota_rollout_bucket.clamp(0, 99);

        let store = Self {
            config_path,
            crypto,
            data,
        };
        store.save();
        store
    }

    pub fn save(&self) {
        if let Some(parent) = self.config_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.data) {
            let tmp = self.config_path.with_extension("json.tmp");
            if fs::write(&tmp, json.as_bytes()).is_ok() {
                let _ = fs::rename(&tmp, &self.config_path);
            }
        }
    }

    pub fn active_profile(&self) -> &ProfileEntry {
        self.data
            .profiles
            .iter()
            .find(|p| p.id == self.data.active_profile_id)
            .unwrap_or(&self.data.profiles[0])
    }

    pub fn active_profile_mut(&mut self) -> &mut ProfileEntry {
        let active_id = self.data.active_profile_id.clone();
        let idx = self
            .data
            .profiles
            .iter()
            .position(|p| p.id == active_id)
            .unwrap_or(0);
        &mut self.data.profiles[idx]
    }

    pub fn active_credentials(&self) -> Credentials {
        self.active_profile().credentials(&self.crypto)
    }

    pub fn set_active_credentials(&mut self, creds: &Credentials) {
        let active_id = self.data.active_profile_id.clone();
        let idx = self
            .data
            .profiles
            .iter()
            .position(|p| p.id == active_id)
            .unwrap_or(0);
        self.data.profiles[idx].set_credentials(creds, &self.crypto);
        self.save();
    }

    pub fn create_profile(
        &mut self,
        name: &str,
        creds: Option<&Credentials>,
        is_kids: bool,
        clone_active_list: bool,
    ) -> String {
        let id = format!("p_{}", random_token_hex(6));
        let mut entry = ProfileEntry {
            id: id.clone(),
            name: name.trim().to_string(),
            is_kids,
            ..ProfileEntry::default_profile()
        };

        if let Some(c) = creds {
            entry.set_credentials(c, &self.crypto);
        } else if clone_active_list {
            let active_creds = self.active_credentials();
            entry.set_credentials(&active_creds, &self.crypto);
        }

        // Kids Mode automatically enables +18 filter with default PIN "0000"
        if is_kids {
            entry.set_parental_pin("0000");
        }

        self.data.profiles.push(entry);
        self.data.active_profile_id = id.clone();
        self.save();
        id
    }

    pub fn switch_profile(&mut self, profile_id: &str) -> bool {
        if self.data.profiles.iter().any(|p| p.id == profile_id) {
            self.data.active_profile_id = profile_id.to_string();
            self.save();
            true
        } else {
            false
        }
    }

    pub fn rename_profile(&mut self, profile_id: &str, new_name: &str) -> bool {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return false;
        }
        if let Some(p) = self.data.profiles.iter_mut().find(|p| p.id == profile_id) {
            p.name = trimmed.to_string();
            self.save();
            true
        } else {
            false
        }
    }

    pub fn delete_profile(&mut self, profile_id: &str, paths: &PortablePaths) -> bool {
        if self.data.profiles.len() <= 1 {
            return false;
        }
        let before = self.data.profiles.len();
        self.data.profiles.retain(|p| p.id != profile_id);
        if self.data.profiles.len() == before {
            return false;
        }
        if self.data.active_profile_id == profile_id {
            self.data.active_profile_id = self.data.profiles[0].id.clone();
        }
        let db_path = paths.db_file_for_profile(profile_id);
        let _ = fs::remove_file(&db_path);
        let _ = fs::remove_file(db_path.with_extension("db-wal"));
        let _ = fs::remove_file(db_path.with_extension("db-shm"));
        self.save();
        true
    }

    pub fn push_recent_search(&mut self, query: &str) {
        let q = query.trim().to_string();
        if q.len() < 2 {
            return;
        }
        let list = &mut self.active_profile_mut().recent_searches;
        list.retain(|x| !x.eq_ignore_ascii_case(&q));
        list.insert(0, q);
        list.truncate(8);
        self.save();
    }

    pub fn clear_recent_searches(&mut self) {
        self.active_profile_mut().recent_searches.clear();
        self.save();
    }
}
