//! Minimal dynamic FFI bindings for `libmpv` (API v2) via `libloading`.
//!
//! All `unsafe` FFI calls in `finsh-player` are isolated to this module so the
//! rest of the crate and workspace remain 100% safe Rust.
#![expect(unsafe_code, reason = "dynamic C FFI to libmpv")]

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr;
use std::sync::{Arc, OnceLock};

use libloading::Library;

/// Opaque `mpv_handle`.
#[repr(C)]
pub(crate) struct MpvHandle {
    _private: [u8; 0],
}

/// Opaque `mpv_render_context`.
#[repr(C)]
pub(crate) struct MpvRenderContext {
    _private: [u8; 0],
}

/// `mpv_render_param` C struct.
#[repr(C)]
pub(crate) struct MpvRenderParam {
    pub(crate) param_type: c_int,
    pub(crate) data: *mut c_void,
}

/// `mpv_event` C struct.
#[repr(C)]
pub(crate) struct MpvEventRaw {
    pub(crate) event_id: c_int,
    pub(crate) error: c_int,
    pub(crate) reply_userdata: u64,
    pub(crate) data: *mut c_void,
}

/// `mpv_event_end_file` C struct (prefix fields).
#[repr(C)]
pub(crate) struct MpvEventEndFile {
    pub(crate) reason: c_int,
    pub(crate) error: c_int,
}

pub(crate) const MPV_FORMAT_FLAG: c_int = 3;
pub(crate) const MPV_FORMAT_DOUBLE: c_int = 5;

pub(crate) const MPV_EVENT_NONE: c_int = 0;
pub(crate) const MPV_EVENT_SHUTDOWN: c_int = 1;
pub(crate) const MPV_EVENT_END_FILE: c_int = 7;
pub(crate) const MPV_EVENT_FILE_LOADED: c_int = 8;

pub(crate) const MPV_END_FILE_REASON_EOF: c_int = 0;
pub(crate) const MPV_END_FILE_REASON_ERROR: c_int = 4;

pub(crate) const MPV_RENDER_PARAM_INVALID: c_int = 0;
pub(crate) const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
pub(crate) const MPV_RENDER_PARAM_SW_SIZE: c_int = 17;
pub(crate) const MPV_RENDER_PARAM_SW_FORMAT: c_int = 18;
pub(crate) const MPV_RENDER_PARAM_SW_STRIDE: c_int = 19;
pub(crate) const MPV_RENDER_PARAM_SW_POINTER: c_int = 20;

pub(crate) const MPV_RENDER_UPDATE_FRAME: u64 = 1;

type FnCreate = unsafe extern "C" fn() -> *mut MpvHandle;
type FnInitialize = unsafe extern "C" fn(*mut MpvHandle) -> c_int;
type FnTerminateDestroy = unsafe extern "C" fn(*mut MpvHandle);
type FnSetOptionString =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int;
type FnSetPropertyString =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int;
type FnSetProperty =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, c_int, *mut c_void) -> c_int;
type FnGetProperty =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, c_int, *mut c_void) -> c_int;
type FnCommand = unsafe extern "C" fn(*mut MpvHandle, *const *const c_char) -> c_int;
type FnWaitEvent = unsafe extern "C" fn(*mut MpvHandle, f64) -> *mut MpvEventRaw;
type FnSetWakeupCallback =
    unsafe extern "C" fn(*mut MpvHandle, Option<unsafe extern "C" fn(*mut c_void)>, *mut c_void);
type FnErrorString = unsafe extern "C" fn(c_int) -> *const c_char;
type FnRenderContextCreate =
    unsafe extern "C" fn(*mut *mut MpvRenderContext, *mut MpvHandle, *mut MpvRenderParam) -> c_int;
type FnRenderContextSetUpdateCallback = unsafe extern "C" fn(
    *mut MpvRenderContext,
    Option<unsafe extern "C" fn(*mut c_void)>,
    *mut c_void,
);
type FnRenderContextUpdate = unsafe extern "C" fn(*mut MpvRenderContext) -> u64;
type FnRenderContextRender =
    unsafe extern "C" fn(*mut MpvRenderContext, *mut MpvRenderParam) -> c_int;
