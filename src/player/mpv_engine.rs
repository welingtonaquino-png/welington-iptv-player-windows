use crate::config::AppSettings;
use crate::model::{AspectMode, AudioNormMode, VodAudioMode};
use crate::player::mpv_ffi::*;
use crate::player::tracks::{mpv_alang_value, mpv_slang_value, MediaTrack};
use egui::Context;
use glow::HasContext;
use serde_json::Value;
use std::ffi::{c_int, c_void, CStr, CString};
use std::num::NonZeroU32;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Default)]
pub struct PlaybackStats {
    pub playing: bool,
    pub paused: bool,
    pub buffering: bool,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub width: i64,
    pub height: i64,
    pub fps: f64,
    pub video_codec: String,
    pub audio_codec: String,
    pub audio_channels: String,
    pub bitrate_kbps: i64,
    pub hwdec_current: String,
    pub cache_sec: f64,
    pub speed: f64,
    pub audio_delay_sec: f64,
    pub sub_delay_sec: f64,
}

#[derive(Debug, Clone)]
pub enum PlayerEvent {
    FileLoaded,
    PlaybackRestart,
    EndFile { eof: bool, error: bool },
}

struct WakeupBridge {
    needs_render: AtomicBool,
    ctx: Context,
}

extern "C" fn on_mpv_render_update(cb_ctx: *mut c_void) {
    if cb_ctx.is_null() {
        return;
    }
    let bridge = unsafe { &*(cb_ctx as *const WakeupBridge) };
    bridge.needs_render.store(true, Ordering::Release);
    bridge.ctx.request_repaint();
}

struct GlFboTarget {
    fbo: glow::Framebuffer,
    tex: glow::Texture,
    width: i32,
    height: i32,
}

struct MpvCore {
    api: MpvApi,
    handle: *mut mpv_handle,
    render_ctx: *mut mpv_render_context,
    wakeup_ptr: *mut WakeupBridge,
    fbo: Option<GlFboTarget>,
    has_video_frame: bool,
}

unsafe impl Send for MpvCore {}

/// Thread-safe `libmpv` GPU engine rendering directly into an OpenGL FBO inside `egui_glow`.
/// Supports zero-proxy direct HTTP/invalid-HTTPS streaming, D3D11VA/DXVA2 HW decoding,
/// all codecs (AC-3/DTS/HEVC/MKV/TS/HLS), dynamic audio normalization, and smooth overlays.
#[derive(Clone)]
pub struct MpvEngine {
    core: Arc<Mutex<Option<MpvCore>>>,
    init_error: Option<String>,
    loaded_library_path: String,
}

impl MpvEngine {
    pub fn init(exe_dir: &Path, settings: &AppSettings, ctx: &Context) -> Self {
        match Self::try_init(exe_dir, settings, ctx) {
            Ok((core, path)) => Self {
                core: Arc::new(Mutex::new(Some(core))),
                init_error: None,
                loaded_library_path: path,
            },
            Err(err) => Self {
                core: Arc::new(Mutex::new(None)),
                init_error: Some(err),
                loaded_library_path: String::new(),
            },
        }
    }

    pub fn is_available(&self) -> bool {
        self.init_error.is_none() && self.core.lock().unwrap().is_some()
    }

    pub fn init_error(&self) -> Option<&str> {
        self.init_error.as_deref()
    }

    pub fn library_path(&self) -> &str {
        &self.loaded_library_path
    }

