# Contributing to `tt-top`

Contributions, bug reports, hardware telemetry dumps from Wormhole/Blackhole/Galaxy systems, and new color schemes are welcome!

## Development Setup

```bash
git clone https://github.com/danindiana/tt-top.git
cd tt-top
cargo test
cargo run -- --demo
```

## Testing Without Physical Tenstorrent Hardware

Use `--demo` to run against the built-in 4-card multi-generation simulator (Grayskull `e150` + `e75`, Wormhole `n300`, Blackhole `p150`):

```bash
cargo run -- --demo --theme cyberpunk
cargo run -- --demo --once
cargo run -- --demo --json
```

## Adding a New Color Scheme

1. Add a new variant to `ThemeId` in `src/theme.rs`.
2. Append it to `ThemeId::ALL` and define its `slug()`, `display_name()`, `description()`, and `palette()` colors.
3. Update `diagrams/theme-palettes.svg` and the theme table in `README.md`.
4. Run `cargo test` — the integration suite automatically renders all 6 tabs across every `ThemeId`.

## Pre-PR Checklist

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```