type FnRenderContextFree = unsafe extern "C" fn(*mut MpvRenderContext);

/// Loaded `libmpv` function table kept alive for the process lifetime.
pub(crate) struct LibMpv {
    _lib: Library,
    create: FnCreate,
    initialize: FnInitialize,
    terminate_destroy: FnTerminateDestroy,
    set_option_string: FnSetOptionString,
    set_property_string: FnSetPropertyString,
    set_property: FnSetProperty,
    get_property: FnGetProperty,
    command: FnCommand,
    wait_event: FnWaitEvent,
    set_wakeup_callback: FnSetWakeupCallback,
    error_string: FnErrorString,
    render_context_create: FnRenderContextCreate,
    render_context_set_update_callback: FnRenderContextSetUpdateCallback,
    render_context_update: FnRenderContextUpdate,
    render_context_render: FnRenderContextRender,
    render_context_free: FnRenderContextFree,
}

// SAFETY: `libmpv` symbols are immutable function pointers in a loaded shared
// library that stays resident for the lifetime of the process.
unsafe impl Send for LibMpv {}
// SAFETY: Same as `Send`; individual `mpv_handle` synchronization is handled
// by `MpvRaw` and `MpvEngine`.
unsafe impl Sync for LibMpv {}

#[cfg(target_os = "linux")]
const CANDIDATES: &[&str] = &["libmpv.so.2", "libmpv.so"];
#[cfg(target_os = "macos")]
const CANDIDATES: &[&str] = &[
    "libmpv.2.dylib",
    "/opt/homebrew/lib/libmpv.2.dylib",
    "/usr/local/lib/libmpv.2.dylib",
    "libmpv.dylib",
];
#[cfg(target_os = "windows")]
const CANDIDATES: &[&str] = &["libmpv-2.dll", "mpv-2.dll", "mpv-1.dll"];
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
const CANDIDATES: &[&str] = &[];

static LIBMPV: OnceLock<Option<LibMpv>> = OnceLock::new();

/// Loads `libmpv` once and caches the result for the process lifetime.
pub(crate) fn load() -> Option<&'static LibMpv> {
    LIBMPV
        .get_or_init(|| {
            for name in CANDIDATES {
                if let Some(lib) = try_load(name) {
                    return Some(lib);
                }
            }
            None
        })
        .as_ref()
}

fn try_load(path: &str) -> Option<LibMpv> {
    // SAFETY: Loading a well-known system shared library by name.
    let lib = unsafe { Library::new(path).ok()? };
    // SAFETY: All symbols match the documented `libmpv` v2 C ABI (`mpv/client.h`, `mpv/render.h`).
    unsafe {
        let create = *lib.get::<FnCreate>(b"mpv_create\0").ok()?;
        let initialize = *lib.get::<FnInitialize>(b"mpv_initialize\0").ok()?;
        let terminate_destroy = *lib
            .get::<FnTerminateDestroy>(b"mpv_terminate_destroy\0")
            .ok()?;
        let set_option_string = *lib
            .get::<FnSetOptionString>(b"mpv_set_option_string\0")
            .ok()?;
        let set_property_string = *lib
            .get::<FnSetPropertyString>(b"mpv_set_property_string\0")
            .ok()?;
        let set_property = *lib.get::<FnSetProperty>(b"mpv_set_property\0").ok()?;
        let get_property = *lib.get::<FnGetProperty>(b"mpv_get_property\0").ok()?;
        let command = *lib.get::<FnCommand>(b"mpv_command\0").ok()?;
        let wait_event = *lib.get::<FnWaitEvent>(b"mpv_wait_event\0").ok()?;
        let set_wakeup_callback = *lib
            .get::<FnSetWakeupCallback>(b"mpv_set_wakeup_callback\0")
            .ok()?;
        let error_string = *lib.get::<FnErrorString>(b"mpv_error_string\0").ok()?;
        let render_context_create = *lib
            .get::<FnRenderContextCreate>(b"mpv_render_context_create\0")
            .ok()?;
        let render_context_set_update_callback = *lib
            .get::<FnRenderContextSetUpdateCallback>(b"mpv_render_context_set_update_callback\0")
            .ok()?;
        let render_context_update = *lib
            .get::<FnRenderContextUpdate>(b"mpv_render_context_update\0")
            .ok()?;
        let render_context_render = *lib
            .get::<FnRenderContextRender>(b"mpv_render_context_render\0")
            .ok()?;
        let render_context_free = *lib
            .get::<FnRenderContextFree>(b"mpv_render_context_free\0")
            .ok()?;

        Some(LibMpv {
            _lib: lib,
            create,
            initialize,
            terminate_destroy,
            set_option_string,
            set_property_string,
            set_property,
            get_property,
            command,
            wait_event,
            set_wakeup_callback,
            error_string,
            render_context_create,
            render_context_set_update_callback,
            render_context_update,
            render_context_render,
            render_context_free,
        })
    }
}

