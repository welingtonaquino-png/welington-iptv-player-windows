use crate::catalog::{is_adult_name, network_family_key, normalize_search_text};
use crate::model::{Category, EpgReminder, SortMode, StreamItem, StreamType, WatchEntry};
use rusqlite::{params, Connection, Result as SqlResult};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Isolated per-profile SQLite WAL database (schema parity with Android v7).
pub struct IptvDatabase {
    conn: Connection,
}

impl IptvDatabase {
    pub fn open(path: &Path) -> SqlResult<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        conn.pragma_update(None, "cache_size", -8000i32)?;
        let db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    pub fn open_in_memory() -> SqlResult<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> SqlResult<()> {
        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS categories (
                id TEXT NOT NULL,
                name TEXT NOT NULL,
                type TEXT NOT NULL,
                sort_order INTEGER NOT NULL DEFAULT 0,
                is_adult INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (id, type)
            );

            CREATE TABLE IF NOT EXISTS streams (
                stream_id TEXT NOT NULL,
                type TEXT NOT NULL,
                name TEXT NOT NULL,
                search_name TEXT NOT NULL,
                category_id TEXT NOT NULL,
                icon_url TEXT NOT NULL DEFAULT '',
                container_extension TEXT NOT NULL DEFAULT '',
                epg_channel_id TEXT NOT NULL DEFAULT '',
                rating TEXT NOT NULL DEFAULT '',
                sort_order INTEGER NOT NULL DEFAULT 0,
                is_adult INTEGER NOT NULL DEFAULT 0,
                tv_archive INTEGER NOT NULL DEFAULT 0,
                tv_archive_duration INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (stream_id, type)
            );

            CREATE INDEX IF NOT EXISTS idx_streams_type_cat ON streams(type, category_id, sort_order);
            CREATE INDEX IF NOT EXISTS idx_streams_search ON streams(type, search_name);

            CREATE TABLE IF NOT EXISTS favorites (
                stream_id TEXT NOT NULL,
                type TEXT NOT NULL,
                added_at INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (stream_id, type)
            );

            CREATE TABLE IF NOT EXISTS watch_history (
                stream_id TEXT NOT NULL,
                type TEXT NOT NULL,
                position_ms INTEGER NOT NULL DEFAULT 0,
                duration_ms INTEGER NOT NULL DEFAULT 0,
                watched INTEGER NOT NULL DEFAULT 0,
                series_id TEXT NOT NULL DEFAULT '',
                subtitle_label TEXT NOT NULL DEFAULT '',
                updated_at INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (stream_id, type)
            );

            CREATE INDEX IF NOT EXISTS idx_watch_updated ON watch_history(updated_at DESC);

            CREATE TABLE IF NOT EXISTS recent_channels (
                stream_id TEXT PRIMARY KEY,
                watched_at INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS pinned_categories (
                category_id TEXT NOT NULL,
                type TEXT NOT NULL,
                PRIMARY KEY (category_id, type)
            );

            CREATE TABLE IF NOT EXISTS hidden_categories (
                category_id TEXT NOT NULL,
                type TEXT NOT NULL,
                PRIMARY KEY (category_id, type)
            );

            CREATE TABLE IF NOT EXISTS epg_reminders (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                stream_id TEXT NOT NULL,
                channel_name TEXT NOT NULL,
                program_title TEXT NOT NULL,
                start_ms INTEGER NOT NULL,
                end_ms INTEGER NOT NULL,
                auto_switch INTEGER NOT NULL DEFAULT 0,
                fired INTEGER NOT NULL DEFAULT 0,
                UNIQUE(stream_id, start_ms)
            );
            ",
        )?;
        Ok(())
    }

    /// Atomic catalog replacement for one stream type (uses a single SQLite transaction so a
    /// mid-sync crash or network error never wipes the local catalog).
    pub fn replace_catalog_for_type(
        &mut self,
        stream_type: StreamType,
        categories: &[(String, String)],
        streams: &[StreamItem],
    ) -> SqlResult<()> {
        let tx = self.conn.transaction()?;
        let t_str = stream_type.as_str();

        let mut adult_cats: HashSet<String> = HashSet::new();
        tx.execute("DELETE FROM categories WHERE type = ?1", params![t_str])?;
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO categories (id, name, type, sort_order, is_adult)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for (idx, (id, name)) in categories.iter().enumerate() {
                let adult = is_adult_name(name);
                if adult {
                    adult_cats.insert(id.clone());
                }
                stmt.execute(params![id, name, t_str, idx as i64, adult as i32])?;
            }
        }

