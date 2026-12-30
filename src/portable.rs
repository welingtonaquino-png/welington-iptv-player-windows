use std::fs;
use std::path::{Path, PathBuf};

/// Portable directory layout.
/// Defaults to `<exe_dir>/data/` so the whole app can live on a USB drive or any folder
/// with zero Windows Registry entries and zero installer.
/// Falls back to `%APPDATA%/WelingtonIPTV` (or `$HOME/.local/share/WelingtonIPTV`)
/// only when the executable directory is read-only (e.g., `Program Files`).
#[derive(Debug, Clone)]
pub struct PortablePaths {
    pub exe_dir: PathBuf,
    pub data_dir: PathBuf,
    pub db_dir: PathBuf,
    pub image_cache_dir: PathBuf,
    pub epg_cache_dir: PathBuf,
    pub subs_cache_dir: PathBuf,
    pub crash_logs_dir: PathBuf,
    pub updates_dir: PathBuf,
    pub recordings_dir: PathBuf,
    pub screenshots_dir: PathBuf,
    pub is_portable_mode: bool,
}

impl PortablePaths {
    pub fn resolve() -> Self {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

        let candidate = exe_dir.join("data");
        if ensure_writable_dir(&candidate) {
            return Self::from_data_dir(exe_dir, candidate, true);
        }

        // Read-only install location fallback
        let fallback = fallback_user_data_dir();
        let _ = fs::create_dir_all(&fallback);
        Self::from_data_dir(exe_dir, fallback, false)
    }

    pub fn for_testing(root: PathBuf) -> Self {
        let data = root.join("data");
        Self::from_data_dir(root, data, true)
    }

    fn from_data_dir(exe_dir: PathBuf, data_dir: PathBuf, is_portable_mode: bool) -> Self {
        let db_dir = data_dir.join("db");
        let cache_dir = data_dir.join("cache");
        let image_cache_dir = cache_dir.join("images");
        let epg_cache_dir = cache_dir.join("epg");
        let subs_cache_dir = cache_dir.join("subs");
        let crash_logs_dir = data_dir.join("crash_logs");
        let updates_dir = data_dir.join("updates");
        let recordings_dir = data_dir.join("gravacoes");
        let screenshots_dir = data_dir.join("screenshots");

        for dir in [
            &data_dir,
            &db_dir,
            &image_cache_dir,
            &epg_cache_dir,
            &subs_cache_dir,
            &crash_logs_dir,
            &updates_dir,
            &recordings_dir,
            &screenshots_dir,
        ] {
            let _ = fs::create_dir_all(dir);
        }

        Self {
            exe_dir,
            data_dir,
            db_dir,
            image_cache_dir,
            epg_cache_dir,
            subs_cache_dir,
            crash_logs_dir,
            updates_dir,
            recordings_dir,
            screenshots_dir,
            is_portable_mode,
        }
    }

    pub fn config_file(&self) -> PathBuf {
        self.data_dir.join("config.json")
    }

    pub fn keystore_file(&self) -> PathBuf {
        self.data_dir.join(".keystore")
    }

    pub fn db_file_for_profile(&self, profile_id: &str) -> PathBuf {
        let safe: String = profile_id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let name = if safe.is_empty() || safe == "default" {
            "profile_default.db".to_string()
        } else {
            format!("profile_{safe}.db")
        };
        self.db_dir.join(name)
    }
}

fn ensure_writable_dir(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".write_probe");
    match fs::write(&probe, b"ok") {
        Ok(()) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn fallback_user_data_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        if !appdata.trim().is_empty() {
            return PathBuf::from(appdata).join("WelingtonIPTV");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("WelingtonIPTV");
        }
    }
    PathBuf::from("data")
}

pub fn dir_size_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                total += dir_size_bytes(&path);
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

pub fn clear_dir_contents(dir: &Path) -> u64 {
    let freed = dir_size_bytes(dir);
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let _ = fs::remove_dir_all(&path);
            } else {
                let _ = fs::remove_file(&path);
            }
        }
    }
    freed
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}
