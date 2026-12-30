use crate::db::IptvDatabase;
use crate::m3u::parse_m3u;
use crate::model::{
    AccountInfo, Credentials, EpgNowNext, EpgProgram, Episode, SeriesInfo, StreamItem, StreamType,
    VodInfo,
};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use reqwest::blocking::Client;
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;

/// Direct IPTV HTTP client (ZERO proxy!).
/// Accepts HTTP and invalid/self-signed HTTPS certificates (common on IPTV Nginx panels)
/// and follows 302 redirects automatically from the user's residential IP.
pub struct XtreamClient {
    http: Client,
    epg_cache: HashMap<String, (i64, EpgNowNext)>,
}

impl XtreamClient {
    pub fn new(accept_invalid_tls: bool) -> Self {
        let http = Client::builder()
            .user_agent("WelingtonIPTV-Windows/1.0")
            .connect_timeout(Duration::from_secs(12))
            .timeout(Duration::from_secs(35))
            .danger_accept_invalid_certs(accept_invalid_tls)
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            http,
            epg_cache: HashMap::new(),
        }
    }

    pub fn http(&self) -> &Client {
        &self.http
    }

    pub fn authenticate(&self, creds: &Credentials) -> Result<AccountInfo, String> {
        if creds.is_m3u() {
            // Verify URL or local file readability
            let url = creds.clean_server();
            if url.starts_with("http://") || url.starts_with("https://") {
                let resp = self
                    .http
                    .get(&url)
                    .send()
                    .map_err(|e| format!("Falha ao acessar lista M3U: {e}"))?;
                if !resp.status().is_success() {
                    return Err(format!("Servidor M3U respondeu HTTP {}", resp.status()));
                }
            } else if !std::path::Path::new(&url).exists() {
                return Err("Arquivo M3U local não encontrado.".to_string());
            }
            return Ok(AccountInfo {
                username: "Playlist M3U".to_string(),
                status: "Active".to_string(),
                exp_date_epoch: 0,
                active_cons: 1,
                max_connections: 1,
                is_trial: false,
            });
        }

        let url = creds.api_url(None, "");
        let val = self
            .get_json(&url)
            .map_err(|e| format!("Erro de conexão/resposta do servidor Xtream: {e}"))?;

        let user_info = val
            .get("user_info")
            .ok_or_else(|| "Credenciais inválidas (user_info ausente).".to_string())?;
        let auth_flag = json_to_i64(user_info.get("auth"));
        let status = json_to_str(user_info.get("status"));
        if auth_flag == 0 && !status.eq_ignore_ascii_case("active") {
            return Err("Usuário ou senha incorretos.".to_string());
        }

        Ok(AccountInfo {
            username: json_to_str(user_info.get("username")),
            status,
            exp_date_epoch: json_to_i64(user_info.get("exp_date")),
            active_cons: json_to_i64(user_info.get("active_cons")) as i32,
            max_connections: json_to_i64(user_info.get("max_connections")) as i32,
            is_trial: json_to_str(user_info.get("is_trial")) == "1",
        })
    }

    /// Syncs full catalog (Live + Movies + Series) into the profile's SQLite database atomically.
    pub fn sync_catalog<F>(
        &self,
        creds: &Credentials,
        db: &mut IptvDatabase,
        mut on_progress: F,
    ) -> Result<(usize, usize, usize, Option<String>), String>
    where
        F: FnMut(&str),
    {
        if creds.is_m3u() {
            on_progress("Baixando playlist M3U...");
            let src = creds.clean_server();
            let text = if src.starts_with("http://") || src.starts_with("https://") {
                let resp = self
                    .http
                    .get(&src)
                    .send()
                    .map_err(|e| format!("Erro ao baixar M3U: {e}"))?;
                if !resp.status().is_success() {
                    return Err(format!("HTTP {} ao baixar M3U", resp.status()));
                }
                resp.text().map_err(|e| format!("Erro lendo M3U: {e}"))?
            } else {
                std::fs::read_to_string(&src)
                    .map_err(|e| format!("Erro lendo arquivo M3U: {e}"))?
            };
            on_progress("Processando lista M3U...");
            let parsed = parse_m3u(&text);
            db.replace_catalog_for_type(
                StreamType::Live,
                &parsed.live_categories,
                &parsed.live_streams,
            )
            .map_err(|e| format!("Erro SQLite Ao Vivo: {e}"))?;
            db.replace_catalog_for_type(
                StreamType::Vod,
                &parsed.vod_categories,
                &parsed.vod_streams,
            )
            .map_err(|e| format!("Erro SQLite Filmes: {e}"))?;
            db.replace_catalog_for_type(
                StreamType::Series,
                &parsed.series_categories,
                &parsed.series_streams,
            )
            .map_err(|e| format!("Erro SQLite Séries: {e}"))?;
            return Ok((
                parsed.live_streams.len(),
                parsed.vod_streams.len(),
                parsed.series_streams.len(),
                parsed.xmltv_url,
            ));
        }

        // Xtream Codes sync
        on_progress("Sincronizando canais Ao Vivo...");
        let live_cats = self.fetch_categories(creds, "get_live_categories")?;
        let live_streams = self.fetch_live_streams(creds)?;
        db.replace_catalog_for_type(StreamType::Live, &live_cats, &live_streams)
            .map_err(|e| format!("Erro SQLite Live: {e}"))?;

        on_progress("Sincronizando Filmes...");
        let vod_cats = self.fetch_categories(creds, "get_vod_categories").unwrap_or_default();
        let vod_streams = self.fetch_vod_streams(creds).unwrap_or_default();
        db.replace_catalog_for_type(StreamType::Vod, &vod_cats, &vod_streams)
            .map_err(|e| format!("Erro SQLite VOD: {e}"))?;

        on_progress("Sincronizando Séries...");
        let series_cats = self.fetch_categories(creds, "get_series_categories").unwrap_or_default();
        let series_streams = self.fetch_series_streams(creds).unwrap_or_default();
        db.replace_catalog_for_type(StreamType::Series, &series_cats, &series_streams)
            .map_err(|e| format!("Erro SQLite Séries: {e}"))?;

        Ok((live_streams.len(), vod_streams.len(), series_streams.len(), None))
    }

    fn fetch_categories(&self, creds: &Credentials, action: &str) -> Result<Vec<(String, String)>, String> {
        let url = creds.api_url(Some(action), "");
        let val = self.get_json(&url)?;
        let Some(arr) = val.as_array() else {
            return Ok(Vec::new());
        };
        let mut out = Vec::with_capacity(arr.len());
        for obj in arr {
            let id = json_to_str(obj.get("category_id"));
            let name = json_to_str(obj.get("category_name"));
            if !id.is_empty() && !name.is_empty() {
                out.push((id, name));
            }
        }
        Ok(out)
    }

    fn fetch_live_streams(&self, creds: &Credentials) -> Result<Vec<StreamItem>, String> {
        let url = creds.api_url(Some("get_live_streams"), "");
        let val = self.get_json(&url)?;
        let Some(arr) = val.as_array() else {
            return Ok(Vec::new());
        };
        let mut out = Vec::with_capacity(arr.len());
        for obj in arr {
            let id = json_to_str(obj.get("stream_id"));
            let name = json_to_str(obj.get("name"));
            if id.is_empty() || name.is_empty() {
                continue;
            }
            let tv_archive = json_to_i64(obj.get("tv_archive")) != 0;
            let tv_archive_days = json_to_i64(obj.get("tv_archive_duration")) as i32;
            out.push(StreamItem {
                stream_id: id,
                name,
                stream_type: StreamType::Live,
                category_id: json_to_str(obj.get("category_id")),
                icon_url: json_to_str(obj.get("stream_icon")),
                container_extension: "ts".to_string(),
                epg_channel_id: json_to_str(obj.get("epg_channel_id")),
                rating: String::new(),
                is_favorite: false,
                tv_archive,
                tv_archive_days,
            });
        }
        Ok(out)
    }

    fn fetch_vod_streams(&self, creds: &Credentials) -> Result<Vec<StreamItem>, String> {
        let url = creds.api_url(Some("get_vod_streams"), "");
        let val = self.get_json(&url)?;
        let Some(arr) = val.as_array() else {
            return Ok(Vec::new());
        };
        let mut out = Vec::with_capacity(arr.len());
        for obj in arr {
            let id = json_to_str(obj.get("stream_id"));
            let name = json_to_str(obj.get("name"));
            if id.is_empty() || name.is_empty() {
                continue;
            }
            let ext = json_to_str(obj.get("container_extension"));
            out.push(StreamItem {
                stream_id: id,
                name,
                stream_type: StreamType::Vod,
                category_id: json_to_str(obj.get("category_id")),
                icon_url: json_to_str(obj.get("stream_icon")),
                container_extension: if ext.is_empty() { "mp4".to_string() } else { ext },
                epg_channel_id: String::new(),
                rating: json_to_str(obj.get("rating")),
                is_favorite: false,
                tv_archive: false,
                tv_archive_days: 0,
            });
        }
        Ok(out)
    }

    fn fetch_series_streams(&self, creds: &Credentials) -> Result<Vec<StreamItem>, String> {
        let url = creds.api_url(Some("get_series"), "");
        let val = self.get_json(&url)?;
        let Some(arr) = val.as_array() else {
            return Ok(Vec::new());
        };
        let mut out = Vec::with_capacity(arr.len());
        for obj in arr {
            let id = json_to_str(obj.get("series_id"));
            let name = json_to_str(obj.get("name"));
            if id.is_empty() || name.is_empty() {
                continue;
            }
            out.push(StreamItem {
                stream_id: id,
                name,
                stream_type: StreamType::Series,
                category_id: json_to_str(obj.get("category_id")),
                icon_url: json_to_str(obj.get("cover")),
                container_extension: String::new(),
                epg_channel_id: String::new(),
                rating: json_to_str(obj.get("rating")),
                is_favorite: false,
                tv_archive: false,
                tv_archive_days: 0,
            });
        }
        Ok(out)
    }

    pub fn fetch_vod_info(&self, creds: &Credentials, item: &StreamItem) -> VodInfo {
        let mut info = VodInfo {
            stream_id: item.stream_id.clone(),
            title: item.name.clone(),
            poster_url: item.icon_url.clone(),
            rating: item.rating.clone(),
            container_extension: item.container_extension.clone(),
            ..Default::default()
        };
        if creds.is_m3u() {
            return info;
        }
        let url = creds.api_url(Some("get_vod_info"), &format!("&vod_id={}", item.stream_id));
        if let Ok(val) = self.get_json(&url) {
            if let Some(m) = val.get("info") {
                let plot = json_to_str(m.get("plot").or_else(|| m.get("description")));
                if !plot.is_empty() {
                    info.plot = plot;
                }
                info.cast = json_to_str(m.get("cast").or_else(|| m.get("actors")));
                info.director = json_to_str(m.get("director"));
                info.genre = json_to_str(m.get("genre"));
                info.release_date = json_to_str(m.get("releasedate").or_else(|| m.get("releaseDate")));
                info.duration = json_to_str(m.get("duration"));
                let r = json_to_str(m.get("rating"));
                if !r.is_empty() {
                    info.rating = r;
                }
                let poster = json_to_str(m.get("movie_image").or_else(|| m.get("cover_big")));
                if !poster.is_empty() {
                    info.poster_url = poster;
                }
                if let Some(bd) = m.get("backdrop_path").and_then(|b| b.as_array()).and_then(|a| a.first()).and_then(|v| v.as_str()) {
                    info.backdrop_url = bd.to_string();
                }
            }
            if let Some(md) = val.get("movie_data") {
                let ext = json_to_str(md.get("container_extension"));
                if !ext.is_empty() {
                    info.container_extension = ext;
                }
            }
        }
        info
    }

    pub fn fetch_series_info(&self, creds: &Credentials, item: &StreamItem) -> Result<SeriesInfo, String> {
        if creds.is_m3u() {
            return Ok(SeriesInfo {
                series_id: item.stream_id.clone(),
                name: item.name.clone(),
                cover_url: item.icon_url.clone(),
                episodes: vec![Episode {
                    id: item.stream_id.clone(),
                    season: 1,
                    episode_num: 1,
                    title: item.name.clone(),
                    container_extension: item.container_extension.clone(),
                    thumb_url: item.icon_url.clone(),
                    ..Default::default()
                }],
                ..Default::default()
            });
        }

        let url = creds.api_url(Some("get_series_info"), &format!("&series_id={}", item.stream_id));
        let val = self.get_json(&url)?;
        Ok(parse_series_info_value(&val, item))
    }

    pub fn fetch_short_epg(&mut self, creds: &Credentials, stream_id: &str) -> Option<EpgNowNext> {
        if creds.is_m3u() {
            return None;
        }
        let now_ms = chrono::Utc::now().timestamp_millis();
        if let Some((cached_at, epg)) = self.epg_cache.get(stream_id) {
            if now_ms - *cached_at < 3 * 60_000 {
                return Some(epg.clone());
            }
        }
        let url = creds.api_url(
            Some("get_short_epg"),
            &format!("&stream_id={stream_id}&limit=4"),
        );
        let val = self.get_json(&url).ok()?;
        let listings = parse_xtream_epg_listings(&val, false);
        let now = listings.iter().find(|p| p.is_live_at(now_ms)).cloned();
        let next = listings.iter().find(|p| p.is_future_at(now_ms)).cloned();
        let res = EpgNowNext { now, next };
        if res.now.is_some() || res.next.is_some() {
            self.epg_cache.insert(stream_id.to_string(), (now_ms, res.clone()));
            Some(res)
        } else {
            None
        }
    }

    /// Fetches full-day EPG (including past Catch-up archive when `include_archive` is true).
    pub fn fetch_full_day_epg(
        &self,
        creds: &Credentials,
        stream_id: &str,
        include_archive: bool,
    ) -> Vec<EpgProgram> {
        if creds.is_m3u() {
            return Vec::new();
        }
        let action = if include_archive {
            "get_simple_data_table"
        } else {
            "get_short_epg"
        };
        let extra = if include_archive {
            format!("&stream_id={stream_id}")
        } else {
            format!("&stream_id={stream_id}&limit=48")
        };
        let url = creds.api_url(Some(action), &extra);
        match self.get_json(&url) {
            Ok(val) => parse_xtream_epg_listings(&val, include_archive),
            Err(_) => Vec::new(),
        }
    }

    fn get_json(&self, url: &str) -> Result<Value, String> {
        let resp = self
            .http
            .get(url)
            .send()
            .map_err(|e| format!("Falha de rede: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status()));
        }
        let text = resp
            .text()
            .map_err(|e| format!("Erro ao ler resposta: {e}"))?;
        parse_lenient_json(&text)
    }
}

