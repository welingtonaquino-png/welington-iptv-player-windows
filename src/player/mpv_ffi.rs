#![allow(non_camel_case_types)]

use libloading::Library;
use std::ffi::{c_char, c_double, c_int, c_void, CStr};
use std::path::Path;
use std::sync::OnceLock;

pub enum mpv_handle {}
pub enum mpv_render_context {}

pub const MPV_EVENT_NONE: c_int = 0;
pub const MPV_EVENT_SHUTDOWN: c_int = 1;
pub const MPV_EVENT_START_FILE: c_int = 6;
pub const MPV_EVENT_END_FILE: c_int = 7;
pub const MPV_EVENT_FILE_LOADED: c_int = 8;
pub const MPV_EVENT_PLAYBACK_RESTART: c_int = 21;

pub const MPV_END_FILE_REASON_EOF: c_int = 0;
pub const MPV_END_FILE_REASON_STOP: c_int = 2;
pub const MPV_END_FILE_REASON_QUIT: c_int = 3;
pub const MPV_END_FILE_REASON_ERROR: c_int = 4;

pub const MPV_RENDER_PARAM_INVALID: c_int = 0;
pub const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
pub const MPV_RENDER_PARAM_OPENGL_INIT_PARAMS: c_int = 2;
pub const MPV_RENDER_PARAM_OPENGL_FBO: c_int = 3;
pub const MPV_RENDER_PARAM_FLIP_Y: c_int = 4;
pub const MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME: c_int = 7;

pub const MPV_RENDER_UPDATE_FRAME: u64 = 1;

