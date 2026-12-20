//! Workspace verification gate: fmt, layering, clippy, cargo test, nsh check, nsh test.
#![expect(clippy::print_stdout, reason = "CLI output")]

use std::process::Command;

use anyhow::{Result, bail};

use crate::deps;

pub(crate) fn run() -> Result<()> {
    run_cmd("cargo", &["fmt", "--all", "--", "--check"])?;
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
    )?;
    run_cmd("cargo", &["test", "--workspace"])?;
    run_cmd("nsh", &["check"])?;
    run_cmd("nsh", &["test"])?;
    println!("xtask check: all checks passed");
    Ok(())
}

fn run_cmd(program: &str, args: &[&str]) -> Result<()> {
    println!("==> {program} {}", args.join(" "));
    let status = Command::new(program).args(args).status()?;
    if !status.success() {
        bail!("command failed: {program} {}", args.join(" "));
    }
    Ok(())
}