    fn try_init(
        exe_dir: &Path,
        settings: &AppSettings,
        ctx: &Context,
    ) -> Result<(MpvCore, String), String> {
        let api = MpvApi::load(exe_dir)?;
        let loaded_from = api.loaded_from.clone();

        let handle = unsafe { (api.mpv_create)() };
        if handle.is_null() {
            return Err("mpv_create() retornou nulo.".to_string());
        }

        // Core options before mpv_initialize
        set_opt(&api, handle, "vo", "libmpv");
        set_opt(&api, handle, "keep-open", "no");
        set_opt(&api, handle, "idle", "yes");
        set_opt(&api, handle, "osc", "no");
        set_opt(&api, handle, "osd-level", "0");
        set_opt(&api, handle, "input-default-bindings", "no");
        set_opt(&api, handle, "input-vo-keyboard", "no");
        set_opt(&api, handle, "user-agent", "WelingtonIPTV-Windows/1.0");
        // Critical for IPTV panels with self-signed/expired red HTTPS certificates (no proxy!)
        set_opt(
            &api,
            handle,
            "tls-verify",
            if settings.accept_invalid_tls_for_iptv { "no" } else { "yes" },
        );
        set_opt(&api, handle, "network-timeout", "15");
        set_opt(&api, handle, "stream-lavf-o", "reconnect=1,reconnect_streamed=1,reconnect_delay_max=5");
        set_opt(&api, handle, "cache", "yes");
        set_opt(&api, handle, "demuxer-max-bytes", "32MiB");
        set_opt(&api, handle, "demuxer-max-back-bytes", "8MiB");
        set_opt(&api, handle, "sub-auto", "fuzzy");
        set_opt(&api, handle, "sub-font-size", "44");

        let hw = if settings.software_video_decode {
            "no"
        } else {
            "auto-safe"
        };
        set_opt(&api, handle, "hwdec", hw);

        let alang = mpv_alang_value(&settings.preferred_audio_lang);
        if !alang.is_empty() {
            set_opt(&api, handle, "alang", alang);
        }
        let slang = mpv_slang_value(&settings.preferred_subtitle_lang);
        if !slang.is_empty() {
            set_opt(&api, handle, "slang", slang);
        }

        let rc = unsafe { (api.mpv_initialize)(handle) };
        if rc < 0 {
            unsafe { (api.mpv_terminate_destroy)(handle) };
            return Err(format!("mpv_initialize() falhou com código {rc}."));
        }

        // Initialize OpenGL render context on the current eframe GL context
        let api_type = CString::new("opengl").unwrap();
        let mut gl_init = mpv_opengl_init_params {
            get_proc_address: gl_get_proc_address,
            get_proc_address_ctx: std::ptr::null_mut(),
        };
        let mut params = [
            mpv_render_param {
                param_type: MPV_RENDER_PARAM_API_TYPE,
                data: api_type.as_ptr() as *mut c_void,
            },
            mpv_render_param {
                param_type: MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
                data: (&mut gl_init as *mut mpv_opengl_init_params) as *mut c_void,
            },
            mpv_render_param {
                param_type: MPV_RENDER_PARAM_INVALID,
                data: std::ptr::null_mut(),
            },
        ];

        let mut render_ctx: *mut mpv_render_context = std::ptr::null_mut();
        let rrc = unsafe { (api.mpv_render_context_create)(&mut render_ctx, handle, params.as_mut_ptr()) };
        if rrc < 0 || render_ctx.is_null() {
            unsafe { (api.mpv_terminate_destroy)(handle) };
            return Err(format!(
                "mpv_render_context_create(opengl) falhou com código {rrc}."
            ));
        }

        let wakeup = Box::new(WakeupBridge {
            needs_render: AtomicBool::new(false),
            ctx: ctx.clone(),
        });
        let wakeup_ptr = Box::into_raw(wakeup);
        unsafe {
            (api.mpv_render_context_set_update_callback)(
                render_ctx,
                Some(on_mpv_render_update),
                wakeup_ptr as *mut c_void,
            );
        }

        let core = MpvCore {
            api,
            handle,
            render_ctx,
            wakeup_ptr,
            fbo: None,
            has_video_frame: false,
        };

        let engine = Self {
            core: Arc::new(Mutex::new(Some(core))),
            init_error: None,
            loaded_library_path: loaded_from.clone(),
        };
        engine.apply_settings(settings, false);
        let core_back = engine.core.lock().unwrap().take().unwrap();
        Ok((core_back, loaded_from))
    }

