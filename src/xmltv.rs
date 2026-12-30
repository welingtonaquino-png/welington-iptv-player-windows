use crate::catalog::{apply_brazilian_alias, normalize_channel_for_epg};
use crate::model::{EpgNowNext, EpgProgram};
use chrono::Utc;
use flate2::read::GzDecoder;
use quick_xml::events::Event;
use quick_xml::Reader;
use reqwest::blocking::Client;
use std::collections::HashMap;
use std::fs;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const BUILTIN_XMLTV_SOURCES: &[&str] = &[
    "https://epgshare01.online/epgshare01/epg_ripper_BR1.xml.gz",
    "https://raw.githubusercontent.com/marcoshimselfxd/EPG-Scrapper-BR/main/epg.xml",
];

const CACHE_TTL_SECS: u64 = 6 * 3600;
const WINDOW_PAST_MS: i64 = 24 * 3_600_000;
const WINDOW_FUTURE_MS: i64 = 26 * 3_600_000;

#[derive(Default)]
struct XmltvData {
    programs_by_id: HashMap<String, Vec<EpgProgram>>,
    name_to_id: HashMap<String, String>,
    resolved_cache: HashMap<String, Option<String>>,
    last_loaded_ms: i64,
    is_loading: bool,
}

/// Streaming XMLTV EPG fallback engine (Brazilian feeds + optional provider/custom XMLTV URL).
/// Uses streaming XML parsing + 6h disk cache to keep RAM tiny.
#[derive(Clone)]
pub struct XmltvEngine {
    cache_dir: PathBuf,
    inner: Arc<Mutex<XmltvData>>,
}

