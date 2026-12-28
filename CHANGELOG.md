# Changelog

All notable changes to **`tt-top`** are documented in this file.

## [0.3.0] - 2026-12-28

### Added
- **2-Tier Firmware Stack Visibility (`src/telemetry/firmware.rs`)**:
  - Passive auto-discovery (or explicit `--fw-dir` / `DAMNED_FW_DIR`) of the native **`tt-damned-fw`** bare-metal RV32IM + ARCv2 firmware stack (`BRISC`, `NCRISC` 16 KB IRAM, `TRISC0/1/2`, `SFPU`, `ARC2` 4 KB ICCM), ABI version parsing (`v50.0.0`), `libdamned_fw.so` detection, and live SRAM/IRAM/ICCM size-budget verification.
  - Passive `/proc/locks` `(dev_major, dev_minor, inode)` monitoring for `/tmp/tt_damned_hw_dev{N}.lock` & `/tmp/tt_damned_hw.lock` hardware `flock()` locks (ignoring blocked `->` waiters) with zero device opens.
- **Opt-In Strictly Read-Only BAR0 CSM Probe (`--bar0`, `src/telemetry/bar0.rs`)**:
  - Disabled by default so standard `tt-top` remains 100% passive with zero `/dev/tenstorrent/*` opens.
  - When `--bar0` is explicitly passed, uses RAII `FdGuard`/`FlockGuard`/`MmapGuard` with `PROT_READ` only on idle Grayskull cards (rate-limited to 2s and auto-skipping busy/locked cards) to decode exact hardware **harvesting fuses** (`ARC_HARVESTING_FUSE_ADDR` at `0x1FEF836C` -> physical NoC0 Y rows) and live **clean-room `ARC2` supervisor** CSM shared block (`0x1FEF0000`, magic `"ARC2"`, heartbeat, board profile, Q12.4 temperature, Simplex veto flags).
- **Exact Bit-Equivalent Simplex Thermal & Power Guardrail**:
  - Implements `arc2_q12_4_to_mc` (62.5 mC/LSB) and `arc2_eval_simplex_step` with `2 °C` thermal / `3 W` power hysteresis bands (`e75` passive 56W: `68/74 °C`, `50 W`; `e150` active 170W: `72/78 °C`, `145 W`) across Overview, Silicon/FW, Health Audit Matrix, live Alerts stream, `--once`, `--json`, CSV Flight Recorder, and Prometheus `/metrics`.
- **Accurate Grayskull 13×12 NoC Floorplan & 5-Core RV32 Tile Telemetry**:
  - Tab 4 (`Silicon & FW`) renders physical Grayskull `Y0`/`Y6` LPDDR4 DRAM rows, `X0` edge `ARC (0,2)` (`ARC0/1/2/3`) & `PCIe (0,4)`, real non-contiguous harvested rows from hardware fuses, LPDDR4 speed (`3700` vs `3200 MT/s`), cooling mode, thermal shutdown (`83 °C`), and the Tier-2 `tt-damned-fw` budget table.
  - Tab 3 (`Tensix`) maps real physical Grayskull `NoC0 (X, Y)` & `NoC1 (12-X, 11-Y)` coordinates, non-contiguous per-row harvesting flags, and 5-core RV32IM breakdown (`BRISC` / `NCRISC 16K IRAM` / `TRISC0..2`).
- **Process Runtime Stack Attribution & `tt-kmd` P2P / Override Detection**:
  - Classifies active client workloads into `damned-fw`, `tt-metal`, `tt-smi/UMD`, or `custom` in Tab 7 (`Procs/KMD`), Overview, and `--once`.
  - Detects `tt-kmd` P2P BAR0 TLB `dma-buf` capability (`1.33-p2p`) and highlights non-default firmware/clock/harvesting module overrides (`arc_fw_override`, `tensix_harvest_override`, `aiclk_ppm_en=N`, etc.).
