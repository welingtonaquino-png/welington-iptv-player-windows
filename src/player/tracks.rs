use crate::catalog::normalize_search_text;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaTrack {
    pub id: i64,
    pub track_type: String, // "audio" | "sub" | "video"
    pub title: String,
    pub lang: String,
    pub codec: String,
    pub selected: bool,
    pub forced: bool,
    pub external: bool,
}

impl MediaTrack {
    pub fn display_label(&self) -> String {
        let mut parts = Vec::new();
        if !self.title.trim().is_empty() {
            parts.push(self.title.trim().to_string());
        }
        if !self.lang.trim().is_empty() {
            let l = self.lang.trim().to_uppercase();
            if !parts.iter().any(|p| p.to_uppercase().contains(&l)) {
                parts.push(l);
            }
        }
        if !self.codec.trim().is_empty() {
            parts.push(self.codec.trim().to_uppercase());
        }
        if self.forced {
            parts.push("Forçada".to_string());
        }
        if self.external {
            parts.push("Externa".to_string());
        }
        if parts.is_empty() {
            format!("Faixa #{}", self.id)
        } else {
            parts.join(" • ")
        }
    }
}

pub const AUDIO_PREF_OPTIONS: &[(&str, &str)] = &[
    ("pt", "Português (PT-BR)"),
    ("en", "Inglês (EN)"),
    ("es", "Espanhol (ES)"),
    ("orig", "Original / Padrão do vídeo"),
];

pub const SUB_PREF_OPTIONS: &[(&str, &str)] = &[
    ("auto_pt", "Auto (PT se áudio estrangeiro)"),
    ("pt", "Português (PT-BR)"),
    ("en", "Inglês (EN)"),
    ("es", "Espanhol (ES)"),
    ("off", "Desligada"),
];

pub fn mpv_alang_value(pref: &str) -> &'static str {
    match pref {
        "pt" => "por,pt,pt-br,ptb,bra,pob",
        "en" => "eng,en,en-us",
        "es" => "spa,es,lat,es-la",
        _ => "",
    }
}

pub fn mpv_slang_value(pref: &str) -> &'static str {
    match pref {
        "pt" | "auto_pt" => "por,pt,pt-br,ptb,bra,pob",
        "en" => "eng,en,en-us",
        "es" => "spa,es,lat,es-la",
        _ => "",
    }
}

pub fn audio_pref_label(pref: &str) -> &'static str {
    AUDIO_PREF_OPTIONS
        .iter()
        .find(|(k, _)| *k == pref)
        .map(|(_, l)| *l)
        .unwrap_or("Português (PT-BR)")
}

pub fn sub_pref_label(pref: &str) -> &'static str {
    SUB_PREF_OPTIONS
        .iter()
        .find(|(k, _)| *k == pref)
        .map(|(_, l)| *l)
        .unwrap_or("Auto (PT se áudio estrangeiro)")
}

pub fn track_matches_lang(track: &MediaTrack, pref: &str) -> bool {
    let hay = normalize_search_text(&format!("{} {}", track.lang, track.title));
    if hay.is_empty() {
        return false;
    }
    let tokens: &[&str] = match pref {
        "pt" => &["pt", "por", "ptb", "pob", "pt br", "portugues", "portuguese", "brasil", "brazil", "dublado", "dub"],
        "en" => &["en", "eng", "english", "ingles", "usa"],
        "es" => &["es", "spa", "esp", "espanol", "espanhol", "spanish", "latino", "castellano"],
        _ => return false,
    };
    let words: Vec<&str> = hay.split_whitespace().collect();
    for &t in tokens {
        if t.contains(' ') {
            if hay.contains(t) {
                return true;
            }
        } else if words.contains(&t) {
            return true;
        }
    }
    false
}

/// Picks preferred audio track ID (or `None` to keep player default / `"orig"`).
pub fn pick_audio_track(tracks: &[MediaTrack], pref: &str) -> Option<i64> {
    if pref == "orig" || pref.is_empty() {
        return None;
    }
    tracks
        .iter()
        .filter(|t| t.track_type == "audio" && track_matches_lang(t, pref))
        .max_by_key(|t| {
            let mut score = 10i32;
            let norm = normalize_search_text(&format!("{} {}", t.lang, t.title));
            if pref == "pt" && (norm.contains("br") || norm.contains("brasil") || norm.contains("pob")) {
                score += 5;
            }
            if !norm.contains("commentary") && !norm.contains("comentario") && !norm.contains("audiodesc") {
                score += 3;
            }
            score
        })
        .map(|t| t.id)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubtitleDecision {
    KeepCurrent,
    Disable,
    Select(i64),
}

/// Picks subtitle track according to preference (`auto_pt`, `pt`, `en`, `es`, `off`).
/// Under `auto_pt`, disables subtitles when Portuguese audio is active, and selects
/// non-forced Portuguese subtitles when foreign audio is playing.
pub fn pick_subtitle_track(
    sub_tracks: &[MediaTrack],
    audio_tracks: &[MediaTrack],
    sub_pref: &str,
) -> SubtitleDecision {
    match sub_pref {
        "off" => SubtitleDecision::Disable,
        "auto_pt" => {
            let active_audio = audio_tracks.iter().find(|t| t.selected);
            if let Some(aud) = active_audio {
                if track_matches_lang(aud, "pt") {
                    return SubtitleDecision::Disable;
                }
            }
            find_best_sub(sub_tracks, "pt")
                .map(SubtitleDecision::Select)
                .unwrap_or(SubtitleDecision::KeepCurrent)
        }
        "pt" | "en" | "es" => find_best_sub(sub_tracks, sub_pref)
            .map(SubtitleDecision::Select)
            .unwrap_or(SubtitleDecision::KeepCurrent),
        _ => SubtitleDecision::KeepCurrent,
    }
}

fn find_best_sub(sub_tracks: &[MediaTrack], lang: &str) -> Option<i64> {
    sub_tracks
        .iter()
        .filter(|t| t.track_type == "sub" && track_matches_lang(t, lang))
        .max_by_key(|t| {
            let mut score = 10i32;
            let norm = normalize_search_text(&format!("{} {}", t.lang, t.title));
            if !t.forced && !norm.contains("forced") && !norm.contains("forcada") {
                score += 10;
            }
            if !norm.contains("sdh") && !norm.contains("cc") {
                score += 2;
            }
            if lang == "pt" && (norm.contains("br") || norm.contains("brasil") || norm.contains("pob")) {
                score += 5;
            }
            score
        })
        .map(|t| t.id)
}
