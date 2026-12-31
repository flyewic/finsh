//! Linux `gtk4::GLArea` + `libmpv` OpenGL native component (`finsh/mpv`).
//!
//! Zero `unsafe` code here: all FFI lives in `finsh_player::MpvGlPlayer`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use finsh_player::{MpvGlEvent, MpvGlPlayer};
use nsh_core::JsonValue;
use nsh_platform_linux::gtk4 as gtk;
use nsh_platform_linux::gtk4::glib;
use nsh_platform_linux::gtk4::prelude::*;
use nsh_platform_linux::{ComponentContext, NativeComponent};
use serde_json::json;

struct Inner {
    ctx: ComponentContext,
    player: Option<MpvGlPlayer>,
    pending_src: Option<String>,
    current_src: Option<String>,
    paused: bool,
    muted: bool,
    volume: f64,
    audio_track: Option<i64>,
    subtitle_track: Option<i64>,
    duration: f64,
    video_w: i64,
    video_h: i64,
    loaded_emitted: bool,
    last_progress_emit: Option<Instant>,
}

impl Inner {
    fn apply_initial_state(&mut self) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        drop(player.set_paused(self.paused));
        drop(player.set_muted(self.muted));
        drop(player.set_volume(self.volume));
        drop(player.set_audio_track(self.audio_track));
        drop(player.set_subtitle_track(self.subtitle_track));
        if let Some(src) = self.pending_src.take().or_else(|| self.current_src.clone()) {
            self.current_src = Some(src.clone());
            self.loaded_emitted = false;
            if let Err(err) = player.load_url(&src) {
                self.ctx
                    .emit("error", json!({ "message": err.to_string() }));
            }
        }
    }

    fn drain_events(&mut self) {
        let events = match self.player.as_ref() {
            Some(player) => player.drain_events(),
            None => return,
        };
        for ev in events {
            match ev {
                MpvGlEvent::FileLoaded => {
                    self.maybe_emit_load();
                }
                MpvGlEvent::Duration(d) => {
                    self.duration = d;
                    self.maybe_emit_load();
                }
                MpvGlEvent::VideoWidth(w) => {
                    self.video_w = w;
                    self.emit_video_size();
                    self.maybe_emit_load();
                }
                MpvGlEvent::VideoHeight(h) => {
                    self.video_h = h;
                    self.emit_video_size();
                    self.maybe_emit_load();
                }
                MpvGlEvent::Position(sec) => {
                    let now = Instant::now();
                    let should_emit = self
                        .last_progress_emit
                        .is_none_or(|prev| now.duration_since(prev) >= Duration::from_millis(250));
                    if should_emit {
                        self.last_progress_emit = Some(now);
                        self.ctx.emit("progress", json!({ "currentTime": sec }));
                    }
                }
                MpvGlEvent::Buffering(is_buffering) => {
                    self.ctx
                        .emit("buffer", json!({ "isBuffering": is_buffering }));
                }
                MpvGlEvent::Ended => {
                    self.ctx.emit("end", json!({}));
                }
                MpvGlEvent::Error(message) => {
                    self.ctx.emit("error", json!({ "message": message }));
                }
                MpvGlEvent::Paused(_) => {}
            }
        }
    }

    fn emit_video_size(&self) {
        if self.video_w > 0 && self.video_h > 0 {
            self.ctx.emit(
                "resize",
                json!({
                    "width": self.video_w,
                    "height": self.video_h,
                }),
            );
        }
    }

    fn maybe_emit_load(&mut self) {
        if self.loaded_emitted || self.duration <= 0.0 {
            return;
        }
        self.loaded_emitted = true;
        self.ctx.emit(
            "load",
            json!({
                "duration": self.duration,
                "size": {
                    "width": self.video_w.max(0),
                    "height": self.video_h.max(0),
                },
            }),
        );
    }
}

/// Embedded `libmpv` video surface backed by `gtk4::GLArea`.
pub(crate) struct MpvGlComponent {
    area: gtk::GLArea,
    state: Rc<RefCell<Inner>>,
}

impl MpvGlComponent {
    pub(crate) fn new(ctx: ComponentContext) -> Self {
        let area = gtk::GLArea::new();
        area.set_auto_render(false);
        area.set_has_depth_buffer(false);
        area.set_has_stencil_buffer(false);
        area.set_hexpand(true);
        area.set_vexpand(true);

        let state = Rc::new(RefCell::new(Inner {
            ctx,
            player: None,
            pending_src: None,
            current_src: None,
            paused: false,
            muted: false,
            volume: 1.0,
            audio_track: None,
            subtitle_track: None,
            duration: 0.0,
            video_w: 0,
            video_h: 0,
            loaded_emitted: false,
            last_progress_emit: None,
        }));

        let wakeup_pending = Arc::new(AtomicBool::new(false));
        Self::connect_signals(&area, &state, wakeup_pending);

        Self { area, state }
    }