- **CI / Soak Health-Gate Mode (`--check`, `src/health.rs`)**:
  - Non-interactive hardware verification gate exiting `0` (PASS) or `2` (FAIL) with human-readable or `--json` diagnostics (`--max-temp <C>`, `--allow-degraded-link`), verifying `tt-kmd`, thermal headroom, Simplex guardrails, PCIe AER/link health, optional `--bar0` harvesting/ARC2 integrity, live `damned-fw` OOO count, and Tier-2 binary budgets.
- **Flight Recorder Replay Mode (`--replay <trace.csv>`, `src/telemetry/replay.rs`)**:
  - Replays recorded RFC 4180 Flight Recorder CSV traces (both v0.2.0 20-column and v0.3.0 23-column schemas) inside the full 8-tab Ratatui TUI with live `REPLAY cur/tot` badge and `[` / `]` frame scrubbing.
- **Zero-Contention Live `tt-damned-fw` Sidecar Telemetry Bridge (`src/telemetry/live_fw.rs`, `--watch-metrics`)**:
  - Passively reads `/dev/shm/tt_damned_live_dev{N}.json`, `/tmp/tt_damned_live_dev{N}.json`, or `--watch-metrics <path>` to display real live scenario, guard mode (`2009L-opt`), waves/s, chip `p50 µs`, NoC0/NoC1 packets, OOO causal error alerts, optional per-tile utilization overrides in Tab 3, and grouped Prometheus metrics (`tt_damned_waves_per_sec`, `tt_damned_chip_p50_us`, `tt_damned_ooo_errors_total`).
- **Expanded Prometheus & Flight Recorder Telemetry**:
  - Added grouped Prometheus 0.0.4 families `tt_active_tensix_cores`, `tt_active_rv32_cores`, `tt_simplex_veto_flags`, `tt_arc2_supervisor_active`, `tt_arc2_heartbeat_total`, `tt_damned_waves_per_sec`, `tt_damned_chip_p50_us`, and `tt_damned_ooo_errors_total`, plus `active_tensix,simplex_veto,arc2_active` CSV Flight Recorder columns.
- **Grayskull 2-Tier FW Screenshot & Synced Diagrams**: Added `screenshots/09-silicon-grayskull-damned.svg` and updated `diagrams/*.mmd` to the 8-tab / 2-tier architecture.

### Fixed (Adversarial Sweeps #3 & #4)
- Enforced 4-byte alignment + CSM bounds checks (`F46`-equivalent) and upper-bound sanity clamping on all parsed BAR0 `DamnedArc2SharedBlock` fields, plus `0xFFFF_FFFF` PCIe link-down rejection.
- Hardened `/proc/locks` parser to match `(dev_major, dev_minor, inode)` (preventing cross-FS inode collisions) and skip blocked waiter (`->`) entries.
- Rate-limited opt-in `--bar0` probes to once per 2s per idle card and added global + per-device non-blocking `flock(LOCK_SH|LOCK_NB)` guards so high-Hz polling never contends with `damned-loader`.
- Capped replay CSV file size (64 MiB), frame count (100k), PCIe link width (64) & lane visualizer (32 lanes) to prevent allocation DoS from malformed traces; rejected negative `dev_id` in sidecar JSON and invalid `--max-temp` CLI inputs.
- Guarded `arc2_q12_4_to_mc`, `arc2_eval_simplex_step`, and `TensixCoreGrid` against 32-bit overflow, zero-limit underflow, NaN/Inf inputs, and all-harvested (`0x3FF`, 0 active tiles) grids; expanded test suite to 27 passing tests.

## [0.2.1] - 2026-12-13

### Added
- **Live TUI Screenshot Gallery** (`screenshots/`): 8 pixel-accurate vector SVG screenshots captured directly from Ratatui (`cargo run --example render_screenshots`), showcasing all 8 built-in color schemes and tabs.
- **Single-`curl` Installer** (`install.sh`) with SHA256 checksum verification, custom `TT_TOP_INSTALL_DIR` / `TT_TOP_VERSION` overrides, and automatic `cargo install` fallback.
- **Automated Release Workflow** (`.github/workflows/release.yml`) packaging `tt-top-linux-x86_64.tar.gz` and `SHA256SUMS` on `v*` tags.

