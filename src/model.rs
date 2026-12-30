use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const APP_VERSION_CODE: i32 = 110;
pub const GITHUB_REPO: &str = "welingtonaquino-png/welington-iptv-player-windows";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StreamType {
    Live,
    Vod,
    Series,
}

impl StreamType {
    pub fn as_str(&self) -> &'static str {
        match self {
            StreamType::Live => "live",
            StreamType::Vod => "vod",
            StreamType::Series => "series",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "vod" | "movie" => StreamType::Vod,
            "series" => StreamType::Series,
            _ => StreamType::Live,
        }
    }

    pub fn label_pt(&self) -> &'static str {
        match self {
            StreamType::Live => "Ao Vivo",
            StreamType::Vod => "Filme",
            StreamType::Series => "Série",
        }
    }
}

pub const M3U_USER_SENTINEL: &str = "__M3U__";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Credentials {
    pub server_url: String,
    pub username: String,
    pub password: String,
}

impl Credentials {
    pub fn new(server_url: impl Into<String>, username: impl Into<String>, password: impl Into<String>) -> Self {
        Self {
            server_url: server_url.into(),
            username: username.into(),
            password: password.into(),
        }
    }

    pub fn for_m3u(url: impl Into<String>) -> Self {
        Self {
            server_url: url.into().trim().to_string(),
            username: M3U_USER_SENTINEL.to_string(),
            password: String::new(),
        }
    }

    pub fn is_m3u(&self) -> bool {
        self.username == M3U_USER_SENTINEL
    }

    pub fn is_valid(&self) -> bool {
        if self.is_m3u() {
            !self.server_url.trim().is_empty()
        } else {
            !self.server_url.trim().is_empty()
                && !self.username.trim().is_empty()
                && !self.password.trim().is_empty()
        }
    }

    pub fn clean_server(&self) -> String {
        let trimmed = self.server_url.trim();
        if self.is_m3u() {
            trimmed.to_string()
        } else {
            trimmed.trim_end_matches('/').to_string()
        }
    }

    pub fn encode_query_param(value: &str) -> String {
        urlencoding::encode(value).into_owned()
    }

    pub fn encode_path_segment(value: &str) -> String {
        urlencoding::encode(value).replace('+', "%20")
    }

    pub fn api_url(&self, action: Option<&str>, extra: &str) -> String {
        let u = Self::encode_query_param(self.username.trim());
        let p = Self::encode_query_param(self.password.trim());
        let base = format!("{}/player_api.php?username={u}&password={p}", self.clean_server());
        match action {
            Some(act) if !act.is_empty() => format!("{base}&action={act}{extra}"),
            _ => base,
        }
    }

    pub fn xmltv_url(&self) -> String {
        if self.is_m3u() {
            return String::new();
        }
        let u = Self::encode_query_param(self.username.trim());
        let p = Self::encode_query_param(self.password.trim());
        format!("{}/xmltv.php?username={u}&password={p}", self.clean_server())
    }

    pub fn build_stream_url(&self, item: &StreamItem, prefer_hls: bool) -> String {
        if item.stream_id.starts_with("http://") || item.stream_id.starts_with("https://") {
            return item.stream_id.clone();
        }
        let u = Self::encode_path_segment(self.username.trim());
        let p = Self::encode_path_segment(self.password.trim());
        match item.stream_type {
            StreamType::Live => {
                let ext = if prefer_hls { "m3u8" } else { "ts" };
                format!("{}/live/{u}/{p}/{}.{ext}", self.clean_server(), item.stream_id)
            }
            StreamType::Vod => self.build_vod_url(&item.stream_id, &item.container_extension),
            StreamType::Series => String::new(),
        }
    }

    pub fn build_vod_url(&self, vod_id: &str, ext: &str) -> String {
        if vod_id.starts_with("http://") || vod_id.starts_with("https://") {
            return vod_id.to_string();
        }
        let clean_ext = ext.trim().trim_start_matches('.');
        let clean_ext = if clean_ext.is_empty() { "mp4" } else { clean_ext };
        let u = Self::encode_path_segment(self.username.trim());
        let p = Self::encode_path_segment(self.password.trim());
        format!("{}/movie/{u}/{p}/{vod_id}.{clean_ext}", self.clean_server())
    }

