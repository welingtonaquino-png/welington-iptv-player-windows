use crate::model::{QualityFilter, StreamItem};
use regex::Regex;
use std::collections::HashMap;
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

/// Normalizes text to lowercase ASCII without accents/diacritics for accent-insensitive search.
pub fn normalize_search_text(input: &str) -> String {
    if input.trim().is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(input.len());
    let mut last_space = true;
    for ch in input.nfd() {
        if unicode_normalization::char::is_combining_mark(ch) {
            continue;
        }
        let lower = ch.to_ascii_lowercase();
        if lower.is_alphanumeric() {
            out.push(lower);
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_string()
}

/// Splits IPTV channel name into `(clean_display_name, optional_quality_badge)`.
/// Recognizes `4K`, `FHD`, `HD`, `SD`.
pub fn split_channel_quality(name: &str) -> (String, Option<&'static str>) {
    static RE_4K: OnceLock<Regex> = OnceLock::new();
    static RE_FHD: OnceLock<Regex> = OnceLock::new();
    static RE_HD: OnceLock<Regex> = OnceLock::new();
    static RE_SD: OnceLock<Regex> = OnceLock::new();
    static RE_STRIP: OnceLock<Regex> = OnceLock::new();

    let re_4k = RE_4K.get_or_init(|| Regex::new(r"(?i)\b(4K|UHD|2160P)\b").unwrap());
    let re_fhd = RE_FHD.get_or_init(|| Regex::new(r"(?i)\b(FHD|FULL\s*HD|1080P|FHD2|H265|HEVC)\b").unwrap());
    let re_hd = RE_HD.get_or_init(|| Regex::new(r"(?i)\b(HD|720P|HD2)\b").unwrap());
    let re_sd = RE_SD.get_or_init(|| Regex::new(r"(?i)\b(SD|480P|SD2)\b").unwrap());
    let re_strip = RE_STRIP.get_or_init(|| {
        Regex::new(r"(?i)(?:\s*\b(?:4K|UHD|2160P|FHD2?|FULL\s*HD|1080P|HD2?|720P|SD2?|480P|H\.?265|HEVC)\b)+").unwrap()
    });

    let tag = if re_4k.is_match(name) {
        Some("4K")
    } else if re_fhd.is_match(name) {
        Some("FHD")
    } else if re_hd.is_match(name) {
        Some("HD")
    } else if re_sd.is_match(name) {
        Some("SD")
    } else {
        None
    };

    let cleaned = re_strip.replace_all(name, "").trim().to_string();
    let final_name = if cleaned.is_empty() {
        name.trim().to_string()
    } else {
        cleaned
    };
    (final_name, tag)
}

pub fn quality_rank(tag: Option<&str>) -> u8 {
    match tag {
        Some("4K") => 4,
        Some("FHD") => 3,
        Some("HD") => 2,
        Some("SD") => 1,
        _ => 0,
    }
}

/// Applies quality filter (including `BestOne` deduplication keeping the highest quality stream
/// per base channel name, preserving order).
pub fn apply_quality_filter(items: Vec<StreamItem>, filter: QualityFilter) -> Vec<StreamItem> {
    match filter {
        QualityFilter::All => items,
        QualityFilter::Uhd4K => items
            .into_iter()
            .filter(|i| split_channel_quality(&i.name).1 == Some("4K"))
            .collect(),
        QualityFilter::Fhd => items
            .into_iter()
            .filter(|i| split_channel_quality(&i.name).1 == Some("FHD"))
            .collect(),
        QualityFilter::Hd => items
            .into_iter()
            .filter(|i| split_channel_quality(&i.name).1 == Some("HD"))
            .collect(),
        QualityFilter::Sd => items
            .into_iter()
            .filter(|i| split_channel_quality(&i.name).1 == Some("SD"))
            .collect(),
        QualityFilter::BestOne => {
            let mut best_by_key: HashMap<String, (usize, u8, StreamItem)> = HashMap::new();
            for (idx, item) in items.into_iter().enumerate() {
                let (base, tag) = split_channel_quality(&item.name);
                let key = normalize_search_text(&base);
                let rank = quality_rank(tag);
                match best_by_key.get(&key) {
                    Some((_, cur_rank, _)) if *cur_rank >= rank => {}
                    Some((first_idx, _, _)) => {
                        best_by_key.insert(key, (*first_idx, rank, item));
                    }
                    None => {
                        best_by_key.insert(key, (idx, rank, item));
                    }
                }
            }
            let mut ordered: Vec<(usize, StreamItem)> = best_by_key
                .into_values()
                .map(|(idx, _, item)| (idx, item))
                .collect();
            ordered.sort_by_key(|(idx, _)| *idx);
            ordered.into_iter().map(|(_, item)| item).collect()
        }
    }
}

/// Adult (+18) keyword classifier matching Android parental control rules.
pub fn is_adult_name(raw: &str) -> bool {
    let norm = normalize_search_text(raw);
    if norm.is_empty() {
        return false;
    }
    const EXACT_TOKENS: &[&str] = &[
        "xxx", "porn", "porno", "adult", "adulto", "adultos", "erotico", "erotica", "sex",
        "sexo", "sexy", "hot", "playboy", "venus", "sexyhot", "privetv", "prive", "brazzers",
        "penthouse", "hustler", "redlight", "bluehustler", "dorcel", "vivid", "naughty",
        "hardcore", "hentai", "xvideos", "onlyfans", "18+", "mais18",
    ];
    if raw.contains("+18") || raw.contains("18+") || raw.contains("🔞") {
        return true;
    }
    for word in norm.split_whitespace() {
        if EXACT_TOKENS.contains(&word) {
            return true;
        }
    }
    norm.contains("sextreme")
        || norm.contains("sexy hot")
        || norm.contains("playboy tv")
        || norm.contains("canal adulto")
        || norm.contains("canais adultos")
        || norm.contains("filmes adultos")
}

/// Shared Brazilian broadcast network families for Preferred Affiliate filtering.
pub const NETWORK_FAMILIES: &[&str] = &["globo", "sbt", "record", "band", "redetv", "cultura"];

pub fn network_display_name(family: &str) -> &'static str {
    match family {
        "globo" => "Globo",
        "sbt" => "SBT",
        "record" => "Record",
        "band" => "Band",
        "redetv" => "RedeTV!",
        "cultura" => "TV Cultura",
        _ => "Rede",
    }
}

pub fn normalize_channel_for_epg(input: &str) -> String {
    static TAG_STRIP: OnceLock<Regex> = OnceLock::new();
    let tag_strip = TAG_STRIP.get_or_init(|| {
        Regex::new(
            r"(?i)(?:^\s*(?:BR|BRA|PT|TV|CANAL)\s*[|:\-]\s*|\b(?:FHD|UHD|4K|8K|HD|SD|H265|H\.265|HEVC|60FPS|30FPS|LEG|DUB|DUAL|BACKUP|ALT|OPC|OPCAO|OPÇÃO|24H|BRASIL|BR)\b|\[[^\]]*\]|\([^)]*\)|[|_•·/]+)",
        )
        .unwrap()
    });
    let no_accents = normalize_search_text(input);
    let stripped = tag_strip.replace_all(&no_accents, " ");
    normalize_search_text(&stripped)
}

pub fn apply_brazilian_alias(norm: &str) -> String {
    let is_globo_affiliate = (norm == "globo"
        || norm.starts_with("globo ")
        || norm.starts_with("rede globo")
        || norm.starts_with("tv globo"))
        && !norm.contains("news")
        && !norm.contains("play")
        && !norm.contains("internacional");

    let is_globo_regional = [
        "nsc ", "rbs ", "rpc", "eptv", "tv anhanguera", "tv bahia", "tv liberal",
        "tv verdes mares", "tv centro america", "tv morena", "tv tem", "tv vanguarda",
        "inter tv", "intertv", "tv cabo branco", "tv paraiba", "tv mirante",
        "rede amazonica", "tv clube", "tv sergipe", "tv asa branca", "tv rio sul",
        "tv integracao", "tv grande rio", "tv tapajos", "tv santa cruz", "tv sudoeste",
        "tv subae", "tv oeste", "tv diante", "tv gazeta sul", "tv gazeta norte",
        "tv gazeta noroeste", "tv gazeta vitoria", "tv gazeta es", "tv tribuna santos",
        "tv fronteira", "tv diario ", "tv nordeste",
    ]
    .iter()
    .any(|p| norm.starts_with(p));

    let is_sbt = ((norm == "sbt" || norm.starts_with("sbt ")) && !norm.contains("news"))
        || [
            "scc sbt", "tv aratu", "tv jangadeiro", "tv tambau", "tv difusora",
            "tv ponta negra", "tv alterosa", "tv massa", "tv jornal", "tv allamanda",
            "tv norte", "tv serra dourada", "tv vitoriosa",
        ]
        .iter()
        .any(|p| norm.starts_with(p));

    let is_record = ((norm == "record" || norm.starts_with("record ") || norm.starts_with("recordtv"))
        && !norm.contains("news"))
        || [
            "ric tv", "rictv", "nd tv", "ndtv", "tv itapoan", "tv vila real",
            "tv paranaiba", "tv guararapes", "tv tropical", "tv cidade",
        ]
        .iter()
        .any(|p| norm.starts_with(p));

    let is_band = (norm == "band" || norm.starts_with("band ") || norm.starts_with("tv band"))
        && !norm.contains("news")
        && !norm.contains("sport");

    let is_redetv = norm == "redetv"
        || norm.starts_with("redetv ")
        || norm.starts_with("rede tv")
        || norm.starts_with("tv pampa");

    let is_cultura =
        norm == "cultura" || norm.starts_with("tv cultura") || norm.starts_with("cultura ");

    if is_globo_affiliate || is_globo_regional {
        "globo".to_string()
    } else if is_sbt {
        "sbt".to_string()
    } else if is_record {
        "record".to_string()
    } else if is_band {
        "band".to_string()
    } else if is_redetv {
        "redetv".to_string()
    } else if is_cultura {
        "cultura".to_string()
    } else if let Some(rest) = norm.strip_prefix("spor tv") {
        format!("sportv{rest}")
    } else if norm.starts_with("caze tv") {
        "cazetv".to_string()
    } else {
        norm.to_string()
    }
}

pub fn network_family_key(raw_channel_name: &str) -> Option<&'static str> {
    let norm = normalize_channel_for_epg(raw_channel_name);
    if norm.len() < 3 {
        return None;
    }
    match apply_brazilian_alias(&norm).as_str() {
        "globo" => Some("globo"),
        "sbt" => Some("sbt"),
        "record" => Some("record"),
        "band" => Some("band"),
        "redetv" => Some("redetv"),
        "cultura" => Some("cultura"),
        _ => None,
    }
}

