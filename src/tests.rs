use crate::catalog::{
    apply_quality_filter, clean_media_title, is_adult_name, network_family_key,
    normalize_search_text, split_channel_quality,
};
use crate::config::ConfigStore;
use crate::crash_log::{redact_secrets, CrashLogManager};
use crate::crypto::{hash_pin, verify_pin, PortableCrypto};
use crate::db::IptvDatabase;
use crate::m3u::parse_m3u;
use crate::model::{Credentials, QualityFilter, SortMode, StreamItem, StreamType};
use crate::player::reconnect::ReconnectPolicy;
use crate::player::tracks::{
    pick_audio_track, pick_subtitle_track, MediaTrack, SubtitleDecision,
};
use crate::portable::PortablePaths;
use crate::updater::{is_eligible_for_rollout, is_newer_version, parse_version_json};
use crate::xmltv::{parse_xmltv_reader, parse_xmltv_time};
use std::collections::HashMap;
use std::io::BufReader;

fn sample_stream(id: &str, name: &str, t: StreamType, cat: &str) -> StreamItem {
    StreamItem {
        stream_id: id.to_string(),
        name: name.to_string(),
        stream_type: t,
        category_id: cat.to_string(),
        icon_url: String::new(),
        container_extension: "mp4".to_string(),
        epg_channel_id: String::new(),
        rating: String::new(),
        is_favorite: false,
        tv_archive: false,
        tv_archive_days: 0,
    }
}

#[test]
fn credentials_encode_special_chars_and_timeshift() {
    let creds = Credentials::new("https://suite.lat:8080///", "user+1@test", "p@ss&w=rd#1/2");
    let api = creds.api_url(Some("get_live_streams"), "");
    assert!(api.starts_with("https://suite.lat:8080/player_api.php?"));
    assert!(api.contains("username=user%2B1%40test"));
    assert!(api.contains("password=p%40ss%26w%3Drd%231%2F2"));
    assert!(api.ends_with("&action=get_live_streams"));

    let ch = sample_stream("123", "Globo FHD", StreamType::Live, "1");
    assert_eq!(
        creds.build_stream_url(&ch, false),
        "https://suite.lat:8080/live/user%2B1%40test/p%40ss%26w%3Drd%231%2F2/123.ts"
    );
    assert_eq!(
        creds.build_stream_url(&ch, true),
        "https://suite.lat:8080/live/user%2B1%40test/p%40ss%26w%3Drd%231%2F2/123.m3u8"
    );

    let start_ms = 1_767_115_800_000i64;
    let end_ms = start_ms + 45 * 60_000;
    let ts_url = creds.build_timeshift_url("901", start_ms, end_ms, false);
    assert!(ts_url.contains("/timeshift/"));
    assert!(ts_url.contains("/45/"));
    assert!(ts_url.ends_with("/901.ts"));

    let fb = creds.build_timeshift_fallback_url("901", start_ms, end_ms);
    assert!(fb.contains("/streaming/timeshift.php?"));
    assert!(fb.contains("duration=45"));
    assert!(fb.contains("stream=901"));

    let m3u = Credentials::for_m3u("http://example.com/list.m3u8");
    assert!(m3u.is_m3u());
    let direct = sample_stream("http://cdn.local/live.m3u8", "Direct", StreamType::Live, "1");
    assert_eq!(m3u.build_stream_url(&direct, false), "http://cdn.local/live.m3u8");
}

#[test]
fn portable_crypto_and_pin_hashing() {
    let crypto = PortableCrypto::from_raw_key([42u8; 32]);
    let enc = crypto.encrypt("MinhaSenha#2026&@");
    assert!(enc.starts_with("enc2:"));
    assert_ne!(enc, "MinhaSenha#2026&@");
    assert_eq!(crypto.decrypt(&enc), "MinhaSenha#2026&@");
    assert_eq!(crypto.decrypt("legacy_plain"), "legacy_plain");

    let h1 = hash_pin("1234");
    let h2 = hash_pin("1234");
    assert!(h1.starts_with("sha256:"));
    assert_ne!(h1, h2); // unique random salt each time
    assert!(verify_pin("1234", &h1));
    assert!(!verify_pin("0000", &h1));
}

