//! Workspace verification gate: fmt, layering, clippy, cargo test, nsh check, nsh test.
#![expect(clippy::print_stdout, reason = "CLI output")]

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Result, bail};

use crate::{codegen, deps};

static TEMP_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDataDir(PathBuf);

impl TempDataDir {
    fn new() -> Result<Self> {
        let seq = TEMP_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "finsh-xtask-data-{}-{nanos}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for TempDataDir {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

pub(crate) fn run() -> Result<()> {
    run_cmd("cargo", &["fmt", "--all", "--", "--check"], &[])?;
    deps::run()?;
    codegen::run(codegen::Mode::Check)?;
    run_cmd(
        "cargo",
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
        &[],
    )?;

    if has_wasm32_target() {
        run_cmd(
            "cargo",
            &[
                "check",
                "-p",
                "finsh-core",
                "-p",
                "finsh-engine",
                "--target",
                "wasm32-unknown-unknown",
            ],
            &[],
        )?;
    } else {
        println!("==> skipping wasm32 check (target wasm32-unknown-unknown not installed)");
    }

    // Isolate tests from any real saved Finsh session or OS keyring on the developer's machine.
    let cargo_temp_data = TempDataDir::new()?;
    let cargo_xdg = cargo_temp_data.0.to_string_lossy().into_owned();
    run_cmd(
        "cargo",
        &["test", "--workspace"],
        &[
            ("XDG_DATA_HOME", cargo_xdg.as_str()),
            ("FINSH_NO_KEYRING", "1"),
        ],
    )?;
    run_cmd("nsh", &["check"], &[])?;

    if has_program("oxlint") {
        run_cmd(
            "oxlint",
            &["--deny-warnings", "-c", ".oxlintrc.json", "."],
            &[],
        )?;
    } else {
        println!("==> skipping oxlint (oxlint not found on PATH)");
    }

    let nsh_temp_data = TempDataDir::new()?;
    let nsh_xdg = nsh_temp_data.0.to_string_lossy().into_owned();
    run_cmd(
        "nsh",
        &["test"],
        &[
            ("XDG_DATA_HOME", nsh_xdg.as_str()),
            ("FINSH_NO_KEYRING", "1"),
        ],
    )?;

    println!("xtask check: all checks passed");
    Ok(())
}

fn has_program(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .output()
        .is_ok_and(|out| out.status.success())
}

fn has_wasm32_target() -> bool {
    Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output()
        .is_ok_and(|out| {
            out.status.success()
                && String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .any(|line| line.trim() == "wasm32-unknown-unknown")
        })
}

fn run_cmd(program: &str, args: &[&str], envs: &[(&str, &str)]) -> Result<()> {
    println!("==> {program} {}", args.join(" "));
    let mut cmd = Command::new(program);
    cmd.args(args);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let status = cmd.status()?;
    if !status.success() {
        bail!("command failed: {program} {}", args.join(" "));
    }
    Ok(())
}
