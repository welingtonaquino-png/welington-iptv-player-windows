use crate::catalog::clean_media_title;
use crate::crypto::sha256_bytes_hex;
use reqwest::blocking::Client;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct OnlineSubtitleHit {
    pub title: String,
    pub language: String,
    pub download_url: String,
    pub file_id: Option<i64>,
    pub source: String,
}

/// Downloads an external subtitle URL (`.srt`, `.ass`, `.vtt`) to `data/cache/subs/`
/// and returns its local file path for libmpv (`sub-add`).
pub fn download_subtitle_to_cache(
    subs_cache_dir: &Path,
    url: &str,
    accept_invalid_tls: bool,
) -> Result<PathBuf, String> {
    let _ = fs::create_dir_all(subs_cache_dir);
    let client = Client::builder()
        .user_agent("WelingtonIPTV-Windows/1.0")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(25))
        .danger_accept_invalid_certs(accept_invalid_tls)
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(url.trim())
        .send()
        .map_err(|e| format!("Falha ao baixar legenda: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {} ao baixar legenda", resp.status()));
    }
    let bytes = resp.bytes().map_err(|e| e.to_string())?;
    let ext = guess_sub_ext(url);
    let hash = sha256_bytes_hex(url.as_bytes());
    let path = subs_cache_dir.join(format!("sub_{}.{ext}", &hash[..16]));
    fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Searches subtitles online via OpenSubtitles public REST API (supports optional API key)
/// and fallback OpenSubtitles legacy search endpoint.
pub fn search_online_subtitles(
    raw_query: &str,
    lang: &str,
    api_key: &str,
) -> Result<Vec<OnlineSubtitleHit>, String> {
    let query = clean_media_title(raw_query);
    if query.len() < 2 {
        return Err("Informe pelo menos 2 caracteres para buscar legendas.".to_string());
    }

    let client = Client::builder()
        .user_agent("WelingtonIPTV v1.0")
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;

    // 1. Official OpenSubtitles v1 REST API if user configured an API key
    if !api_key.trim().is_empty() {
        let lang_code = match lang {
            "en" => "en",
            "es" => "es",
            _ => "pt-br,pt-pt",
        };
        let url = format!(
            "https://api.opensubtitles.com/api/v1/subtitles?query={}&languages={lang_code}",
            urlencoding::encode(&query)
        );
        if let Ok(resp) = client
            .get(&url)
            .header("Api-Key", api_key.trim())
            .header("Accept", "application/json")
            .send()
        {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<Value>() {
                    let mut hits = Vec::new();
                    if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
                        for item in arr.iter().take(15) {
                            let attrs = item.get("attributes");
                            let release = attrs
                                .and_then(|a| a.get("release"))
                                .and_then(|v| v.as_str())
                                .unwrap_or(&query)
                                .to_string();
                            let language = attrs
                                .and_then(|a| a.get("language"))
                                .and_then(|v| v.as_str())
                                .unwrap_or(lang)
                                .to_string();
                            let file_id = attrs
                                .and_then(|a| a.get("files"))
                                .and_then(|f| f.as_array())
                                .and_then(|a| a.first())
                                .and_then(|f| f.get("file_id"))
                                .and_then(|v| v.as_i64());
                            if file_id.is_some() {
                                hits.push(OnlineSubtitleHit {
                                    title: release,
                                    language,
                                    download_url: String::new(),
                                    file_id,
                                    source: "OpenSubtitles API".to_string(),
                                });
                            }
                        }
                    }
                    if !hits.is_empty() {
                        return Ok(hits);
                    }
                }
            }
        }
    }

    // 2. Public no-key OpenSubtitles legacy REST search (matching Android player behavior)
    let iso3 = match lang {
        "en" => "eng",
        "es" => "spa",
        _ => "pob",
    };
    let url = format!(
        "https://rest.opensubtitles.org/search/query-{}/sublanguageid-{iso3}",
        urlencoding::encode(&query.to_lowercase())
    );
    let resp = client
        .get(&url)
        .header("X-User-Agent", "TemporaryUserAgent")
        .send()
        .map_err(|e| format!("Falha ao consultar OpenSubtitles: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "OpenSubtitles respondeu HTTP {}. Você também pode carregar um arquivo .srt/.ass local ou configurar uma Api-Key nas Configurações.",
            resp.status()
        ));
    }

    let val: Value = resp
        .json()
        .map_err(|e| format!("Resposta inesperada do OpenSubtitles: {e}"))?;
    let mut hits = Vec::new();
    if let Some(arr) = val.as_array() {
        for item in arr.iter().take(15) {
            let name = item
                .get("SubFileName")
                .or_else(|| item.get("MovieReleaseName"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let dl = item
                .get("SubDownloadLink")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .replace(".gz", "");
            let language = item
                .get("LanguageName")
                .and_then(|v| v.as_str())
                .unwrap_or(lang);
            if !name.is_empty() && dl.starts_with("http") {
                hits.push(OnlineSubtitleHit {
                    title: name.to_string(),
                    language: language.to_string(),
                    download_url: dl,
                    file_id: None,
                    source: "OpenSubtitles".to_string(),
                });
            }
        }
    }
    Ok(hits)
}

pub fn resolve_opensubtitles_v1_download(file_id: i64, api_key: &str) -> Result<String, String> {
    let client = Client::builder()
        .user_agent("WelingtonIPTV v1.0")
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post("https://api.opensubtitles.com/api/v1/download")
        .header("Api-Key", api_key.trim())
        .header("Accept", "application/json")
        .json(&serde_json::json!({ "file_id": file_id }))
        .send()
        .map_err(|e| e.to_string())?;
    let val: Value = resp.json().map_err(|e| e.to_string())?;
    val.get("link")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| "Link de download não retornado pela API.".to_string())
}

fn guess_sub_ext(url: &str) -> &'static str {
    let low = url.to_ascii_lowercase();
    if low.contains(".ass") {
        "ass"
    } else if low.contains(".vtt") {
        "vtt"
    } else {
        "srt"
    }
}
