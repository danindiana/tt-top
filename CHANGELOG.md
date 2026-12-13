# Changelog

All notable changes to **`tt-top`** are documented in this file.

## [Unreleased]

### Added
- **Tab 3: `Tensix` Core Utilization Squares Matrix** (`src/ui/tensix.rs`, `TensixCoreGrid`):
  - Renders every Tensix core on the selected card as an individual geometric small square (`4×2`) that smoothly fills and drains across 16 bottom-to-top vertical levels (`▁`–`█`) with dynamic theme-aware heat colors and clear harvested row indicators (`░░`).
  - Interactive display toggles: **`v`** for `%` numeric overlay inside each core square and **`g`** for compact (`2×1`) vs full geometric (`4×2`) tiles (with automatic responsive fallback for smaller terminals).
  - Live sidebar showing aggregate mean utilization gauge, peak `(X, Y)` core, `▲ rising` / `▼ draining` core counts, 4-bucket utilization distribution histogram, 240-sample aggregate utilization sparkline, and per-row NoC activity bars.
  - Added `diagrams/tensix-grid.svg` and unit/rendering tests for all 16 fill levels and grid dynamics.
- **Adversarial Hardening & Bug Fixes**:
  - Guarded all `Gauge::ratio`, `MetricStats`, and `read_f64` paths against `NaN`/`±Inf` to eliminate any possibility of Ratatui gauge panics.
  - Added architectural nominal sensor ceilings (`TDP`, `TDC`, `VCore`, `Temp`) for silicon where `tt-kmd` omits hwmon `*_max` attributes (e.g., Blackhole).
  - Fixed Wormhole (`n150`/`n300`) and Blackhole (`p100`) Tensix grid geometry so `(rows - harvested_rows) * cols == active_tensix_cores` across every SKU.
  - Added non-TTY startup guard with clear CLI hint (`--once`/`--json`), terminal raw-mode rollback on setup failure, key-repeat scrolling, tiny-terminal resize guard, and `1`–`8` instant theme selection inside the Theme Picker modal.
  - Sanitized control characters in `/proc/<pid>/cmdline`, `comm`, and hostname; handled `(deleted)` device FD symlinks, inverted/uppercase PCI BAR hex entries, and millisecond snapshot filenames.
  - Fixed `N/A` display for zero-sample sensors in Tab 2 statistics and double-parentheses `tt-kmd` label in `--demo --once`.
  - Synced all diagrams in `diagrams/` to the 7-tab architecture and expanded adversarial test suite to 13 tests.

## [0.1.0] - 2026-12-13

### Added
- **Zero-side-effect Linux hardware telemetry engine** reading `/sys/class/tenstorrent/tenstorrent!*`, `hwmon`, PCIe sysfs, `/proc/<pid>/fd`, `/proc/interrupts`, and `/sys/module/tenstorrent/*`.
- **Multi-generation Tenstorrent silicon support** for **Grayskull** (`e75`, `e150`), **Wormhole** (`n150`, `n300`, `galaxy-wormhole`), and **Blackhole** (`p100`, `p150`, `p300`).
- **6-tab Ratatui 0.30 TUI**:
  1. `Overview` — Fleet table, live color-graded gauges, real-time Braille Power/Thermal chart, AICLK sparkline, hardware identity, and active process strip.
  2. `Telemetry` — 4-panel Braille oscilloscopes with single-card and fleet-overlay (`a`) modes plus exhaustive Min/Avg/Max/Headroom/Efficiency statistics table.
  3. `Silicon & FW` — Thermal-tinted Unicode Tensix die floorplan, clock domains, firmware manifest, silicon specs, and raw `tt_*` sysfs viewer.
  4. `PCIe & Bus` — Visual PCIe lane indicator, negotiated vs max link bandwidth gauge, automatic degradation alerts, BAR0–BAR5 mappings, AER error counters, and IRQ/IOMMU/NUMA/DMA inspector.
  5. `Procs & KMD` — Live Tenstorrent client process table, full command-line & memory inspector, and `tt-kmd` driver status + scrollable module parameters.
  6. `Alerts & Log` — Automated per-card hardware health audit matrix and scrollable timestamped diagnostic event stream.
- **8 built-in color schemes** (`tenstorrent`, `cyberpunk`, `phosphor`, `amber`, `nord`, `gruvbox`, `dracula`, `high-contrast`) with live cycling (`t`/`T`), interactive live-preview Theme Picker modal (`c`), and `--theme` CLI flag.
- **Headless CLI utilities**: `--once` formatted snapshot table, `--json` machine-readable telemetry output, `--list-themes`, `--demo` 4-card fleet simulator, and in-TUI JSON snapshot export (`s`).
- **Comprehensive tests, CI workflow, and vector/Mermaid architecture diagrams** in `diagrams/`.