/// Callback trampoline passed to `mpv_render_context_set_update_callback`
/// and `mpv_set_wakeup_callback`.
unsafe extern "C" fn wake_trampoline(ctx: *mut c_void) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: `ctx` is a pointer to an `Arc<dyn Fn() + Send + Sync>` owned by
    // `MpvRaw` and kept alive until after both callbacks are unregistered in `Drop`.
    let callback = unsafe { &*(ctx.cast::<Arc<dyn Fn() + Send + Sync>>()) };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| callback()));
}

/// Owned `mpv_handle` + software `mpv_render_context` pair.
pub(crate) struct MpvRaw {
    api: &'static LibMpv,
    handle: *mut MpvHandle,
    render_ctx: *mut MpvRenderContext,
    // Kept boxed so its address is stable while registered with mpv.
    wake_cb: Option<Box<Arc<dyn Fn() + Send + Sync>>>,
}

// SAFETY: `libmpv` handles are thread-safe per `mpv/client.h` ("the API is
// thread-safe"), and `MpvEngine` additionally serializes mutations under a Mutex.
unsafe impl Send for MpvRaw {}

impl MpvRaw {
    pub(crate) fn new() -> Result<Self, String> {
        let api = load().ok_or_else(|| "libmpv shared library not found".to_owned())?;
        // SAFETY: `mpv_create` takes no arguments and returns a fresh handle or null.
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err("mpv_create returned null".to_owned());
        }

        let mut raw = Self {
            api,
            handle,
            render_ctx: ptr::null_mut(),
            wake_cb: None,
        };

        // Baseline options for embedded rendering with hardware decode fallback.
        for (k, v) in [
            ("vo", "libmpv"),
            ("hwdec", "auto-copy"),
            ("keep-open", "no"),
            ("osc", "no"),
            ("osd-level", "0"),
            ("ytdl", "no"),
            ("sub-auto", "no"),
            ("sid", "no"),
            ("audio-client-name", "Finsh"),
        ] {
            let _ = raw.set_option_string(k, v);
        }

        // SAFETY: `raw.handle` is valid and uninitialized.
        let rc = unsafe { (api.initialize)(raw.handle) };
        if rc < 0 {
            return Err(format!("mpv_initialize failed: {}", raw.err_str(rc)));
        }

