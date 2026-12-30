use crate::crypto::random_token_hex;
use crate::model::Credentials;
use egui::ColorImage;
use qrcode::{Color as QrColor, QrCode};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct PairingPayload {
    pub credentials: Option<Credentials>,
    pub sync_data: Option<Value>,
}

/// Local Wi-Fi HTTP QR Pairing Server (100% protocol-compatible with Android `QrPairingServer`!).
/// Endpoints (all token-validated):
/// - `GET  /pair?t=<token>`   -> Mobile-friendly web form to send Xtream / M3U to Windows PC
/// - `POST /pair`             -> Receives JSON or form payload (credentials + favorites/history)
/// - `GET  /export?t=<token>` -> Exports Windows PC credentials + favorites + history to Android TV / Phone
/// - `GET  /logs?t=<token>`   -> Downloads redacted local crash logs
pub struct QrPairingServer {
    running: Arc<AtomicBool>,
    pub token: String,
    pub local_ip: String,
    pub port: u16,
    rx: Receiver<PairingPayload>,
}

impl QrPairingServer {
    pub fn start(
        export_snapshot: Option<Value>,
        crash_logs_text: String,
    ) -> Result<Self, String> {
        let local_ip = local_ip_address::local_ip()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|_| "127.0.0.1".to_string());
        let listener =
            TcpListener::bind("0.0.0.0:0").map_err(|e| format!("Falha ao abrir porta local: {e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| e.to_string())?
            .port();
        let _ = listener.set_nonblocking(true);

        let token = random_token_hex(12);
        let running = Arc::new(AtomicBool::new(true));
        let (tx, rx) = mpsc::channel::<PairingPayload>();

        let run_flag = Arc::clone(&running);
        let tok = token.clone();
        let export_arc = Arc::new(export_snapshot);
        let logs_arc = Arc::new(crash_logs_text);

        std::thread::Builder::new()
            .name("qr-pairing-srv".to_string())
            .spawn(move || {
                while run_flag.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let tok_c = tok.clone();
                            let exp_c = Arc::clone(&export_arc);
                            let logs_c = Arc::clone(&logs_arc);
                            let tx_c = tx.clone();
                            std::thread::spawn(move || {
                                handle_client(stream, &tok_c, &exp_c, &logs_c, &tx_c);
                            });
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(80));
                        }
                        Err(_) => break,
                    }
                }
            })
            .map_err(|e| e.to_string())?;

        Ok(Self {
            running,
            token,
            local_ip,
            port,
            rx,
        })
    }

    pub fn pair_url(&self) -> String {
        format!("http://{}:{}/pair?t={}", self.local_ip, self.port, self.token)
    }

    pub fn export_url(&self) -> String {
        format!("http://{}:{}/export?t={}", self.local_ip, self.port, self.token)
    }

    pub fn logs_url(&self) -> String {
        format!("http://{}:{}/logs?t={}", self.local_ip, self.port, self.token)
    }

    pub fn try_recv(&self) -> Option<PairingPayload> {
        self.rx.try_recv().ok()
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::Relaxed);
    }
}

impl Drop for QrPairingServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Pulls account credentials + favorites + watch history from an Android TV/Phone `QrPairingServer` URL!
pub fn pull_from_remote_pair_url(raw_url: &str) -> Result<PairingPayload, String> {
    let url = raw_url.trim().replace("/pair?", "/export?");
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("Informe uma URL válida (ex: http://192.168.0.10:54321/pair?t=...).".to_string());
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(&url)
        .send()
        .map_err(|e| format!("Não foi possível conectar ao dispositivo na rede Wi-Fi: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Dispositivo respondeu HTTP {}", resp.status()));
    }
    let val: Value = resp
        .json()
        .map_err(|e| format!("Resposta inválida: {e}"))?;

    let mode = val.get("mode").and_then(|v| v.as_str()).unwrap_or("xtream");
    let server = val.get("server").and_then(|v| v.as_str()).unwrap_or("").trim();
    let username = val.get("username").and_then(|v| v.as_str()).unwrap_or("").trim();
    let password = val.get("password").and_then(|v| v.as_str()).unwrap_or("").trim();

    let credentials = if mode == "m3u" && !server.is_empty() {
        Some(Credentials::for_m3u(server))
    } else if !server.is_empty() && !username.is_empty() && !password.is_empty() {
        Some(Credentials::new(server, username, password))
    } else {
        None
    };

    let sync_data = val.get("syncData").cloned();
    Ok(PairingPayload {
        credentials,
        sync_data,
    })
}

