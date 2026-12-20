//! Workspace verification gate: fmt, layering, clippy, cargo test, nsh check, nsh test.
#![expect(clippy::print_stdout, reason = "CLI output")]

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use anyhow::{Result, bail};

use crate::deps;

struct TempDataDir(PathBuf);

impl TempDataDir {
    fn new() -> Result<Self> {
        let dir = std::env::temp_dir().join(format!("finsh-xtask-data-{}", std::process::id()));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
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
    run_cmd(
        "cargo",
        &["test", "--workspace"],
        &[("FINSH_NO_KEYRING", "1")],
    )?;
    run_cmd("nsh", &["check"], &[])?;

    // Isolate nsh test from any real saved Finsh session or OS keyring on the developer's machine.
    let temp_data = TempDataDir::new()?;
    let xdg_val = temp_data.0.to_string_lossy().into_owned();
    run_cmd(
        "nsh",
        &["test"],
        &[
            ("XDG_DATA_HOME", xdg_val.as_str()),
            ("FINSH_NO_KEYRING", "1"),
        ],
    )?;

    println!("xtask check: all checks passed");
    Ok(())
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
