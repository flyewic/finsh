//! Zero-FFI out-of-process `mpv` launcher with JSON-IPC progress tracking.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::PlayerError;

static IPC_SEQ: AtomicU64 = AtomicU64::new(1);

/// Snapshot of an external `mpv` playback session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalMpvStatus {
    /// Whether the external `mpv` process is currently running.
    pub active: bool,
    /// Current playback position in milliseconds.
    pub position_ms: u64,
    /// Media duration in milliseconds (0 until reported by `mpv`).
    pub duration_ms: u64,
    /// Whether playback is currently paused.
    pub is_paused: bool,
    /// Whether `mpv` has exited cleanly.
    pub ended: bool,
    /// Optional error message if launch or process execution failed.
    pub error: Option<String>,
}

/// Returns `true` when the `mpv` CLI executable is available on `PATH`.
pub fn is_external_mpv_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        Command::new("mpv")
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    })
}

/// Handle to a running out-of-process `mpv` player tracked via JSON IPC.
#[derive(Debug)]
pub struct ExternalMpv {
    status: Arc<Mutex<ExternalMpvStatus>>,
    stop_flag: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    ipc_path: PathBuf,
}

impl ExternalMpv {
    /// Spawns an external `mpv` window for `url` and tracks playback state via JSON IPC.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError::Backend`] if `url` is unsupported or `mpv` fails to spawn.
    pub fn launch(url: &str, title: &str, start_secs: f64) -> Result<Self, PlayerError> {
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err(PlayerError::Backend(
                "external mpv only accepts http:// or https:// stream URLs".to_owned(),
            ));
        }

        let seq = IPC_SEQ.fetch_add(1, Ordering::Relaxed);
        let ipc_path = make_ipc_path(seq);
        let mut cmd = Command::new("mpv");
        cmd.arg("--force-window=yes")
            .arg("--keep-open=no")
            .arg("--really-quiet")
            .arg(format!("--input-ipc-server={}", ipc_path.display()));
        if !title.trim().is_empty() {
            cmd.arg(format!("--force-media-title={}", title.trim()));
        }
        if start_secs.is_finite() && start_secs > 0.0 {
            cmd.arg(format!("--start={start_secs:.3}"));
        }
        cmd.arg("--")
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        let child = cmd
            .spawn()
            .map_err(|err| PlayerError::Backend(format!("failed to spawn mpv: {err}")))?;

        let status = Arc::new(Mutex::new(ExternalMpvStatus {
            active: true,
            ..ExternalMpvStatus::default()
        }));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let child_arc = Arc::new(Mutex::new(Some(child)));

        let t_status = Arc::clone(&status);
        let t_stop = Arc::clone(&stop_flag);
        let t_child = Arc::clone(&child_arc);
        let t_ipc = ipc_path.clone();

        drop(
            thread::Builder::new()
                .name(format!("finsh-mpv-ipc-{seq}"))
                .spawn(move || monitor_mpv(&t_status, &t_stop, &t_child, &t_ipc)),
        );

        Ok(Self {
            status,
            stop_flag,
            child: child_arc,
            ipc_path,
        })
    }

    /// Returns the latest playback snapshot reported by `mpv`.
    pub fn status(&self) -> ExternalMpvStatus {
        self.status
            .lock()
            .map_or_else(|_| ExternalMpvStatus::default(), |g| g.clone())
    }

    /// Terminates the external `mpv` process if it is still running.
    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Ok(mut guard) = self.child.lock()
            && let Some(mut child) = guard.take()
        {
            drop(child.kill());
            drop(child.wait());
        }
        if let Ok(mut guard) = self.status.lock() {
            guard.active = false;
            guard.ended = true;
        }
        #[cfg(unix)]
        drop(std::fs::remove_file(&self.ipc_path));
    }
}

impl Drop for ExternalMpv {
    fn drop(&mut self) {
        self.stop();
    }
}

fn make_ipc_path(seq: u64) -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(format!(r"\\.\pipe\finsh-mpv-{}-{seq}", std::process::id()))
    }
    #[cfg(not(windows))]
    {
        std::env::temp_dir().join(format!("finsh-mpv-{}-{seq}.sock", std::process::id()))
    }
}

fn secs_to_ms(secs: f64) -> Option<u64> {
    if !secs.is_finite() || secs < 0.0 {
        return None;
    }
    let ms = (secs * 1000.0).round();
    #[expect(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped finite non-negative milliseconds to u64"
    )]
    Some(ms as u64)
}