impl XmltvEngine {
    pub fn new(cache_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&cache_dir);
        Self {
            cache_dir,
            inner: Arc::new(Mutex::new(XmltvData::default())),
        }
    }

    pub fn status_summary(&self) -> String {
        let g = self.inner.lock().unwrap();
        if g.is_loading {
            return "Atualizando guia EPG...".to_string();
        }
        if g.programs_by_id.is_empty() {
            return "Aguardando carga".to_string();
        }
        let progs: usize = g.programs_by_id.values().map(|v| v.len()).sum();
        format!("{} canais • {} prog.", g.programs_by_id.len(), progs)
    }

    pub fn refresh_async(&self, custom_urls: Vec<String>, force: bool, accept_invalid_tls: bool) {
        {
            let mut g = self.inner.lock().unwrap();
            if g.is_loading {
                return;
            }
            let now = Utc::now().timestamp_millis();
            if !force && g.last_loaded_ms > 0 && now - g.last_loaded_ms < (CACHE_TTL_SECS as i64 * 1000) && !g.programs_by_id.is_empty() {
                return;
            }
            g.is_loading = true;
        }

        let engine = self.clone();
        std::thread::Builder::new()
            .name("xmltv-sync".to_string())
            .spawn(move || {
                engine.refresh_sync(&custom_urls, force, accept_invalid_tls);
            })
            .ok();
    }

    pub fn refresh_sync(&self, custom_urls: &[String], force: bool, accept_invalid_tls: bool) {
        let client = Client::builder()
            .user_agent("WelingtonIPTV-Windows/1.0")
            .connect_timeout(Duration::from_secs(12))
            .timeout(Duration::from_secs(60))
            .danger_accept_invalid_certs(accept_invalid_tls)
            .build()
            .unwrap_or_else(|_| Client::new());

        let mut sources: Vec<String> = custom_urls
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
            .collect();
        for &src in BUILTIN_XMLTV_SOURCES {
            sources.push(src.to_string());
        }

        let now_ms = Utc::now().timestamp_millis();
        let min_ms = now_ms - WINDOW_PAST_MS;
        let max_ms = now_ms + WINDOW_FUTURE_MS;

        let mut merged_progs: HashMap<String, Vec<EpgProgram>> = HashMap::new();
        let mut merged_names: HashMap<String, String> = HashMap::new();

        for (idx, url) in sources.iter().enumerate() {
            let is_gz = url.to_ascii_lowercase().ends_with(".gz");
            let cache_file = self.cache_dir.join(format!(
                "xmltv_{idx}.{}",
                if is_gz { "xml.gz" } else { "xml" }
            ));
            let needs_dl = force || !is_cache_fresh(&cache_file);
            if needs_dl {
                if let Ok(mut resp) = client.get(url).send() {
                    if resp.status().is_success() {
                        let tmp = cache_file.with_extension("tmp");
                        if let Ok(mut out) = fs::File::create(&tmp) {
                            if std::io::copy(&mut resp, &mut out).is_ok() {
                                let _ = fs::rename(&tmp, &cache_file);
                            }
                        }
                    }
                }
            }
            if cache_file.exists() {
                let _ = parse_xmltv_file(
                    &cache_file,
                    is_gz,
                    min_ms,
                    max_ms,
                    &mut merged_names,
                    &mut merged_progs,
                );
            }
        }

        for list in merged_progs.values_mut() {
            list.sort_by_key(|p| p.start_ms);
            list.dedup_by_key(|p| p.start_ms);
        }

        let mut g = self.inner.lock().unwrap();
        if !merged_progs.is_empty() {
            g.programs_by_id = merged_progs;
            g.name_to_id = merged_names;
            g.resolved_cache.clear();
            g.last_loaded_ms = Utc::now().timestamp_millis();
        }
        g.is_loading = false;
    }

    pub fn get_now_next(&self, channel_name: &str, epg_channel_id: &str) -> Option<EpgNowNext> {
        let now_ms = Utc::now().timestamp_millis();
        let mut g = self.inner.lock().unwrap();
        let ch_id = resolve_channel_id_locked(&mut g, channel_name, epg_channel_id)?;
        let list = g.programs_by_id.get(&ch_id)?;
        let now = list.iter().find(|p| p.is_live_at(now_ms)).cloned();
        let next = list.iter().find(|p| p.is_future_at(now_ms)).cloned();
        if now.is_some() || next.is_some() {
            Some(EpgNowNext { now, next })
        } else {
            None
        }
    }

    pub fn get_full_day(
        &self,
        channel_name: &str,
        epg_channel_id: &str,
        include_past: bool,
    ) -> Vec<EpgProgram> {
        let now_ms = Utc::now().timestamp_millis();
        let cutoff = if include_past {
            now_ms - WINDOW_PAST_MS
        } else {
            now_ms - 60 * 60_000
        };
        let mut g = self.inner.lock().unwrap();
        let Some(ch_id) = resolve_channel_id_locked(&mut g, channel_name, epg_channel_id) else {
            return Vec::new();
        };
        let Some(list) = g.programs_by_id.get(&ch_id) else {
            return Vec::new();
        };
        list.iter()
            .filter(|p| p.end_ms >= cutoff)
            .cloned()
            .collect()
    }
}

fn is_cache_fresh(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if meta.len() < 128 {
        return false;
    }
    let Ok(modified) = meta.modified() else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .map(|d| d.as_secs() < CACHE_TTL_SECS)
        .unwrap_or(false)
}

