/// Exponential backoff auto-reconnect policy + silent freeze watchdog.
/// Exact parity with Android `ReconnectPolicy`:
/// - Up to 8 automatic retries for Live TV (5 for VOD/Series/Catch-up)
/// - Alternates TS <-> HLS protocol on retries for Live TV
/// - Detects silent freeze when active playback makes zero progress for >= 14 seconds
#[derive(Debug, Clone)]
pub struct ReconnectPolicy {
    attempts: usize,
    last_progress_value_ms: i64,
    last_progress_wall_ms: i64,
    has_started_playing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconnectStep {
    pub attempt: usize,
    pub max_attempts: usize,
    pub delay_ms: u64,
    pub use_hls: bool,
    pub switched_protocol: bool,
}

impl Default for ReconnectPolicy {
    fn default() -> Self {
        Self::new()
    }
}

impl ReconnectPolicy {
    pub const MAX_LIVE_ATTEMPTS: usize = 8;
    pub const MAX_VOD_ATTEMPTS: usize = 5;
    pub const FREEZE_TIMEOUT_MS: i64 = 14_000;
    const BACKOFF_MS: &'static [u64] = &[1500, 3000, 5000, 8000, 12000, 15000, 20000, 25000];

    pub fn new() -> Self {
        Self {
            attempts: 0,
            last_progress_value_ms: -1,
            last_progress_wall_ms: 0,
            has_started_playing: false,
        }
    }

    pub fn reset(&mut self) {
        self.attempts = 0;
        self.last_progress_value_ms = -1;
        self.last_progress_wall_ms = 0;
        self.has_started_playing = false;
    }

    pub fn on_playback_healthy(&mut self, playback_pos_ms: i64, now_wall_ms: i64) {
        self.attempts = 0;
        self.has_started_playing = true;
        if playback_pos_ms != self.last_progress_value_ms || self.last_progress_wall_ms == 0 {
            self.last_progress_value_ms = playback_pos_ms;
            self.last_progress_wall_ms = now_wall_ms;
        }
    }

    pub fn record_position_sample(&mut self, playback_pos_ms: i64, now_wall_ms: i64) {
        if !self.has_started_playing {
            self.has_started_playing = true;
            self.last_progress_value_ms = playback_pos_ms;
            self.last_progress_wall_ms = now_wall_ms;
            return;
        }
        if playback_pos_ms != self.last_progress_value_ms {
            self.last_progress_value_ms = playback_pos_ms;
            self.last_progress_wall_ms = now_wall_ms;
        }
    }

    pub fn is_frozen(&self, now_wall_ms: i64) -> bool {
        if !self.has_started_playing || self.last_progress_wall_ms <= 0 {
            return false;
        }
        (now_wall_ms - self.last_progress_wall_ms) >= Self::FREEZE_TIMEOUT_MS
    }

    pub fn next_step(&mut self, is_live: bool, initial_prefer_hls: bool) -> Option<ReconnectStep> {
        let max_attempts = if is_live {
            Self::MAX_LIVE_ATTEMPTS
        } else {
            Self::MAX_VOD_ATTEMPTS
        };
        if self.attempts >= max_attempts {
            return None;
        }
        let idx = self.attempts;
        self.attempts += 1;

        let delay_ms = Self::BACKOFF_MS[idx.min(Self::BACKOFF_MS.len() - 1)];
        let use_hls = if is_live {
            if idx % 2 == 1 {
                !initial_prefer_hls
            } else {
                initial_prefer_hls
            }
        } else {
            initial_prefer_hls
        };
        let switched_protocol = is_live && (use_hls != initial_prefer_hls);

        Some(ReconnectStep {
            attempt: self.attempts,
            max_attempts,
            delay_ms,
            use_hls,
            switched_protocol,
        })
    }

    pub fn attempts(&self) -> usize {
        self.attempts
    }
}
