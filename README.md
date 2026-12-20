# Finsh

Cross-platform native Jellyfin client built with Rust and TSX on [Longbridge Native Shell (NSH)](https://github.com/longbridge/nsh).

Targets Linux (GTK 4), macOS (AppKit), Windows (Win32), iOS (UIKit), Android (Views), GPUI, and Web from one codebase.

## Development

```sh
just run                  # native desktop host with hot reload
just run --target web     # browser dev host
just check                # fmt, crate layering, clippy -D warnings, cargo test, nsh check, nsh test
```

## Architecture

See [docs/specs/architecture.md](docs/specs/architecture.md) and [docs/roadmap.md](docs/roadmap.md).

## License

Apache-2.0. See [LICENSE](LICENSE).
