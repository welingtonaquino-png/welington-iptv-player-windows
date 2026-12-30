use crate::catalog::{clean_media_title, normalize_search_text};
use crate::crypto::sha256_bytes_hex;
use crate::model::StreamType;
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use reqwest::blocking::Client;
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MAX_GPU_TEXTURES: usize = 180;
const MAX_CONCURRENT_JOBS: usize = 4;

struct LoadedImage {
    key: String,
    resolved_url: Option<String>,
    rgba: Option<(usize, usize, Vec<u8>)>,
}

struct FetchJob {
    key: String,
    raw_url: String,
    title: String,
    stream_type: StreamType,
    max_dim: u32,
}

/// Memory-bounded artwork & logo loader (max 180 GPU textures in RAM + disk cache).
/// Supports fallback cascade:
/// - Live TV: curated Brazilian/Intl `tv-logos` map
/// - Movies/Series: IMDb Suggestion -> iTunes BR/US -> TVMaze -> Wikipedia PT
pub struct ArtworkCache {
    cache_dir: PathBuf,
    textures: HashMap<String, TextureHandle>,
    lru: VecDeque<String>,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
    job_tx: Sender<FetchJob>,
    done_rx: Receiver<LoadedImage>,
    resolved_urls: HashMap<String, String>,
}

impl ArtworkCache {
    pub fn new(cache_dir: PathBuf, accept_invalid_tls: bool, egui_ctx: Option<Context>) -> Self {
        let _ = fs::create_dir_all(&cache_dir);
        let (job_tx, job_rx) = mpsc::channel::<FetchJob>();
        let (done_tx, done_rx) = mpsc::channel::<LoadedImage>();
        let shared_rx = Arc::new(Mutex::new(job_rx));

        for idx in 0..MAX_CONCURRENT_JOBS {
            let rx = Arc::clone(&shared_rx);
            let tx = done_tx.clone();
            let dir = cache_dir.clone();
            let ctx = egui_ctx.clone();
            std::thread::Builder::new()
                .name(format!("art-worker-{idx}"))
                .spawn(move || {
                    let client = Client::builder()
                        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) WelingtonIPTV/1.0")
                        .connect_timeout(Duration::from_secs(4))
                        .timeout(Duration::from_secs(8))
                        .danger_accept_invalid_certs(accept_invalid_tls)
                        .build()
                        .unwrap_or_else(|_| Client::new());

                    loop {
                        let job = {
                            let guard = rx.lock().unwrap();
                            guard.recv()
                        };
                        let Ok(job) = job else {
                            break;
                        };
                        let res = process_job(&client, &dir, &job);
                        let _ = tx.send(res);
                        if let Some(c) = &ctx {
                            c.request_repaint();
                        }
                    }
                })
                .ok();
        }

        Self {
            cache_dir,
            textures: HashMap::new(),
            lru: VecDeque::new(),
            in_flight: HashSet::new(),
            failed: HashSet::new(),
            job_tx,
            done_rx,
            resolved_urls: HashMap::new(),
        }
    }

    pub fn poll(&mut self, ctx: &Context) -> Vec<(String, String)> {
        let mut newly_resolved = Vec::new();
        while let Ok(item) = self.done_rx.try_recv() {
            self.in_flight.remove(&item.key);
            if let Some(url) = item.resolved_url {
                self.resolved_urls.insert(item.key.clone(), url.clone());
                newly_resolved.push((item.key.clone(), url));
            }
            if let Some((w, h, rgba)) = item.rgba {
                let img = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                let handle = ctx.load_texture(
                    format!("art:{}", item.key),
                    img,
                    TextureOptions::LINEAR,
                );
                self.insert_texture(item.key, handle);
            } else {
                self.failed.insert(item.key);
            }
        }
        newly_resolved
    }

    pub fn get_or_request(
        &mut self,
        key: &str,
        raw_url: &str,
        title: &str,
        stream_type: StreamType,
        max_dim: u32,
    ) -> Option<&TextureHandle> {
        if self.textures.contains_key(key) {
            return self.textures.get(key);
        }
        if !self.in_flight.contains(key) && !self.failed.contains(key) {
            self.in_flight.insert(key.to_string());
            let _ = self.job_tx.send(FetchJob {
                key: key.to_string(),
                raw_url: raw_url.to_string(),
                title: title.to_string(),
                stream_type,
                max_dim,
            });
        }
        None
    }

    pub fn clear_memory(&mut self) {
        self.textures.clear();
        self.lru.clear();
        self.failed.clear();
        self.in_flight.clear();
    }

    pub fn cache_dir(&self) -> &PathBuf {
        &self.cache_dir
    }

    fn insert_texture(&mut self, key: String, handle: TextureHandle) {
        if !self.textures.contains_key(&key) {
            self.lru.push_back(key.clone());
        }
        self.textures.insert(key, handle);
        while self.textures.len() > MAX_GPU_TEXTURES {
            if let Some(evict) = self.lru.pop_front() {
                self.textures.remove(&evict);
            } else {
                break;
            }
        }
    }
}