    pub fn build_episode_url(&self, episode_id: &str, ext: &str) -> String {
        if episode_id.starts_with("http://") || episode_id.starts_with("https://") {
            return episode_id.to_string();
        }
        let clean_ext = ext.trim().trim_start_matches('.');
        let clean_ext = if clean_ext.is_empty() { "mp4" } else { clean_ext };
        let u = Self::encode_path_segment(self.username.trim());
        let p = Self::encode_path_segment(self.password.trim());
        format!("{}/series/{u}/{p}/{episode_id}.{clean_ext}", self.clean_server())
    }

    pub fn build_timeshift_url(
        &self,
        stream_id: &str,
        start_ms: i64,
        end_ms: i64,
        prefer_hls: bool,
    ) -> String {
        if stream_id.starts_with("http://") || stream_id.starts_with("https://") {
            return stream_id.to_string();
        }
        let u = Self::encode_path_segment(self.username.trim());
        let p = Self::encode_path_segment(self.password.trim());
        let duration_min = ((end_ms - start_ms) / 60_000).max(1);
        let start_str = format_timeshift_start(start_ms);
        let ext = if prefer_hls { "m3u8" } else { "ts" };
        format!(
            "{}/timeshift/{u}/{p}/{duration_min}/{start_str}/{stream_id}.{ext}",
            self.clean_server()
        )
    }

    pub fn build_timeshift_fallback_url(
        &self,
        stream_id: &str,
        start_ms: i64,
        end_ms: i64,
    ) -> String {
        if stream_id.starts_with("http://") || stream_id.starts_with("https://") {
            return String::new();
        }
        let u = Self::encode_query_param(self.username.trim());
        let p = Self::encode_query_param(self.password.trim());
        let duration_min = ((end_ms - start_ms) / 60_000).max(1);
        let start_str = Self::encode_query_param(&format_timeshift_start(start_ms));
        let sid = Self::encode_query_param(stream_id);
        format!(
            "{}/streaming/timeshift.php?username={u}&password={p}&stream={sid}&start={start_str}&duration={duration_min}",
            self.clean_server()
        )
    }
}