#[repr(C)]
pub struct mpv_event {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct mpv_event_end_file {
    pub reason: c_int,
    pub error: c_int,
}

#[repr(C)]
pub struct mpv_render_param {
    pub param_type: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct mpv_opengl_init_params {
    pub get_proc_address: extern "C" fn(ctx: *mut c_void, name: *const c_char) -> *mut c_void,
    pub get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
pub struct mpv_opengl_fbo {
    pub fbo: c_int,
    pub w: c_int,
    pub h: c_int,
    pub internal_format: c_int,
}

pub type FnMpvCreate = unsafe extern "C" fn() -> *mut mpv_handle;
pub type FnMpvInitialize = unsafe extern "C" fn(*mut mpv_handle) -> c_int;
pub type FnMpvTerminateDestroy = unsafe extern "C" fn(*mut mpv_handle);
pub type FnMpvSetOptionString =
    unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int;
pub type FnMpvSetPropertyString =
    unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int;
pub type FnMpvGetPropertyString =
    unsafe extern "C" fn(*mut mpv_handle, *const c_char) -> *mut c_char;
pub type FnMpvFree = unsafe extern "C" fn(*mut c_void);
pub type FnMpvCommand = unsafe extern "C" fn(*mut mpv_handle, *const *const c_char) -> c_int;
pub type FnMpvCommandAsync =
    unsafe extern "C" fn(*mut mpv_handle, u64, *const *const c_char) -> c_int;
pub type FnMpvWaitEvent = unsafe extern "C" fn(*mut mpv_handle, c_double) -> *const mpv_event;
pub type FnMpvRenderContextCreate = unsafe extern "C" fn(
    *mut *mut mpv_render_context,
    *mut mpv_handle,
    *mut mpv_render_param,
) -> c_int;
pub type FnMpvRenderContextSetUpdateCallback = unsafe extern "C" fn(
    *mut mpv_render_context,
    Option<extern "C" fn(*mut c_void)>,
    *mut c_void,
);
pub type FnMpvRenderContextUpdate = unsafe extern "C" fn(*mut mpv_render_context) -> u64;
pub type FnMpvRenderContextRender =
    unsafe extern "C" fn(*mut mpv_render_context, *mut mpv_render_param) -> c_int;
pub type FnMpvRenderContextReportSwap = unsafe extern "C" fn(*mut mpv_render_context);
pub type FnMpvRenderContextFree = unsafe extern "C" fn(*mut mpv_render_context);

/// Dynamically loaded `libmpv` API table (supports portable `libmpv-2.dll` next to `.exe`
/// as well as system `libmpv.so.2` on Linux).
pub struct MpvApi {
    _lib: Library,
    pub loaded_from: String,
    pub mpv_create: FnMpvCreate,
    pub mpv_initialize: FnMpvInitialize,
    pub mpv_terminate_destroy: FnMpvTerminateDestroy,
    pub mpv_set_option_string: FnMpvSetOptionString,
    pub mpv_set_property_string: FnMpvSetPropertyString,
    pub mpv_get_property_string: FnMpvGetPropertyString,
    pub mpv_free: FnMpvFree,
    pub mpv_command: FnMpvCommand,
    pub mpv_command_async: FnMpvCommandAsync,
    pub mpv_wait_event: FnMpvWaitEvent,
    pub mpv_render_context_create: FnMpvRenderContextCreate,
    pub mpv_render_context_set_update_callback: FnMpvRenderContextSetUpdateCallback,
    pub mpv_render_context_update: FnMpvRenderContextUpdate,
    pub mpv_render_context_render: FnMpvRenderContextRender,
    pub mpv_render_context_report_swap: FnMpvRenderContextReportSwap,
    pub mpv_render_context_free: FnMpvRenderContextFree,
}

unsafe impl Send for MpvApi {}
unsafe impl Sync for MpvApi {}

impl MpvApi {
    pub fn load(exe_dir: &Path) -> Result<Self, String> {
        let mut candidates: Vec<String> = Vec::new();
        #[cfg(windows)]
        {
            for name in ["libmpv-2.dll", "mpv-2.dll", "mpv-1.dll"] {
                let p = exe_dir.join(name);
                if p.exists() {
                    candidates.push(p.to_string_lossy().into_owned());
                }
            }
            candidates.push("libmpv-2.dll".to_string());
            candidates.push("mpv-2.dll".to_string());
            candidates.push("mpv-1.dll".to_string());
        }
        #[cfg(not(windows))]
        {
            for name in ["libmpv.so.2", "libmpv.so.1", "libmpv.so"] {
                let p = exe_dir.join(name);
                if p.exists() {
                    candidates.push(p.to_string_lossy().into_owned());
                }
            }
            candidates.push("libmpv.so.2".to_string());
            candidates.push("libmpv.so.1".to_string());
            candidates.push("libmpv.so".to_string());
        }

        let mut last_err = String::new();
        for cand in candidates {
            let lib = unsafe { Library::new(&cand) };
            match lib {
                Ok(lib) => {
                    let api = unsafe { Self::from_library(lib, cand)? };
                    return Ok(api);
                }
                Err(e) => last_err = format!("{cand}: {e}"),
            }
        }
        Err(format!(
            "Motor de vídeo libmpv não encontrado ({last_err}). Coloque libmpv-2.dll na mesma pasta de WelingtonIPTV.exe."
        ))
    }

    unsafe fn from_library(lib: Library, loaded_from: String) -> Result<Self, String> {
        macro_rules! sym {
            ($name:literal, $ty:ty) => {{
                let s: libloading::Symbol<$ty> = lib
                    .get($name)
                    .map_err(|e| format!("Símbolo ausente em libmpv: {e}"))?;
                *s
            }};
        }

        let mpv_create = sym!(b"mpv_create\0", FnMpvCreate);
        let mpv_initialize = sym!(b"mpv_initialize\0", FnMpvInitialize);
        let mpv_terminate_destroy = sym!(b"mpv_terminate_destroy\0", FnMpvTerminateDestroy);
        let mpv_set_option_string = sym!(b"mpv_set_option_string\0", FnMpvSetOptionString);
        let mpv_set_property_string = sym!(b"mpv_set_property_string\0", FnMpvSetPropertyString);
        let mpv_get_property_string = sym!(b"mpv_get_property_string\0", FnMpvGetPropertyString);
        let mpv_free = sym!(b"mpv_free\0", FnMpvFree);
        let mpv_command = sym!(b"mpv_command\0", FnMpvCommand);
        let mpv_command_async = sym!(b"mpv_command_async\0", FnMpvCommandAsync);
        let mpv_wait_event = sym!(b"mpv_wait_event\0", FnMpvWaitEvent);
        let mpv_render_context_create =
            sym!(b"mpv_render_context_create\0", FnMpvRenderContextCreate);
        let mpv_render_context_set_update_callback = sym!(
            b"mpv_render_context_set_update_callback\0",
            FnMpvRenderContextSetUpdateCallback
        );
        let mpv_render_context_update =
            sym!(b"mpv_render_context_update\0", FnMpvRenderContextUpdate);
        let mpv_render_context_render =
            sym!(b"mpv_render_context_render\0", FnMpvRenderContextRender);
        let mpv_render_context_report_swap = sym!(
            b"mpv_render_context_report_swap\0",
            FnMpvRenderContextReportSwap
        );
        let mpv_render_context_free = sym!(b"mpv_render_context_free\0", FnMpvRenderContextFree);

        Ok(Self {
            _lib: lib,
            loaded_from,
            mpv_create,
            mpv_initialize,
            mpv_terminate_destroy,
            mpv_set_option_string,
            mpv_set_property_string,
            mpv_get_property_string,
            mpv_free,
            mpv_command,
            mpv_command_async,
            mpv_wait_event,
            mpv_render_context_create,
            mpv_render_context_set_update_callback,
            mpv_render_context_update,
            mpv_render_context_render,
            mpv_render_context_report_swap,
            mpv_render_context_free,
        })
    }
}

/// Cross-platform OpenGL symbol lookup for `mpv_opengl_init_params`.
/// On Windows, checks `wglGetProcAddress` first and falls back to `opengl32.dll`
/// (required for OpenGL 1.1 core functions like `glGetString`/`glViewport`).
pub extern "C" fn gl_get_proc_address(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    if name.is_null() {
        return std::ptr::null_mut();
    }

    #[cfg(windows)]
    {
        type WglGetProc = unsafe extern "system" fn(*const c_char) -> *mut c_void;
        struct WinGl {
            lib: Library,
            wgl_get_proc: Option<WglGetProc>,
        }
        unsafe impl Send for WinGl {}
        unsafe impl Sync for WinGl {}

        static WIN_GL: OnceLock<Option<WinGl>> = OnceLock::new();
        let entry = WIN_GL.get_or_init(|| {
            let lib = unsafe { Library::new("opengl32.dll").ok()? };
            let wgl_get_proc = unsafe {
                lib.get::<WglGetProc>(b"wglGetProcAddress\0")
                    .ok()
                    .map(|s| *s)
            };
            Some(WinGl { lib, wgl_get_proc })
        });
        if let Some(gl) = entry {
            if let Some(wgl) = gl.wgl_get_proc {
                let p = unsafe { wgl(name) };
                let addr = p as usize;
                if addr != 0 && addr != 1 && addr != 2 && addr != 3 && addr != usize::MAX {
                    return p;
                }
            }
            if let Ok(cstr) = unsafe { CStr::from_ptr(name) }.to_str() {
                let mut sym_name = cstr.as_bytes().to_vec();
                sym_name.push(0);
                if let Ok(sym) = unsafe { gl.lib.get::<*mut c_void>(&sym_name) } {
                    return unsafe { sym.into_raw().as_raw_ptr() };
                }
            }
        }
        std::ptr::null_mut()
    }

    #[cfg(not(windows))]
    {
        type GlxGetProc = unsafe extern "C" fn(*const c_char) -> *mut c_void;
        struct UnixGl {
            _lib: Library,
            getter: Option<GlxGetProc>,
        }
        unsafe impl Send for UnixGl {}
        unsafe impl Sync for UnixGl {}

        static UNIX_GL: OnceLock<Option<UnixGl>> = OnceLock::new();
        let entry = UNIX_GL.get_or_init(|| {
            for lib_name in ["libGL.so.1", "libGL.so", "libEGL.so.1"] {
                if let Ok(lib) = unsafe { Library::new(lib_name) } {
                    let getter = unsafe {
                        lib.get::<GlxGetProc>(b"glXGetProcAddressARB\0")
                            .or_else(|_| lib.get::<GlxGetProc>(b"glXGetProcAddress\0"))
                            .or_else(|_| lib.get::<GlxGetProc>(b"eglGetProcAddress\0"))
                            .ok()
                            .map(|s| *s)
                    };
                    return Some(UnixGl { _lib: lib, getter });
                }
            }
            None
        });
        if let Some(gl) = entry {
            if let Some(get_fn) = gl.getter {
                return unsafe { get_fn(name) };
            }
        }
        let _ = unsafe { CStr::from_ptr(name) };
        std::ptr::null_mut()
    }
}