/// Generates a crisp black-and-white QR code `egui::ColorImage` for display inside the app.
pub fn render_qr_color_image(content: &str, scale: usize) -> Option<ColorImage> {
    let code = QrCode::new(content.as_bytes()).ok()?;
    let width = code.width();
    let quiet = 4usize;
    let total = (width + quiet * 2) * scale;
    let mut pixels = vec![255u8; total * total * 4];

    for y in 0..width {
        for x in 0..width {
            if code[(x, y)] == QrColor::Dark {
                for dy in 0..scale {
                    for dx in 0..scale {
                        let px = (x + quiet) * scale + dx;
                        let py = (y + quiet) * scale + dy;
                        let idx = (py * total + px) * 4;
                        pixels[idx] = 15;
                        pixels[idx + 1] = 23;
                        pixels[idx + 2] = 42;
                        pixels[idx + 3] = 255;
                    }
                }
            }
        }
    }
    Some(ColorImage::from_rgba_unmultiplied([total, total], &pixels))
}

pub fn build_export_json(creds: &Credentials, sync_data: Value) -> Value {
    if creds.is_m3u() {
        json!({
            "mode": "m3u",
            "server": creds.clean_server(),
            "username": "",
            "password": "",
            "syncData": sync_data
        })
    } else {
        json!({
            "mode": "xtream",
            "server": creds.clean_server(),
            "username": creds.username,
            "password": creds.password,
            "syncData": sync_data
        })
    }
}