/// Cleans IPTV prefixes/tags from Movie/Series titles for clean display & artwork fallback lookup.
pub fn clean_media_title(raw: &str) -> String {
    static P1: OnceLock<Regex> = OnceLock::new();
    static P2: OnceLock<Regex> = OnceLock::new();
    static BRACKETS: OnceLock<Regex> = OnceLock::new();
    static PARENS: OnceLock<Regex> = OnceLock::new();
    static TECH: OnceLock<Regex> = OnceLock::new();
    static YEAR: OnceLock<Regex> = OnceLock::new();
    static SYMS: OnceLock<Regex> = OnceLock::new();

    let p1 = P1.get_or_init(|| {
        Regex::new(r"(?i)^\s*(?:\[[^\]]*\]|\([^)]*\)|[A-Z]{2,6}\s*[|:\-/]+)\s*").unwrap()
    });
    let p2 = P2.get_or_init(|| {
        Regex::new(r"(?i)^\s*(?:filme|filmes|serie|series|série|séries|novela|anime|doc|4k|uhd|fhd|hd|sd|lancamento|lançamento)\s*[|:\-/]+\s*").unwrap()
    });
    let brackets = BRACKETS.get_or_init(|| Regex::new(r"\[[^\]]*\]").unwrap());
    let parens = PARENS.get_or_init(|| Regex::new(r"\([^)]*\)").unwrap());
    let tech = TECH.get_or_init(|| {
        Regex::new(r"(?i)\b(4K|UHD|FHD|HD|SD|H265|H264|HEVC|HDR|HDR10|1080P|720P|2160P|WEB-?DL|BLURAY|CAM|TS|LEG|DUB|DUBLADO|LEGENDADO|DUAL|NACIONAL|CAMRIP|EXTENDED|DIRECTORS CUT|COMPLETO|COMPLETA|S\d{1,2}E\d{1,2}|T\d{1,2})\b").unwrap()
    });
    let year = YEAR.get_or_init(|| Regex::new(r"\b(19|20)\d{2}\b").unwrap());
    let syms = SYMS.get_or_init(|| Regex::new(r"[|*_]+").unwrap());

    let s = p1.replace(raw, "");
    let s = p2.replace(&s, "");
    let s = brackets.replace_all(&s, " ");
    let s = parens.replace_all(&s, " ");
    let s = tech.replace_all(&s, " ");
    let s = year.replace_all(&s, " ");
    let s = syms.replace_all(&s, " ");
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Generates deterministic monogram initials & RGB accent color when no logo/poster is loaded yet.
pub fn monogram_spec(raw_name: &str, is_poster: bool) -> (String, [u8; 3]) {
    const PALETTE: [[u8; 3]; 10] = [
        [2, 132, 199],   // Sky Blue
        [37, 99, 235],   // Royal Blue
        [124, 58, 237],  // Violet
        [219, 39, 119],  // Pink
        [220, 38, 38],   // Crimson
        [234, 88, 12],   // Orange
        [217, 119, 6],   // Amber
        [5, 150, 105],   // Emerald
        [13, 148, 136],  // Teal
        [79, 70, 229],   // Indigo
    ];

    let (clean, _) = split_channel_quality(raw_name);
    let words: Vec<&str> = clean
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();

    let initials = if words.len() >= 2 {
        let c1 = words[0].chars().next().unwrap_or('T');
        let c2 = words[1].chars().next().unwrap_or('V');
        format!("{c1}{c2}").to_uppercase()
    } else if let Some(w) = words.first() {
        let limit = if is_poster { 2 } else { 3 };
        w.chars().take(limit).collect::<String>().to_uppercase()
    } else {
        "TV".to_string()
    };

    let mut hash: u32 = 2166136261;
    for b in clean.as_bytes() {
        hash ^= *b as u32;
        hash = hash.wrapping_mul(16777619);
    }
    let color = PALETTE[(hash as usize) % PALETTE.len()];
    (initials, color)
}