    pub fn apply_settings(&self, settings: &AppSettings, is_vod: bool) {
        let guard = self.core.lock().unwrap();
        let Some(c) = guard.as_ref() else {
            return;
        };
        set_prop(
            &c.api,
            c.handle,
            "hwdec",
            if settings.software_video_decode {
                "no"
            } else {
                "auto-safe"
            },
        );
        let buf_sec = (settings.buffer_ms as f64 / 1000.0).clamp(0.3, 15.0);
        set_prop(&c.api, c.handle, "cache-secs", &format!("{buf_sec:.1}"));
        set_prop(&c.api, c.handle, "volume", &format!("{:.0}", settings.volume.clamp(0.0, 150.0)));
        set_prop(&c.api, c.handle, "mute", if settings.muted { "yes" } else { "no" });
        apply_audio_norm_raw(&c.api, c.handle, settings.audio_norm);
        apply_vod_audio_raw(&c.api, c.handle, settings.vod_audio_mode, is_vod);
        apply_aspect_raw(&c.api, c.handle, settings.aspect_mode);
        apply_video_eq_raw(&c.api, c.handle, settings);

        let alang = mpv_alang_value(&settings.preferred_audio_lang);
        set_prop(&c.api, c.handle, "alang", alang);
        let slang = mpv_slang_value(&settings.preferred_subtitle_lang);
        set_prop(&c.api, c.handle, "slang", slang);
    }

