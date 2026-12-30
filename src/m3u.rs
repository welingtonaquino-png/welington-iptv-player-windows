use crate::model::{StreamItem, StreamType};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

pub struct ParsedM3u {
    pub live_categories: Vec<(String, String)>,
    pub live_streams: Vec<StreamItem>,
    pub vod_categories: Vec<(String, String)>,
    pub vod_streams: Vec<StreamItem>,
    pub series_categories: Vec<(String, String)>,
    pub series_streams: Vec<StreamItem>,
    pub xmltv_url: Option<String>,
}

/// Parses M3U / M3U8 playlists (supports `tvg-id`, `tvg-name`, `tvg-logo`, `group-title`,
/// `catchup`, `catchup-days`, `tvg-rec`, `url-tvg`, and auto-classifies Live / Movies / Series).
pub fn parse_m3u(content: &str) -> ParsedM3u {
    static ATTR_RE: OnceLock<Regex> = OnceLock::new();
    let attr_re = ATTR_RE.get_or_init(|| Regex::new(r#"([A-Za-z0-9_-]+)="([^"]*)""#).unwrap());

    let mut live_cats: Vec<(String, String)> = Vec::new();
    let mut vod_cats: Vec<(String, String)> = Vec::new();
    let mut series_cats: Vec<(String, String)> = Vec::new();
    let mut live_cat_seen: HashSet<String> = HashSet::new();
    let mut vod_cat_seen: HashSet<String> = HashSet::new();
    let mut series_cat_seen: HashSet<String> = HashSet::new();

    let mut live_streams: Vec<StreamItem> = Vec::new();
    let mut vod_streams: Vec<StreamItem> = Vec::new();
    let mut series_streams: Vec<StreamItem> = Vec::new();

    let mut xmltv_url: Option<String> = None;

    let mut cur_name = String::new();
    let mut cur_attrs: HashMap<String, String> = HashMap::new();
    let mut pending_extinf = false;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("#EXTM3U") {
            for cap in attr_re.captures_iter(line) {
                let k = cap[1].to_ascii_lowercase();
                if k == "url-tvg" || k == "x-tvg-url" {
                    let v = cap[2].trim();
                    if v.starts_with("http://") || v.starts_with("https://") {
                        xmltv_url = Some(v.to_string());
                    }
                }
            }
            continue;
        }
        if line.starts_with("#EXTINF") {
            cur_attrs.clear();
            for cap in attr_re.captures_iter(line) {
                cur_attrs.insert(cap[1].to_ascii_lowercase(), cap[2].trim().to_string());
            }
            let comma_title = line
                .rsplit_once(',')
                .map(|(_, r)| r.trim())
                .unwrap_or("")
                .to_string();
            cur_name = if !comma_title.is_empty() {
                comma_title
            } else {
                cur_attrs.get("tvg-name").cloned().unwrap_or_default()
            };
            pending_extinf = true;
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        if !pending_extinf && !(line.starts_with("http://") || line.starts_with("https://")) {
            continue;
        }
        pending_extinf = false;

        let url = line.to_string();
        let group = cur_attrs
            .get("group-title")
            .cloned()
            .filter(|g| !g.is_empty())
            .unwrap_or_else(|| "Geral".to_string());
        let icon_url = cur_attrs.get("tvg-logo").cloned().unwrap_or_default();
        let epg_id = cur_attrs.get("tvg-id").cloned().unwrap_or_default();

        let catchup_days = cur_attrs
            .get("catchup-days")
            .or_else(|| cur_attrs.get("tvg-rec"))
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(0);
        let has_catchup = cur_attrs
            .get("catchup")
            .map(|v| !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("none"))
            .unwrap_or(false)
            || catchup_days > 0;

        let stream_type = classify_m3u_entry(&url, &group, &cur_name);
        let ext = guess_extension(&url);
        let cat_id = format!("m3u_{}", group.to_ascii_lowercase());
        let name = if cur_name.trim().is_empty() {
            url.rsplit('/').next().unwrap_or("Stream").to_string()
        } else {
            cur_name.clone()
        };

        let item = StreamItem {
            stream_id: url,
            name,
            stream_type,
            category_id: cat_id.clone(),
            icon_url,
            container_extension: ext,
            epg_channel_id: epg_id,
            rating: String::new(),
            is_favorite: false,
            tv_archive: has_catchup && stream_type == StreamType::Live,
            tv_archive_days: if has_catchup { catchup_days.max(1) } else { 0 },
        };

        match stream_type {
            StreamType::Live => {
                if live_cat_seen.insert(cat_id.clone()) {
                    live_cats.push((cat_id, group));
                }
                live_streams.push(item);
            }
            StreamType::Vod => {
                if vod_cat_seen.insert(cat_id.clone()) {
                    vod_cats.push((cat_id, group));
                }
                vod_streams.push(item);
            }
            StreamType::Series => {
                if series_cat_seen.insert(cat_id.clone()) {
                    series_cats.push((cat_id, group));
                }
                series_streams.push(item);
            }
        }
    }

    ParsedM3u {
        live_categories: live_cats,
        live_streams,
        vod_categories: vod_cats,
        vod_streams,
        series_categories: series_cats,
        series_streams,
        xmltv_url,
    }
}

fn classify_m3u_entry(url: &str, group: &str, name: &str) -> StreamType {
    let url_l = url.to_ascii_lowercase();
    let grp_l = group.to_ascii_lowercase();
    let name_l = name.to_ascii_lowercase();

    if url_l.contains("/series/")
        || grp_l.contains("serie")
        || grp_l.contains("série")
        || grp_l.contains("novela")
        || has_episode_marker(&name_l)
    {
        return StreamType::Series;
    }

    let path_only = url_l.split('?').next().unwrap_or(&url_l);
    if url_l.contains("/movie/")
        || path_only.ends_with(".mp4")
        || path_only.ends_with(".mkv")
        || path_only.ends_with(".avi")
        || path_only.ends_with(".mov")
        || grp_l.contains("filme")
        || grp_l.contains("movie")
        || grp_l.contains("vod")
    {
        return StreamType::Vod;
    }

    StreamType::Live
}

fn has_episode_marker(name_l: &str) -> bool {
    static EP_RE: OnceLock<Regex> = OnceLock::new();
    let re = EP_RE.get_or_init(|| Regex::new(r"\bs\d{1,2}\s*e\d{1,3}\b").unwrap());
    re.is_match(name_l)
}

fn guess_extension(url: &str) -> String {
    let path_only = url.split('?').next().unwrap_or(url);
    if let Some((_, ext)) = path_only.rsplit_once('.') {
        if ext.len() <= 5 && ext.chars().all(|c| c.is_ascii_alphanumeric()) {
            return ext.to_ascii_lowercase();
        }
    }
    "mp4".to_string()
}
