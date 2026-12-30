use crate::crypto::sha256_file_hex;
use crate::model::{UpdateInfo, APP_VERSION, APP_VERSION_CODE, GITHUB_REPO};
use reqwest::blocking::Client;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Compares semantic versions like `1.2.0` vs `1.1.9`.
pub fn is_newer_version(remote: &str, current: &str) -> bool {
    let parse = |s: &str| -> Vec<u32> {
        s.trim()
            .trim_start_matches(['v', 'V'])
            .split('.')
            .map(|p| {
                p.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse::<u32>()
                    .unwrap_or(0)
            })
            .collect()
    };
    let r = parse(remote);
    let c = parse(current);
    let len = r.len().max(c.len());
    for i in 0..len {
        let rv = *r.get(i).unwrap_or(&0);
        let cv = *c.get(i).unwrap_or(&0);
        if rv != cv {
            return rv > cv;
        }
    }
    false
}

pub fn is_eligible_for_rollout(
    rollout_percent: i32,
    device_bucket: i32,
    is_mandatory: bool,
    manual_check: bool,
) -> bool {
    if is_mandatory || manual_check || rollout_percent >= 100 {
        return true;
    }
    if rollout_percent <= 0 {
        return false;
    }
    device_bucket.clamp(0, 99) < rollout_percent
}

pub fn parse_version_json(
    json_str: &str,
    current_version: &str,
    current_version_code: i32,
    device_bucket: i32,
    manual_check: bool,
) -> Option<UpdateInfo> {
    let val: Value = serde_json::from_str(json_str).ok()?;
    let version = val.get("version")?.as_str()?.trim().to_string();
    let version_code = val
        .get("versionCode")
        .and_then(|v| v.as_i64())
        .unwrap_or(0) as i32;
    let min_req = val
        .get("minRequiredVersionCode")
        .and_then(|v| v.as_i64())
        .unwrap_or(0) as i32;
    let rollout = val
        .get("rolloutPercent")
        .and_then(|v| v.as_i64())
        .unwrap_or(100)
        .clamp(0, 100) as i32;
    let url = val.get("url")?.as_str()?.trim().to_string();
    let sha256 = val
        .get("sha256")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let notes = val
        .get("notes")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    if url.is_empty() {
        return None;
    }

    let newer = if version_code > 0 {
        version_code > current_version_code || is_newer_version(&version, current_version)
    } else {
        is_newer_version(&version, current_version)
    };
    if !newer {
        return None;
    }

    let is_mandatory = min_req > 0 && current_version_code < min_req;
    if !is_eligible_for_rollout(rollout, device_bucket, is_mandatory, manual_check) {
        return None;
    }

    Some(UpdateInfo {
        version,
        version_code,
        min_required_version_code: min_req,
        rollout_percent: rollout,
        url,
        sha256,
        notes,
        is_mandatory,
    })
}

pub fn check_github_update(device_bucket: i32, manual_check: bool) -> Result<Option<UpdateInfo>, String> {
    let client = Client::builder()
        .user_agent("WelingtonIPTV-Windows/1.0")
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;

    let url = format!("https://github.com/{GITHUB_REPO}/releases/latest/download/version.json");
    let resp = client
        .get(&url)
        .send()
        .map_err(|e| format!("Falha ao verificar atualizações: {e}"))?;
    if !resp.status().is_success() {
        return Ok(None);
    }
    let body = resp.text().map_err(|e| e.to_string())?;
    Ok(parse_version_json(
        &body,
        APP_VERSION,
        APP_VERSION_CODE,
        device_bucket,
        manual_check,
    ))
}

/// Downloads portable ZIP update, verifies SHA-256 checksum, extracts to `data/updates/staged/`,
/// and prepares a clean portable Windows updater script (`.bat`) that swaps `WelingtonIPTV.exe`
/// safely after exit without touching `data/`.
pub fn download_and_stage_portable_update(
    info: &UpdateInfo,
    updates_dir: &Path,
    exe_dir: &Path,
) -> Result<PathBuf, String> {
    let _ = fs::create_dir_all(updates_dir);
    let zip_path = updates_dir.join(format!("update_{}.zip", info.version));

    let client = Client::builder()
        .user_agent("WelingtonIPTV-Windows/1.0")
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|e| e.to_string())?;

    let mut resp = client
        .get(&info.url)
        .send()
        .map_err(|e| format!("Falha ao baixar atualização: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Download falhou com HTTP {}", resp.status()));
    }
    {
        let mut out = fs::File::create(&zip_path).map_err(|e| e.to_string())?;
        std::io::copy(&mut resp, &mut out).map_err(|e| e.to_string())?;
    }

    if !info.sha256.is_empty() {
        let actual = sha256_file_hex(&zip_path).map_err(|e| e.to_string())?;
        if !actual.eq_ignore_ascii_case(&info.sha256) {
            let _ = fs::remove_file(&zip_path);
            return Err(format!(
                "Hash SHA-256 inválido! Esperado {}, recebido {}.",
                info.sha256, actual
            ));
        }
    }

    let staged_dir = updates_dir.join("staged");
    let _ = fs::remove_dir_all(&staged_dir);
    fs::create_dir_all(&staged_dir).map_err(|e| e.to_string())?;

    let file = fs::File::open(&zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("ZIP inválido: {e}"))?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else {
            continue;
        };
        let target = staged_dir.join(rel);
        if entry.is_dir() {
            let _ = fs::create_dir_all(&target);
        } else {
            if let Some(p) = target.parent() {
                let _ = fs::create_dir_all(p);
            }
            let mut out = fs::File::create(&target).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        }
    }

    let script = updates_dir.join("apply_update.bat");
    let bat = format!(
        "@echo off\r\n\
         timeout /t 2 /nobreak >nul\r\n\
         xcopy /E /Y \"{}\\*\" \"{}\" >nul\r\n\
         start \"\" \"{}\\WelingtonIPTV.exe\"\r\n",
        staged_dir.display(),
        exe_dir.display(),
        exe_dir.display()
    );
    fs::write(&script, bat).map_err(|e| e.to_string())?;
    Ok(script)
}