fn resolve_channel_id_locked(
    data: &mut XmltvData,
    raw_channel_name: &str,
    epg_id: &str,
) -> Option<String> {
    if !epg_id.is_empty() && data.programs_by_id.contains_key(epg_id) {
        return Some(epg_id.to_string());
    }
    if let Some(cached) = data.resolved_cache.get(raw_channel_name) {
        return cached.clone();
    }
    let norm = normalize_channel_for_epg(raw_channel_name);
    if norm.len() < 2 {
        data.resolved_cache.insert(raw_channel_name.to_string(), None);
        return None;
    }
    let alias = apply_brazilian_alias(&norm);
    let mut candidates = vec![norm.clone(), norm.replace(' ', "")];
    if alias != norm {
        candidates.push(alias.clone());
        candidates.push(alias.replace(' ', ""));
    }
    for c in &candidates {
        if let Some(id) = data.name_to_id.get(c) {
            if data.programs_by_id.contains_key(id) {
                let hit = Some(id.clone());
                data.resolved_cache
                    .insert(raw_channel_name.to_string(), hit.clone());
                return hit;
            }
        }
    }

    // Fuzzy prefix/contains match (prefer closest length)
    let mut best: Option<(usize, String)> = None;
    for (k, v) in &data.name_to_id {
        if k.len() < 3 || !data.programs_by_id.contains_key(v) {
            continue;
        }
        let matched = k == &alias
            || (alias.len() >= 4
                && (k.starts_with(&format!("{alias} ")) || alias.starts_with(&format!("{k} "))))
            || (alias.len() >= 5 && (k.contains(&alias) || alias.contains(k.as_str())));
        if matched {
            let diff = k.len().abs_diff(alias.len());
            if best.as_ref().map(|(d, _)| diff < *d).unwrap_or(true) {
                best = Some((diff, v.clone()));
            }
        }
    }
    let hit = best.map(|(_, id)| id);
    data.resolved_cache
        .insert(raw_channel_name.to_string(), hit.clone());
    hit
}

fn parse_xmltv_file(
    path: &Path,
    is_gz: bool,
    min_ms: i64,
    max_ms: i64,
    name_to_id: &mut HashMap<String, String>,
    programs_by_id: &mut HashMap<String, Vec<EpgProgram>>,
) -> Result<(), String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    if is_gz {
        let gz = GzDecoder::new(BufReader::new(file));
        parse_xmltv_reader(BufReader::new(gz), min_ms, max_ms, name_to_id, programs_by_id)
    } else {
        parse_xmltv_reader(BufReader::new(file), min_ms, max_ms, name_to_id, programs_by_id)
    }
}