    pub fn apply_video_eq(&self, settings: &AppSettings) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            apply_video_eq_raw(&c.api, c.handle, settings);
        }
    }

    pub fn start_recording(&self, output_path: &Path) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            set_prop(&c.api, c.handle, "stream-record", &output_path.to_string_lossy());
        }
    }

    pub fn stop_recording(&self) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            set_prop(&c.api, c.handle, "stream-record", "");
        }
    }

    pub fn save_screenshot(&self, output_path: &Path) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            let p = output_path.to_string_lossy().into_owned();
            run_command_async(&c.api, c.handle, &["screenshot-to-file", &p, "subtitles"]);
        }
    }

    pub fn load_url(&self, url: &str, start_pos_ms: i64, is_vod: bool, settings: &AppSettings) {
        let mut guard = self.core.lock().unwrap();
        let Some(c) = guard.as_mut() else {
            return;
        };
        c.has_video_frame = false;
        set_prop(&c.api, c.handle, "stream-record", "");
        apply_vod_audio_raw(&c.api, c.handle, settings.vod_audio_mode, is_vod);
        apply_audio_norm_raw(&c.api, c.handle, settings.audio_norm);
        apply_aspect_raw(&c.api, c.handle, settings.aspect_mode);
        apply_video_eq_raw(&c.api, c.handle, settings);
        set_prop(&c.api, c.handle, "pause", "no");
        set_prop(&c.api, c.handle, "speed", "1.0");
        set_prop(&c.api, c.handle, "audio-delay", "0");
        set_prop(&c.api, c.handle, "sub-delay", "0");

        if start_pos_ms > 5_000 {
            let sec = start_pos_ms as f64 / 1000.0;
            set_prop(&c.api, c.handle, "start", &format!("{sec:.1}"));
        } else {
            set_prop(&c.api, c.handle, "start", "none");
        }

        run_command_async(&c.api, c.handle, &["loadfile", url, "replace"]);
    }

    pub fn stop(&self) {
        let mut guard = self.core.lock().unwrap();
        let Some(c) = guard.as_mut() else {
            return;
        };
        c.has_video_frame = false;
        set_prop(&c.api, c.handle, "stream-record", "");
        run_command_async(&c.api, c.handle, &["stop"]);
    }

    pub fn toggle_pause(&self) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            run_command(&c.api, c.handle, &["cycle", "pause"]);
        }
    }

    pub fn set_paused(&self, paused: bool) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            set_prop(&c.api, c.handle, "pause", if paused { "yes" } else { "no" });
        }
    }

    pub fn seek_relative_sec(&self, delta_sec: f64) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            let s = format!("{delta_sec:.1}");
            run_command(&c.api, c.handle, &["seek", &s, "relative"]);
        }
    }

    pub fn seek_absolute_ms(&self, pos_ms: i64) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            let s = format!("{:.2}", (pos_ms.max(0) as f64) / 1000.0);
            run_command(&c.api, c.handle, &["seek", &s, "absolute"]);
        }
    }

    pub fn set_volume(&self, vol: f32) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            set_prop(&c.api, c.handle, "volume", &format!("{:.0}", vol.clamp(0.0, 150.0)));
        }
    }

    pub fn set_muted(&self, muted: bool) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            set_prop(&c.api, c.handle, "mute", if muted { "yes" } else { "no" });
        }
    }

    pub fn set_speed(&self, rate: f64) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            set_prop(&c.api, c.handle, "speed", &format!("{:.2}", rate.clamp(0.5, 2.5)));
        }
    }

    pub fn set_audio_norm(&self, mode: AudioNormMode) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            apply_audio_norm_raw(&c.api, c.handle, mode);
        }
    }

    pub fn set_aspect_mode(&self, mode: AspectMode) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            apply_aspect_raw(&c.api, c.handle, mode);
        }
    }

    pub fn adjust_audio_delay(&self, delta_sec: f64) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            let cur = get_prop_f64(&c.api, c.handle, "audio-delay").unwrap_or(0.0);
            set_prop(&c.api, c.handle, "audio-delay", &format!("{:.2}", cur + delta_sec));
        }
    }

    pub fn reset_audio_delay(&self) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            set_prop(&c.api, c.handle, "audio-delay", "0");
        }
    }

    pub fn adjust_sub_delay(&self, delta_sec: f64) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            let cur = get_prop_f64(&c.api, c.handle, "sub-delay").unwrap_or(0.0);
            set_prop(&c.api, c.handle, "sub-delay", &format!("{:.2}", cur + delta_sec));
        }
    }

    pub fn reset_sub_delay(&self) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            set_prop(&c.api, c.handle, "sub-delay", "0");
        }
    }

    pub fn set_audio_track(&self, id: i64) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            set_prop(&c.api, c.handle, "aid", &id.to_string());
        }
    }

    pub fn set_subtitle_track(&self, id: Option<i64>) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            match id {
                Some(sid) => set_prop(&c.api, c.handle, "sid", &sid.to_string()),
                None => set_prop(&c.api, c.handle, "sid", "no"),
            }
        }
    }

    pub fn add_external_subtitle(&self, path: &str) {
        let guard = self.core.lock().unwrap();
        if let Some(c) = guard.as_ref() {
            run_command(&c.api, c.handle, &["sub-add", path, "select"]);
        }
    }

    pub fn list_tracks(&self) -> Vec<MediaTrack> {
        let guard = self.core.lock().unwrap();
        let Some(c) = guard.as_ref() else {
            return Vec::new();
        };
        let Some(raw) = get_prop_string(&c.api, c.handle, "track-list") else {
            return Vec::new();
        };
        let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&raw) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for item in arr {
            let id = item.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            let track_type = item
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if id <= 0 || track_type.is_empty() {
                continue;
            }
            out.push(MediaTrack {
                id,
                track_type,
                title: item
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                lang: item
                    .get("lang")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                codec: item
                    .get("codec")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                selected: item
                    .get("selected")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                forced: item
                    .get("forced")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                external: item
                    .get("external")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            });
        }
        out
    }

    pub fn poll_events(&self) -> Vec<PlayerEvent> {
        let guard = self.core.lock().unwrap();
        let Some(c) = guard.as_ref() else {
            return Vec::new();
        };
        let mut events = Vec::new();
        for _ in 0..32 {
            let ev_ptr = unsafe { (c.api.mpv_wait_event)(c.handle, 0.0) };
            if ev_ptr.is_null() {
                break;
            }
            let ev = unsafe { &*ev_ptr };
            match ev.event_id {
                MPV_EVENT_NONE => break,
                MPV_EVENT_FILE_LOADED => events.push(PlayerEvent::FileLoaded),
                MPV_EVENT_PLAYBACK_RESTART => events.push(PlayerEvent::PlaybackRestart),
                MPV_EVENT_END_FILE => {
                    let (eof, err) = if !ev.data.is_null() {
                        let ef = unsafe { &*(ev.data as *const mpv_event_end_file) };
                        (
                            ef.reason == MPV_END_FILE_REASON_EOF,
                            ef.reason == MPV_END_FILE_REASON_ERROR || ef.error < 0,
                        )
                    } else {
                        (false, false)
                    };
                    events.push(PlayerEvent::EndFile { eof, error: err });
                }
                _ => {}
            }
        }
        events
    }

    pub fn poll_stats(&self) -> PlaybackStats {
        let guard = self.core.lock().unwrap();
        let Some(c) = guard.as_ref() else {
            return PlaybackStats::default();
        };
        let idle = get_prop_string(&c.api, c.handle, "idle-active")
            .map(|s| s == "yes")
            .unwrap_or(true);
        let paused = get_prop_string(&c.api, c.handle, "pause")
            .map(|s| s == "yes")
            .unwrap_or(false);
        let buffering = get_prop_string(&c.api, c.handle, "paused-for-cache")
            .map(|s| s == "yes")
            .unwrap_or(false);
        let pos_sec = get_prop_f64(&c.api, c.handle, "time-pos").unwrap_or(0.0);
        let dur_sec = get_prop_f64(&c.api, c.handle, "duration").unwrap_or(0.0);
        let width = get_prop_f64(&c.api, c.handle, "video-params/w").unwrap_or(0.0) as i64;
        let height = get_prop_f64(&c.api, c.handle, "video-params/h").unwrap_or(0.0) as i64;
        let fps = get_prop_f64(&c.api, c.handle, "estimated-vf-fps")
            .or_else(|| get_prop_f64(&c.api, c.handle, "container-fps"))
            .unwrap_or(0.0);
        let vbitrate = get_prop_f64(&c.api, c.handle, "video-bitrate").unwrap_or(0.0);
        let abitrate = get_prop_f64(&c.api, c.handle, "audio-bitrate").unwrap_or(0.0);

        PlaybackStats {
            playing: !idle && !paused,
            paused,
            buffering,
            position_ms: (pos_sec * 1000.0).max(0.0) as i64,
            duration_ms: (dur_sec * 1000.0).max(0.0) as i64,
            width,
            height,
            fps,
            video_codec: get_prop_string(&c.api, c.handle, "video-codec").unwrap_or_default(),
            audio_codec: get_prop_string(&c.api, c.handle, "audio-codec-name").unwrap_or_default(),
            audio_channels: get_prop_string(&c.api, c.handle, "audio-params/channels")
                .unwrap_or_default(),
            bitrate_kbps: ((vbitrate + abitrate) / 1000.0) as i64,
            hwdec_current: get_prop_string(&c.api, c.handle, "hwdec-current")
                .unwrap_or_else(|| "sw".to_string()),
            cache_sec: get_prop_f64(&c.api, c.handle, "demuxer-cache-duration").unwrap_or(0.0),
            speed: get_prop_f64(&c.api, c.handle, "speed").unwrap_or(1.0),
            audio_delay_sec: get_prop_f64(&c.api, c.handle, "audio-delay").unwrap_or(0.0),
            sub_delay_sec: get_prop_f64(&c.api, c.handle, "sub-delay").unwrap_or(0.0),
        }
    }

    /// Renders `libmpv` directly into an offscreen OpenGL FBO and blits it into the target `egui`
    /// rect, preserving `eframe`'s FBO/scissor state so translucent HUDs draw cleanly on top.
    pub fn paint_video_in_rect(&self, ui: &mut egui::Ui, rect: egui::Rect) {
        let core = Arc::clone(&self.core);
        let cb = egui_glow::CallbackFn::new(move |info, painter| {
            let gl = painter.gl();
            let mut guard = core.lock().unwrap();
            let Some(c) = guard.as_mut() else {
                return;
            };

            let vp = info.viewport_in_pixels();
            let w = vp.width_px.max(2);
            let h = vp.height_px.max(2);

            unsafe {
                let prev_draw_fbo = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING);
                let prev_read_fbo = gl.get_parameter_i32(glow::READ_FRAMEBUFFER_BINDING);

                // Lazily allocate/resize offscreen FBO matching the physical video rect
                let needs_alloc = match &c.fbo {
                    Some(t) => t.width != w || t.height != h,
                    None => true,
                };
                if needs_alloc {
                    if let Some(old) = c.fbo.take() {
                        gl.delete_framebuffer(old.fbo);
                        gl.delete_texture(old.tex);
                    }
                    if let (Ok(fbo), Ok(tex)) = (gl.create_framebuffer(), gl.create_texture()) {
                        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                        gl.tex_image_2d(
                            glow::TEXTURE_2D,
                            0,
                            glow::RGBA8 as i32,
                            w,
                            h,
                            0,
                            glow::RGBA,
                            glow::UNSIGNED_BYTE,
                            None,
                        );
                        gl.tex_parameter_i32(
                            glow::TEXTURE_2D,
                            glow::TEXTURE_MIN_FILTER,
                            glow::LINEAR as i32,
                        );
                        gl.tex_parameter_i32(
                            glow::TEXTURE_2D,
                            glow::TEXTURE_MAG_FILTER,
                            glow::LINEAR as i32,
                        );
                        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
                        gl.framebuffer_texture_2d(
                            glow::FRAMEBUFFER,
                            glow::COLOR_ATTACHMENT0,
                            glow::TEXTURE_2D,
                            Some(tex),
                            0,
                        );
                        gl.clear_color(0.0, 0.0, 0.0, 1.0);
                        gl.clear(glow::COLOR_BUFFER_BIT);
                        c.fbo = Some(GlFboTarget {
                            fbo,
                            tex,
                            width: w,
                            height: h,
                        });
                    }
                }

                let Some(target) = c.fbo.as_ref() else {
                    restore_fbos(gl, prev_draw_fbo, prev_read_fbo);
                    return;
                };

                let wakeup = &*(c.wakeup_ptr as *const WakeupBridge);
                let flag_dirty = wakeup.needs_render.swap(false, Ordering::AcqRel);
                let mpv_flags = (c.api.mpv_render_context_update)(c.render_ctx);
                if flag_dirty || (mpv_flags & MPV_RENDER_UPDATE_FRAME) != 0 || needs_alloc || !c.has_video_frame {
                    let mut fbo_param = mpv_opengl_fbo {
                        fbo: target.fbo.0.get() as c_int,
                        w,
                        h,
                        internal_format: glow::RGBA8 as c_int,
                    };
                    // OpenGL FBO origin is bottom-left while libmpv outputs top-to-bottom -> flip_y = 1!
                    let mut flip_y: c_int = 1;
                    let mut block_target: c_int = 0;
                    let mut params = [
                        mpv_render_param {
                            param_type: MPV_RENDER_PARAM_OPENGL_FBO,
                            data: (&mut fbo_param as *mut mpv_opengl_fbo) as *mut c_void,
                        },
                        mpv_render_param {
                            param_type: MPV_RENDER_PARAM_FLIP_Y,
                            data: (&mut flip_y as *mut c_int) as *mut c_void,
                        },
                        mpv_render_param {
                            param_type: MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME,
                            data: (&mut block_target as *mut c_int) as *mut c_void,
                        },
                        mpv_render_param {
                            param_type: MPV_RENDER_PARAM_INVALID,
                            data: std::ptr::null_mut(),
                        },
                    ];
                    if (c.api.mpv_render_context_render)(c.render_ctx, params.as_mut_ptr()) >= 0 {
                        c.has_video_frame = true;
                        (c.api.mpv_render_context_report_swap)(c.render_ctx);
                    }
                }

                // Blit offscreen FBO into eframe's draw framebuffer clipped to egui clip rect
                let clip = info.clip_rect_in_pixels();
                let draw_fbo = i32_to_fbo(prev_draw_fbo);
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(target.fbo));
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, draw_fbo);
                gl.enable(glow::SCISSOR_TEST);
                gl.scissor(clip.left_px, clip.from_bottom_px, clip.width_px, clip.height_px);
                gl.blit_framebuffer(
                    0,
                    0,
                    target.width,
                    target.height,
                    vp.left_px,
                    vp.from_bottom_px,
                    vp.left_px + vp.width_px,
                    vp.from_bottom_px + vp.height_px,
                    glow::COLOR_BUFFER_BIT,
                    glow::LINEAR,
                );

                restore_fbos(gl, prev_draw_fbo, prev_read_fbo);
            }
        });

        ui.painter()
            .add(egui::PaintCallback {
                rect,
                callback: Arc::new(cb),
            });
    }

    pub fn shutdown(&self, gl: Option<&glow::Context>) {
        let mut guard = self.core.lock().unwrap();
        if let Some(mut c) = guard.take() {
            unsafe {
                (c.api.mpv_render_context_set_update_callback)(c.render_ctx, None, std::ptr::null_mut());
                (c.api.mpv_render_context_free)(c.render_ctx);
                if let (Some(gl), Some(target)) = (gl, c.fbo.take()) {
                    gl.delete_framebuffer(target.fbo);
                    gl.delete_texture(target.tex);
                }
                (c.api.mpv_terminate_destroy)(c.handle);
                if !c.wakeup_ptr.is_null() {
                    let _ = Box::from_raw(c.wakeup_ptr);
                }
            }
        }
    }
}