    fn connect_signals(
        area: &gtk::GLArea,
        state: &Rc<RefCell<Inner>>,
        wakeup_pending: Arc<AtomicBool>,
    ) {
        {
            let state_realize = Rc::clone(state);
            let wakeup_flag = Arc::clone(&wakeup_pending);
            area.connect_realize(move |gl_area| {
                gl_area.make_current();
                if let Some(err) = gl_area.error() {
                    state_realize.borrow().ctx.emit(
                        "error",
                        json!({ "message": format!("GLArea error: {err}") }),
                    );
                    return;
                }

                let render_queued = Arc::new(AtomicBool::new(false));
                let weak_area = glib::SendWeakRef::from(gl_area.downgrade());
                let on_render = {
                    let render_queued = Arc::clone(&render_queued);
                    move || {
                        if !render_queued.swap(true, Ordering::AcqRel) {
                            let weak_area = weak_area.clone();
                            let render_queued = Arc::clone(&render_queued);
                            glib::MainContext::default().invoke(move || {
                                render_queued.store(false, Ordering::Release);
                                if let Some(a) = weak_area.upgrade() {
                                    a.queue_render();
                                }
                            });
                        }
                    }
                };
                let on_wakeup = {
                    let wakeup_flag = Arc::clone(&wakeup_flag);
                    move || {
                        wakeup_flag.store(true, Ordering::Release);
                    }
                };

                match MpvGlPlayer::new(on_render, on_wakeup) {
                    Ok(player) => {
                        let mut inner = state_realize.borrow_mut();
                        inner.player = Some(player);
                        inner.apply_initial_state();
                    }
                    Err(err) => {
                        state_realize
                            .borrow()
                            .ctx
                            .emit("error", json!({ "message": err.to_string() }));
                    }
                }
            });
        }

        {
            let state_render = Rc::clone(state);
            area.connect_render(move |gl_area, _gl_ctx| {
                let scale = gl_area.scale_factor().max(1);
                let width = gl_area.width().saturating_mul(scale);
                let height = gl_area.height().saturating_mul(scale);
                let inner = state_render.borrow();
                if let Some(player) = inner.player.as_ref() {
                    let _updated = player.should_render();
                    player.render_current_fbo(width, height);
                }
                glib::Propagation::Stop
            });
        }

        {
            let state_unrealize = Rc::clone(state);
            area.connect_unrealize(move |gl_area| {
                if gl_area.is_realized() {
                    gl_area.make_current();
                }
                let inner = &mut *state_unrealize.borrow_mut();
                if inner.pending_src.is_none() {
                    inner.pending_src.clone_from(&inner.current_src);
                }
                if let Some(mut player) = inner.player.take() {
                    player.destroy_gl();
                }
            });
        }

        {
            let weak_state = Rc::downgrade(state);
            glib::timeout_add_local(Duration::from_millis(100), move || {
                let Some(rc) = weak_state.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                if wakeup_pending.swap(false, Ordering::AcqRel) {
                    rc.borrow_mut().drain_events();
                }
                glib::ControlFlow::Continue
            });
        }
    }
}

impl Drop for MpvGlComponent {
    fn drop(&mut self) {
        if self.area.is_realized() {
            self.area.make_current();
        }
        if let Some(mut player) = self.state.borrow_mut().player.take() {
            player.destroy_gl();
        }
    }
}

impl NativeComponent for MpvGlComponent {
    fn widget(&self) -> gtk::Widget {
        self.area.clone().upcast()
    }

    fn set_prop(&mut self, name: &str, value: Option<&JsonValue>) {
        let mut inner = self.state.borrow_mut();
        match name {
            "src" => {
                let Some(src) = value.and_then(JsonValue::as_str).filter(|s| !s.is_empty()) else {
                    return;
                };
                if inner.current_src.as_deref() == Some(src) {
                    return;
                }
                if inner.player.is_some() {
                    inner.current_src = Some(src.to_owned());
                    inner.loaded_emitted = false;
                    inner.duration = 0.0;
                    inner.last_progress_emit = None;
                    let load_res = inner.player.as_ref().map(|p| p.load_url(src));
                    if let Some(Err(err)) = load_res {
                        inner
                            .ctx
                            .emit("error", json!({ "message": err.to_string() }));
                    }
                } else {
                    inner.pending_src = Some(src.to_owned());
                }
            }
            "paused" => {
                let paused = value.and_then(JsonValue::as_bool).unwrap_or(false);
                inner.paused = paused;
                if let Some(player) = inner.player.as_ref() {
                    drop(player.set_paused(paused));
                }
            }
            "muted" => {
                let muted = value.and_then(JsonValue::as_bool).unwrap_or(false);
                inner.muted = muted;
                if let Some(player) = inner.player.as_ref() {
                    drop(player.set_muted(muted));
                }
            }
            "volume" => {
                let volume = value.and_then(JsonValue::as_f64).unwrap_or(1.0);
                inner.volume = volume;
                if let Some(player) = inner.player.as_ref() {
                    drop(player.set_volume(volume));
                }
            }
            "audioTrack" => {
                let track = value.and_then(JsonValue::as_i64).filter(|n| *n > 0);
                inner.audio_track = track;
                if let Some(player) = inner.player.as_ref() {
                    drop(player.set_audio_track(track));
                }
            }
            "subtitleTrack" => {
                let track = value.and_then(JsonValue::as_i64).filter(|n| *n > 0);
                inner.subtitle_track = track;
                if let Some(player) = inner.player.as_ref() {
                    drop(player.set_subtitle_track(track));
                }
            }
            _ => {}
        }
    }

    fn command(&mut self, name: &str, args: &JsonValue) {
        if name == "seek"
            && let Some(seconds) = args.get("seconds").and_then(JsonValue::as_f64)
            && let Some(player) = self.state.borrow().player.as_ref()
        {
            drop(player.seek_absolute(seconds));
        }
    }
}
