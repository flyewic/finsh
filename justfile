set shell := ["bash", "-euo", "pipefail", "-c"]

# Show available recipes
default:
    @just --list

# Run Finsh in the native development host (pass --target web|ios|android|macos|linux|windows|gpui)
run *args:
    nsh run {{args}}

# Start the local mock Jellyfin server and launch Finsh (default: native host; optional target: web, gpui, linux, macos, windows, ios, android, tui)
mock target="" *args:
    #!/usr/bin/env bash
    set -euo pipefail
    MOCK_PID=""
    cleanup() {
      if [[ -n "$MOCK_PID" ]]; then
        kill "$MOCK_PID" 2>/dev/null || true
        wait "$MOCK_PID" 2>/dev/null || true
      fi
    }
    trap cleanup EXIT INT TERM
    if ! curl -fsS http://127.0.0.1:8096/System/Info/Public >/dev/null 2>&1; then
      cargo build -p finsh-mock-cli
      ./target/debug/finsh-mock &
      MOCK_PID=$!
      for _ in $(seq 1 50); do
        if curl -fsS http://127.0.0.1:8096/System/Info/Public >/dev/null 2>&1; then
          break
        fi
        sleep 0.1
      done
    fi
    if [[ -n "{{target}}" ]]; then
      nsh run --target "{{target}}" {{args}}
    else
      nsh run {{args}}
    fi

# Start only the standalone mock Jellyfin HTTP server (default: http://127.0.0.1:8096)
mock-server *args:
    cargo run -p finsh-mock-cli -- {{args}}

# Run full verification gate (fmt, crate layering, clippy -D warnings, cargo test, nsh check, nsh test)
check:
    cargo run -p xtask -- check

# Verify unidirectional crate layering
deps:
    cargo run -p xtask -- deps

# Type check TSX and Rust bridge via NSH
nsh-check:
    nsh check

# Run headless NSH UI tests
nsh-test *args:
    nsh test {{args}}

# Format all workspace crates
fmt:
    cargo fmt --all

# Run all Rust workspace tests
test:
    cargo test --workspace

# Package installable app for target (web, linux, macos, windows, ios, android)
package target="web":
    nsh package --target {{target}}

# Clean Cargo and NSH build artifacts
clean:
    cargo clean
    rm -rf .nsh/out
