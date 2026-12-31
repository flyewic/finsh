//! Workspace automation tasks: `check`, `codegen`, and `deps`.
#![expect(clippy::print_stdout, reason = "CLI output")]

mod check;
mod codegen;
mod deps;

use anyhow::{Result, bail};

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let Some(cmd) = args.next() else {
        print_usage();
        return Ok(());
    };

    match cmd.as_str() {
        "check" => check::run(),
        "codegen" => {
            let mode = match args.next().as_deref() {
                None => codegen::Mode::Write,
                Some("--check") => codegen::Mode::Check,
                Some(flag) => bail!("unknown codegen flag `{flag}` (expected: --check)"),
            };
            codegen::run(mode)
        }
        "deps" => deps::run(),
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(())
        }
        other => bail!("unknown xtask command `{other}` (expected: check, codegen, deps)"),
    }
}

fn print_usage() {
    println!("Usage: cargo run -p xtask -- <check|codegen [--check]|deps>");
}