### Fixed (Adversarial Sweep #2)
- Grouped Prometheus `/metrics` metric families strictly per Prometheus 0.0.4 exposition spec (no interleaved `# HELP` blocks), added `\n` label escaping, query-string stripping, `HEAD` support, and `405 Method Not Allowed` for non-GET/HEAD requests.
- Made `UserConfig::save()` atomic via temp-file + `rename` and added `UserConfig::sanitize()` to clamp invalid/NaN values on load.
- Added parent directory creation and RFC 4180 CSV quoting/escaping in `FlightRecorder`.
- Fixed exact clickable tab hitbox alignment by explicitly setting zero tab padding on Ratatui `Tabs` (also freeing 16 horizontal cols for narrower terminals).
- Added proper IPv6 address formatting (`std::net::Ipv6Addr`) for `/proc/net/tcp6` listening sockets and responsive 2-col/3-col PCIe layout for 80-col terminals.
- Fixed Theme Picker modal click-dismiss to cleanly restore the original theme instead of leaving previewed colors unlogged.

## [0.2.0] - 2026-12-13

### Added
- **Upgraded `+` / `-` Refresh Rate Control**: Expanded live refresh rates across `50ms` (`20 Hz`) to `5000ms` (`0.2 Hz`) with clear `Hz·ms` header & toast readouts.
- **Tab 6 (`Net/Sys`) — Networking, Mesh Fabric & Host Bottleneck Telemetry** (`src/ui/netsys.rs`):
  - Live host NICs from `/sys/class/net/*` (`operstate`, speed, RX/TX throughput, packets/sec, errors/drops, PCIe BDF) + dual-trace Braille RX/TX Mbps oscilloscope.
  - Active TCP/TCP6 listening sockets (`/proc/net/tcp*`) attributed to live Tenstorrent processes (`vllm-tt`, `ttnn-train`, etc.) and API/metrics ports.
  - Tenstorrent inter-chip Ethernet mesh fabric summary (100GbE Wormhole / 400GbE Blackhole / PCIe Grayskull).
  - Per-core host CPU utilization bars (`/proc/stat`), RAM/Swap pressure, NVMe/block Disk R/W MB/s (`/proc/diskstats`), and host chassis `hwmon` thermal correlation (`k10temp`, `nvme`, `amdgpu`, motherboard VRM) alongside peak Tenstorrent ASIC temp.
- **Live PCIe Bus Topology & Bottleneck Tree** (Tab 5 `PCIe`): Walks real sysfs upstream Root Ports and switches, highlighting link downgrades and NICs sharing the same PCIe switch.
- **Interactive Mouse Support & Clickable Tensix Core Inspector**: Click tabs, Overview card rows, scroll lists with the wheel, and click any Tensix core square in Tab 3 (or step with `w/a/x/d`, `Esc` clear) to inspect its live gauge, `▲/▼` delta, 48-tick per-core sparkline, and L1 SRAM.
- **Flight Recorder (`src/recorder.rs`)**: Press `W` (or `--record <csv>`) for continuous timestamped multi-card CSV logging with live `● REC(N)` header indicator.
- **Built-in Prometheus `/metrics` Exporter (`src/prometheus.rs`)**: `--prometheus <addr>` (and headless `--prometheus-only`) serves Prometheus text exposition format with zero extra daemons.
- **Session Energy (`Wh`/`kWh`) & Electricity Cost Tracker**: Integrates board wattage over time per card & fleet-wide (`--kwh-rate`).
- **Persistent Config (`~/.config/tt-top/config.toml`)**: Auto-saves theme, refresh rate, Tensix tile mode, energy rate, and alert thresholds (`--no-config` to bypass).
- **`tt-metal` Watcher Auto-Detection**: Surfaces open `tt-metal` watcher files held by active Tenstorrent processes in Tab 7 (`Procs/KMD`).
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