#[test]
fn catalog_normalization_quality_adult_and_affiliates() {
    assert_eq!(normalize_search_text("Ação & Aventura — São Paulo!"), "acao aventura sao paulo");
    assert_eq!(clean_media_title("BR | [4K] Matrix (1999) DUBLADO FHD"), "Matrix");

    let (name, tag) = split_channel_quality("Globo SP FHD H265");
    assert_eq!(name, "Globo SP");
    assert_eq!(tag, Some("FHD"));

    let list = vec![
        sample_stream("1", "Globo SP SD", StreamType::Live, "1"),
        sample_stream("2", "Globo SP 4K", StreamType::Live, "1"),
        sample_stream("3", "Globo SP HD", StreamType::Live, "1"),
        sample_stream("4", "SBT FHD", StreamType::Live, "1"),
    ];
    let best = apply_quality_filter(list, QualityFilter::BestOne);
    assert_eq!(best.len(), 2);
    assert_eq!(best[0].stream_id, "2");
    assert_eq!(best[1].stream_id, "4");

    assert!(is_adult_name("Canais +18 XXX"));
    assert!(is_adult_name("Playboy TV HD"));
    assert!(!is_adult_name("Globo Filmes FHD"));

    assert_eq!(network_family_key("BR | NSC TV Chapecó FHD"), Some("globo"));
    assert_eq!(network_family_key("GloboNews HD"), None);
    assert_eq!(network_family_key("SCC SBT SC FHD"), Some("sbt"));
    assert_eq!(network_family_key("RIC TV Record PR"), Some("record"));
    assert_eq!(network_family_key("BandSports HD"), None);
}

#[test]
fn m3u_parser_extracts_catchup_and_classifies_types() {
    let raw = r#"#EXTM3U url-tvg="https://epg.local/guide.xml.gz"
#EXTINF:-1 tvg-id="globo.br" tvg-logo="http://img/globo.png" group-title="Abertos" catchup="default" catchup-days="7",Globo FHD
http://srv/live/u/p/101.ts
#EXTINF:-1 group-title="Filmes Ação",Matrix (1999)
http://srv/movie/u/p/501.mkv
#EXTINF:-1 group-title="Séries",Breaking Bad S01E01
http://srv/series/u/p/901.mp4
"#;
    let parsed = parse_m3u(raw);
    assert_eq!(parsed.xmltv_url.as_deref(), Some("https://epg.local/guide.xml.gz"));
    assert_eq!(parsed.live_streams.len(), 1);
    assert!(parsed.live_streams[0].tv_archive);
    assert_eq!(parsed.live_streams[0].tv_archive_days, 7);
    assert_eq!(parsed.vod_streams.len(), 1);
    assert_eq!(parsed.series_streams.len(), 1);
}

#[test]
fn xmltv_time_and_stream_parser() {
    let t_brt = parse_xmltv_time("20261230180000 -0300").unwrap();
    let t_utc = parse_xmltv_time("20261230210000 +0000").unwrap();
    assert_eq!(t_brt, t_utc);

    let xml = r#"<tv>
      <channel id="globo.br"><display-name>Globo SP</display-name></channel>
      <programme start="20261230180000 -0300" stop="20261230190000 -0300" channel="globo.br">
        <title>Jornal Nacional</title>
        <desc>Notícias do dia</desc>
      </programme>
    </tv>"#;
    let mut names = HashMap::new();
    let mut progs = HashMap::new();
    parse_xmltv_reader(
        BufReader::new(xml.as_bytes()),
        t_brt - 10_000,
        t_brt + 7_200_000,
        &mut names,
        &mut progs,
    )
    .unwrap();
    assert_eq!(progs.get("globo.br").map(|v| v.len()), Some(1));
    assert_eq!(progs["globo.br"][0].title, "Jornal Nacional");
}