fn apply_ipc_line(line: &str, status: &Mutex<ExternalMpvStatus>) {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(line) else {
        return;
    };
    if val.get("event").and_then(serde_json::Value::as_str) != Some("property-change") {
        return;
    }
    let Some(name) = val.get("name").and_then(serde_json::Value::as_str) else {
        return;
    };
    let Ok(mut guard) = status.lock() else {
        return;
    };
    match name {
        "time-pos" => {
            if let Some(ms) = val
                .get("data")
                .and_then(serde_json::Value::as_f64)
                .and_then(secs_to_ms)
            {
                guard.position_ms = ms;
            }
        }
        "duration" => {
            if let Some(ms) = val
                .get("data")
                .and_then(serde_json::Value::as_f64)
                .and_then(secs_to_ms)
            {
                guard.duration_ms = ms;
            }
        }
        "pause" => {
            if let Some(paused) = val.get("data").and_then(serde_json::Value::as_bool) {
                guard.is_paused = paused;
            }
        }
        _ => {}
    }
}

fn child_has_exited(child_arc: &Mutex<Option<Child>>) -> bool {
    let Ok(mut guard) = child_arc.lock() else {
        return true;
    };
    let Some(child) = guard.as_mut() else {
        return true;
    };
    match child.try_wait() {
        Ok(Some(_)) => {
            drop(guard.take());
            true
        }
        Ok(None) => false,
        Err(_) => true,
    }
}

#[cfg(unix)]
fn monitor_mpv(
    status: &Mutex<ExternalMpvStatus>,
    stop_flag: &AtomicBool,
    child_arc: &Mutex<Option<Child>>,
    ipc_path: &std::path::Path,
) {
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::os::unix::net::UnixStream;

    // Wait briefly for mpv to bind its IPC socket.
    let mut stream = None;
    for _ in 0..40 {
        if stop_flag.load(Ordering::Relaxed) || child_has_exited(child_arc) {
            break;
        }
        if let Ok(conn) = UnixStream::connect(ipc_path) {
            stream = Some(conn);
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }

    if let Some(mut conn) = stream {
        drop(conn.set_read_timeout(Some(Duration::from_millis(250))));
        let commands = concat!(
            "{\"command\":[\"observe_property\",1,\"time-pos\"]}\n",
            "{\"command\":[\"observe_property\",2,\"duration\"]}\n",
            "{\"command\":[\"observe_property\",3,\"pause\"]}\n"
        );
        if conn.write_all(commands.as_bytes()).is_ok() {
            let mut reader = BufReader::new(conn);
            let mut line = String::new();
            while !stop_flag.load(Ordering::Relaxed) {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) => apply_ipc_line(&line, status),
                    Err(err)
                        if matches!(
                            err.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                        ) =>
                    {
                        if child_has_exited(child_arc) {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        }
    }

    // Reap child process if still present.
    while !stop_flag.load(Ordering::Relaxed) && !child_has_exited(child_arc) {
        thread::sleep(Duration::from_millis(100));
    }
    if let Ok(mut guard) = status.lock() {
        guard.active = false;
        guard.ended = true;
    }
    drop(std::fs::remove_file(ipc_path));
}

#[cfg(not(unix))]
fn monitor_mpv(
    status: &Mutex<ExternalMpvStatus>,
    stop_flag: &AtomicBool,
    child_arc: &Mutex<Option<Child>>,
    _ipc_path: &std::path::Path,
) {
    while !stop_flag.load(Ordering::Relaxed) && !child_has_exited(child_arc) {
        thread::sleep(Duration::from_millis(150));
    }
    if let Ok(mut guard) = status.lock() {
        guard.active = false;
        guard.ended = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_http_stream_urls() {
        let err = ExternalMpv::launch("file:///etc/passwd", "Bad", 0.0).expect_err("reject file");
        assert!(err.to_string().contains("http"));
    }

    #[test]
    fn parses_mpv_property_change_ipc_events() {
        let status = Mutex::new(ExternalMpvStatus {
            active: true,
            ..ExternalMpvStatus::default()
        });
        apply_ipc_line(
            r#"{"event":"property-change","id":1,"name":"time-pos","data":42.5}"#,
            &status,
        );
        apply_ipc_line(
            r#"{"event":"property-change","id":2,"name":"duration","data":120.0}"#,
            &status,
        );
        apply_ipc_line(
            r#"{"event":"property-change","id":3,"name":"pause","data":true}"#,
            &status,
        );
        let snap = status.lock().expect("lock").clone();
        assert_eq!(snap.position_ms, 42_500);
        assert_eq!(snap.duration_ms, 120_000);
        assert!(snap.is_paused);
    }
}