        tx.execute("DELETE FROM streams WHERE type = ?1", params![t_str])?;
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO streams (
                    stream_id, type, name, search_name, category_id, icon_url,
                    container_extension, epg_channel_id, rating, sort_order,
                    is_adult, tv_archive, tv_archive_duration
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            )?;
            for (idx, item) in streams.iter().enumerate() {
                let search = normalize_search_text(&item.name);
                let adult = adult_cats.contains(&item.category_id) || is_adult_name(&item.name);
                stmt.execute(params![
                    item.stream_id,
                    t_str,
                    item.name,
                    search,
                    item.category_id,
                    item.icon_url,
                    item.container_extension,
                    item.epg_channel_id,
                    item.rating,
                    idx as i64,
                    adult as i32,
                    item.tv_archive as i32,
                    item.tv_archive_days,
                ])?;
            }
        }
        tx.commit()
    }

    pub fn catalog_counts(&self) -> (usize, usize, usize) {
        let count_type = |t: &str| -> usize {
            self.conn
                .query_row(
                    "SELECT COUNT(*) FROM streams WHERE type = ?1",
                    params![t],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0) as usize
        };
        (count_type("live"), count_type("vod"), count_type("series"))
    }

    pub fn get_categories(
        &self,
        stream_type: StreamType,
        hide_adult: bool,
        include_hidden: bool,
    ) -> Vec<Category> {
        let t_str = stream_type.as_str();
        let sql = "
            SELECT c.id, c.name,
                   CASE WHEN p.category_id IS NOT NULL THEN 1 ELSE 0 END AS is_pinned,
                   CASE WHEN h.category_id IS NOT NULL THEN 1 ELSE 0 END AS is_hidden,
                   (SELECT COUNT(*) FROM streams s
                    WHERE s.type = c.type AND s.category_id = c.id
                      AND (?2 = 0 OR s.is_adult = 0)) AS item_count
            FROM categories c
            LEFT JOIN pinned_categories p ON p.category_id = c.id AND p.type = c.type
            LEFT JOIN hidden_categories h ON h.category_id = c.id AND h.type = c.type
            WHERE c.type = ?1
              AND (?2 = 0 OR c.is_adult = 0)
              AND (?3 = 1 OR h.category_id IS NULL)
            ORDER BY is_pinned DESC, c.sort_order ASC
        ";
        let mut out = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(sql) {
            if let Ok(rows) = stmt.query_map(
                params![t_str, hide_adult as i32, include_hidden as i32],
                |r| {
                    Ok(Category {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        stream_type,
                        is_pinned: r.get::<_, i32>(2)? != 0,
                        is_hidden: r.get::<_, i32>(3)? != 0,
                        item_count: r.get::<_, i64>(4)? as usize,
                    })
                },
            ) {
                for c in rows.flatten() {
                    out.push(c);
                }
            }
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    pub fn get_streams(
        &self,
        stream_type: StreamType,
        category_id: Option<&str>,
        search_query: &str,
        hide_adult: bool,
        sort: SortMode,
        preferred_affiliates: &HashMap<String, (String, String)>,
        limit: usize,
    ) -> Vec<StreamItem> {
        let t_str = stream_type.as_str();
        let norm_q = normalize_search_text(search_query);
        let like_q = format!("%{norm_q}%");
        let order = match sort {
            SortMode::Default => "s.sort_order ASC",
            SortMode::AlphaAsc => "s.search_name ASC",
            SortMode::AlphaDesc => "s.search_name DESC",
        };
        let cat_filter = match category_id {
            Some(c) if !c.is_empty() && c != "ALL" => Some(c),
            _ => None,
        };

        let sql = format!(
            "SELECT s.stream_id, s.name, s.type, s.category_id, s.icon_url,
                    s.container_extension, s.epg_channel_id, s.rating,
                    CASE WHEN f.stream_id IS NOT NULL THEN 1 ELSE 0 END AS is_fav,
                    s.tv_archive, s.tv_archive_duration
             FROM streams s
             LEFT JOIN favorites f ON f.stream_id = s.stream_id AND f.type = s.type
             LEFT JOIN hidden_categories h ON h.category_id = s.category_id AND h.type = s.type
             WHERE s.type = ?1
               AND (?2 = 0 OR s.is_adult = 0)
               AND (?3 IS NULL OR s.category_id = ?3)
               AND (?3 IS NOT NULL OR h.category_id IS NULL)
               AND (?4 = '' OR s.search_name LIKE ?5)
             ORDER BY {order}
             LIMIT ?6"
        );

        let mut out = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(&sql) {
            if let Ok(rows) = stmt.query_map(
                params![
                    t_str,
                    hide_adult as i32,
                    cat_filter,
                    norm_q,
                    like_q,
                    limit as i64
                ],
                read_stream_row,
            ) {
                for item in rows.flatten() {
                    if stream_type == StreamType::Live && !preferred_affiliates.is_empty() {
                        if let Some(fam) = network_family_key(&item.name) {
                            if let Some((pref_id, _)) = preferred_affiliates.get(fam) {
                                if !pref_id.is_empty() && item.stream_id != *pref_id {
                                    continue;
                                }
                            }
                        }
                    }
                    out.push(item);
                }
            }
        }
        out
    }

    /// Global accent-insensitive search across Live + Movies + Series simultaneously.
    pub fn search_global(&self, query: &str, hide_adult: bool, limit: usize) -> Vec<StreamItem> {
        let norm_q = normalize_search_text(query);
        if norm_q.is_empty() {
            return Vec::new();
        }
        let like_q = format!("%{norm_q}%");
        let sql = "
            SELECT s.stream_id, s.name, s.type, s.category_id, s.icon_url,
                   s.container_extension, s.epg_channel_id, s.rating,
                   CASE WHEN f.stream_id IS NOT NULL THEN 1 ELSE 0 END AS is_fav,
                   s.tv_archive, s.tv_archive_duration
            FROM streams s
            LEFT JOIN favorites f ON f.stream_id = s.stream_id AND f.type = s.type
            WHERE s.search_name LIKE ?1
              AND (?2 = 0 OR s.is_adult = 0)
            ORDER BY CASE s.type WHEN 'live' THEN 0 WHEN 'vod' THEN 1 ELSE 2 END, s.search_name ASC
            LIMIT ?3
        ";
        let mut out = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(sql) {
            if let Ok(rows) =
                stmt.query_map(params![like_q, hide_adult as i32, limit as i64], read_stream_row)
            {
                for item in rows.flatten() {
                    out.push(item);
                }
            }
        }
        out
    }

    pub fn get_live_streams_for_family(&self, family: &str, hide_adult: bool) -> Vec<StreamItem> {
        let all = self.get_streams(
            StreamType::Live,
            None,
            "",
            hide_adult,
            SortMode::AlphaAsc,
            &HashMap::new(),
            20_000,
        );
        all.into_iter()
            .filter(|i| network_family_key(&i.name) == Some(family))
            .collect()
    }

    pub fn get_stream_by_id(&self, stream_id: &str, stream_type: StreamType) -> Option<StreamItem> {
        let sql = "
            SELECT s.stream_id, s.name, s.type, s.category_id, s.icon_url,
                   s.container_extension, s.epg_channel_id, s.rating,
                   CASE WHEN f.stream_id IS NOT NULL THEN 1 ELSE 0 END AS is_fav,
                   s.tv_archive, s.tv_archive_duration
            FROM streams s
            LEFT JOIN favorites f ON f.stream_id = s.stream_id AND f.type = s.type
            WHERE s.stream_id = ?1 AND s.type = ?2
            LIMIT 1
        ";
        self.conn
            .query_row(sql, params![stream_id, stream_type.as_str()], read_stream_row)
            .ok()
    }

    pub fn get_related_vod(&self, category_id: &str, exclude_id: &str, hide_adult: bool, limit: usize) -> Vec<StreamItem> {
        let sql = "
            SELECT s.stream_id, s.name, s.type, s.category_id, s.icon_url,
                   s.container_extension, s.epg_channel_id, s.rating,
                   CASE WHEN f.stream_id IS NOT NULL THEN 1 ELSE 0 END AS is_fav,
                   s.tv_archive, s.tv_archive_duration
            FROM streams s
            LEFT JOIN favorites f ON f.stream_id = s.stream_id AND f.type = s.type
            WHERE s.type = 'vod' AND s.category_id = ?1 AND s.stream_id != ?2
              AND (?3 = 0 OR s.is_adult = 0)
            ORDER BY s.sort_order ASC
            LIMIT ?4
        ";
        let mut out = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(sql) {
            if let Ok(rows) = stmt.query_map(
                params![category_id, exclude_id, hide_adult as i32, limit as i64],
                read_stream_row,
            ) {
                for item in rows.flatten() {
                    out.push(item);
                }
            }
        }
        out
    }

    pub fn update_stream_icon(&self, stream_id: &str, stream_type: StreamType, url: &str) {
        let _ = self.conn.execute(
            "UPDATE streams SET icon_url = ?1 WHERE stream_id = ?2 AND type = ?3 AND (icon_url = '' OR icon_url IS NULL)",
            params![url, stream_id, stream_type.as_str()],
        );
    }

    // ---- Favorites ----

    pub fn toggle_favorite(&self, stream_id: &str, stream_type: StreamType) -> bool {
        let exists: bool = self
            .conn
            .query_row(
                "SELECT 1 FROM favorites WHERE stream_id = ?1 AND type = ?2",
                params![stream_id, stream_type.as_str()],
                |_| Ok(true),
            )
            .unwrap_or(false);
        if exists {
            let _ = self.conn.execute(
                "DELETE FROM favorites WHERE stream_id = ?1 AND type = ?2",
                params![stream_id, stream_type.as_str()],
            );
            false
        } else {
            let now = chrono::Utc::now().timestamp_millis();
            let _ = self.conn.execute(
                "INSERT OR REPLACE INTO favorites (stream_id, type, added_at) VALUES (?1, ?2, ?3)",
                params![stream_id, stream_type.as_str(), now],
            );
            true
        }
    }

    pub fn get_favorites(&self, hide_adult: bool) -> Vec<StreamItem> {
        let sql = "
            SELECT s.stream_id, s.name, s.type, s.category_id, s.icon_url,
                   s.container_extension, s.epg_channel_id, s.rating,
                   1 AS is_fav, s.tv_archive, s.tv_archive_duration
            FROM favorites f
            JOIN streams s ON s.stream_id = f.stream_id AND s.type = f.type
            WHERE (?1 = 0 OR s.is_adult = 0)
            ORDER BY f.added_at DESC
        ";
        let mut out = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(sql) {
            if let Ok(rows) = stmt.query_map(params![hide_adult as i32], read_stream_row) {
                for item in rows.flatten() {
                    out.push(item);
                }
            }
        }
        out
    }

    // ---- Category pin/hide ----

    pub fn toggle_pin_category(&self, category_id: &str, stream_type: StreamType) -> bool {
        let exists: bool = self
            .conn
            .query_row(
                "SELECT 1 FROM pinned_categories WHERE category_id = ?1 AND type = ?2",
                params![category_id, stream_type.as_str()],
                |_| Ok(true),
            )
            .unwrap_or(false);
        if exists {
            let _ = self.conn.execute(
                "DELETE FROM pinned_categories WHERE category_id = ?1 AND type = ?2",
                params![category_id, stream_type.as_str()],
            );
            false
        } else {
            let _ = self.conn.execute(
                "INSERT OR REPLACE INTO pinned_categories (category_id, type) VALUES (?1, ?2)",
                params![category_id, stream_type.as_str()],
            );
            true
        }
    }

    pub fn toggle_hide_category(&self, category_id: &str, stream_type: StreamType) -> bool {
        let exists: bool = self
            .conn
            .query_row(
                "SELECT 1 FROM hidden_categories WHERE category_id = ?1 AND type = ?2",
                params![category_id, stream_type.as_str()],
                |_| Ok(true),
            )
            .unwrap_or(false);
        if exists {
            let _ = self.conn.execute(
                "DELETE FROM hidden_categories WHERE category_id = ?1 AND type = ?2",
                params![category_id, stream_type.as_str()],
            );
            false
        } else {
            let _ = self.conn.execute(
                "INSERT OR REPLACE INTO hidden_categories (category_id, type) VALUES (?1, ?2)",
                params![category_id, stream_type.as_str()],
            );
            true
        }
    }

    // ---- Recent Live Channels (last 10) ----

    pub fn record_recent_channel(&self, stream_id: &str) {
        let now = chrono::Utc::now().timestamp_millis();
        let _ = self.conn.execute(
            "INSERT OR REPLACE INTO recent_channels (stream_id, watched_at) VALUES (?1, ?2)",
            params![stream_id, now],
        );
        let _ = self.conn.execute(
            "DELETE FROM recent_channels WHERE stream_id NOT IN (
                SELECT stream_id FROM recent_channels ORDER BY watched_at DESC LIMIT 10
            )",
            [],
        );
    }

    pub fn get_recent_channels(&self, hide_adult: bool) -> Vec<StreamItem> {
        let sql = "
            SELECT s.stream_id, s.name, s.type, s.category_id, s.icon_url,
                   s.container_extension, s.epg_channel_id, s.rating,
                   CASE WHEN f.stream_id IS NOT NULL THEN 1 ELSE 0 END AS is_fav,
                   s.tv_archive, s.tv_archive_duration
            FROM recent_channels r
            JOIN streams s ON s.stream_id = r.stream_id AND s.type = 'live'
            LEFT JOIN favorites f ON f.stream_id = s.stream_id AND f.type = s.type
            WHERE (?1 = 0 OR s.is_adult = 0)
            ORDER BY r.watched_at DESC
            LIMIT 10
        ";
        let mut out = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(sql) {
            if let Ok(rows) = stmt.query_map(params![hide_adult as i32], read_stream_row) {
                for item in rows.flatten() {
                    out.push(item);
                }
            }
        }
        out
    }

    // ---- Watch History & Continue Watching ----

    pub fn save_watch_progress(
        &self,
        stream_id: &str,
        stream_type: StreamType,
        position_ms: i64,
        duration_ms: i64,
        series_id: &str,
        subtitle_label: &str,
    ) {
        let now = chrono::Utc::now().timestamp_millis();
        let ratio = if duration_ms > 0 {
            position_ms as f64 / duration_ms as f64
        } else {
            0.0
        };
        let completed = duration_ms > 60_000 && ratio >= 0.92;

        // Auto-remove completed standalone Movies from Continue Watching
        if stream_type == StreamType::Vod && completed {
            let _ = self.conn.execute(
                "DELETE FROM watch_history WHERE stream_id = ?1 AND type = 'vod'",
                params![stream_id],
            );
            return;
        }

        let _ = self.conn.execute(
            "INSERT OR REPLACE INTO watch_history
             (stream_id, type, position_ms, duration_ms, watched, series_id, subtitle_label, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                stream_id,
                stream_type.as_str(),
                position_ms.max(0),
                duration_ms.max(0),
                completed as i32,
                series_id,
                subtitle_label,
                now
            ],
        );

        // Also update the parent Series entry so Continue Watching shelf shows the series card
        if stream_type == StreamType::Series && !series_id.is_empty() && series_id != stream_id {
            let _ = self.conn.execute(
                "INSERT OR REPLACE INTO watch_history
                 (stream_id, type, position_ms, duration_ms, watched, series_id, subtitle_label, updated_at)
                 VALUES (?1, 'series', ?2, ?3, 0, ?1, ?4, ?5)",
                params![series_id, position_ms.max(0), duration_ms.max(0), subtitle_label, now],
            );
        }
    }

    pub fn on_series_episode_completed(
        &self,
        series_id: &str,
        episode_id: &str,
        has_next_episode: bool,
        next_label: &str,
    ) {
        let now = chrono::Utc::now().timestamp_millis();
        let _ = self.conn.execute(
            "INSERT OR REPLACE INTO watch_history
             (stream_id, type, position_ms, duration_ms, watched, series_id, subtitle_label, updated_at)
             VALUES (?1, 'series', 1, 1, 1, ?2, '', ?3)",
            params![episode_id, series_id, now],
        );
        if has_next_episode {
            // Keep Series card in Continue Watching pointing to the next episode!
            let _ = self.conn.execute(
                "INSERT OR REPLACE INTO watch_history
                 (stream_id, type, position_ms, duration_ms, watched, series_id, subtitle_label, updated_at)
                 VALUES (?1, 'series', 0, 1, 0, ?1, ?2, ?3)",
                params![series_id, next_label, now],
            );
        } else {
            // Last episode of entire series completed → clear parent card from Continue Watching
            let _ = self.conn.execute(
                "DELETE FROM watch_history WHERE stream_id = ?1 AND type = 'series'",
                params![series_id],
            );
        }
    }

    pub fn remove_watch_history(&self, stream_id: &str, stream_type: StreamType) {
        let _ = self.conn.execute(
            "DELETE FROM watch_history WHERE stream_id = ?1 AND type = ?2",
            params![stream_id, stream_type.as_str()],
        );
    }

    pub fn mark_episodes_watched(&mut self, series_id: &str, episode_ids: &[String]) {
        let now = chrono::Utc::now().timestamp_millis();
        if let Ok(tx) = self.conn.transaction() {
            for ep_id in episode_ids {
                let _ = tx.execute(
                    "INSERT OR REPLACE INTO watch_history
                     (stream_id, type, position_ms, duration_ms, watched, series_id, subtitle_label, updated_at)
                     VALUES (?1, 'series', 1, 1, 1, ?2, '', ?3)",
                    params![ep_id, series_id, now],
                );
            }
            let _ = tx.commit();
        }
    }

    pub fn get_saved_position_ms(&self, stream_id: &str, stream_type: StreamType) -> i64 {
        self.conn
            .query_row(
                "SELECT position_ms, watched FROM watch_history WHERE stream_id = ?1 AND type = ?2",
                params![stream_id, stream_type.as_str()],
                |r| {
                    let pos: i64 = r.get(0)?;
                    let watched: i32 = r.get(1)?;
                    Ok(if watched != 0 { 0 } else { pos })
                },
            )
            .unwrap_or(0)
    }

    pub fn get_watched_episode_ids(&self, series_id: &str) -> HashSet<String> {
        let mut out = HashSet::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT stream_id FROM watch_history WHERE type = 'series' AND series_id = ?1 AND watched = 1 AND stream_id != ?1",
        ) {
            if let Ok(rows) = stmt.query_map(params![series_id], |r| r.get::<_, String>(0)) {
                for id in rows.flatten() {
                    out.insert(id);
                }
            }
        }
        out
    }

    pub fn get_episode_progress_map(&self, series_id: &str) -> HashMap<String, f32> {
        let mut out = HashMap::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT stream_id, position_ms, duration_ms, watched FROM watch_history WHERE type = 'series' AND series_id = ?1 AND stream_id != ?1",
        ) {
            if let Ok(rows) = stmt.query_map(params![series_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i32>(3)? != 0,
                ))
            }) {
                for (id, pos, dur, watched) in rows.flatten() {
                    let pct = if watched {
                        1.0
                    } else if dur > 0 {
                        (pos as f32 / dur as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    out.insert(id, pct);
                }
            }
        }
        out
    }

    pub fn get_continue_watching(
        &self,
        type_filter: Option<StreamType>,
        hide_adult: bool,
        limit: usize,
    ) -> Vec<WatchEntry> {
        let t_param = type_filter.map(|t| t.as_str().to_string());
        let sql = "
            SELECT s.stream_id, s.name, s.type, s.category_id, s.icon_url,
                   s.container_extension, s.epg_channel_id, s.rating,
                   CASE WHEN f.stream_id IS NOT NULL THEN 1 ELSE 0 END AS is_fav,
                   s.tv_archive, s.tv_archive_duration,
                   w.position_ms, w.duration_ms, w.watched, w.series_id, w.subtitle_label, w.updated_at
            FROM watch_history w
            JOIN streams s ON s.stream_id = w.stream_id AND s.type = w.type
            LEFT JOIN favorites f ON f.stream_id = s.stream_id AND f.type = s.type
            WHERE w.watched = 0
              AND (?1 IS NULL OR w.type = ?1)
              AND (?2 = 0 OR s.is_adult = 0)
            ORDER BY w.updated_at DESC
            LIMIT ?3
        ";
        let mut out = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(sql) {
            if let Ok(rows) = stmt.query_map(
                params![t_param, hide_adult as i32, limit as i64],
                |r| {
                    let item = read_stream_row(r)?;
                    Ok(WatchEntry {
                        item,
                        position_ms: r.get(11)?,
                        duration_ms: r.get(12)?,
                        watched: r.get::<_, i32>(13)? != 0,
                        series_id: r.get(14)?,
                        subtitle_label: r.get(15)?,
                        updated_at: r.get(16)?,
                    })
                },
            ) {
                for entry in rows.flatten() {
                    out.push(entry);
                }
            }
        }
        out
    }

    // ---- Persistent EPG Reminders ----

    pub fn upsert_epg_reminder(
        &self,
        stream_id: &str,
        channel_name: &str,
        program_title: &str,
        start_ms: i64,
        end_ms: i64,
        auto_switch: bool,
    ) -> SqlResult<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO epg_reminders
             (stream_id, channel_name, program_title, start_ms, end_ms, auto_switch, fired)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)",
            params![
                stream_id,
                channel_name,
                program_title,
                start_ms,
                end_ms,
                auto_switch as i32
            ],
        )?;
        Ok(())
    }

    pub fn delete_epg_reminder(&self, id: i64) {
        let _ = self
            .conn
            .execute("DELETE FROM epg_reminders WHERE id = ?1", params![id]);
    }

    pub fn mark_reminder_fired(&self, id: i64) {
        let _ = self.conn.execute(
            "UPDATE epg_reminders SET fired = 1 WHERE id = ?1",
            params![id],
        );
    }

    pub fn list_upcoming_reminders(&self, now_ms: i64) -> Vec<EpgReminder> {
        // Prune expired reminders older than 2 hours
        let _ = self.conn.execute(
            "DELETE FROM epg_reminders WHERE end_ms < ?1",
            params![now_ms - 2 * 3_600_000],
        );
        let mut out = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT id, stream_id, channel_name, program_title, start_ms, end_ms, auto_switch, fired
             FROM epg_reminders
             WHERE fired = 0 AND end_ms > ?1
             ORDER BY start_ms ASC",
        ) {
            if let Ok(rows) = stmt.query_map(params![now_ms], |r| {
                Ok(EpgReminder {
                    id: r.get(0)?,
                    stream_id: r.get(1)?,
                    channel_name: r.get(2)?,
                    program_title: r.get(3)?,
                    start_ms: r.get(4)?,
                    end_ms: r.get(5)?,
                    auto_switch: r.get::<_, i32>(6)? != 0,
                    fired: r.get::<_, i32>(7)? != 0,
                })
            }) {
                for r in rows.flatten() {
                    out.push(r);
                }
            }
        }
        out
    }

    pub fn pop_due_reminders(&self, now_ms: i64) -> Vec<EpgReminder> {
        let all = self.list_upcoming_reminders(now_ms);
        let mut due = Vec::new();
        for rem in all {
            if rem.start_ms <= now_ms + 3_000 {
                self.mark_reminder_fired(rem.id);
                due.push(rem);
            }
        }
        due
    }

    // ---- Android-compatible Sync Export / Import JSON (QR Pairing Wi-Fi) ----

    pub fn export_sync_json(&self) -> Value {
        let mut favs = Vec::new();
        if let Ok(mut stmt) = self
            .conn
            .prepare("SELECT stream_id, type, added_at FROM favorites")
        {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok(json!({
                    "streamId": r.get::<_, String>(0)?,
                    "type": r.get::<_, String>(1)?,
                    "addedAt": r.get::<_, i64>(2)?
                }))
            }) {
                for row in rows.flatten() {
                    favs.push(row);
                }
            }
        }

        let mut pinned = Vec::new();
        if let Ok(mut stmt) = self
            .conn
            .prepare("SELECT category_id, type FROM pinned_categories")
        {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok(json!({
                    "categoryId": r.get::<_, String>(0)?,
                    "type": r.get::<_, String>(1)?
                }))
            }) {
                for row in rows.flatten() {
                    pinned.push(row);
                }
            }
        }

        let mut hidden = Vec::new();
        if let Ok(mut stmt) = self
            .conn
            .prepare("SELECT category_id, type FROM hidden_categories")
        {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok(json!({
                    "categoryId": r.get::<_, String>(0)?,
                    "type": r.get::<_, String>(1)?
                }))
            }) {
                for row in rows.flatten() {
                    hidden.push(row);
                }
            }
        }

        let mut history = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT stream_id, type, position_ms, duration_ms, watched, series_id, subtitle_label, updated_at
             FROM watch_history LIMIT 400",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok(json!({
                    "streamId": r.get::<_, String>(0)?,
                    "type": r.get::<_, String>(1)?,
                    "positionMs": r.get::<_, i64>(2)?,
                    "durationMs": r.get::<_, i64>(3)?,
                    "watched": r.get::<_, i32>(4)? != 0,
                    "seriesId": r.get::<_, String>(5)?,
                    "subtitleLabel": r.get::<_, String>(6)?,
                    "updatedAt": r.get::<_, i64>(7)?
                }))
            }) {
                for row in rows.flatten() {
                    history.push(row);
                }
            }
        }

        json!({
            "favorites": favs,
            "pinnedCategories": pinned,
            "hiddenCategories": hidden,
            "watchHistory": history
        })
    }

    pub fn import_sync_json(&mut self, data: &Value) -> usize {
        let mut imported = 0usize;
        let Ok(tx) = self.conn.transaction() else {
            return 0;
        };

        if let Some(favs) = data.get("favorites").and_then(|v| v.as_array()) {
            for f in favs {
                let sid = f.get("streamId").and_then(|v| v.as_str()).unwrap_or("");
                let stype = f.get("type").and_then(|v| v.as_str()).unwrap_or("live");
                let added = f.get("addedAt").and_then(|v| v.as_i64()).unwrap_or(0);
                if !sid.is_empty()
                    && tx
                        .execute(
                            "INSERT OR IGNORE INTO favorites (stream_id, type, added_at) VALUES (?1, ?2, ?3)",
                            params![sid, stype, added],
                        )
                        .is_ok()
                {
                    imported += 1;
                }
            }
        }

        if let Some(pins) = data.get("pinnedCategories").and_then(|v| v.as_array()) {
            for p in pins {
                let cid = p.get("categoryId").and_then(|v| v.as_str()).unwrap_or("");
                let stype = p.get("type").and_then(|v| v.as_str()).unwrap_or("live");
                if !cid.is_empty() {
                    let _ = tx.execute(
                        "INSERT OR IGNORE INTO pinned_categories (category_id, type) VALUES (?1, ?2)",
                        params![cid, stype],
                    );
                }
            }
        }

        if let Some(hides) = data.get("hiddenCategories").and_then(|v| v.as_array()) {
            for h in hides {
                let cid = h.get("categoryId").and_then(|v| v.as_str()).unwrap_or("");
                let stype = h.get("type").and_then(|v| v.as_str()).unwrap_or("live");
                if !cid.is_empty() {
                    let _ = tx.execute(
                        "INSERT OR IGNORE INTO hidden_categories (category_id, type) VALUES (?1, ?2)",
                        params![cid, stype],
                    );
                }
            }
        }

        if let Some(hist) = data.get("watchHistory").and_then(|v| v.as_array()) {
            for w in hist {
                let sid = w.get("streamId").and_then(|v| v.as_str()).unwrap_or("");
                let stype = w.get("type").and_then(|v| v.as_str()).unwrap_or("vod");
                let pos = w.get("positionMs").and_then(|v| v.as_i64()).unwrap_or(0);
                let dur = w.get("durationMs").and_then(|v| v.as_i64()).unwrap_or(0);
                let watched = w.get("watched").and_then(|v| v.as_bool()).unwrap_or(false);
                let series_id = w.get("seriesId").and_then(|v| v.as_str()).unwrap_or("");
                let label = w.get("subtitleLabel").and_then(|v| v.as_str()).unwrap_or("");
                let updated = w.get("updatedAt").and_then(|v| v.as_i64()).unwrap_or(0);
                if !sid.is_empty()
                    && tx
                        .execute(
                            "INSERT OR REPLACE INTO watch_history
                             (stream_id, type, position_ms, duration_ms, watched, series_id, subtitle_label, updated_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                            params![sid, stype, pos, dur, watched as i32, series_id, label, updated],
                        )
                        .is_ok()
                {
                    imported += 1;
                }
            }
        }

        let _ = tx.commit();
        imported
    }
}

fn read_stream_row(r: &rusqlite::Row<'_>) -> SqlResult<StreamItem> {
    let type_str: String = r.get(2)?;
    Ok(StreamItem {
        stream_id: r.get(0)?,
        name: r.get(1)?,
        stream_type: StreamType::from_db(&type_str),
        category_id: r.get(3)?,
        icon_url: r.get(4)?,
        container_extension: r.get(5)?,
        epg_channel_id: r.get(6)?,
        rating: r.get(7)?,
        is_favorite: r.get::<_, i32>(8)? != 0,
        tv_archive: r.get::<_, i32>(9)? != 0,
        tv_archive_days: r.get(10)?,
    })
}