fn handle_client(
    mut stream: TcpStream,
    token: &str,
    export_snapshot: &Option<Value>,
    crash_logs: &str,
    tx: &Sender<PairingPayload>,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(6)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(6)));

    let mut reader = BufReader::new(&stream);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line).is_err() {
        return;
    }
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    let method = parts.first().copied().unwrap_or("");
    let path = parts.get(1).copied().unwrap_or("");

    let mut content_len = 0usize;
    let mut content_type = String::new();
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let t = line.trim();
                if t.is_empty() {
                    break;
                }
                if let Some((k, v)) = t.split_once(':') {
                    match k.trim().to_ascii_lowercase().as_str() {
                        "content-length" => content_len = v.trim().parse().unwrap_or(0),
                        "content-type" => content_type = v.trim().to_ascii_lowercase(),
                        _ => {}
                    }
                }
            }
        }
    }

    if method == "GET" && path.starts_with("/logs") {
        if extract_query_token(path) != token {
            write_http(&mut stream, 403, "text/plain; charset=utf-8", "Forbidden");
            return;
        }
        write_http(&mut stream, 200, "text/plain; charset=utf-8", crash_logs);
        return;
    }

    if method == "GET" && path.starts_with("/export") {
        if extract_query_token(path) != token {
            write_http(&mut stream, 403, "application/json", r#"{"ok":false,"error":"invalid_token"}"#);
            return;
        }
        if let Some(exp) = export_snapshot {
            write_http(&mut stream, 200, "application/json; charset=utf-8", &exp.to_string());
        } else {
            write_http(&mut stream, 404, "application/json", r#"{"ok":false,"error":"no_account"}"#);
        }
        return;
    }

    if method == "GET" && path.starts_with("/pair") {
        if extract_query_token(path) != token {
            write_http(&mut stream, 403, "text/plain; charset=utf-8", "Forbidden: invalid token");
            return;
        }
        let html = build_pairing_html(token);
        write_http(&mut stream, 200, "text/html; charset=utf-8", &html);
        return;
    }

    if method == "POST" && path.starts_with("/pair") {
        let len = content_len.min(2 * 1024 * 1024);
        let mut body = vec![0u8; len];
        if reader.read_exact(&mut body).is_err() && len > 0 {
            write_http(&mut stream, 400, "application/json", r#"{"ok":false}"#);
            return;
        }
        let text = String::from_utf8_lossy(&body);
        if let Some((req_tok, payload)) = parse_post_payload(&text, &content_type) {
            if req_tok != token {
                write_http(&mut stream, 403, "application/json", r#"{"ok":false,"error":"invalid_token"}"#);
                return;
            }
            if content_type.contains("application/x-www-form-urlencoded") {
                write_http(
                    &mut stream,
                    200,
                    "text/html; charset=utf-8",
                    "<html><body style='background:#0b1324;color:#fff;font-family:sans-serif;text-align:center;padding:40px'><h2>Dados enviados para o Welington IPTV Windows!</h2><p>Pode fechar esta aba.</p></body></html>",
                );
            } else {
                write_http(&mut stream, 200, "application/json", r#"{"ok":true}"#);
            }
            let _ = tx.send(payload);
        } else {
            write_http(&mut stream, 400, "application/json", r#"{"ok":false,"error":"invalid_payload"}"#);
        }
        return;
    }

    write_http(&mut stream, 404, "text/plain", "Not Found");
}

fn extract_query_token(path: &str) -> String {
    let Some((_, q)) = path.split_once('?') else {
        return String::new();
    };
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "t" {
                return urlencoding::decode(v).map(|s| s.into_owned()).unwrap_or_default();
            }
        }
    }
    String::new()
}

fn parse_post_payload(body: &str, content_type: &str) -> Option<(String, PairingPayload)> {
    if content_type.contains("application/x-www-form-urlencoded") || !body.trim_start().starts_with('{') {
        let mut map = std::collections::HashMap::<String, String>::new();
        for pair in body.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                let dk = urlencoding::decode(&k.replace('+', " ")).unwrap_or_default().into_owned();
                let dv = urlencoding::decode(&v.replace('+', " ")).unwrap_or_default().into_owned();
                map.insert(dk, dv);
            }
        }
        let tok = map.get("token").cloned().unwrap_or_default();
        let mode = map.get("mode").map(|s| s.as_str()).unwrap_or("xtream");
        let server = map.get("server").cloned().unwrap_or_default();
        let username = map.get("username").cloned().unwrap_or_default();
        let password = map.get("password").cloned().unwrap_or_default();
        let creds = if mode == "m3u" && !server.trim().is_empty() {
            Some(Credentials::for_m3u(server))
        } else if !server.trim().is_empty() && !username.trim().is_empty() && !password.trim().is_empty() {
            Some(Credentials::new(server, username, password))
        } else {
            None
        };
        return Some((tok, PairingPayload { credentials: creds, sync_data: None }));
    }

    let val: Value = serde_json::from_str(body).ok()?;
    let tok = val.get("token").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let mode = val.get("mode").and_then(|v| v.as_str()).unwrap_or("xtream");
    let server = val.get("server").and_then(|v| v.as_str()).unwrap_or("").trim();
    let username = val.get("username").and_then(|v| v.as_str()).unwrap_or("").trim();
    let password = val.get("password").and_then(|v| v.as_str()).unwrap_or("").trim();
    let creds = if mode == "m3u" && !server.is_empty() {
        Some(Credentials::for_m3u(server))
    } else if !server.is_empty() && !username.is_empty() && !password.is_empty() {
        Some(Credentials::new(server, username, password))
    } else {
        None
    };
    let sync_data = val.get("syncData").cloned();
    Some((tok, PairingPayload { credentials: creds, sync_data }))
}

fn write_http(stream: &mut TcpStream, status: u16, content_type: &str, body: &str) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Error",
    };
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

fn build_pairing_html(token: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="pt-BR"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Pareamento Welington IPTV Windows</title>
<style>
body{{background:#0b1324;color:#e2e8f0;font-family:system-ui,sans-serif;max-width:460px;margin:28px auto;padding:0 16px}}
h2{{color:#38bdf8}} label{{display:block;margin-top:12px;font-size:14px;color:#94a3b8}}
input,select{{width:100%;padding:10px;border-radius:8px;border:1px solid #334155;background:#111c33;color:#fff;margin-top:4px;box-sizing:border-box}}
button{{margin-top:18px;width:100%;padding:12px;border:0;border-radius:8px;background:#0284c7;color:#fff;font-weight:700;font-size:15px;cursor:pointer}}
</style></head><body>
<h2>Parear com Welington IPTV (Windows)</h2>
<form method="POST" action="/pair">
<input type="hidden" name="token" value="{token}">
<label>Tipo</label><select name="mode"><option value="xtream">Xtream Codes</option><option value="m3u">Playlist M3U/M3U8</option></select>
<label>Servidor / URL M3U</label><input name="server" placeholder="http://servidor:8080" required>
<label>Usuário (Xtream)</label><input name="username" placeholder="usuario">
<label>Senha (Xtream)</label><input name="password" type="password" placeholder="senha">
<button type="submit">Enviar para o PC</button>
</form></body></html>"#
    )
}