#[test]
fn sqlite_catalog_search_continue_watching_reminders_and_sync() {
    let mut db = IptvDatabase::open_in_memory().unwrap();
    db.replace_catalog_for_type(
        StreamType::Live,
        &[("1".into(), "Abertos".into()), ("99".into(), "Adulto +18".into())],
        &[
            sample_stream("10", "Globo São Paulo FHD", StreamType::Live, "1"),
            sample_stream("11", "Canal Adulto XXX", StreamType::Live, "99"),
        ],
    )
    .unwrap();
    db.replace_catalog_for_type(
        StreamType::Vod,
        &[("2".into(), "Filmes".into())],
        &[sample_stream("50", "Coração Valente", StreamType::Vod, "2")],
    )
    .unwrap();
    db.replace_catalog_for_type(
        StreamType::Series,
        &[("3".into(), "Séries".into())],
        &[sample_stream("70", "Dark", StreamType::Series, "3")],
    )
    .unwrap();

    // Accent-insensitive global search hiding adult
    let hits = db.search_global("coracao", true, 20);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].stream_id, "50");

    let live_clean = db.get_streams(StreamType::Live, None, "", true, SortMode::Default, &HashMap::new(), 50);
    assert_eq!(live_clean.len(), 1);

    // Favorites & Continue Watching
    assert!(db.toggle_favorite("10", StreamType::Live));
    assert_eq!(db.get_favorites(true).len(), 1);

    db.save_watch_progress("50", StreamType::Vod, 600_000, 3_600_000, "", "");
    assert_eq!(db.get_continue_watching(Some(StreamType::Vod), true, 10).len(), 1);
    // Completing movie removes it from Continue Watching
    db.save_watch_progress("50", StreamType::Vod, 3_500_000, 3_600_000, "", "");
    assert_eq!(db.get_continue_watching(Some(StreamType::Vod), true, 10).len(), 0);

    // Series episode completion retains parent card when more episodes exist, clears on finale
    db.on_series_episode_completed("70", "ep1", true, "Próx: T1 • E02");
    assert_eq!(db.get_continue_watching(Some(StreamType::Series), true, 10).len(), 1);
    db.on_series_episode_completed("70", "ep2", false, "");
    assert_eq!(db.get_continue_watching(Some(StreamType::Series), true, 10).len(), 0);

    // Reminders
    let now = 1_767_100_000_000i64;
    db.upsert_epg_reminder("10", "Globo", "Novela", now + 1000, now + 3_600_000, true).unwrap();
    assert_eq!(db.list_upcoming_reminders(now).len(), 1);
    assert_eq!(db.pop_due_reminders(now + 2000).len(), 1);
    assert_eq!(db.list_upcoming_reminders(now + 3000).len(), 0);

    // QR Sync export/import roundtrip
    let exported = db.export_sync_json();
    let mut db2 = IptvDatabase::open_in_memory().unwrap();
    let count = db2.import_sync_json(&exported);
    assert!(count >= 1);
}

#[test]
fn reconnect_policy_backoff_alternation_and_freeze() {
    let mut p = ReconnectPolicy::new();
    let s1 = p.next_step(true, false).unwrap();
    assert_eq!(s1.attempt, 1);
    assert!(!s1.use_hls);
    let s2 = p.next_step(true, false).unwrap();
    assert_eq!(s2.attempt, 2);
    assert!(s2.use_hls);
    assert!(s2.switched_protocol);
    assert!(s2.delay_ms > s1.delay_ms);

    for _ in 0..6 {
        assert!(p.next_step(true, false).is_some());
    }
    assert!(p.next_step(true, false).is_none()); // capped at 8

    p.reset();
    p.on_playback_healthy(1000, 10_000);
    assert!(!p.is_frozen(20_000));
    assert!(p.is_frozen(24_000)); // 14s without progress
    p.record_position_sample(2000, 24_500);
    assert!(!p.is_frozen(30_000));
}