fn format_timeshift_start(start_ms: i64) -> String {
    Local
        .timestamp_millis_opt(start_ms)
        .single()
        .map(|dt| dt.format("%Y-%m-%d:%H-%M").to_string())
        .unwrap_or_else(|| "1970-01-01:00-00".to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub stream_type: StreamType,
    pub is_pinned: bool,
    pub is_hidden: bool,
    pub item_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamItem {
    pub stream_id: String,
    pub name: String,
    pub stream_type: StreamType,
    pub category_id: String,
    pub icon_url: String,
    pub container_extension: String,
    pub epg_channel_id: String,
    pub rating: String,
    pub is_favorite: bool,
    pub tv_archive: bool,
    pub tv_archive_days: i32,
}

impl StreamItem {
    pub fn key(&self) -> String {
        format!("{}:{}", self.stream_type.as_str(), self.stream_id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EpgProgram {
    pub title: String,
    pub description: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub has_archive: bool,
}

impl EpgProgram {
    pub fn is_live_at(&self, now_ms: i64) -> bool {
        self.start_ms <= now_ms && now_ms < self.end_ms
    }

    pub fn is_past_at(&self, now_ms: i64) -> bool {
        self.end_ms <= now_ms
    }

    pub fn is_future_at(&self, now_ms: i64) -> bool {
        self.start_ms > now_ms
    }

    pub fn progress_at(&self, now_ms: i64) -> f32 {
        let total = (self.end_ms - self.start_ms).max(1) as f32;
        ((now_ms - self.start_ms) as f32 / total).clamp(0.0, 1.0)
    }

    pub fn time_range_str(&self) -> String {
        format!("{} - {}", fmt_hhmm(self.start_ms), fmt_hhmm(self.end_ms))
    }
}

pub fn fmt_hhmm(ms: i64) -> String {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|dt| dt.format("%H:%M").to_string())
        .unwrap_or_else(|| "--:--".to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EpgNowNext {
    pub now: Option<EpgProgram>,
    pub next: Option<EpgProgram>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VodInfo {
    pub stream_id: String,
    pub title: String,
    pub plot: String,
    pub cast: String,
    pub director: String,
    pub genre: String,
    pub release_date: String,
    pub duration: String,
    pub rating: String,
    pub poster_url: String,
    pub backdrop_url: String,
    pub container_extension: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Episode {
    pub id: String,
    pub season: i32,
    pub episode_num: i32,
    pub title: String,
    pub plot: String,
    pub duration: String,
    pub container_extension: String,
    pub thumb_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SeriesInfo {
    pub series_id: String,
    pub name: String,
    pub plot: String,
    pub cast: String,
    pub director: String,
    pub genre: String,
    pub release_date: String,
    pub rating: String,
    pub cover_url: String,
    pub backdrop_url: String,
    pub episodes: Vec<Episode>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AccountInfo {
    pub username: String,
    pub status: String,
    pub exp_date_epoch: i64,
    pub active_cons: i32,
    pub max_connections: i32,
    pub is_trial: bool,
}

impl AccountInfo {
    pub fn days_until_expiry(&self, now_sec: i64) -> Option<i64> {
        if self.exp_date_epoch <= 0 {
            return None;
        }
        Some((self.exp_date_epoch - now_sec) / 86_400)
    }

    pub fn expiry_display(&self) -> String {
        if self.exp_date_epoch <= 0 {
            return "Ilimitada / N/D".to_string();
        }
        Local
            .timestamp_opt(self.exp_date_epoch, 0)
            .single()
            .map(|dt| dt.format("%d/%m/%Y").to_string())
            .unwrap_or_else(|| "N/D".to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchEntry {
    pub item: StreamItem,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub watched: bool,
    pub series_id: String,
    pub subtitle_label: String,
    pub updated_at: i64,
}

impl WatchEntry {
    pub fn progress_ratio(&self) -> f32 {
        if self.watched {
            return 1.0;
        }
        if self.duration_ms <= 0 {
            return 0.0;
        }
        (self.position_ms as f32 / self.duration_ms as f32).clamp(0.0, 1.0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EpgReminder {
    pub id: i64,
    pub stream_id: String,
    pub channel_name: String,
    pub program_title: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub auto_switch: bool,
    pub fired: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum QualityFilter {
    #[default]
    All,
    BestOne,
    Uhd4K,
    Fhd,
    Hd,
    Sd,
}

impl QualityFilter {
    pub fn label(&self) -> &'static str {
        match self {
            QualityFilter::All => "Todas",
            QualityFilter::BestOne => "Melhor 1x",
            QualityFilter::Uhd4K => "4K",
            QualityFilter::Fhd => "FHD",
            QualityFilter::Hd => "HD",
            QualityFilter::Sd => "SD",
        }
    }

    pub fn all() -> &'static [QualityFilter] {
        &[
            QualityFilter::All,
            QualityFilter::BestOne,
            QualityFilter::Uhd4K,
            QualityFilter::Fhd,
            QualityFilter::Hd,
            QualityFilter::Sd,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SortMode {
    #[default]
    Default,
    AlphaAsc,
    AlphaDesc,
}

impl SortMode {
    pub fn label(&self) -> &'static str {
        match self {
            SortMode::Default => "Padrão",
            SortMode::AlphaAsc => "A–Z",
            SortMode::AlphaDesc => "Z–A",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            SortMode::Default => SortMode::AlphaAsc,
            SortMode::AlphaAsc => SortMode::AlphaDesc,
            SortMode::AlphaDesc => SortMode::Default,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AudioNormMode {
    #[default]
    Strong,
    Soft,
    NightVoice,
    Off,
}

impl AudioNormMode {
    pub fn label(&self) -> &'static str {
        match self {
            AudioNormMode::Strong => "Forte (Anti-Comercial)",
            AudioNormMode::Soft => "Suave",
            AudioNormMode::NightVoice => "Noturno / Voz",
            AudioNormMode::Off => "Desligado",
        }
    }

    pub fn all() -> &'static [AudioNormMode] {
        &[
            AudioNormMode::Strong,
            AudioNormMode::Soft,
            AudioNormMode::NightVoice,
            AudioNormMode::Off,
        ]
    }

    pub fn mpv_af_filter(&self) -> &'static str {
        match self {
            AudioNormMode::Strong => "lavfi=[dynaudnorm=f=150:g=15:p=0.92:m=10]",
            AudioNormMode::Soft => "lavfi=[dynaudnorm=f=250:g=21:p=0.90:m=5]",
            AudioNormMode::NightVoice => {
                "lavfi=[acompressor=threshold=-22dB:ratio=4:attack=10:release=150:makeup=4,highpass=f=120,lowpass=f=8000]"
            }
            AudioNormMode::Off => "",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VodAudioMode {
    #[default]
    Auto,
    StereoPcm,
    HdmiPassthrough,
}

impl VodAudioMode {
    pub fn label(&self) -> &'static str {
        match self {
            VodAudioMode::Auto => "Auto (Padrão)",
            VodAudioMode::StereoPcm => "Estéreo 2.0 PCM",
            VodAudioMode::HdmiPassthrough => "Passthrough HDMI (5.1/DTS)",
        }
    }

    pub fn all() -> &'static [VodAudioMode] {
        &[
            VodAudioMode::Auto,
            VodAudioMode::StereoPcm,
            VodAudioMode::HdmiPassthrough,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AspectMode {
    #[default]
    Fit,
    Fill,
    Stretch16x9,
    Ratio4x3,
    Zoom115,
}

impl AspectMode {
    pub fn label(&self) -> &'static str {
        match self {
            AspectMode::Fit => "Ajustar (Original)",
            AspectMode::Fill => "Preencher (Cortar)",
            AspectMode::Stretch16x9 => "Esticar 16:9",
            AspectMode::Ratio4x3 => "4:3 Clássico",
            AspectMode::Zoom115 => "Zoom +15%",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            AspectMode::Fit => AspectMode::Fill,
            AspectMode::Fill => AspectMode::Stretch16x9,
            AspectMode::Stretch16x9 => AspectMode::Ratio4x3,
            AspectMode::Ratio4x3 => AspectMode::Zoom115,
            AspectMode::Zoom115 => AspectMode::Fit,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AppTheme {
    #[default]
    SkyBlue,
    AmoledBlack,
    CinemaRed,
    CinemaDark,
}

impl AppTheme {
    pub fn label(&self) -> &'static str {
        match self {
            AppTheme::SkyBlue => "Azul Sky",
            AppTheme::AmoledBlack => "AMOLED Preto Puro",
            AppTheme::CinemaRed => "Cinema Vermelho",
            AppTheme::CinemaDark => "Cinema Dark",
        }
    }

    pub fn all() -> &'static [AppTheme] {
        &[
            AppTheme::SkyBlue,
            AppTheme::AmoledBlack,
            AppTheme::CinemaRed,
            AppTheme::CinemaDark,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FontScale {
    #[default]
    Normal,
    Plus15,
    Plus30,
}

impl FontScale {
    pub fn label(&self) -> &'static str {
        match self {
            FontScale::Normal => "Normal",
            FontScale::Plus15 => "+15%",
            FontScale::Plus30 => "+30%",
        }
    }

    pub fn factor(&self) -> f32 {
        match self {
            FontScale::Normal => 1.0,
            FontScale::Plus15 => 1.15,
            FontScale::Plus30 => 1.30,
        }
    }

    pub fn all() -> &'static [FontScale] {
        &[FontScale::Normal, FontScale::Plus15, FontScale::Plus30]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub version: String,
    pub version_code: i32,
    pub min_required_version_code: i32,
    pub rollout_percent: i32,
    pub url: String,
    pub sha256: String,
    pub notes: String,
    pub is_mandatory: bool,
}