fn i32_to_fbo(raw: i32) -> Option<glow::Framebuffer> {
    if raw > 0 {
        NonZeroU32::new(raw as u32).map(glow::NativeFramebuffer)
    } else {
        None
    }
}

unsafe fn restore_fbos(gl: &glow::Context, draw_fbo: i32, read_fbo: i32) {
    gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, i32_to_fbo(draw_fbo));
    gl.bind_framebuffer(glow::READ_FRAMEBUFFER, i32_to_fbo(read_fbo));
}

fn apply_audio_norm_raw(api: &MpvApi, handle: *mut mpv_handle, mode: AudioNormMode) {
    set_prop(api, handle, "af", mode.mpv_af_filter());
}

fn apply_video_eq_raw(api: &MpvApi, handle: *mut mpv_handle, settings: &AppSettings) {
    set_prop(
        api,
        handle,
        "deinterlace",
        if settings.deinterlace { "yes" } else { "no" },
    );
    set_prop(api, handle, "brightness", &settings.brightness.clamp(-50, 50).to_string());
    set_prop(api, handle, "contrast", &settings.contrast.clamp(-50, 50).to_string());
    set_prop(api, handle, "saturation", &settings.saturation.clamp(-50, 50).to_string());
    set_prop(api, handle, "sharpen", &format!("{:.2}", settings.sharpen.clamp(0.0, 1.5)));
}