/// Lenient JSON parser that strips UTF-8 BOMs and any PHP notice/whitespace preceding `{` or `[`.
pub fn parse_lenient_json(raw: &str) -> Result<Value, String> {
    let clean = raw.trim().trim_start_matches('\u{feff}').trim();
    if let Ok(v) = serde_json::from_str::<Value>(clean) {
        return Ok(v);
    }
    if let Some(pos) = clean.find(['{', '[']) {
        if let Ok(v) = serde_json::from_str::<Value>(&clean[pos..]) {
            return Ok(v);
        }
    }
    Err("JSON inválido retornado pelo servidor IPTV.".to_string())
}

/// Parses Xtream `get_series_info` payloads where `episodes` may be either an Object
/// (`{"1": [...], "Season 2": [...]}`) or an Array (`[[...], [...]]`), and `info` may be `{}` or `[]`.
pub fn parse_series_info_value(val: &Value, item: &StreamItem) -> SeriesInfo {
    let mut info = SeriesInfo {
        series_id: item.stream_id.clone(),
        name: item.name.clone(),
        cover_url: item.icon_url.clone(),
        rating: item.rating.clone(),
        ..Default::default()
    };

    if let Some(meta) = val.get("info").and_then(|v| v.as_object()) {
        info.plot = json_to_str(meta.get("plot").or_else(|| meta.get("description")));
        info.cast = json_to_str(meta.get("cast"));
        info.director = json_to_str(meta.get("director"));
        info.genre = json_to_str(meta.get("genre"));
        info.release_date = json_to_str(
            meta.get("releaseDate")
                .or_else(|| meta.get("release_date"))
                .or_else(|| meta.get("releasedate")),
        );
        let r = json_to_str(meta.get("rating"));
        if !r.is_empty() {
            info.rating = r;
        }
        let cover = json_to_str(meta.get("cover"));
        if !cover.is_empty() {
            info.cover_url = cover;
        }
        if let Some(bd_val) = meta.get("backdrop_path") {
            if let Some(s) = bd_val.as_str() {
                info.backdrop_url = s.trim().to_string();
            } else if let Some(s) = bd_val.as_array().and_then(|a| a.first()).and_then(|v| v.as_str()) {
                info.backdrop_url = s.trim().to_string();
            }
        }
    }

    let mut episodes = Vec::new();
    let parse_ep_list = |arr: &[Value], fallback_season: i32, out: &mut Vec<Episode>| {
        for (idx, ep) in arr.iter().enumerate() {
            let id = json_to_str(ep.get("id"));
            if id.is_empty() {
                continue;
            }
            let ep_season = json_to_i64(ep.get("season")) as i32;
            let season = if ep_season > 0 { ep_season } else { fallback_season };
            let ep_num_raw = json_to_i64(ep.get("episode_num")) as i32;
            let ep_num = if ep_num_raw > 0 { ep_num_raw } else { (idx + 1) as i32 };
            let title = json_to_str(ep.get("title"));
            let ext = json_to_str(ep.get("container_extension"));
            let ep_info = ep.get("info").and_then(|i| i.as_object());
            out.push(Episode {
                id,
                season: season.max(1),
                episode_num: ep_num,
                title: if title.is_empty() {
                    format!("Episódio {ep_num}")
                } else {
                    title
                },
                plot: ep_info
                    .map(|i| json_to_str(i.get("plot").or_else(|| i.get("overview"))))
                    .unwrap_or_default(),
                duration: ep_info
                    .map(|i| json_to_str(i.get("duration")))
                    .unwrap_or_default(),
                container_extension: if ext.is_empty() { "mp4".to_string() } else { ext },
                thumb_url: ep_info
                    .map(|i| json_to_str(i.get("movie_image")))
                    .unwrap_or_default(),
            });
        }
    };

    if let Some(eps_val) = val.get("episodes") {
        if let Some(eps_obj) = eps_val.as_object() {
            for (season_key, list_val) in eps_obj {
                let digits: String = season_key.chars().filter(|c| c.is_ascii_digit()).collect();
                let season_num = digits.parse::<i32>().unwrap_or(1).max(1);
                if let Some(arr) = list_val.as_array() {
                    parse_ep_list(arr, season_num, &mut episodes);
                } else if let Some(sub_obj) = list_val.as_object() {
                    let vals: Vec<Value> = sub_obj.values().cloned().collect();
                    parse_ep_list(&vals, season_num, &mut episodes);
                }
            }
        } else if let Some(eps_arr) = eps_val.as_array() {
            // Some panels return episodes as [[ep1, ep2], [ep3]] or a flat [ep1, ep2]
            if eps_arr.iter().all(|e| e.is_object()) {
                parse_ep_list(eps_arr, 1, &mut episodes);
            } else {
                for (idx, entry) in eps_arr.iter().enumerate() {
                    if let Some(inner) = entry.as_array() {
                        parse_ep_list(inner, (idx + 1) as i32, &mut episodes);
                    } else if entry.is_object() {
                        parse_ep_list(std::slice::from_ref(entry), 1, &mut episodes);
                    }
                }
            }
        }
    }

    episodes.sort_by_key(|e| (e.season, e.episode_num));
    info.episodes = episodes;
    info
}

