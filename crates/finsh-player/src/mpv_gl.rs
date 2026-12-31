//! Dynamic `libmpv.so.2` OpenGL render-context wrapper for Linux.
//!
//! All `unsafe` FFI is isolated in this module so the rest of Finsh remains
//! `#![forbid(unsafe_code)]`. Libraries are loaded at runtime via `libloading`
//! so builds do not require `libmpv-dev` and binaries gracefully fall back to
//! GTK `<Video>` when `libmpv.so.2` is not installed.

#![expect(
    unsafe_code,
    reason = "dynamic libmpv.so.2 and OpenGL FFI isolated to this module"
)]

use std::ffi::{CStr, CString, c_char, c_double, c_int, c_uint, c_void};
use std::ptr;
use std::sync::{Arc, Once, OnceLock};

use libloading::Library;

use crate::PlayerError;

// C ABI constants verified against `/usr/include/mpv/{client,render,render_gl}.h`.
const LC_NUMERIC: c_int = 1;
const GL_VIEWPORT: c_uint = 0x0BA2;
const GL_FRAMEBUFFER_BINDING: c_uint = 0x8CA6;

const MPV_FORMAT_STRING: c_int = 1;
const MPV_FORMAT_FLAG: c_int = 3;
const MPV_FORMAT_INT64: c_int = 4;
const MPV_FORMAT_DOUBLE: c_int = 5;

const MPV_EVENT_NONE: c_int = 0;
const MPV_EVENT_END_FILE: c_int = 7;
const MPV_EVENT_FILE_LOADED: c_int = 8;
const MPV_EVENT_PROPERTY_CHANGE: c_int = 22;

const MPV_END_FILE_REASON_EOF: c_int = 0;
const MPV_END_FILE_REASON_ERROR: c_int = 4;

const MPV_RENDER_PARAM_INVALID: c_int = 0;
const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
const MPV_RENDER_PARAM_OPENGL_INIT_PARAMS: c_int = 2;
const MPV_RENDER_PARAM_OPENGL_FBO: c_int = 3;
const MPV_RENDER_PARAM_FLIP_Y: c_int = 4;
const MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME: c_int = 12;

const MPV_RENDER_UPDATE_FRAME: u64 = 1;

const PROP_TIME_POS: u64 = 1;
const PROP_DURATION: u64 = 2;
const PROP_PAUSE: u64 = 3;
const PROP_PAUSED_FOR_CACHE: u64 = 4;
const PROP_VIDEO_W: u64 = 5;
const PROP_VIDEO_H: u64 = 6;

unsafe extern "C" {
    fn setlocale(category: c_int, locale: *const c_char) -> *const c_char;
}

static LOCALE_INIT: Once = Once::new();

/// Ensures `LC_NUMERIC` is set to `"C"` once (required by `libmpv` under GTK).
/// Call as early as possible during Linux component registration.
pub fn init_mpv_locale() {
    LOCALE_INIT.call_once(|| {
        // SAFETY: setting C numeric locale once with a static NUL-terminated string.
        unsafe {
            setlocale(LC_NUMERIC, c"C".as_ptr());
        }
    });
}

#[repr(C)]
struct MpvHandle {
    _private: [u8; 0],
}

#[repr(C)]
struct MpvRenderContext {
    _private: [u8; 0],
}

