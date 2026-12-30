use crate::model::APP_VERSION;
use chrono::Local;
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const MAX_LOG_FILES: usize = 10;
const MAX_LOG_BYTES: usize = 32 * 1024;

#[derive(Debug, Clone)]
pub struct CrashLogEntry {
    pub file_name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub preview: String,
}

/// Local-only crash logger (zero telemetry / zero Firebase).
/// Automatically redacts passwords and IPTV stream credentials before writing to disk.
pub struct CrashLogManager {
    dir: PathBuf,
}

impl CrashLogManager {
    pub fn new(dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&dir);
        Self { dir }
    }

    pub fn install_panic_hook(dir: PathBuf) {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let mgr = CrashLogManager::new(dir.clone());
            let thread = std::thread::current();
            let thread_name = thread.name().unwrap_or("unnamed");
            let location = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_else(|| "unknown".to_string());
            let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "panic payload".to_string()
            };
            let bt = std::backtrace::Backtrace::force_capture();
            let report = format!(
                "=== Welington IPTV Player Windows Crash Report ===\n\
                 Timestamp: {}\n\
                 Version: {}\n\
                 OS: {} ({})\n\
                 Thread: {}\n\
                 Location: {}\n\
                 Message: {}\n\n\
                 Backtrace:\n{}\n",
                Local::now().format("%Y-%m-%d %H:%M:%S %z"),
                APP_VERSION,
                std::env::consts::OS,
                std::env::consts::ARCH,
                thread_name,
                location,
                payload,
                bt
            );
            let _ = mgr.write_report("panic", &report);
            prev(info);
        }));
    }

    pub fn record_non_fatal(&self, tag: &str, message: &str) {
        let report = format!(
            "=== Non-Fatal Error ({tag}) ===\n\
             Timestamp: {}\n\
             Version: {}\n\
             Details: {}\n",
            Local::now().format("%Y-%m-%d %H:%M:%S %z"),
            APP_VERSION,
            message
        );
        let _ = self.write_report(tag, &report);
    }

    pub fn write_report(&self, tag: &str, raw_content: &str) -> std::io::Result<PathBuf> {
        let _ = fs::create_dir_all(&self.dir);
        let redacted = redact_secrets(raw_content);
        let truncated = truncate_utf8(&redacted, MAX_LOG_BYTES);
        let safe_tag: String = tag
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .take(16)
            .collect();
        let ts = Local::now().format("%Y%m%d_%H%M%S_%3f");
        let path = self.dir.join(format!("crash_{ts}_{safe_tag}.log"));
        fs::write(&path, truncated.as_bytes())?;
        self.prune_old_logs();
        Ok(path)
    }

    pub fn list_logs(&self) -> Vec<CrashLogEntry> {
        let mut entries: Vec<(std::time::SystemTime, CrashLogEntry)> = Vec::new();
        if let Ok(rd) = fs::read_dir(&self.dir) {
            for entry in rd.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("log") {
                    continue;
                }
                let meta = match entry.metadata() {
                    Ok(m) => m,
                    Err(_) => continue,
                };
                let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                let content = fs::read_to_string(&path).unwrap_or_default();
                let preview: String = content.lines().take(5).collect::<Vec<_>>().join(" | ");
                let file_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("crash.log")
                    .to_string();
                entries.push((
                    modified,
                    CrashLogEntry {
                        file_name,
                        path,
                        size_bytes: meta.len(),
                        preview,
                    },
                ));
            }
        }
        entries.sort_by_key(|a| std::cmp::Reverse(a.0));
        entries.into_iter().map(|(_, e)| e).collect()
    }

    pub fn read_log(&self, path: &Path) -> String {
        fs::read_to_string(path).unwrap_or_else(|_| "Não foi possível ler o arquivo de log.".to_string())
    }

    pub fn export_all_bundle(&self) -> String {
        let logs = self.list_logs();
        if logs.is_empty() {
            return "Nenhum log de falha registrado.".to_string();
        }
        let mut out = String::new();
        for item in logs {
            out.push_str(&format!("\n========== {} ==========\n", item.file_name));
            out.push_str(&self.read_log(&item.path));
            out.push('\n');
        }
        out
    }

    pub fn clear_all(&self) -> usize {
        let mut count = 0;
        if let Ok(rd) = fs::read_dir(&self.dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("log") && fs::remove_file(p).is_ok() {
                    count += 1;
                }
            }
        }
        count
    }

    fn prune_old_logs(&self) {
        let logs = self.list_logs();
        if logs.len() > MAX_LOG_FILES {
            for old in &logs[MAX_LOG_FILES..] {
                let _ = fs::remove_file(&old.path);
            }
        }
    }
}

/// Redacts Xtream/M3U passwords, tokens, and `/live|movie|series|timeshift/<user>/<pass>/` segments.
pub fn redact_secrets(input: &str) -> String {
    static RE_QUERY_PASS: OnceLock<Regex> = OnceLock::new();
    static RE_QUERY_TOKEN: OnceLock<Regex> = OnceLock::new();
    static RE_STREAM_PATH: OnceLock<Regex> = OnceLock::new();
    static RE_BASIC_AUTH: OnceLock<Regex> = OnceLock::new();

    let re_pass = RE_QUERY_PASS.get_or_init(|| {
        Regex::new(r"(?i)([?&](?:password|pass|pwd|passwd)=)[^&\s]+").unwrap()
    });
    let re_token = RE_QUERY_TOKEN.get_or_init(|| {
        Regex::new(r"(?i)([?&](?:token|api_key|apikey|t)=)[^&\s]+").unwrap()
    });
    let re_stream = RE_STREAM_PATH.get_or_init(|| {
        Regex::new(r"(?i)(/(?:live|movie|series|timeshift)/)([^/\s]+)/([^/\s]+)/").unwrap()
    });
    let re_basic = RE_BASIC_AUTH.get_or_init(|| {
        Regex::new(r"(https?://)([^:@/\s]+):([^@/\s]+)@").unwrap()
    });

    let s = re_pass.replace_all(input, "${1}***");
    let s = re_token.replace_all(&s, "${1}***");
    let s = re_stream.replace_all(&s, "${1}${2}/***/");
    let s = re_basic.replace_all(&s, "${1}${2}:***@");
    s.into_owned()
}

fn truncate_utf8(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}