fn process_job(client: &Client, cache_dir: &std::path::Path, job: &FetchJob) -> LoadedImage {
    let mut url = job.raw_url.trim().to_string();
    let mut fallback_used = false;

    if !url.starts_with("http://") && !url.starts_with("https://") {
        if let Some(fb) = resolve_fallback_url(client, &job.title, job.stream_type) {
            url = fb;
            fallback_used = true;
        }
    }

    if !url.starts_with("http://") && !url.starts_with("https://") {
        return LoadedImage {
            key: job.key.clone(),
            resolved_url: None,
            rgba: None,
        };
    }

    let bytes = match fetch_or_disk_cache(client, cache_dir, &url) {
        Some(b) => Some(b),
        None if !fallback_used => {
            if let Some(fb) = resolve_fallback_url(client, &job.title, job.stream_type) {
                url = fb;
                fallback_used = true;
                fetch_or_disk_cache(client, cache_dir, &url)
            } else {
                None
            }
        }
        None => None,
    };

    let rgba = bytes.and_then(|b| decode_and_resize(&b, job.max_dim));
    LoadedImage {
        key: job.key.clone(),
        resolved_url: if fallback_used && rgba.is_some() {
            Some(url)
        } else {
            None
        },
        rgba,
    }
}

fn fetch_or_disk_cache(client: &Client, cache_dir: &std::path::Path, url: &str) -> Option<Vec<u8>> {
    let hash = sha256_bytes_hex(url.as_bytes());
    let file_path = cache_dir.join(format!("{}.img", &hash[..24]));
    if let Ok(existing) = fs::read(&file_path) {
        if existing.len() > 64 {
            return Some(existing);
        }
    }
    let resp = client.get(url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().ok()?;
    if bytes.len() < 64 || bytes.len() > 4 * 1024 * 1024 {
        return None;
    }
    let _ = fs::write(&file_path, &bytes);
    Some(bytes.to_vec())
}

fn decode_and_resize(bytes: &[u8], max_dim: u32) -> Option<(usize, usize, Vec<u8>)> {
    let img = image::load_from_memory(bytes).ok()?;
    let resized = if img.width() > max_dim || img.height() > max_dim {
        img.thumbnail(max_dim, max_dim)
    } else {
        img
    };
    let rgba = resized.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some((w as usize, h as usize, rgba.into_raw()))
}

fn resolve_fallback_url(client: &Client, title: &str, stream_type: StreamType) -> Option<String> {
    match stream_type {
        StreamType::Live => resolve_brazil_live_logo(title),
        StreamType::Vod => {
            let clean = clean_media_title(title);
            if clean.len() < 2 {
                return None;
            }
            fetch_imdb_poster(client, &clean)
                .or_else(|| fetch_itunes_artwork(client, &clean, "movie", "movie", "BR"))
                .or_else(|| fetch_itunes_artwork(client, &clean, "movie", "movie", "US"))
                .or_else(|| fetch_tvmaze_poster(client, &clean))
        }
        StreamType::Series => {
            let clean = clean_media_title(title);
            if clean.len() < 2 {
                return None;
            }
            fetch_imdb_poster(client, &clean)
                .or_else(|| fetch_tvmaze_poster(client, &clean))
                .or_else(|| fetch_itunes_artwork(client, &clean, "tvShow", "tvSeason", "BR"))
                .or_else(|| fetch_itunes_artwork(client, &clean, "tvShow", "tvSeason", "US"))
        }
    }
}

pub fn resolve_brazil_live_logo(raw_name: &str) -> Option<String> {
    let norm = normalize_search_text(raw_name);
    if norm.is_empty() {
        return None;
    }
    const LOGOS: &[(&str, &str)] = &[
        ("globo news", "globo-news-br"),
        ("globonews", "globo-news-br"),
        ("globo", "globo-br"),
        ("sbt", "sbt-br"),
        ("record news", "record-news-br"),
        ("record", "record-tv-br"),
        ("band news", "band-news-br"),
        ("bandnews", "band-news-br"),
        ("band sports", "bandsports-br"),
        ("bandsports", "bandsports-br"),
        ("band", "band-br"),
        ("redetv", "redetv-br"),
        ("rede tv", "redetv-br"),
        ("cultura", "tv-cultura-br"),
        ("tv brasil", "tv-brasil-br"),
        ("gazeta", "tv-gazeta-br"),
        ("aparecida", "tv-aparecida-br"),
        ("cancao nova", "tv-cancao-nova-br"),
        ("sportv 3", "sportv-3-br"),
        ("sportv 2", "sportv-2-br"),
        ("sportv", "sportv-br"),
        ("premiere", "premiere-br"),
        ("combate", "combate-br"),
        ("espn 4", "espn-4-br"),
        ("espn 3", "espn-3-br"),
        ("espn 2", "espn-2-br"),
        ("espn", "espn-br"),
        ("cnn brasil", "cnn-brasil-br"),
        ("cnn", "united-states/cnn-us"),
        ("jovem pan", "jovem-pan-news-br"),
        ("telecine premium", "telecine-premium-br"),
        ("telecine action", "telecine-action-br"),
        ("telecine touch", "telecine-touch-br"),
        ("telecine fun", "telecine-fun-br"),
        ("telecine pipoca", "telecine-pipoca-br"),
        ("telecine cult", "telecine-cult-br"),
        ("hbo 2", "hbo-2-br"),
        ("hbo plus", "hbo-plus-br"),
        ("hbo family", "hbo-family-br"),
        ("hbo signature", "hbo-signature-br"),
        ("hbo", "hbo-br"),
        ("cinemax", "cinemax-br"),
        ("megapix", "megapix-br"),
        ("universal tv", "universal-tv-br"),
        ("space", "space-br"),
        ("tnt series", "tnt-series-br"),
        ("tnt", "tnt-br"),
        ("warner", "warner-channel-br"),
        ("axn", "axn-br"),
        ("sony", "sony-channel-br"),
        ("star channel", "star-channel-br"),
        ("paramount", "paramount-network-br"),
        ("discovery kids", "discovery-kids-br"),
        ("discovery turbo", "discovery-turbo-br"),
        ("discovery home", "discovery-home-and-health-br"),
        ("discovery", "discovery-channel-br"),
        ("animal planet", "animal-planet-br"),
        ("history", "history-br"),
        ("national geographic", "national-geographic-br"),
        ("natgeo", "national-geographic-br"),
        ("cartoon network", "cartoon-network-br"),
        ("nickelodeon", "nickelodeon-br"),
        ("gloob", "gloob-br"),
        ("multishow", "multishow-br"),
        ("gnt", "gnt-br"),
        ("viva", "viva-br"),
        ("bis", "bis-br"),
        ("off", "canal-off-br"),
        ("tlc", "tlc-br"),
        ("hgtv", "hgtv-br"),
        ("food network", "food-network-br"),
        ("comedy central", "comedy-central-br"),
        ("mtv", "mtv-br"),
    ];
    for &(token, slug) in LOGOS {
        if norm.contains(token) {
            return Some(if slug.contains('/') {
                format!("https://raw.githubusercontent.com/tv-logo/tv-logos/main/countries/{slug}.png")
            } else {
                format!("https://raw.githubusercontent.com/tv-logo/tv-logos/main/countries/brazil/{slug}.png")
            });
        }
    }
    None
}

fn fetch_imdb_poster(client: &Client, query: &str) -> Option<String> {
    let q = urlencoding::encode(query);
    let url = format!("https://v3.sg.media-imdb.com/suggestion/x/{q}.json");
    let val: Value = client.get(url).send().ok()?.json().ok()?;
    let arr = val.get("d")?.as_array()?;
    for item in arr {
        let id = item.get("id").and_then(|v| v.as_str()).unwrap_or("");
        if !id.starts_with("tt") {
            continue;
        }
        let img = item
            .get("i")
            .and_then(|i| i.get("imageUrl"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if img.starts_with("http") {
            return Some(img.replace("._V1_.", "._V1_UX300_."));
        }
    }
    None
}

fn fetch_itunes_artwork(
    client: &Client,
    query: &str,
    media: &str,
    entity: &str,
    country: &str,
) -> Option<String> {
    let q = urlencoding::encode(query);
    let url = format!(
        "https://itunes.apple.com/search?term={q}&media={media}&entity={entity}&country={country}&limit=3"
    );
    let val: Value = client.get(url).send().ok()?.json().ok()?;
    let first = val.get("results")?.as_array()?.first()?;
    let art = first
        .get("artworkUrl100")
        .or_else(|| first.get("artworkUrl60"))
        .and_then(|v| v.as_str())?;
    Some(art.replace("100x100", "300x450").replace("60x60", "300x450"))
}

fn fetch_tvmaze_poster(client: &Client, query: &str) -> Option<String> {
    let q = urlencoding::encode(query);
    let url = format!("https://api.tvmaze.com/singlesearch/shows?q={q}");
    let val: Value = client.get(url).send().ok()?.json().ok()?;
    val.get("image")
        .and_then(|i| i.get("medium").or_else(|| i.get("original")))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}
