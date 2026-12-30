use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;

const ENC_PREFIX: &str = "enc2:";
const PIN_PREFIX: &str = "sha256:";

/// Portable AES-256-GCM encryption for credentials stored inside `data/config.json`.
/// Uses a random 32-byte key stored in `data/.keystore`, so the entire portable folder
/// (including a USB pendrive) can move between Windows PCs without losing saved logins.
pub struct PortableCrypto {
    key_bytes: [u8; 32],
}

impl PortableCrypto {
    pub fn load_or_create(keystore_path: &Path) -> Self {
        if let Ok(raw) = fs::read(keystore_path) {
            if raw.len() == 32 {
                let mut key_bytes = [0u8; 32];
                key_bytes.copy_from_slice(&raw);
                return Self { key_bytes };
            }
            if let Ok(text) = std::str::from_utf8(&raw) {
                if let Ok(decoded) = B64.decode(text.trim()) {
                    if decoded.len() == 32 {
                        let mut key_bytes = [0u8; 32];
                        key_bytes.copy_from_slice(&decoded);
                        return Self { key_bytes };
                    }
                }
            }
        }

        let mut key_bytes = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut key_bytes);
        if let Some(parent) = keystore_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let encoded = B64.encode(key_bytes);
        let _ = fs::write(keystore_path, encoded.as_bytes());
        Self { key_bytes }
    }

    pub fn from_raw_key(key_bytes: [u8; 32]) -> Self {
        Self { key_bytes }
    }

    pub fn encrypt(&self, plaintext: &str) -> String {
        if plaintext.is_empty() {
            return String::new();
        }
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&self.key_bytes));
        let mut nonce_bytes = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);
        match cipher.encrypt(nonce, plaintext.as_bytes()) {
            Ok(mut ct) => {
                let mut combined = Vec::with_capacity(12 + ct.len());
                combined.extend_from_slice(&nonce_bytes);
                combined.append(&mut ct);
                format!("{ENC_PREFIX}{}", B64.encode(combined))
            }
            Err(_) => plaintext.to_string(),
        }
    }

    pub fn decrypt(&self, stored: &str) -> String {
        if stored.is_empty() {
            return String::new();
        }
        let Some(payload) = stored.strip_prefix(ENC_PREFIX) else {
            // Plaintext legacy fallback
            return stored.to_string();
        };
        let Ok(raw) = B64.decode(payload.trim()) else {
            return String::new();
        };
        if raw.len() <= 12 {
            return String::new();
        }
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&self.key_bytes));
        let nonce = Nonce::from_slice(&raw[..12]);
        cipher
            .decrypt(nonce, &raw[12..])
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .unwrap_or_default()
    }
}

/// Salted SHA-256 hash for Parental Control PIN (mirrors Android SecurePrefs).
pub fn hash_pin(pin: &str) -> String {
    let trimmed = pin.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    let salt_hex = hex::encode(salt);
    let digest = compute_pin_digest(&salt_hex, trimmed);
    format!("{PIN_PREFIX}{salt_hex}:{digest}")
}

pub fn verify_pin(candidate: &str, stored_hash: &str) -> bool {
    let cand = candidate.trim();
    let stored = stored_hash.trim();
    if stored.is_empty() {
        return false;
    }
    if let Some(rest) = stored.strip_prefix(PIN_PREFIX) {
        if let Some((salt_hex, expected)) = rest.split_once(':') {
            let actual = compute_pin_digest(salt_hex, cand);
            return constant_time_eq(actual.as_bytes(), expected.as_bytes());
        }
        return false;
    }
    constant_time_eq(cand.as_bytes(), stored.as_bytes())
}

fn compute_pin_digest(salt_hex: &str, pin: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(salt_hex.as_bytes());
    hasher.update(b":");
    hasher.update(pin.as_bytes());
    hex::encode(hasher.finalize())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn sha256_bytes_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub fn sha256_file_hex(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn random_token_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut buf);
    hex::encode(buf)
}