#[test]
fn track_language_matcher_prefers_pt_and_auto_pt_subs() {
    let audio = vec![
        MediaTrack {
            id: 1,
            track_type: "audio".into(),
            title: "English 5.1".into(),
            lang: "eng".into(),
            codec: "ac3".into(),
            selected: true,
            forced: false,
            external: false,
        },
        MediaTrack {
            id: 2,
            track_type: "audio".into(),
            title: "Português Brasil".into(),
            lang: "por".into(),
            codec: "aac".into(),
            selected: false,
            forced: false,
            external: false,
        },
    ];
    assert_eq!(pick_audio_track(&audio, "pt"), Some(2));
    assert_eq!(pick_audio_track(&audio, "orig"), None);

    let subs = vec![
        MediaTrack {
            id: 10,
            track_type: "sub".into(),
            title: "PT-BR Forçada".into(),
            lang: "por".into(),
            codec: "subrip".into(),
            selected: false,
            forced: true,
            external: false,
        },
        MediaTrack {
            id: 11,
            track_type: "sub".into(),
            title: "Português Completo".into(),
            lang: "pob".into(),
            codec: "subrip".into(),
            selected: false,
            forced: false,
            external: false,
        },
    ];
    // Active audio is English -> auto_pt picks non-forced Portuguese sub (#11)
    assert_eq!(
        pick_subtitle_track(&subs, &audio, "auto_pt"),
        SubtitleDecision::Select(11)
    );
    assert_eq!(
        pick_subtitle_track(&subs, &audio, "off"),
        SubtitleDecision::Disable
    );
    // If Portuguese audio is selected -> auto_pt disables subtitles
    let mut pt_active = audio.clone();
    pt_active[0].selected = false;
    pt_active[1].selected = true;
    assert_eq!(
        pick_subtitle_track(&subs, &pt_active, "auto_pt"),
        SubtitleDecision::Disable
    );
}

