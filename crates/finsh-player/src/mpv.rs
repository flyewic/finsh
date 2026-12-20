//! Safe `libmpv` playback engine built on top of `mpv_ffi`.

use std::fmt;
use std::sync::Arc;

use finsh_core::{PlaybackState, PlaybackStatus};

use crate::mpv_ffi::{
    MPV_END_FILE_REASON_EOF, MPV_END_FILE_REASON_ERROR, MPV_EVENT_END_FILE, MPV_EVENT_FILE_LOADED,
    MPV_EVENT_SHUTDOWN, MpvRaw, load,
};
use crate::{MediaPlayer, PlaybackSource, PlayerError};

/// Events drained from the `libmpv` event queue.
#[derive(Debug, Clone, PartialEq)]
pub enum MpvEvent {
    /// Media headers loaded and playback is ready.
    Loaded {
        /// Total duration in seconds, if known.
        duration_secs: f64,
    },
    /// Stream reached end of file.
    Ended,
    /// Playback failed with an error message.
    Error(String),
}

/// Returns `true` when `libmpv` is dynamically available on this machine.
#[must_use]
pub fn is_mpv_available() -> bool {
    load().is_some()
}

/// Safe wrapper over a `libmpv` playback + software render context.
pub struct MpvEngine {
    raw: MpvRaw,
    state: PlaybackState,
}

impl fmt::Debug for MpvEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MpvEngine")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

impl MpvEngine {
    /// Creates a new `libmpv` engine configured for embedded rendering.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError::Backend`] if `libmpv` cannot be loaded or initialized.
    pub fn new() -> Result<Self, PlayerError> {
        let raw = MpvRaw::new().map_err(PlayerError::Backend)?;
        Ok(Self {
            raw,
            state: PlaybackState::default(),
        })
    }

    /// Registers a callback invoked by `libmpv` whenever a new video frame is ready.
    pub fn set_update_callback(&mut self, cb: Arc<dyn Fn() + Send + Sync>) {
        self.raw.set_update_callback(cb);
    }

    /// Loads a media URL, optionally starting at `start_secs`.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError::Backend`] if `loadfile` fails.
    pub fn load_url(&mut self, url: &str, start_secs: Option<f64>) -> Result<(), PlayerError> {
        if let Some(secs) = start_secs.filter(|s| *s > 0.5) {
            let start_opt = format!("+{secs:.3}");
            let _ = self.raw.set_property_string("start", &start_opt);
        } else {
            let _ = self.raw.set_property_string("start", "none");
        }
        self.raw
            .command(&["loadfile", url, "replace"])
            .map_err(PlayerError::Backend)?;
        self.state.status = PlaybackStatus::Playing;
        Ok(())
    }

