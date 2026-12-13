# Changelog

All notable changes to **`tt-top`** are documented in this file.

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
