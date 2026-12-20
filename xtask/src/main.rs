//! Workspace automation tasks: `check` and `deps`.
#![expect(clippy::print_stdout, reason = "CLI output")]

mod check;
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
        "deps" => deps::run(),
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(())
        }
        other => bail!("unknown xtask command `{other}` (expected: check, deps)"),
    }
}

fn print_usage() {
    println!("Usage: cargo run -p xtask -- <check|deps>");
}
