//! Standalone CLI launcher for the local Jellyfin mock HTTP server (`malm run mock`).
#![expect(clippy::print_stdout, reason = "CLI output")]

use anyhow::{Context as _, Result, bail};
use finsh_mock::{MockConfig, MockJellyfinServer};

fn main() -> Result<()> {
    let mut port: u16 = 8096;
    let mut latency_ms: u64 = 0;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => {
                let raw = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for `--port`"))?;
                port = raw.parse().context("invalid `--port` value")?;
            }
            "--latency-ms" => {
                let raw = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for `--latency-ms`"))?;
                latency_ms = raw.parse().context("invalid `--latency-ms` value")?;
            }
            "-h" | "--help" => {
                println!("Usage: finsh-mock [--port 8096] [--latency-ms 0]");
                return Ok(());
            }
            other => bail!("unknown argument `{other}`"),
        }
    }

    let bind_addr = format!("127.0.0.1:{port}");
    let server = MockJellyfinServer::spawn(MockConfig {
        bind_addr,
        latency_ms,
        quick_connect_auto_approve_polls: 2,
    })?;

    println!(
        "Finsh mock Jellyfin server listening on {}",
        server.base_url()
    );
    println!("  Sign in: any non-empty username + any password (except \"wrong\")");
    println!("  Quick Connect: auto-approves after 2 polls");
    if latency_ms > 0 {
        println!("  Artificial latency: {latency_ms} ms");
    }

    server.wait();
    Ok(())
}