#[repr(C)]
struct MpvRenderParam {
    kind: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct MpvOpenGlInitParams {
    get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
struct MpvOpenGlFbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

#[repr(C)]
struct MpvEvent {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct MpvEventProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct MpvEventEndFile {
    reason: c_int,
    error: c_int,
    playlist_entry_id: i64,
}

type GlGetProcAddressFn = unsafe extern "C" fn(*const c_char) -> *mut c_void;
type GlGetCurrentContextFn = unsafe extern "C" fn() -> *mut c_void;
type GlGetIntegervFn = unsafe extern "C" fn(c_uint, *mut c_int);
type MpvCallbackFn = Option<unsafe extern "C" fn(*mut c_void)>;

struct GlLoader {
    egl: Option<Library>,
    gl: Option<Library>,
    gles: Option<Library>,
    egl_get_current_ctx: Option<GlGetCurrentContextFn>,
    glx_get_current_ctx: Option<GlGetCurrentContextFn>,
    egl_get_proc: Option<GlGetProcAddressFn>,
    glx_get_proc: Option<GlGetProcAddressFn>,
}

// SAFETY: loaded shared libraries and their resolved C function pointers are
// process-global immutable symbols safe to share across threads.
unsafe impl Send for GlLoader {}
// SAFETY: same as above.
unsafe impl Sync for GlLoader {}

impl GlLoader {
    fn load() -> Result<Self, PlayerError> {
        // SAFETY: opening standard system GL/EGL shared libraries by soname.
        let egl = unsafe { Library::new("libEGL.so.1").ok() };
        // SAFETY: opening standard system GL shared library by soname.
        let gl = unsafe { Library::new("libGL.so.1").ok() };
        // SAFETY: opening standard system GLESv2 shared library by soname.
        let gles = unsafe { Library::new("libGLESv2.so.2").ok() };

        // SAFETY: resolving standard EGL/GLX context and proc-address C symbols.
        let egl_get_current_ctx = egl.as_ref().and_then(|lib| unsafe {
            lib.get::<GlGetCurrentContextFn>(b"eglGetCurrentContext\0")
                .ok()
                .map(|s| *s)
        });
        // SAFETY: resolving `glXGetCurrentContext` with its standard C signature.
        let glx_get_current_ctx = gl.as_ref().and_then(|lib| unsafe {
            lib.get::<GlGetCurrentContextFn>(b"glXGetCurrentContext\0")
                .ok()
                .map(|s| *s)
        });
        // SAFETY: resolving `eglGetProcAddress` with its standard C signature.
        let egl_get_proc = egl.as_ref().and_then(|lib| unsafe {
            lib.get::<GlGetProcAddressFn>(b"eglGetProcAddress\0")
                .ok()
                .map(|s| *s)
        });
        // SAFETY: resolving `glXGetProcAddressARB` with its standard C signature.
        let glx_get_proc = gl.as_ref().and_then(|lib| unsafe {
            lib.get::<GlGetProcAddressFn>(b"glXGetProcAddressARB\0")
                .ok()
                .map(|s| *s)
        });

        if egl_get_proc.is_none() && glx_get_proc.is_none() {
            return Err(PlayerError::Backend(
                "neither libEGL.so.1 nor libGL.so.1 provides OpenGL proc lookup".to_owned(),
            ));
        }

        Ok(Self {
            egl,
            gl,
            gles,
            egl_get_current_ctx,
            glx_get_current_ctx,
            egl_get_proc,
            glx_get_proc,
        })
    }

    fn is_egl_current(&self) -> bool {
        self.egl_get_current_ctx
            .is_some_and(|f| !unsafe { f() }.is_null())
    }

    fn is_glx_current(&self) -> bool {
        self.glx_get_current_ctx
            .is_some_and(|f| !unsafe { f() }.is_null())
    }

    fn has_current_context(&self) -> bool {
        self.is_egl_current() || self.is_glx_current()
    }

    unsafe fn dlsym_from(lib: Option<&Library>, name: *const c_char) -> *mut c_void {
        let Some(lib) = lib else {
            return ptr::null_mut();
        };
        // SAFETY: `name` is a valid NUL-terminated C string from caller.
        let bytes = unsafe { CStr::from_ptr(name) }.to_bytes_with_nul();
        // SAFETY: looking up an OpenGL function symbol by name; `lib` lives in `'static` `GlLoader`.
        unsafe { lib.get::<*mut c_void>(bytes) }
            .ok()
            .map_or(ptr::null_mut(), |sym| {
                // SAFETY: `lib` outlives the returned raw function pointer in static `MPV_API`.
                unsafe { sym.into_raw() }.into_raw()
            })
    }

    unsafe fn proc_address(&self, name: *const c_char) -> *mut c_void {
        if self.is_egl_current() {
            if let Some(f) = self.egl_get_proc {
                // SAFETY: caller passes a valid NUL-terminated OpenGL symbol name.
                let p = unsafe { f(name) };
                if !p.is_null() {
                    return p;
                }
            }
            // SAFETY: fallback to dlsym on GLES/GL for EGL < 1.5 core symbols.
            let p = unsafe { Self::dlsym_from(self.gles.as_ref(), name) };
            if !p.is_null() {
                return p;
            }
            return unsafe { Self::dlsym_from(self.gl.as_ref(), name) };
        }
        if self.is_glx_current() {
            if let Some(f) = self.glx_get_proc {
                // SAFETY: caller passes a valid NUL-terminated OpenGL symbol name.
                let p = unsafe { f(name) };
                if !p.is_null() {
                    return p;
                }
            }
            // SAFETY: fallback to dlsym on libGL for core GLX symbols.
            return unsafe { Self::dlsym_from(self.gl.as_ref(), name) };
        }
        // Fallback if context query symbols were unavailable.
        if let Some(f) = self.egl_get_proc {
            let p = unsafe { f(name) };
            if !p.is_null() {
                return p;
            }
        }
        if let Some(f) = self.glx_get_proc {
            let p = unsafe { f(name) };
            if !p.is_null() {
                return p;
            }
        }
        let _ = &self.egl;
        ptr::null_mut()
    }

    /// Resolves `glGetIntegerv` on the currently bound OpenGL/GLES context.
    fn resolve_gl_get_integerv(&self) -> Option<GlGetIntegervFn> {
        // SAFETY: `c"glGetIntegerv"` is a valid static NUL-terminated symbol name.
        let ptr = unsafe { self.proc_address(c"glGetIntegerv".as_ptr()) };
        if ptr.is_null() {
            return None;
        }
        // SAFETY: `glGetIntegerv` has C signature `void (*)(GLenum, GLint *)`.
        Some(unsafe { std::mem::transmute::<*mut c_void, GlGetIntegervFn>(ptr) })
    }
}

struct MpvApi {
    _lib: Library,
    gl: GlLoader,
    create: unsafe extern "C" fn() -> *mut MpvHandle,
    initialize: unsafe extern "C" fn(*mut MpvHandle) -> c_int,
    set_option_string: unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int,
    set_property_async:
        unsafe extern "C" fn(*mut MpvHandle, u64, *const c_char, c_int, *mut c_void) -> c_int,
    command_async: unsafe extern "C" fn(*mut MpvHandle, u64, *const *const c_char) -> c_int,
    observe_property: unsafe extern "C" fn(*mut MpvHandle, u64, *const c_char, c_int) -> c_int,
    wait_event: unsafe extern "C" fn(*mut MpvHandle, c_double) -> *const MpvEvent,
    set_wakeup_callback: unsafe extern "C" fn(*mut MpvHandle, MpvCallbackFn, *mut c_void),
    terminate_destroy: unsafe extern "C" fn(*mut MpvHandle),
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    render_context_create: unsafe extern "C" fn(
        *mut *mut MpvRenderContext,
        *mut MpvHandle,
        *mut MpvRenderParam,
    ) -> c_int,
    render_context_set_update_callback:
        unsafe extern "C" fn(*mut MpvRenderContext, MpvCallbackFn, *mut c_void),
    render_context_update: unsafe extern "C" fn(*mut MpvRenderContext) -> u64,
    render_context_render:
        unsafe extern "C" fn(*mut MpvRenderContext, *mut MpvRenderParam) -> c_int,
    render_context_report_swap: unsafe extern "C" fn(*mut MpvRenderContext),
    render_context_free: unsafe extern "C" fn(*mut MpvRenderContext),
}

// SAFETY: `Library` and resolved `libmpv` function pointers are process-global
// immutable symbols kept alive in a `OnceLock`.
unsafe impl Send for MpvApi {}
// SAFETY: same as above.
unsafe impl Sync for MpvApi {}

impl MpvApi {
    fn load() -> Result<Self, PlayerError> {
        let gl = GlLoader::load()?;
        // SAFETY: loading standard `libmpv.so.2` (or `libmpv.so`) by soname.
        let lib = unsafe {
            Library::new("libmpv.so.2")
                .or_else(|_| Library::new("libmpv.so"))
                .map_err(|e| PlayerError::Backend(format!("libmpv.so.2 unavailable: {e}")))?
        };

        macro_rules! sym {
            ($name:literal, $ty:ty) => {{
                // SAFETY: symbol names and C signatures match `/usr/include/mpv/{client,render}.h`.
                *unsafe {
                    lib.get::<$ty>($name).map_err(|e| {
                        PlayerError::Backend(format!(
                            "missing libmpv symbol {}: {e}",
                            String::from_utf8_lossy($name)
                        ))
                    })?
                }
            }};
        }

        Ok(Self {
            create: sym!(b"mpv_create\0", unsafe extern "C" fn() -> *mut MpvHandle),
            initialize: sym!(
                b"mpv_initialize\0",
                unsafe extern "C" fn(*mut MpvHandle) -> c_int
            ),
            set_option_string: sym!(
                b"mpv_set_option_string\0",
                unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int
            ),
            set_property_async: sym!(
                b"mpv_set_property_async\0",
                unsafe extern "C" fn(
                    *mut MpvHandle,
                    u64,
                    *const c_char,
                    c_int,
                    *mut c_void,
                ) -> c_int
            ),
            command_async: sym!(
                b"mpv_command_async\0",
                unsafe extern "C" fn(*mut MpvHandle, u64, *const *const c_char) -> c_int
            ),
            observe_property: sym!(
                b"mpv_observe_property\0",
                unsafe extern "C" fn(*mut MpvHandle, u64, *const c_char, c_int) -> c_int
            ),
            wait_event: sym!(
                b"mpv_wait_event\0",
                unsafe extern "C" fn(*mut MpvHandle, c_double) -> *const MpvEvent
            ),
            set_wakeup_callback: sym!(
                b"mpv_set_wakeup_callback\0",
                unsafe extern "C" fn(*mut MpvHandle, MpvCallbackFn, *mut c_void)
            ),
            terminate_destroy: sym!(
                b"mpv_terminate_destroy\0",
                unsafe extern "C" fn(*mut MpvHandle)
            ),
            error_string: sym!(
                b"mpv_error_string\0",
                unsafe extern "C" fn(c_int) -> *const c_char
            ),
            render_context_create: sym!(
                b"mpv_render_context_create\0",
                unsafe extern "C" fn(
                    *mut *mut MpvRenderContext,
                    *mut MpvHandle,
                    *mut MpvRenderParam,
                ) -> c_int
            ),
            render_context_set_update_callback: sym!(
                b"mpv_render_context_set_update_callback\0",
                unsafe extern "C" fn(*mut MpvRenderContext, MpvCallbackFn, *mut c_void)
            ),
            render_context_update: sym!(
                b"mpv_render_context_update\0",
                unsafe extern "C" fn(*mut MpvRenderContext) -> u64
            ),
            render_context_render: sym!(
                b"mpv_render_context_render\0",
                unsafe extern "C" fn(*mut MpvRenderContext, *mut MpvRenderParam) -> c_int
            ),
            render_context_report_swap: sym!(
                b"mpv_render_context_report_swap\0",
                unsafe extern "C" fn(*mut MpvRenderContext)
            ),
            render_context_free: sym!(
                b"mpv_render_context_free\0",
                unsafe extern "C" fn(*mut MpvRenderContext)
            ),
            _lib: lib,
            gl,
        })
    }

    fn err_msg(&self, code: c_int) -> String {
        // SAFETY: `mpv_error_string` returns a static NUL-terminated C string.
        let ptr = unsafe { (self.error_string)(code) };
        if ptr.is_null() {
            return format!("mpv error {code}");
        }
        // SAFETY: pointer is non-null static C string from libmpv.
        unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned()
    }
}

static MPV_API: OnceLock<Result<MpvApi, String>> = OnceLock::new();

fn mpv_api() -> Result<&'static MpvApi, PlayerError> {
    MPV_API
        .get_or_init(|| MpvApi::load().map_err(|e| e.to_string()))
        .as_ref()
        .map_err(|msg| PlayerError::Backend(msg.clone()))
}

/// Returns `true` when `libmpv.so.2` and OpenGL proc lookup are available on this Linux host.
#[must_use]
pub fn is_embedded_mpv_available() -> bool {
    mpv_api().is_ok()
}

/// Events drained from an active [`MpvGlPlayer`].
#[derive(Debug, Clone, PartialEq)]
pub enum MpvGlEvent {
    /// Media file finished opening.
    FileLoaded,
    /// Total duration in seconds.
    Duration(f64),
    /// Current playback position in seconds.
    Position(f64),
    /// Decoded video pixel width.
    VideoWidth(i64),
    /// Decoded video pixel height.
    VideoHeight(i64),
    /// Pause state changed.
    Paused(bool),
    /// Buffering / paused-for-cache state changed.
    Buffering(bool),
    /// Playback naturally reached EOF.
    Ended,
    /// Playback failed with a human-readable message.
    Error(String),
}

type BoxedCallback = Arc<dyn Fn() + Send + Sync>;

unsafe extern "C" fn gl_get_proc_address(ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    if ctx.is_null() || name.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: `ctx` is a `&'static GlLoader` passed at `mpv_render_context_create`.
    let loader = unsafe { &*ctx.cast::<GlLoader>() };
    // SAFETY: `name` is a NUL-terminated GL symbol name from libmpv.
    unsafe { loader.proc_address(name) }
}

unsafe extern "C" fn trampoline_callback(ctx: *mut c_void) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: `ctx` points to a `Box<BoxedCallback>` owned by `MpvGlPlayer`
    // and kept alive until after callbacks are cleared and mpv is terminated.
    let cb = unsafe { &*ctx.cast::<BoxedCallback>() };
    cb();
}

/// In-process `libmpv` player bound to an active OpenGL context (e.g. `gtk4::GLArea`).
pub struct MpvGlPlayer {
    api: &'static MpvApi,
    gl_get_integerv: Option<GlGetIntegervFn>,
    handle: *mut MpvHandle,
    render_ctx: *mut MpvRenderContext,
    render_cb_ptr: *mut BoxedCallback,
    wakeup_cb_ptr: *mut BoxedCallback,
}

impl std::fmt::Debug for MpvGlPlayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MpvGlPlayer")
            .field("active", &(!self.handle.is_null()))
            .field("has_render_ctx", &(!self.render_ctx.is_null()))
            .finish_non_exhaustive()
    }
}