        // Initialize software render context (MPV_RENDER_API_TYPE_SW = "sw").
        let sw_api = c"sw";
        let mut params = [
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_API_TYPE,
                data: sw_api.as_ptr().cast_mut().cast(),
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_INVALID,
                data: ptr::null_mut(),
            },
        ];
        let mut render_ctx: *mut MpvRenderContext = ptr::null_mut();
        // SAFETY: `raw.handle` is initialized and `params` is null-terminated with `INVALID`.
        let rrc = unsafe {
            (api.render_context_create)(&raw mut render_ctx, raw.handle, params.as_mut_ptr())
        };
        if rrc < 0 || render_ctx.is_null() {
            return Err(format!(
                "mpv_render_context_create(sw) failed: {}",
                raw.err_str(rrc)
            ));
        }
        raw.render_ctx = render_ctx;

        Ok(raw)
    }

    pub(crate) fn err_str(&self, code: c_int) -> String {
        // SAFETY: `mpv_error_string` returns a static null-terminated C string.
        let ptr = unsafe { (self.api.error_string)(code) };
        if ptr.is_null() {
            return format!("mpv error {code}");
        }
        // SAFETY: Valid static C string from libmpv.
        unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned()
    }

    pub(crate) fn set_option_string(&self, name: &str, value: &str) -> Result<(), String> {
        let c_name = CString::new(name).map_err(|_| "interior NUL in option name".to_owned())?;
        let c_val = CString::new(value).map_err(|_| "interior NUL in option value".to_owned())?;
        // SAFETY: `self.handle` is valid; CStrings remain alive for the call.
        let rc =
            unsafe { (self.api.set_option_string)(self.handle, c_name.as_ptr(), c_val.as_ptr()) };
        if rc < 0 {
            Err(self.err_str(rc))
        } else {
            Ok(())
        }
    }

    pub(crate) fn set_property_string(&self, name: &str, value: &str) -> Result<(), String> {
        let c_name = CString::new(name).map_err(|_| "interior NUL in property name".to_owned())?;
        let c_val = CString::new(value).map_err(|_| "interior NUL in property value".to_owned())?;
        // SAFETY: `self.handle` is valid; CStrings remain alive for the call.
        let rc =
            unsafe { (self.api.set_property_string)(self.handle, c_name.as_ptr(), c_val.as_ptr()) };
        if rc < 0 {
            Err(self.err_str(rc))
        } else {
            Ok(())
        }
    }

    #[expect(clippy::fn_params_excessive_bools, reason = "matches libmpv flag API")]
    pub(crate) fn set_property_flag(&self, name: &str, value: bool) -> Result<(), String> {
        let c_name = CString::new(name).map_err(|_| "interior NUL in property name".to_owned())?;
        let mut flag: c_int = i32::from(value);
        // SAFETY: `flag` points to a valid `c_int` matching `MPV_FORMAT_FLAG`.
        let rc = unsafe {
            (self.api.set_property)(
                self.handle,
                c_name.as_ptr(),
                MPV_FORMAT_FLAG,
                (&raw mut flag).cast(),
            )
        };
        if rc < 0 {
            Err(self.err_str(rc))
        } else {
            Ok(())
        }
    }

    pub(crate) fn set_property_double(&self, name: &str, mut value: f64) -> Result<(), String> {
        let c_name = CString::new(name).map_err(|_| "interior NUL in property name".to_owned())?;
        // SAFETY: `value` points to a valid `f64` matching `MPV_FORMAT_DOUBLE`.
        let rc = unsafe {
            (self.api.set_property)(
                self.handle,
                c_name.as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&raw mut value).cast(),
            )
        };
        if rc < 0 {
            Err(self.err_str(rc))
        } else {
            Ok(())
        }
    }

    pub(crate) fn get_property_double(&self, name: &str) -> Option<f64> {
        let c_name = CString::new(name).ok()?;
        let mut value: f64 = 0.0;
        // SAFETY: `value` points to a valid `f64` matching `MPV_FORMAT_DOUBLE`.
        let rc = unsafe {
            (self.api.get_property)(
                self.handle,
                c_name.as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&raw mut value).cast(),
            )
        };
        if rc >= 0 && value.is_finite() {
            Some(value)
        } else {
            None
        }
    }

    pub(crate) fn command(&self, args: &[&str]) -> Result<(), String> {
        let c_args: Vec<CString> = args
            .iter()
            .map(|s| CString::new(*s).map_err(|_| "interior NUL in command arg".to_owned()))
            .collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const c_char> = c_args.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(ptr::null());
        // SAFETY: `ptrs` is a null-terminated array of valid C string pointers.
        let rc = unsafe { (self.api.command)(self.handle, ptrs.as_ptr()) };
        if rc < 0 {
            Err(self.err_str(rc))
        } else {
            Ok(())
        }
    }

    pub(crate) fn set_update_callback(&mut self, cb: Arc<dyn Fn() + Send + Sync>) {
        // Unregister existing callbacks synchronously before replacing the boxed Arc.
        // SAFETY: Passing `None` unregisters callbacks before dropping the previous `wake_cb`.
        unsafe {
            (self.api.set_wakeup_callback)(self.handle, None, ptr::null_mut());
            if !self.render_ctx.is_null() {
                (self.api.render_context_set_update_callback)(
                    self.render_ctx,
                    None,
                    ptr::null_mut(),
                );
            }
        }
        self.wake_cb = Some(Box::new(cb));
        let Some(boxed) = self.wake_cb.as_mut() else {
            return;
        };
        let ptr: *mut c_void = ptr::from_mut::<Arc<dyn Fn() + Send + Sync>>(boxed.as_mut()).cast();
        // SAFETY: `self.wake_cb` is stored in place before deriving `ptr` and kept alive until `Drop`.
        unsafe {
            (self.api.set_wakeup_callback)(self.handle, Some(wake_trampoline), ptr);
            if !self.render_ctx.is_null() {
                (self.api.render_context_set_update_callback)(
                    self.render_ctx,
                    Some(wake_trampoline),
                    ptr,
                );
            }
        }
    }

    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "internal helper taking force_redraw flag"
    )]
    pub(crate) fn render_rgba(
        &self,
        width: u32,
        height: u32,
        buf: &mut [u8],
        force_redraw: bool,
    ) -> bool {
        if self.render_ctx.is_null() || width == 0 || height == 0 {
            return false;
        }
        let stride = (width as usize).saturating_mul(4);
        let needed = stride.saturating_mul(height as usize);
        if buf.len() < needed {
            return false;
        }
        // SAFETY: `self.render_ctx` is valid.
        let flags = unsafe { (self.api.render_context_update)(self.render_ctx) };
        if (flags & MPV_RENDER_UPDATE_FRAME) == 0 && !force_redraw {
            return false;
        }

        let mut size: [c_int; 2] = [
            c_int::try_from(width).unwrap_or(c_int::MAX),
            c_int::try_from(height).unwrap_or(c_int::MAX),
        ];
        let fmt = c"rgba";
        let mut stride_val: usize = stride;
        let mut params = [
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_SW_SIZE,
                data: size.as_mut_ptr().cast(),
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_SW_FORMAT,
                data: fmt.as_ptr().cast_mut().cast(),
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_SW_STRIDE,
                data: (&raw mut stride_val).cast(),
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_SW_POINTER,
                data: buf.as_mut_ptr().cast(),
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_INVALID,
                data: ptr::null_mut(),
            },
        ];
        // SAFETY: `buf` has at least `stride * height` writable bytes and `params` is terminated.
        let rc = unsafe { (self.api.render_context_render)(self.render_ctx, params.as_mut_ptr()) };
        rc >= 0
    }

    pub(crate) fn poll_event(&self) -> Option<(c_int, Option<(c_int, c_int)>)> {
        // SAFETY: `timeout = 0.0` polls non-blockingly and returns a pointer valid until next call.
        let ev_ptr = unsafe { (self.api.wait_event)(self.handle, 0.0) };
        if ev_ptr.is_null() {
            return None;
        }
        // SAFETY: Non-null `mpv_event` returned by `mpv_wait_event`.
        let ev = unsafe { &*ev_ptr };
        if ev.event_id == MPV_EVENT_NONE {
            return None;
        }
        let end_info = if ev.event_id == MPV_EVENT_END_FILE && !ev.data.is_null() {
            // SAFETY: For `MPV_EVENT_END_FILE`, `data` points to `mpv_event_end_file`.
            let end = unsafe { &*(ev.data.cast::<MpvEventEndFile>()) };
            Some((end.reason, end.error))
        } else {
            None
        };
        Some((ev.event_id, end_info))
    }
}

impl Drop for MpvRaw {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: Unregister event wakeup callback before dropping `wake_cb`.
            unsafe {
                (self.api.set_wakeup_callback)(self.handle, None, ptr::null_mut());
            }
        }
        if !self.render_ctx.is_null() {
            // SAFETY: Unregister render callback and free render context before terminating mpv.
            unsafe {
                (self.api.render_context_set_update_callback)(
                    self.render_ctx,
                    None,
                    ptr::null_mut(),
                );
                (self.api.render_context_free)(self.render_ctx);
            }
            self.render_ctx = ptr::null_mut();
        }
        self.wake_cb = None;
        if !self.handle.is_null() {
            // SAFETY: `self.handle` is valid and render context has already been freed.
            unsafe {
                (self.api.terminate_destroy)(self.handle);
            }
            self.handle = ptr::null_mut();
        }
    }
}