fn parse_xtream_epg_listings(val: &Value, default_archive: bool) -> Vec<EpgProgram> {
    let Some(arr) = val.get("epg_listings").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let start_ms = parse_xtream_ts(item.get("start_timestamp"), item.get("start"));
        let end_ms = parse_xtream_ts(item.get("stop_timestamp"), item.get("end"));
        if start_ms <= 0 || end_ms <= start_ms {
            continue;
        }
        let title = decode_maybe_b64(&json_to_str(item.get("title")));
        let description = decode_maybe_b64(&json_to_str(item.get("description")));
        let has_archive = item
            .get("has_archive")
            .map(|v| json_to_i64(Some(v)) != 0)
            .unwrap_or(default_archive);
        out.push(EpgProgram {
            title,
            description,
            start_ms,
            end_ms,
            has_archive,
        });
    }
    out.sort_by_key(|p| p.start_ms);
    out
}

fn parse_xtream_ts(ts_field: Option<&Value>, str_field: Option<&Value>) -> i64 {
    let sec = json_to_i64(ts_field);
    if sec > 1_000_000_000 {
        return sec * 1000;
    }
    let s = json_to_str(str_field);
    if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(s.trim(), "%Y-%m-%d %H:%M:%S") {
        return dt.and_utc().timestamp_millis();
    }
    0
}

fn decode_maybe_b64(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Ok(bytes) = B64.decode(trimmed) {
        if let Ok(s) = String::from_utf8(bytes) {
            if !s.chars().any(|c| c.is_control() && c != '\n' && c != '\r' && c != '\t') {
                return s;
            }
        }
    }
    trimmed.to_string()
}

pub fn json_to_str(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => if *b { "1" } else { "0" }.to_string(),
        _ => String::new(),
    }
}

pub fn json_to_i64(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse::<i64>().unwrap_or(0),
        Some(Value::Bool(b)) => i64::from(*b),
        _ => 0,
    }
}