    /// Sets paused state.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError::Backend`] if `libmpv` rejects the property update.
    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "matches player paused flag"
    )]
    pub fn set_paused(&mut self, paused: bool) -> Result<(), PlayerError> {
        self.raw
            .set_property_flag("pause", paused)
            .map_err(PlayerError::Backend)?;
        if self.state.status != PlaybackStatus::Idle {
            self.state.status = if paused {
                PlaybackStatus::Paused
            } else {
                PlaybackStatus::Playing
            };
        }
        Ok(())
    }

    /// Sets muted state.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError::Backend`] if `libmpv` rejects the property update.
    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "matches player muted flag"
    )]
    pub fn set_muted(&self, muted: bool) -> Result<(), PlayerError> {
        self.raw
            .set_property_flag("mute", muted)
            .map_err(PlayerError::Backend)
    }

    /// Sets playback volume (`0.0..=1.0`, mapped to mpv's `0..=100`).
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError::Backend`] if `libmpv` rejects the property update.
    pub fn set_volume(&self, volume: f64) -> Result<(), PlayerError> {
        let clamped = (volume.clamp(0.0, 1.0)) * 100.0;
        self.raw
            .set_property_double("volume", clamped)
            .map_err(PlayerError::Backend)
    }

    /// Seeks to an absolute timestamp in seconds.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError::Backend`] if the seek command fails.
    pub fn seek_seconds(&mut self, secs: f64) -> Result<(), PlayerError> {
        let target = secs.max(0.0);
        let pos = format!("{target:.3}");
        self.raw
            .command(&["seek", &pos, "absolute"])
            .map_err(PlayerError::Backend)?;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "target is clamped >= 0.0"
        )]
        {
            self.state.position_ms = (target * 1000.0) as u64;
        }
        Ok(())
    }

    /// Loads an external subtitle URL or hides subtitles when `None`.
    pub fn set_subtitle_url(&self, url: Option<&str>) {
        match url {
            Some(src) if !src.is_empty() => {
                let _ = self.raw.command(&["sub-add", src, "select"]);
                let _ = self.raw.set_property_flag("sub-visibility", true);
            }
            _ => {
                let _ = self.raw.set_property_string("sid", "no");
                let _ = self.raw.set_property_flag("sub-visibility", false);
            }
        }
    }

    /// Stops playback and clears the current playlist.
    pub fn stop_playback(&mut self) {
        let _ = self.raw.command(&["stop"]);
        self.state = PlaybackState::default();
    }

    /// Returns `(current_time_secs, duration_secs)` from `libmpv`.
    #[must_use]
    pub fn timing_secs(&self) -> (f64, f64) {
        let pos = self
            .raw
            .get_property_double("time-pos")
            .unwrap_or(0.0)
            .max(0.0);
        let dur = self
            .raw
            .get_property_double("duration")
            .unwrap_or(0.0)
            .max(0.0);
        (pos, dur)
    }

    /// Renders the latest video frame into an RGBA buffer (`width * height * 4` bytes).
    ///
    /// Pass `force_redraw = true` after resizing the target texture while paused.
    /// Returns `true` when a frame was written into `buf`.
    #[expect(clippy::fn_params_excessive_bools, reason = "force_redraw flag")]
    pub fn render_rgba(&self, width: u32, height: u32, buf: &mut [u8], force_redraw: bool) -> bool {
        self.raw.render_rgba(width, height, buf, force_redraw)
    }

    /// Drains all pending `libmpv` events without blocking.
    pub fn poll_events(&mut self) -> Vec<MpvEvent> {
        let mut events = Vec::new();
        while let Some((event_id, end_info)) = self.raw.poll_event() {
            match event_id {
                MPV_EVENT_FILE_LOADED => {
                    let (_, dur) = self.timing_secs();
                    events.push(MpvEvent::Loaded { duration_secs: dur });
                }
                MPV_EVENT_END_FILE => {
                    if let Some((reason, err_code)) = end_info {
                        if reason == MPV_END_FILE_REASON_EOF {
                            self.state.status = PlaybackStatus::Idle;
                            events.push(MpvEvent::Ended);
                        } else if reason == MPV_END_FILE_REASON_ERROR {
                            self.state.status = PlaybackStatus::Idle;
                            events.push(MpvEvent::Error(self.raw.err_str(err_code)));
                        }
                    }
                }
                MPV_EVENT_SHUTDOWN => {
                    self.state.status = PlaybackStatus::Idle;
                    break;
                }
                _ => {}
            }
        }
        events
    }
}

impl MediaPlayer for MpvEngine {
    fn load(&mut self, source: PlaybackSource) -> Result<(), PlayerError> {
        #[expect(clippy::cast_precision_loss, reason = "ms to seconds conversion")]
        let start_secs = if source.start_position_ms > 0 {
            Some(source.start_position_ms as f64 / 1000.0)
        } else {
            None
        };
        self.load_url(&source.stream_url, start_secs)?;
        self.state = PlaybackState {
            item_id: Some(source.item_id),
            status: PlaybackStatus::Playing,
            position_ms: source.start_position_ms,
            duration_ms: source.duration_ms,
            audio_track_index: None,
            subtitle_track_index: None,
        };
        Ok(())
    }

    fn pause(&mut self) -> Result<(), PlayerError> {
        if self.state.item_id.is_none() {
            return Err(PlayerError::NotLoaded);
        }
        self.set_paused(true)
    }

    fn resume(&mut self) -> Result<(), PlayerError> {
        if self.state.item_id.is_none() {
            return Err(PlayerError::NotLoaded);
        }
        self.set_paused(false)
    }

    fn seek_ms(&mut self, position_ms: u64) -> Result<(), PlayerError> {
        if self.state.item_id.is_none() {
            return Err(PlayerError::NotLoaded);
        }
        #[expect(clippy::cast_precision_loss, reason = "ms to seconds conversion")]
        self.seek_seconds(position_ms as f64 / 1000.0)
    }

    fn stop(&mut self) {
        self.stop_playback();
    }

    fn state(&self) -> PlaybackState {
        let mut snapshot = self.state.clone();
        if snapshot.item_id.is_some() {
            let (pos, dur) = self.timing_secs();
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "timing_secs is clamped >= 0.0"
            )]
            {
                if pos > 0.0 {
                    snapshot.position_ms = (pos * 1000.0) as u64;
                }
                if dur > 0.0 {
                    snapshot.duration_ms = (dur * 1000.0) as u64;
                }
            }
        }
        snapshot
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probes_and_initializes_mpv_when_installed() {
        if !is_mpv_available() {
            return;
        }
        let mut engine = match MpvEngine::new() {
            Ok(e) => e,
            Err(err) => {
                // In headless containers without audio/video drivers, mpv init may fail cleanly.
                let _ = err;
                return;
            }
        };
        assert_eq!(engine.state().status, PlaybackStatus::Idle);
        engine.stop();
    }
}