fn apply_vod_audio_raw(api: &MpvApi, handle: *mut mpv_handle, mode: VodAudioMode, is_vod: bool) {
    if !is_vod {
        set_prop(api, handle, "audio-spdif", "");
        set_prop(api, handle, "audio-channels", "auto-safe");
        return;
    }
    match mode {
        VodAudioMode::Auto => {
            set_prop(api, handle, "audio-spdif", "");
            set_prop(api, handle, "audio-channels", "auto-safe");
        }
        VodAudioMode::StereoPcm => {
            set_prop(api, handle, "audio-spdif", "");
            set_prop(api, handle, "audio-channels", "stereo");
        }
        VodAudioMode::HdmiPassthrough => {
            set_prop(api, handle, "audio-channels", "auto");
            set_prop(api, handle, "audio-spdif", "ac3,eac3,dts,dts-hd,truehd");
        }
    }
}

fn apply_aspect_raw(api: &MpvApi, handle: *mut mpv_handle, mode: AspectMode) {
    match mode {
        AspectMode::Fit => {
            set_prop(api, handle, "keepaspect", "yes");
            set_prop(api, handle, "video-aspect-override", "-1");
            set_prop(api, handle, "panscan", "0.0");
            set_prop(api, handle, "video-zoom", "0.0");
        }
        AspectMode::Fill => {
            set_prop(api, handle, "keepaspect", "yes");
            set_prop(api, handle, "video-aspect-override", "-1");
            set_prop(api, handle, "panscan", "1.0");
            set_prop(api, handle, "video-zoom", "0.0");
        }
        AspectMode::Stretch16x9 => {
            set_prop(api, handle, "keepaspect", "no");
            set_prop(api, handle, "video-aspect-override", "16:9");
            set_prop(api, handle, "panscan", "0.0");
            set_prop(api, handle, "video-zoom", "0.0");
        }
        AspectMode::Ratio4x3 => {
            set_prop(api, handle, "keepaspect", "yes");
            set_prop(api, handle, "video-aspect-override", "4:3");
            set_prop(api, handle, "panscan", "0.0");
            set_prop(api, handle, "video-zoom", "0.0");
        }
        AspectMode::Zoom115 => {
            set_prop(api, handle, "keepaspect", "yes");
            set_prop(api, handle, "video-aspect-override", "-1");
            set_prop(api, handle, "panscan", "0.0");
            set_prop(api, handle, "video-zoom", "0.20");
        }
    }
}

