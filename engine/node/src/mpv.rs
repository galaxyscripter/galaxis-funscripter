//! Minimal libmpv client binding, loaded at runtime with `libloading`.
//!
//! Loading at runtime (instead of linking) means the engine still loads when libmpv is
//! missing, and lets a packaged app point at its own bundled copy later.
//! Only the handful of calls the player needs are bound.

// A few calls (string properties, reading properties back) are for later phases (VR filters).
#![allow(dead_code)]

use libloading::Library;
use std::ffi::{c_char, c_double, c_int, c_void, CStr, CString};
use std::sync::OnceLock;

pub const FORMAT_STRING: c_int = 1;
pub const FORMAT_FLAG: c_int = 3;
pub const FORMAT_DOUBLE: c_int = 5;

pub const EVENT_NONE: c_int = 0;
pub const EVENT_SHUTDOWN: c_int = 1;
pub const EVENT_LOG_MESSAGE: c_int = 2;
pub const EVENT_END_FILE: c_int = 7;
pub const EVENT_FILE_LOADED: c_int = 8;
pub const EVENT_SEEK: c_int = 20;
pub const EVENT_PLAYBACK_RESTART: c_int = 21;
pub const EVENT_PROPERTY_CHANGE: c_int = 22;

#[repr(C)]
pub struct Event {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct EventProperty {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct EventLogMessage {
    pub prefix: *const c_char,
    pub level: *const c_char,
    pub text: *const c_char,
    pub log_level: c_int,
}

#[repr(C)]
pub struct EventEndFile {
    pub reason: c_int,
    pub error: c_int,
}

type Handle = *mut c_void;

struct Api {
    _lib: Library,
    create: unsafe extern "C" fn() -> Handle,
    initialize: unsafe extern "C" fn(Handle) -> c_int,
    terminate_destroy: unsafe extern "C" fn(Handle),
    set_option_string: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    set_property_string: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    set_property: unsafe extern "C" fn(Handle, *const c_char, c_int, *mut c_void) -> c_int,
    get_property: unsafe extern "C" fn(Handle, *const c_char, c_int, *mut c_void) -> c_int,
    command: unsafe extern "C" fn(Handle, *mut *const c_char) -> c_int,
    observe_property: unsafe extern "C" fn(Handle, u64, *const c_char, c_int) -> c_int,
    request_log_messages: unsafe extern "C" fn(Handle, *const c_char) -> c_int,
    wait_event: unsafe extern "C" fn(Handle, c_double) -> *mut Event,
    wakeup: unsafe extern "C" fn(Handle),
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    render_context_create:
        unsafe extern "C" fn(*mut *mut c_void, Handle, *mut RenderParam) -> c_int,
    render_context_render: unsafe extern "C" fn(*mut c_void, *mut RenderParam) -> c_int,
    render_context_update: unsafe extern "C" fn(*mut c_void) -> u64,
    render_context_report_swap: unsafe extern "C" fn(*mut c_void),
    render_context_free: unsafe extern "C" fn(*mut c_void),
}

// Render API (render.h / render_gl.h): mpv draws frames into our OpenGL framebuffer.
pub const RENDER_PARAM_INVALID: c_int = 0;
pub const RENDER_PARAM_API_TYPE: c_int = 1;
pub const RENDER_PARAM_OPENGL_INIT_PARAMS: c_int = 2;
pub const RENDER_PARAM_OPENGL_FBO: c_int = 3;
pub const RENDER_PARAM_FLIP_Y: c_int = 4;
pub const RENDER_UPDATE_FRAME: u64 = 1;

#[repr(C)]
pub struct RenderParam {
    pub kind: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct OpenGlInitParams {
    pub get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    pub get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
pub struct OpenGlFbo {
    pub fbo: c_int,
    pub w: c_int,
    pub h: c_int,
    pub internal_format: c_int,
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();

/// Where to look for libmpv, first match wins. `GALAXY_LIBMPV` overrides everything.
fn candidates() -> Vec<String> {
    let mut v = Vec::new();
    if let Ok(p) = std::env::var("GALAXY_LIBMPV") {
        // The app's own and no other.
        if std::env::var("GALAXY_MEDIA_ONLY").is_ok() {
            return vec![p];
        }
        v.push(p);
    }
    if cfg!(target_os = "macos") {
        v.push("/opt/homebrew/lib/libmpv.2.dylib".into());
        v.push("/usr/local/lib/libmpv.2.dylib".into());
        v.push("libmpv.2.dylib".into());
    } else if cfg!(target_os = "windows") {
        v.push("libmpv-2.dll".into());
        v.push("mpv-2.dll".into());
    } else {
        v.push("libmpv.so.2".into());
        v.push("libmpv.so".into());
    }
    v
}

fn load() -> Result<Api, String> {
    let mut tried = Vec::new();
    for path in candidates() {
        // SAFETY: loading a well-known shared library; its initialisers are libmpv's own.
        match unsafe { Library::new(&path) } {
            Ok(lib) => unsafe {
                macro_rules! sym {
                    ($name:literal) => {
                        *lib.get(concat!($name, "\0").as_bytes())
                            .map_err(|e| format!("{path}: {e}"))?
                    };
                }
                return Ok(Api {
                    create: sym!("mpv_create"),
                    initialize: sym!("mpv_initialize"),
                    terminate_destroy: sym!("mpv_terminate_destroy"),
                    set_option_string: sym!("mpv_set_option_string"),
                    set_property_string: sym!("mpv_set_property_string"),
                    set_property: sym!("mpv_set_property"),
                    get_property: sym!("mpv_get_property"),
                    command: sym!("mpv_command"),
                    observe_property: sym!("mpv_observe_property"),
                    request_log_messages: sym!("mpv_request_log_messages"),
                    wait_event: sym!("mpv_wait_event"),
                    wakeup: sym!("mpv_wakeup"),
                    error_string: sym!("mpv_error_string"),
                    render_context_create: sym!("mpv_render_context_create"),
                    render_context_render: sym!("mpv_render_context_render"),
                    render_context_update: sym!("mpv_render_context_update"),
                    render_context_report_swap: sym!("mpv_render_context_report_swap"),
                    render_context_free: sym!("mpv_render_context_free"),
                    _lib: lib,
                });
            },
            Err(e) => tried.push(format!("{path} ({e})")),
        }
    }
    Err(format!("libmpv not found. Tried: {}", tried.join("; ")))
}

fn api() -> Result<&'static Api, String> {
    API.get_or_init(load).as_ref().map_err(|e| e.clone())
}

/// Whether libmpv could be loaded, and if not, why.
pub fn available() -> Result<(), String> {
    api().map(|_| ())
}

fn cstr(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap()
}

/// One mpv instance. All methods are thread-safe per the libmpv API.
pub struct Mpv {
    h: Handle,
    api: &'static Api,
}

// SAFETY: libmpv's client API is thread-safe for all functions used here.
unsafe impl Send for Mpv {}
unsafe impl Sync for Mpv {}

impl Mpv {
    pub fn create() -> Result<Mpv, String> {
        let api = api()?;
        let h = unsafe { (api.create)() };
        if h.is_null() {
            return Err("mpv_create failed".into());
        }
        Ok(Mpv { h, api })
    }

    fn check(&self, what: &str, code: c_int) -> Result<(), String> {
        if code >= 0 {
            Ok(())
        } else {
            let msg = unsafe { CStr::from_ptr((self.api.error_string)(code)) }.to_string_lossy();
            Err(format!("{what}: {msg}"))
        }
    }

    pub fn set_option(&self, name: &str, value: &str) -> Result<(), String> {
        let (n, v) = (cstr(name), cstr(value));
        self.check(&format!("option {name}={value}"), unsafe {
            (self.api.set_option_string)(self.h, n.as_ptr(), v.as_ptr())
        })
    }

    pub fn initialize(&self) -> Result<(), String> {
        self.check("mpv_initialize", unsafe { (self.api.initialize)(self.h) })
    }

    pub fn command(&self, args: &[&str]) -> Result<(), String> {
        let owned: Vec<CString> = args.iter().map(|a| cstr(a)).collect();
        let mut ptrs: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        self.check(&format!("command {}", args.join(" ")), unsafe {
            (self.api.command)(self.h, ptrs.as_mut_ptr())
        })
    }

    pub fn set_string(&self, name: &str, value: &str) -> Result<(), String> {
        let (n, v) = (cstr(name), cstr(value));
        self.check(&format!("set {name}"), unsafe {
            (self.api.set_property_string)(self.h, n.as_ptr(), v.as_ptr())
        })
    }

    pub fn set_flag(&self, name: &str, value: bool) -> Result<(), String> {
        let n = cstr(name);
        let mut v: c_int = value as c_int;
        self.check(&format!("set {name}"), unsafe {
            (self.api.set_property)(
                self.h,
                n.as_ptr(),
                FORMAT_FLAG,
                &mut v as *mut c_int as *mut c_void,
            )
        })
    }

    pub fn set_double(&self, name: &str, value: f64) -> Result<(), String> {
        let n = cstr(name);
        let mut v: c_double = value;
        self.check(&format!("set {name}"), unsafe {
            (self.api.set_property)(
                self.h,
                n.as_ptr(),
                FORMAT_DOUBLE,
                &mut v as *mut c_double as *mut c_void,
            )
        })
    }

    pub fn get_double(&self, name: &str) -> Option<f64> {
        let n = cstr(name);
        let mut v: c_double = 0.0;
        let r = unsafe {
            (self.api.get_property)(
                self.h,
                n.as_ptr(),
                FORMAT_DOUBLE,
                &mut v as *mut c_double as *mut c_void,
            )
        };
        (r >= 0).then_some(v)
    }

    pub fn get_flag(&self, name: &str) -> Option<bool> {
        let n = cstr(name);
        let mut v: c_int = 0;
        let r = unsafe {
            (self.api.get_property)(
                self.h,
                n.as_ptr(),
                FORMAT_FLAG,
                &mut v as *mut c_int as *mut c_void,
            )
        };
        (r >= 0).then_some(v != 0)
    }

    pub fn observe(&self, id: u64, name: &str, format: c_int) -> Result<(), String> {
        let n = cstr(name);
        self.check(&format!("observe {name}"), unsafe {
            (self.api.observe_property)(self.h, id, n.as_ptr(), format)
        })
    }

    pub fn request_log(&self, level: &str) -> Result<(), String> {
        let l = cstr(level);
        self.check("request_log_messages", unsafe {
            (self.api.request_log_messages)(self.h, l.as_ptr())
        })
    }

    /// Waits up to `timeout` seconds for the next event. The pointer is valid until the next call.
    pub fn wait_event(&self, timeout: f64) -> &Event {
        unsafe { &*(self.api.wait_event)(self.h, timeout) }
    }

    pub fn wakeup(&self) {
        unsafe { (self.api.wakeup)(self.h) }
    }
}

/// An OpenGL render context. Every call needs the OpenGL context it was created with to be current.
pub struct RenderContext {
    ctx: *mut c_void,
    api: &'static Api,
}

// SAFETY: guarded by the caller holding the OpenGL context lock.
unsafe impl Send for RenderContext {}

impl RenderContext {
    /// Creates the context. The OpenGL context must be current on this thread.
    pub fn create_gl(
        mpv: &Mpv,
        get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    ) -> Result<RenderContext, String> {
        let api_type = cstr("opengl");
        let mut init = OpenGlInitParams {
            get_proc_address,
            get_proc_address_ctx: std::ptr::null_mut(),
        };
        let mut params = [
            RenderParam {
                kind: RENDER_PARAM_API_TYPE,
                data: api_type.as_ptr() as *mut c_void,
            },
            RenderParam {
                kind: RENDER_PARAM_OPENGL_INIT_PARAMS,
                data: &mut init as *mut _ as *mut c_void,
            },
            RenderParam {
                kind: RENDER_PARAM_INVALID,
                data: std::ptr::null_mut(),
            },
        ];
        let mut ctx = std::ptr::null_mut();
        let r = unsafe { (mpv.api.render_context_create)(&mut ctx, mpv.h, params.as_mut_ptr()) };
        mpv.check("mpv_render_context_create", r)?;
        Ok(RenderContext { ctx, api: mpv.api })
    }

    /// True when mpv has a new frame to draw.
    pub fn has_new_frame(&self) -> bool {
        unsafe { (self.api.render_context_update)(self.ctx) & RENDER_UPDATE_FRAME != 0 }
    }

    /// Draws the current frame into framebuffer `fbo` of `w`×`h` pixels.
    pub fn render(&self, fbo: i32, w: i32, h: i32) {
        let mut target = OpenGlFbo {
            fbo,
            w,
            h,
            internal_format: 0,
        };
        let mut flip: c_int = 1;
        let mut params = [
            RenderParam {
                kind: RENDER_PARAM_OPENGL_FBO,
                data: &mut target as *mut _ as *mut c_void,
            },
            RenderParam {
                kind: RENDER_PARAM_FLIP_Y,
                data: &mut flip as *mut _ as *mut c_void,
            },
            RenderParam {
                kind: RENDER_PARAM_INVALID,
                data: std::ptr::null_mut(),
            },
        ];
        unsafe {
            (self.api.render_context_render)(self.ctx, params.as_mut_ptr());
            (self.api.render_context_report_swap)(self.ctx);
        }
    }
}

impl Drop for RenderContext {
    fn drop(&mut self) {
        unsafe { (self.api.render_context_free)(self.ctx) }
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        unsafe { (self.api.terminate_destroy)(self.h) }
    }
}

/// Reads a C string from libmpv without taking ownership.
pub fn read_cstr(p: *const c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
    }
}
