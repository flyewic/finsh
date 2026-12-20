set shell := ["bash", "-euo", "pipefail", "-c"]

# Show available recipes
default:
    @just --list

# Run Finsh in the native development host (pass --target web|ios|android|macos|linux|windows|gpui)
run *args:
    nsh run {{args}}

# Start the local mock Jellyfin HTTP server (default: http://127.0.0.1:8096)
mock *args:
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