fn set_opt(api: &MpvApi, handle: *mut mpv_handle, name: &str, val: &str) {
    if let (Ok(n), Ok(v)) = (CString::new(name), CString::new(val)) {
        unsafe {
            (api.mpv_set_option_string)(handle, n.as_ptr(), v.as_ptr());
        }
    }
}

fn set_prop(api: &MpvApi, handle: *mut mpv_handle, name: &str, val: &str) {
    if let (Ok(n), Ok(v)) = (CString::new(name), CString::new(val)) {
        unsafe {
            (api.mpv_set_property_string)(handle, n.as_ptr(), v.as_ptr());
        }
    }
}

fn get_prop_string(api: &MpvApi, handle: *mut mpv_handle, name: &str) -> Option<String> {
    let n = CString::new(name).ok()?;
    let ptr = unsafe { (api.mpv_get_property_string)(handle, n.as_ptr()) };
    if ptr.is_null() {
        return None;
    }
    let out = unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned();
    unsafe { (api.mpv_free)(ptr as *mut c_void) };
    Some(out)
}

fn get_prop_f64(api: &MpvApi, handle: *mut mpv_handle, name: &str) -> Option<f64> {
    get_prop_string(api, handle, name)?.trim().parse::<f64>().ok()
}

fn run_command(api: &MpvApi, handle: *mut mpv_handle, args: &[&str]) {
    let cstrings: Vec<CString> = args
        .iter()
        .filter_map(|a| CString::new(*a).ok())
        .collect();
    let mut ptrs: Vec<*const std::ffi::c_char> = cstrings.iter().map(|s| s.as_ptr()).collect();
    ptrs.push(std::ptr::null());
    unsafe {
        (api.mpv_command)(handle, ptrs.as_ptr());
    }
}

fn run_command_async(api: &MpvApi, handle: *mut mpv_handle, args: &[&str]) {
    let cstrings: Vec<CString> = args
        .iter()
        .filter_map(|a| CString::new(*a).ok())
        .collect();
    let mut ptrs: Vec<*const std::ffi::c_char> = cstrings.iter().map(|s| s.as_ptr()).collect();
    ptrs.push(std::ptr::null());
    unsafe {
        (api.mpv_command_async)(handle, 0, ptrs.as_ptr());
    }
}