impl MpvGlPlayer {
    /// Creates an `mpv` instance and OpenGL render context on the **currently bound**
    /// OpenGL context.
    ///
    /// Both callbacks may be invoked from `libmpv` background threads and must only
    /// schedule work onto the UI main loop (never call GTK directly).
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError::Backend`] if no OpenGL context is current, or if
    /// `libmpv.so.2` cannot be loaded or initialized.
    pub fn new(
        on_render_update: impl Fn() + Send + Sync + 'static,
        on_wakeup: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, PlayerError> {
        let api = mpv_api()?;
        if !api.gl.has_current_context() {
            return Err(PlayerError::Backend(
                "no active OpenGL context when initializing libmpv".to_owned(),
            ));
        }
        init_mpv_locale();
        let gl_get_integerv = api.gl.resolve_gl_get_integerv();

        // SAFETY: creating a new libmpv client handle.
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err(PlayerError::Backend("mpv_create returned null".to_owned()));
        }

        let mut player = Self {
            api,
            gl_get_integerv,
            handle,
            render_ctx: ptr::null_mut(),
            render_cb_ptr: ptr::null_mut(),
            wakeup_cb_ptr: ptr::null_mut(),
        };

        for (key, val) in [
            ("vo", "libmpv"),
            ("hwdec", "auto-safe"),
            ("keep-open", "yes"),
            ("ytdl", "no"),
            ("osd-level", "0"),
            ("sid", "no"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("terminal", "no"),
        ] {
            player.set_option_string(key, val)?;
        }

        // SAFETY: `handle` is non-null and options have been set.
        let init_rc = unsafe { (api.initialize)(player.handle) };
        if init_rc < 0 {
            return Err(PlayerError::Backend(format!(
                "mpv_initialize failed: {}",
                api.err_msg(init_rc)
            )));
        }

        player.observe(PROP_TIME_POS, "time-pos", MPV_FORMAT_DOUBLE);
        player.observe(PROP_DURATION, "duration", MPV_FORMAT_DOUBLE);
        player.observe(PROP_PAUSE, "pause", MPV_FORMAT_FLAG);
        player.observe(PROP_PAUSED_FOR_CACHE, "paused-for-cache", MPV_FORMAT_FLAG);
        player.observe(PROP_VIDEO_W, "video-params/w", MPV_FORMAT_INT64);
        player.observe(PROP_VIDEO_H, "video-params/h", MPV_FORMAT_INT64);

        let mut gl_params = MpvOpenGlInitParams {
            get_proc_address: gl_get_proc_address,
            get_proc_address_ctx: ptr::from_ref(&api.gl).cast::<c_void>().cast_mut(),
        };
        let mut params = [
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_API_TYPE,
                data: c"opengl".as_ptr().cast::<c_void>().cast_mut(),
            },
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
                data: ptr::from_mut(&mut gl_params).cast::<c_void>(),
            },
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_INVALID,
                data: ptr::null_mut(),
            },
        ];

        // SAFETY: verified an active OpenGL context above, `player.handle` is
        // initialized, and `params` is terminated with INVALID.
        let rc = unsafe {
            (api.render_context_create)(
                ptr::from_mut(&mut player.render_ctx),
                player.handle,
                params.as_mut_ptr(),
            )
        };
        if rc < 0 || player.render_ctx.is_null() {
            return Err(PlayerError::Backend(format!(
                "mpv_render_context_create failed: {}",
                api.err_msg(rc)
            )));
        }

        let render_cb: BoxedCallback = Arc::new(on_render_update);
        let wakeup_cb: BoxedCallback = Arc::new(on_wakeup);
        player.render_cb_ptr = Box::into_raw(Box::new(render_cb));
        player.wakeup_cb_ptr = Box::into_raw(Box::new(wakeup_cb));

        // SAFETY: `render_cb_ptr` and `wakeup_cb_ptr` remain valid until after
        // callbacks are cleared and `mpv` is terminated in `destroy_gl`/`Drop`.
        unsafe {
            (api.render_context_set_update_callback)(
                player.render_ctx,
                Some(trampoline_callback),
                player.render_cb_ptr.cast::<c_void>(),
            );
            (api.set_wakeup_callback)(
                player.handle,
                Some(trampoline_callback),
                player.wakeup_cb_ptr.cast::<c_void>(),
            );
        }

        Ok(player)
    }

    fn set_option_string(&self, key: &str, value: &str) -> Result<(), PlayerError> {
        let c_key = CString::new(key)
            .map_err(|e| PlayerError::Backend(format!("invalid mpv option key {key}: {e}")))?;
        let c_val = CString::new(value)
            .map_err(|e| PlayerError::Backend(format!("invalid mpv option value {value}: {e}")))?;
        // SAFETY: `handle` is valid and both C strings are NUL-terminated.
        let rc =
            unsafe { (self.api.set_option_string)(self.handle, c_key.as_ptr(), c_val.as_ptr()) };
        if rc < 0 {
            return Err(PlayerError::Backend(format!(
                "mpv_set_option_string({key}) failed: {}",
                self.api.err_msg(rc)
            )));
        }
        Ok(())
    }

    fn observe(&self, userdata: u64, name: &str, format: c_int) {
        if let Ok(c_name) = CString::new(name) {
            // SAFETY: `handle` is initialized and `c_name` is NUL-terminated.
            let _ = unsafe {
                (self.api.observe_property)(self.handle, userdata, c_name.as_ptr(), format)
            };
        }
    }

    /// Returns `true` if `libmpv` has a new frame ready to render.
    #[must_use]
    pub fn should_render(&self) -> bool {
        if self.render_ctx.is_null() {
            return false;
        }
        // SAFETY: `render_ctx` is valid while `self` is alive.
        let flags = unsafe { (self.api.render_context_update)(self.render_ctx) };
        (flags & MPV_RENDER_UPDATE_FRAME) != 0
    }

    /// Renders the current video frame into the currently bound OpenGL FBO.
    ///
    /// Queries `GL_VIEWPORT` for exact fractional-HiDPI FBO dimensions, falling
    /// back to `(fallback_width, fallback_height)` if unavailable.
    pub fn render_current_fbo(&self, fallback_width: i32, fallback_height: i32) {
        if self.render_ctx.is_null() || !self.api.gl.has_current_context() {
            return;
        }
        let mut fbo_id: c_int = 0;
        let mut viewport: [c_int; 4] = [0; 4];
        if let Some(get_int) = self.gl_get_integerv {
            // SAFETY: verified an active OpenGL context above.
            unsafe {
                get_int(GL_FRAMEBUFFER_BINDING, ptr::from_mut(&mut fbo_id));
                get_int(GL_VIEWPORT, viewport.as_mut_ptr());
            }
        }
        let width = if viewport[2] > 0 {
            viewport[2]
        } else {
            fallback_width
        };
        let height = if viewport[3] > 0 {
            viewport[3]
        } else {
            fallback_height
        };
        if width <= 0 || height <= 0 {
            return;
        }
        let mut fbo = MpvOpenGlFbo {
            fbo: fbo_id,
            w: width,
            h: height,
            internal_format: 0,
        };
        let mut flip_y: c_int = 1;
        let mut block: c_int = 0;
        let mut params = [
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_OPENGL_FBO,
                data: ptr::from_mut(&mut fbo).cast::<c_void>(),
            },
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_FLIP_Y,
                data: ptr::from_mut(&mut flip_y).cast::<c_void>(),
            },
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME,
                data: ptr::from_mut(&mut block).cast::<c_void>(),
            },
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_INVALID,
                data: ptr::null_mut(),
            },
        ];

        // SAFETY: called on the OpenGL thread with an active context.
        unsafe {
            let _ = (self.api.render_context_render)(self.render_ctx, params.as_mut_ptr());
            (self.api.render_context_report_swap)(self.render_ctx);
        }
    }

    /// Starts playing `url`, replacing any active media.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError::Backend`] if `url` contains a NUL byte or mpv rejects it.
    pub fn load_url(&self, url: &str) -> Result<(), PlayerError> {
        self.run_command(&["loadfile", url, "replace"])
    }

    /// Pauses or resumes playback.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError::Backend`] if mpv rejects the property update.
    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "boolean setter mirrors mpv pause flag property"
    )]
    pub fn set_paused(&self, paused: bool) -> Result<(), PlayerError> {
        let mut flag: c_int = i32::from(paused);
        self.set_property_raw("pause", MPV_FORMAT_FLAG, ptr::from_mut(&mut flag).cast())
    }

    /// Mutes or unmutes audio.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError::Backend`] if mpv rejects the property update.
    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "boolean setter mirrors mpv mute flag property"
    )]
    pub fn set_muted(&self, muted: bool) -> Result<(), PlayerError> {
        let mut flag: c_int = i32::from(muted);
        self.set_property_raw("mute", MPV_FORMAT_FLAG, ptr::from_mut(&mut flag).cast())
    }

    /// Sets volume on a `0.0..=1.0` scale (mapped to mpv `0..=100`).
    /// Non-finite values are ignored.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError::Backend`] if mpv rejects the property update.
    pub fn set_volume(&self, volume_0_to_1: f64) -> Result<(), PlayerError> {
        if !volume_0_to_1.is_finite() {
            return Ok(());
        }
        let mut vol: c_double = (volume_0_to_1.clamp(0.0, 1.0)) * 100.0;
        self.set_property_raw("volume", MPV_FORMAT_DOUBLE, ptr::from_mut(&mut vol).cast())
    }

    /// Seeks to an absolute timestamp in seconds. Non-finite values are ignored.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError::Backend`] if mpv rejects the seek command.
    pub fn seek_absolute(&self, seconds: f64) -> Result<(), PlayerError> {
        if !seconds.is_finite() {
            return Ok(());
        }
        let target = format!("{:.3}", seconds.max(0.0));
        self.run_command(&["seek", &target, "absolute"])
    }

    /// Selects a 1-based audio track (`aid`), or `"auto"` when `None`.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError::Backend`] if mpv rejects the property update.
    pub fn set_audio_track(&self, ordinal: Option<i64>) -> Result<(), PlayerError> {
        let val = ordinal
            .filter(|n| *n > 0)
            .map_or_else(|| "auto".to_owned(), |n| n.to_string());
        self.set_property_string("aid", &val)
    }

    /// Selects a 1-based subtitle track (`sid`), or `"no"` when `None`.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError::Backend`] if mpv rejects the property update.
    pub fn set_subtitle_track(&self, ordinal: Option<i64>) -> Result<(), PlayerError> {
        let val = ordinal
            .filter(|n| *n > 0)
            .map_or_else(|| "no".to_owned(), |n| n.to_string());
        self.set_property_string("sid", &val)
    }

    fn set_property_string(&self, name: &str, value: &str) -> Result<(), PlayerError> {
        let c_val = CString::new(value)
            .map_err(|e| PlayerError::Backend(format!("invalid mpv value for {name}: {e}")))?;
        let mut ptr_val: *const c_char = c_val.as_ptr();
        self.set_property_raw(name, MPV_FORMAT_STRING, ptr::from_mut(&mut ptr_val).cast())
    }

    fn set_property_raw(
        &self,
        name: &str,
        format: c_int,
        data: *mut c_void,
    ) -> Result<(), PlayerError> {
        if self.handle.is_null() {
            return Err(PlayerError::NotLoaded);
        }
        let c_name = CString::new(name)
            .map_err(|e| PlayerError::Backend(format!("invalid mpv property {name}: {e}")))?;
        // Use async property updates so GTK's render thread never deadlocks waiting on mpv core.
        // SAFETY: `handle` is valid and `data` matches `format`; libmpv copies the value synchronously.
        let rc =
            unsafe { (self.api.set_property_async)(self.handle, 0, c_name.as_ptr(), format, data) };
        if rc < 0 {
            return Err(PlayerError::Backend(format!(
                "mpv_set_property_async({name}) failed: {}",
                self.api.err_msg(rc)
            )));
        }
        Ok(())
    }

    fn run_command(&self, args: &[&str]) -> Result<(), PlayerError> {
        if self.handle.is_null() {
            return Err(PlayerError::NotLoaded);
        }
        let c_args: Vec<CString> = args
            .iter()
            .map(|a| {
                CString::new(*a)
                    .map_err(|e| PlayerError::Backend(format!("mpv command arg contains NUL: {e}")))
            })
            .collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const c_char> = c_args.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(ptr::null());
        // Use async commands so GTK's render thread never blocks waiting on mpv core.
        // SAFETY: `handle` is valid and `ptrs` is a NULL-terminated array of C strings
        // (copied synchronously by `mpv_command_async`).
        let rc = unsafe { (self.api.command_async)(self.handle, 0, ptrs.as_ptr()) };
        if rc < 0 {
            return Err(PlayerError::Backend(format!(
                "mpv_command_async failed: {}",
                self.api.err_msg(rc)
            )));
        }
        Ok(())
    }

    /// Drains all queued `libmpv` events without blocking.
    #[must_use]
    pub fn drain_events(&self) -> Vec<MpvGlEvent> {
        let mut out = Vec::new();
        if self.handle.is_null() {
            return out;
        }
        loop {
            // SAFETY: `handle` is valid; timeout 0.0 is non-blocking.
            let ev_ptr = unsafe { (self.api.wait_event)(self.handle, 0.0) };
            if ev_ptr.is_null() {
                break;
            }
            // SAFETY: libmpv returns a valid event pointer until the next `mpv_wait_event`.
            let ev = unsafe { &*ev_ptr };
            if ev.event_id == MPV_EVENT_NONE {
                break;
            }
            match ev.event_id {
                MPV_EVENT_FILE_LOADED => out.push(MpvGlEvent::FileLoaded),
                MPV_EVENT_END_FILE if !ev.data.is_null() => {
                    // SAFETY: `MPV_EVENT_END_FILE` carries `mpv_event_end_file*`.
                    let end = unsafe { &*ev.data.cast::<MpvEventEndFile>() };
                    if end.reason == MPV_END_FILE_REASON_EOF {
                        out.push(MpvGlEvent::Ended);
                    } else if end.reason == MPV_END_FILE_REASON_ERROR {
                        out.push(MpvGlEvent::Error(self.api.err_msg(end.error)));
                    }
                }
                MPV_EVENT_PROPERTY_CHANGE if !ev.data.is_null() => {
                    // SAFETY: `MPV_EVENT_PROPERTY_CHANGE` carries `mpv_event_property*`.
                    let prop = unsafe { &*ev.data.cast::<MpvEventProperty>() };
                    if prop.data.is_null() {
                        continue;
                    }
                    match (ev.reply_userdata, prop.format) {
                        (PROP_TIME_POS, MPV_FORMAT_DOUBLE) => {
                            // SAFETY: format is `MPV_FORMAT_DOUBLE`.
                            let val = unsafe { *prop.data.cast::<c_double>() };
                            if val.is_finite() {
                                out.push(MpvGlEvent::Position(val));
                            }
                        }
                        (PROP_DURATION, MPV_FORMAT_DOUBLE) => {
                            // SAFETY: format is `MPV_FORMAT_DOUBLE`.
                            let val = unsafe { *prop.data.cast::<c_double>() };
                            if val.is_finite() && val > 0.0 {
                                out.push(MpvGlEvent::Duration(val));
                            }
                        }
                        (PROP_PAUSE, MPV_FORMAT_FLAG) => {
                            // SAFETY: format is `MPV_FORMAT_FLAG`.
                            let flag = unsafe { *prop.data.cast::<c_int>() };
                            out.push(MpvGlEvent::Paused(flag != 0));
                        }
                        (PROP_PAUSED_FOR_CACHE, MPV_FORMAT_FLAG) => {
                            // SAFETY: format is `MPV_FORMAT_FLAG`.
                            let flag = unsafe { *prop.data.cast::<c_int>() };
                            out.push(MpvGlEvent::Buffering(flag != 0));
                        }
                        (PROP_VIDEO_W, MPV_FORMAT_INT64) => {
                            // SAFETY: format is `MPV_FORMAT_INT64`.
                            let val = unsafe { *prop.data.cast::<i64>() };
                            if val > 0 {
                                out.push(MpvGlEvent::VideoWidth(val));
                            }
                        }
                        (PROP_VIDEO_H, MPV_FORMAT_INT64) => {
                            // SAFETY: format is `MPV_FORMAT_INT64`.
                            let val = unsafe { *prop.data.cast::<i64>() };
                            if val > 0 {
                                out.push(MpvGlEvent::VideoHeight(val));
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Releases the OpenGL render context (only if a GL context is current) and
    /// terminates `libmpv`.
    pub fn destroy_gl(&mut self) {
        if !self.render_ctx.is_null() {
            // SAFETY: clearing the update callback is safe from any thread;
            // only free the GL render context when an OpenGL context is current.
            unsafe {
                (self.api.render_context_set_update_callback)(
                    self.render_ctx,
                    None,
                    ptr::null_mut(),
                );
                if self.api.gl.has_current_context() {
                    (self.api.render_context_free)(self.render_ctx);
                }
            }
            self.render_ctx = ptr::null_mut();
        }
        if !self.handle.is_null() {
            // SAFETY: clearing wakeup callback and terminating mpv (joins worker threads).
            unsafe {
                (self.api.set_wakeup_callback)(self.handle, None, ptr::null_mut());
                (self.api.terminate_destroy)(self.handle);
            }
            self.handle = ptr::null_mut();
        }
        if !self.render_cb_ptr.is_null() {
            // SAFETY: mpv render context is freed / callbacks cleared; reclaiming Box.
            drop(unsafe { Box::from_raw(self.render_cb_ptr) });
            self.render_cb_ptr = ptr::null_mut();
        }
        if !self.wakeup_cb_ptr.is_null() {
            // SAFETY: mpv is terminated; reclaiming Box.
            drop(unsafe { Box::from_raw(self.wakeup_cb_ptr) });
            self.wakeup_cb_ptr = ptr::null_mut();
        }
    }
}

impl Drop for MpvGlPlayer {
    fn drop(&mut self) {
        self.destroy_gl();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[test]
    fn init_mpv_locale_is_thread_safe_and_idempotent() {
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(init_mpv_locale);
            }
        });
    }

    #[test]
    fn trampolines_tolerate_null_and_invoke_boxed_callback() {
        // SAFETY: passing null pointers directly tests the null-guard branches.
        unsafe {
            assert!(gl_get_proc_address(ptr::null_mut(), ptr::null()).is_null());
            assert!(gl_get_proc_address(ptr::null_mut(), c"glGetIntegerv".as_ptr()).is_null());
            trampoline_callback(ptr::null_mut());
        }

        let hits = Arc::new(AtomicUsize::new(0));
        let cb: BoxedCallback = {
            let hits = Arc::clone(&hits);
            Arc::new(move || {
                hits.fetch_add(1, Ordering::Relaxed);
            })
        };
        let raw = Box::into_raw(Box::new(cb));
        // SAFETY: `raw` is a valid `Box<BoxedCallback>` pointer, reclaimed right after.
        unsafe {
            trampoline_callback(raw.cast::<c_void>());
            trampoline_callback(raw.cast::<c_void>());
            drop(Box::from_raw(raw));
        }
        assert_eq!(hits.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn new_without_gl_context_returns_error_cleanly() {
        let err = MpvGlPlayer::new(|| {}, || {}).expect_err("must reject missing GL context");
        assert!(matches!(err, PlayerError::Backend(_)));
    }

    #[test]
    fn gl_loader_handles_missing_symbols_safely() {
        let Ok(loader) = GlLoader::load() else {
            return;
        };
        assert!(!loader.has_current_context());
        // SAFETY: passing a static NUL-terminated nonexistent symbol name.
        let missing = unsafe {
            GlLoader::dlsym_from(
                loader.gl.as_ref(),
                c"finsh_definitely_nonexistent_gl_symbol_999".as_ptr(),
            )
        };
        assert!(missing.is_null());
    }

    #[test]
    fn headless_libmpv_lifecycle_handles_edge_inputs_and_double_destroy() {
        let Ok(api) = mpv_api() else {
            // Host/CI has no libmpv.so.2 installed; skip cleanly.
            return;
        };
        init_mpv_locale();
        // SAFETY: creating an isolated headless `vo=null` libmpv handle for testing.
        let handle = unsafe { (api.create)() };
        assert!(!handle.is_null());

        let mut player = MpvGlPlayer {
            api,
            gl_get_integerv: None,
            handle,
            render_ctx: ptr::null_mut(),
            render_cb_ptr: ptr::null_mut(),
            wakeup_cb_ptr: ptr::null_mut(),
        };

        player.set_option_string("vo", "null").expect("vo=null");
        player.set_option_string("ao", "null").expect("ao=null");
        player
            .set_option_string("terminal", "no")
            .expect("terminal=no");

        // NUL-byte rejection on option, URL, and property strings.
        assert!(player.set_option_string("vo\0bad", "null").is_err());
        assert!(player.set_option_string("vo", "nu\0ll").is_err());

        // SAFETY: handle is valid and configured with `vo=null`.
        assert!(unsafe { (api.initialize)(player.handle) } >= 0);

        assert!(player.load_url("http://example.invalid/\0bad").is_err());
        assert!(player.set_property_string("sid", "1\0bad").is_err());

        // Edge numeric / boolean / track values should never error or panic.
        player.set_paused(true).expect("pause");
        player.set_paused(false).expect("unpause");
        player.set_muted(true).expect("mute");
        player.set_volume(f64::NAN).expect("nan volume ignored");
        player
            .set_volume(f64::INFINITY)
            .expect("inf volume ignored");
        player.set_volume(-10.0).expect("clamped low volume");
        player.set_volume(5.0).expect("clamped high volume");
        player.seek_absolute(f64::NAN).expect("nan seek ignored");
        player
            .seek_absolute(f64::NEG_INFINITY)
            .expect("inf seek ignored");
        player.seek_absolute(-5.0).expect("negative seek clamped");
        player.set_audio_track(None).expect("aid auto");
        player
            .set_audio_track(Some(-1))
            .expect("aid negative->auto");
        player.set_audio_track(Some(0)).expect("aid zero->auto");
        player.set_audio_track(Some(1)).expect("aid 1");
        player.set_subtitle_track(None).expect("sid no");
        player
            .set_subtitle_track(Some(-1))
            .expect("sid negative->no");
        player.set_subtitle_track(Some(1)).expect("sid 1");

        // Rendering with no render context / invalid sizes is a safe no-op.
        assert!(!player.should_render());
        player.render_current_fbo(0, 0);
        player.render_current_fbo(-100, -100);

        let _events = player.drain_events();

        // Double `destroy_gl` + `Drop` must be completely idempotent and reject post-destroy calls.
        player.destroy_gl();
        player.destroy_gl();
        assert!(matches!(
            player.set_paused(true),
            Err(PlayerError::NotLoaded)
        ));
        assert!(matches!(
            player.load_url("http://x"),
            Err(PlayerError::NotLoaded)
        ));
        assert_eq!(player.drain_events(), Vec::<MpvGlEvent>::new());
        drop(player);
    }
}