#[test]
fn crash_log_redacts_passwords_and_prunes_old_files() {
    let raw = "Error opening http://srv:8080/live/joao/superSecret99/123.ts and http://srv/player_api.php?username=joao&password=MyPass123&t=tok999";
    let clean = redact_secrets(raw);
    assert!(!clean.contains("superSecret99"));
    assert!(!clean.contains("MyPass123"));
    assert!(!clean.contains("tok999"));
    assert!(clean.contains("/live/joao/***/123.ts"));
    assert!(clean.contains("password=***"));

    let tmp = std::env::temp_dir().join(format!("welington_iptv_test_{}", rand::random::<u32>()));
    let mgr = CrashLogManager::new(tmp.clone());
    for i in 0..12 {
        let _ = mgr.write_report("test", &format!("log {i} password=secret{i}"));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(mgr.list_logs().len() <= 10);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn ota_updater_semver_rollout_and_mandatory() {
    assert!(is_newer_version("1.1.0", "1.0.0"));
    assert!(is_newer_version("v2.0.0", "1.9.9"));
    assert!(!is_newer_version("1.0.0", "1.0.0"));

    assert!(is_eligible_for_rollout(50, 20, false, false));
    assert!(!is_eligible_for_rollout(50, 75, false, false));
    assert!(is_eligible_for_rollout(10, 99, true, false)); // mandatory bypasses rollout
    assert!(is_eligible_for_rollout(10, 99, false, true)); // manual check bypasses rollout

    let json = r#"{
        "version": "1.2.0",
        "versionCode": 120,
        "minRequiredVersionCode": 110,
        "rolloutPercent": 25,
        "url": "https://github.com/test/WelingtonIPTV-Windows-Portable.zip",
        "sha256": "abcdef1234",
        "notes": "Melhorias"
    }"#;
    let upd = parse_version_json(json, "1.0.0", 100, 80, false).unwrap();
    assert!(upd.is_mandatory);
    assert_eq!(upd.version, "1.2.0");
}

#[test]
fn multi_profile_kids_mode_sets_default_pin() {
    let tmp = std::env::temp_dir().join(format!("welington_iptv_cfg_{}", rand::random::<u32>()));
    let paths = PortablePaths::for_testing(tmp.clone());
    let mut cfg = ConfigStore::load(&paths);
    let kids_id = cfg.create_profile("Crianças", None, true, true);
    assert_eq!(cfg.data.active_profile_id, kids_id);
    assert!(cfg.active_profile().is_kids);
    assert!(cfg.active_profile().verify_parental_pin("0000"));
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn xtream_lenient_json_strips_bom_and_php_notices() {
    use crate::xtream::parse_lenient_json;

    let with_bom = "\u{feff}  {\"ok\": true, \"count\": 3}";
    let v = parse_lenient_json(with_bom).unwrap();
    assert_eq!(v["count"].as_i64(), Some(3));

    let with_php_notice = "<b>Warning</b>: Undefined index in /var/www/player_api.php on line 12\n[{\"series_id\": 99}]";
    let v2 = parse_lenient_json(with_php_notice).unwrap();
    assert_eq!(v2[0]["series_id"].as_i64(), Some(99));
}

#[test]
fn xtream_series_info_parses_object_and_array_episode_schemas() {
    use crate::xtream::{parse_lenient_json, parse_series_info_value};

    let item = sample_stream("77", "Stranger Things", StreamType::Series, "3");

    // 1. Standard Xtream object keyed by "Season 1" and "2", with string backdrop_path
    let obj_payload = r#"{
        "info": {
            "plot": "Mistério em Hawkins",
            "release_date": "2016-07-15",
            "rating": "8.7",
            "backdrop_path": "https://img/bg.jpg"
        },
        "episodes": {
            "Season 1": [
                {"id": "101", "episode_num": "1", "title": "Piloto", "container_extension": "mkv"},
                {"id": "102", "episode_num": 2, "title": "Capítulo Dois"}
            ],
            "2": [
                {"id": "201", "episode_num": 1, "title": "MADMAX"}
            ]
        }
    }"#;
    let info1 = parse_series_info_value(&parse_lenient_json(obj_payload).unwrap(), &item);
    assert_eq!(info1.plot, "Mistério em Hawkins");
    assert_eq!(info1.release_date, "2016-07-15");
    assert_eq!(info1.backdrop_url, "https://img/bg.jpg");
    assert_eq!(info1.episodes.len(), 3);
    assert_eq!((info1.episodes[0].season, info1.episodes[0].episode_num), (1, 1));
    assert_eq!((info1.episodes[2].season, info1.episodes[2].episode_num), (2, 1));

    // 2. Non-standard panel returning info as [] and episodes as nested arrays [[...], [...]]
    let arr_payload = r#"{
        "info": [],
        "episodes": [
            [{"id": "301", "title": "Ep A"}, {"id": "302", "title": "Ep B"}],
            [{"id": "401", "title": "Ep C"}]
        ]
    }"#;
    let info2 = parse_series_info_value(&parse_lenient_json(arr_payload).unwrap(), &item);
    assert_eq!(info2.episodes.len(), 3);
    assert_eq!((info2.episodes[0].season, info2.episodes[0].episode_num), (1, 1));
    assert_eq!((info2.episodes[1].season, info2.episodes[1].episode_num), (1, 2));
    assert_eq!((info2.episodes[2].season, info2.episodes[2].episode_num), (2, 1));
}

#[test]
fn sqlite_mark_episodes_watched_batch() {
    let mut db = IptvDatabase::open_in_memory().unwrap();
    db.mark_episodes_watched("70", &["ep1".into(), "ep2".into(), "ep3".into()]);
    let watched = db.get_watched_episode_ids("70");
    assert!(watched.contains("ep1"));
    assert!(watched.contains("ep2"));
    assert!(watched.contains("ep3"));
    assert_eq!(watched.len(), 3);
}

#[test]
fn short_codec_label_compacts_verbose_mpv_strings() {
    use crate::ui::theme::short_codec_label;

    assert_eq!(short_codec_label("H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10"), "H.264");
    assert_eq!(short_codec_label("HEVC (High Efficiency Video Coding)"), "HEVC");
    assert_eq!(short_codec_label("av1"), "AV1");
    assert_eq!(short_codec_label("vp9"), "VP9");
    assert_eq!(short_codec_label(""), "");
}