pub fn parse_xmltv_reader<R: Read>(
    reader: BufReader<R>,
    min_ms: i64,
    max_ms: i64,
    name_to_id: &mut HashMap<String, String>,
    programs_by_id: &mut HashMap<String, Vec<EpgProgram>>,
) -> Result<(), String> {
    let mut xml = Reader::from_reader(reader);
    xml.config_mut().trim_text(true);

    let mut buf = Vec::with_capacity(4096);
    let mut in_channel_id: Option<String> = None;
    let mut in_display_name = false;

    let mut cur_prog_channel: Option<String> = None;
    let mut cur_prog: Option<EpgProgram> = None;
    let mut in_title = false;
    let mut in_desc = false;

    loop {
        buf.clear();
        match xml.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"channel" => {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref() == b"id" {
                            if let Ok(id) = attr.unescape_value() {
                                let id_str = id.to_string();
                                let norm_id = normalize_channel_for_epg(&id_str);
                                if !norm_id.is_empty() {
                                    name_to_id.entry(norm_id).or_insert_with(|| id_str.clone());
                                }
                                in_channel_id = Some(id_str);
                            }
                        }
                    }
                }
                b"display-name" if in_channel_id.is_some() => {
                    in_display_name = true;
                }
                b"programme" => {
                    let mut ch = String::new();
                    let mut start_ms = 0i64;
                    let mut stop_ms = 0i64;
                    for attr in e.attributes().flatten() {
                        if let Ok(val) = attr.unescape_value() {
                            match attr.key.as_ref() {
                                b"channel" => ch = val.to_string(),
                                b"start" => start_ms = parse_xmltv_time(&val).unwrap_or(0),
                                b"stop" => stop_ms = parse_xmltv_time(&val).unwrap_or(0),
                                _ => {}
                            }
                        }
                    }
                    if !ch.is_empty() && start_ms > 0 && stop_ms > start_ms && stop_ms >= min_ms && start_ms <= max_ms {
                        cur_prog_channel = Some(ch);
                        cur_prog = Some(EpgProgram {
                            title: String::new(),
                            description: String::new(),
                            start_ms,
                            end_ms: stop_ms,
                            has_archive: false,
                        });
                    }
                }
                b"title" if cur_prog.is_some() => in_title = true,
                b"desc" if cur_prog.is_some() => in_desc = true,
                _ => {}
            },
            Ok(Event::Text(ref e)) => {
                if in_display_name {
                    if let (Some(ch_id), Ok(text)) = (&in_channel_id, e.unescape()) {
                        let norm = normalize_channel_for_epg(&text);
                        if !norm.is_empty() {
                            name_to_id.entry(norm.clone()).or_insert_with(|| ch_id.clone());
                            let compact = norm.replace(' ', "");
                            if !compact.is_empty() {
                                name_to_id.entry(compact).or_insert_with(|| ch_id.clone());
                            }
                            let alias = apply_brazilian_alias(&norm);
                            if alias != norm {
                                name_to_id.entry(alias).or_insert_with(|| ch_id.clone());
                            }
                        }
                    }
                } else if in_title {
                    if let (Some(p), Ok(text)) = (&mut cur_prog, e.unescape()) {
                        p.title.push_str(&text);
                    }
                } else if in_desc {
                    if let (Some(p), Ok(text)) = (&mut cur_prog, e.unescape()) {
                        p.description.push_str(&text);
                    }
                }
            }
            Ok(Event::End(ref e)) => match e.name().as_ref() {
                b"channel" => {
                    in_channel_id = None;
                    in_display_name = false;
                }
                b"display-name" => in_display_name = false,
                b"title" => in_title = false,
                b"desc" => in_desc = false,
                b"programme" => {
                    if let (Some(ch), Some(p)) = (cur_prog_channel.take(), cur_prog.take()) {
                        if !p.title.is_empty() {
                            programs_by_id.entry(ch).or_default().push(p);
                        }
                    }
                    in_title = false;
                    in_desc = false;
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
    }
    Ok(())
}

/// Parses XMLTV timestamps like `20261230183000 -0300` or `20261230183000 +0000` into UTC epoch ms.
pub fn parse_xmltv_time(raw: &str) -> Option<i64> {
    let s = raw.trim();
    if s.len() < 14 {
        return None;
    }
    let y: i32 = s.get(0..4)?.parse().ok()?;
    let mo: i32 = s.get(4..6)?.parse().ok()?;
    let d: i32 = s.get(6..8)?.parse().ok()?;
    let hh: i64 = s.get(8..10)?.parse().ok()?;
    let mm: i64 = s.get(10..12)?.parse().ok()?;
    let ss: i64 = s.get(12..14)?.parse().ok()?;

    let days = days_from_civil(y, mo, d);
    let mut utc_sec = days * 86_400 + hh * 3600 + mm * 60 + ss;

    let rest = s[14..].trim();
    if rest.len() >= 5 {
        let sign = match rest.as_bytes()[0] {
            b'+' => 1i64,
            b'-' => -1i64,
            _ => 0i64,
        };
        if sign != 0 {
            if let (Ok(oh), Ok(om)) = (rest[1..3].parse::<i64>(), rest[3..5].parse::<i64>()) {
                let offset_sec = sign * (oh * 3600 + om * 60);
                utc_sec -= offset_sec;
            }
        }
    }
    Some(utc_sec * 1000)
}

fn days_from_civil(y: i32, m: i32, d: i32) -> i64 {
    let yr = (if m <= 2 { y - 1 } else { y }) as i64;
    let era = if yr >= 0 { yr } else { yr - 399 } / 400;
    let yoe = yr - era * 400;
    let mp = (m + if m > 2 { -3 } else { 9 }) as i64;
    let doy = (153 * mp + 2) / 5 + (d as i64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
