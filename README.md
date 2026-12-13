<div align="center">

<img src="./diagrams/logo.svg" alt="tt-top — Tenstorrent Silicon Telemetry TUI Logo" width="760" />

<br/>

**Cool, utilitarian, and exhaustive terminal hardware monitor for Tenstorrent AI accelerators — built in Rust with [Ratatui](https://ratatui.rs/).**

[![CI](https://github.com/danindiana/tt-top/actions/workflows/ci.yml/badge.svg)](https://github.com/danindiana/tt-top/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/Rust-1.88%2B%20(Edition%202024)-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Ratatui](https://img.shields.io/badge/Ratatui-0.30.2-00d4c8?logo=rust&logoColor=white)](https://ratatui.rs/)
[![Tenstorrent Silicon](https://img.shields.io/badge/Tenstorrent-Grayskull%20%7C%20Wormhole%20%7C%20Blackhole-00b8b0)](https://tenstorrent.com/)
[![Color Schemes](https://img.shields.io/badge/Color%20Schemes-8%20Built--in%20Themes-ff2a85)](#color-schemes)
[![Platform](https://img.shields.io/badge/Platform-Linux%20sysfs%20%2F%20hwmon%20%2F%20procfs-informational?logo=linux&logoColor=white)](#passive-zero-side-effect-architecture)
[![License: MIT](https://img.shields.io/badge/License-MIT-2ed88a.svg)](./LICENSE)

*Real-time Braille telemetry oscilloscopes · Thermal-tinted Tensix die floorplan · PCIe Gen/Width/BAR/AER diagnostics · Live `/dev/tenstorrent/*` client process tracking · `tt-kmd` driver introspection · 8 live-switchable color schemes · Zero-side-effect passive reads*

</div>

---

## Table of Contents

- [Why `tt-top`?](#why-tt-top)
- [Interface Overview](#interface-overview)
- [Exhaustive Telemetry Coverage](#exhaustive-telemetry-coverage)
- [Color Schemes](#color-schemes)
- [The 7 Interactive TUI Views](#the-7-interactive-tui-views)
- [Installation & Building](#installation--building)
- [CLI Usage & Scripting](#cli-usage--scripting)
- [Interactive Keybindings](#interactive-keybindings)
- [Live Hardware Output Example](#live-hardware-output-example)
- [Passive Zero-Side-Effect Architecture](#passive-zero-side-effect-architecture)
- [Diagrams](#diagrams)
- [Project Layout](#project-layout)
- [Testing & Quality Checks](#testing--quality-checks)
- [Troubleshooting](#troubleshooting)
- [Contributing & License](#contributing--license)

---

## Why `tt-top`?

Running inference, training, or kernel bring-up on **Tenstorrent Grayskull (`e75`/`e150`), Wormhole (`n150`/`n300`/`Galaxy`), or Blackhole (`p100`/`p150`/`p300`)** silicon requires visibility far beyond a single temperature number. You need to see at a glance:

- Are all cards boosting to full **`AICLK`**, or throttling thermally?
- How close is each board to its **TDP (Watts)** and **TDC (Amps)** envelopes, and does **`VCore × Current`** match reported board power?
- Is a secondary card stuck in a **degraded PCIe link** (e.g., `Gen3 x4` at `3.9 GB/s` instead of `Gen4 x16` at `31.5 GB/s`)?
- Are **PCIe AER** correctable, non-fatal, or fatal errors accumulating during long-context runs?
- Which exact **Linux PIDs** hold open file descriptors to `/dev/tenstorrent/N`, how much host RAM are they consuming, and what are their full command lines?
- What version and module parameters (`aiclk_ppm_en`, `ddr_train_en`, `watchdog_fw_en`, etc.) is **`tt-kmd`** currently running with?

**`tt-top`** combines `nvtop`/`btop`-class live Braille visualization with exhaustive Linux hardware diagnostics in a single fast, zero-dependency-at-runtime native Rust binary — **without ever interfering with active Tenstorrent workloads**.

---

## Interface Overview

<p align="center">
  <img src="./diagrams/tui-layout.svg" alt="tt-top TUI Wireframe and 6-View Architecture" width="100%" />
</p>

---

## Exhaustive Telemetry Coverage

| Subsystem | Kernel / Hardware Source | Telemetry & Diagnostics Collected |
| :--- | :--- | :--- |
| **Clocks & Identity** | `/sys/class/tenstorrent/tenstorrent!N/tt_*` | `AICLK` (dynamic AI clock MHz), `AXICLK` (AXI bus MHz), `ARCCLK` (ARC management MHz), board SKU (`e150`, `e75`, `n150`, `n300`, `p150`, etc.), 64-bit board serial, device node & char `major:minor`, all raw `tt_*` sysfs attributes |
| **Firmware Manifest** | `/sys/class/tenstorrent/tenstorrent!N/tt_*_ver` | FW bundle version, ARC firmware, `tt-flash` version, Ethernet firmware (Wormhole), M3 bootloader & M3 app firmware (Wormhole/Blackhole) |
| **Hwmon Power & Thermals** | `/sys/class/tenstorrent/.../device/hwmon/hwmon*` | ASIC temperature (`°C` + max limit + thermal headroom `Δ°C`), board power (`W` + TDP limit + `%`), current (`A` + TDC limit + `%`), VCore rail (`mV` + max + `%`), optional fan RPM & extra rails |
| **Derived Efficiency Metrics** | Computed live per tick | Instantaneous `MHz/W` clock efficiency, apparent core rail `V × I` power vs reported board power, 240-sample rolling **Min / Avg / Max** across all channels |
| **PCIe Link & Bandwidth** | `/sys/bus/pci/devices/<BDF>/*` | BDF address, Vendor/Device/Subsystem IDs, revision, class code, negotiated vs max PCIe Gen & lane width, computed unidirectional GB/s vs theoretical max, **automatic link-degradation warning** |
| **PCIe BARs, AER & Binding** | `resource`, `aer_dev_*`, `/proc/interrupts` | `BAR0`–`BAR5` base/end/size/flags (`MMIO`, `64-bit`, `Prefetchable`), AER Correctable / Non-Fatal / Fatal totals + non-zero per-register breakdown, MSI IRQ count & live `IRQ/s` rate, IOMMU group, NUMA node, local CPU affinity list, DMA mask bits, D-state, `d3cold_allowed`, reset method |
| **Live Client Processes** | `/proc/<pid>/fd/*`, `status`, `stat`, `cmdline` | Every process holding `/dev/tenstorrent/N`, PID, username/UID, mapped card list, open FD count, thread count, process state, RSS & VmSize memory, cumulative CPU time, full command line |
| **Kernel Driver (`tt-kmd`)** | `/sys/module/tenstorrent/*` | Driver version, `initstate`, module `refcnt`, `coresize`, `srcversion`, taint flags, and every live module parameter under `/sys/module/tenstorrent/parameters/*` |
| **Fleet Health & Events** | Real-time state diffing engine | Automated per-card audit matrix (`Thermal`, `Power/TDP`, `VCore`, `PCIe Link`, `AER`, `FW`) + timestamped live event log for warnings, process attach/detach, and snapshots |

---

## Color Schemes

`tt-top` ships with **8 handcrafted color schemes** designed for everything from modern truecolor terminals to retro CRT monitoring consoles and high-visibility datacenter displays.

<p align="center">
  <img src="./diagrams/theme-palettes.svg" alt="tt-top 8 Built-in Color Schemes" width="100%" />
</p>

### Switching Color Schemes

- **Live interactive picker with real-time preview**: Press **`c`** inside `tt-top`, use **`↑`/`↓`** to preview every palette live on the full UI behind the modal, press **`Enter`** to apply, or **`Esc`** to revert.
- **Instant cycle**: Press **`t`** (next theme) or **`T`** (previous theme) at any time.
- **CLI startup flag**: Launch directly into any palette via `tt-top --theme <slug>`.

| CLI Slug (`--theme`) | Display Name | Aesthetic & Best Use |
| :--- | :--- | :--- |
| `tenstorrent` *(default)* | **Tenstorrent Teal** | Signature obsidian dark with electric teal (`#00D4C8`), deep cyan, and ember thermal highlights |
| `cyberpunk` | **Cyberpunk Neon** | Deep midnight void with neon magenta (`#FF2A85`), electric cyan (`#00F0FF`), and acid yellow warnings |
| `phosphor` | **CRT Green Phosphor** | Classic utilitarian P31 green phosphor (`#33FF66`) terminal monitor aesthetic |
| `amber` | **VT220 Amber Scope** | Warm industrial amber (`#FFB000`) oscilloscope monitor with copper and gold accents |
| `nord` | **Arctic Nord** | Calm Polar Night (`#242933`) with Frost blues (`#88C0D0`) and Aurora status colors |
| `gruvbox` | **Gruvbox Dark** | Warm retro charcoal (`#1D2021`) with mustard (`#FABD2F`), sage, aqua, and terracotta |
| `dracula` | **Dracula Night** | Deep slate (`#1E202A`) with violet (`#BD93F9`), neon pink (`#FF79C6`), cyan, and emerald |
| `high-contrast` | **High-Contrast Mono** | Maximum legibility pure black (`#000000`) & crisp white (`#FFFFFF`) with bold semantic alerts |

---

## The 7 Interactive TUI Views

<p align="center">
  <img src="./diagrams/tensix-grid.svg" alt="tt-top Tab 3 Tensix Core Utilization Squares Matrix" width="100%" />
</p>

| Key | View | What You Get |
| :---: | :--- | :--- |
| **`1`** | **Overview** *(Mission Control)* | Multi-card Fleet Summary table · Selected card 5-rail horizontal gauges (`ASIC Temp`, `Board Power`, `Current/TDC`, `VCore`, `AICLK`) + `MHz/W` & `V×I` metrics · Real-time Braille Power & Thermal trace · `AICLK` sparkline · Hardware identity & active processes strip |
| **`2`** | **Telemetry** *(Deep Oscilloscope)* | 4 high-resolution Braille `Chart` oscilloscopes (`Power`, `Temperature`, `Current`, `AICLK`) · Press **`a`** to toggle **Fleet Overlay Mode** comparing all cards side-by-side · Exhaustive **Current / Min / Avg / Max / Limit / Headroom / Sample Count** statistics table |
| **`3`** | **Tensix** *(Core Utilization Squares)* | Every Tensix core rendered as an individual geometric small square (`4×2`) that smoothly **fills up and drains down across 16 vertical levels** (`▁`–`█`) with dynamic heat shading · Harvested rows clearly marked (`░░`) · Toggle **`v`** for live `%` overlays inside each square and **`g`** for compact (`2×1`) mode · Aggregate mean gauge, peak `(X, Y)` core, `▲ rising / ▼ draining` counters, 4-bucket load histogram, utilization sparkline, and per-row NoC activity bars |
| **`4`** | **Silicon** *(Die & Firmware)* | Thermal-tinted Unicode **Tensix Core Die Floorplan** visualizing active vs harvested Tensix rows, DRAM channels, ARC core, PCIe endpoint, and Wormhole/Blackhole Ethernet cores · Clock domains · Complete firmware manifest · Silicon specs (`L1 SRAM`, `DRAM`, `NoC`, `Matrix precisions`) · Raw `/sys/class/tenstorrent/tenstorrent!N/*` attributes |
| **`5`** | **PCIe** *(Fabric Diagnostics)* | Visual per-lane PCIe link visualizer (`██` active vs `░░` unused) · Unidirectional GB/s bandwidth gauge & automatic degradation warning · `BAR0`–`BAR5` memory region map (`64-bit`/`Prefetch`/`MMIO`) · Full **AER** error table (Correctable / Non-Fatal / Fatal + non-zero counters) · IRQ count & rate, IOMMU group, NUMA node, CPU affinity, DMA mask, power state |
| **`6`** | **Procs/KMD** *(Workloads & Driver)* | Live table of processes holding `/dev/tenstorrent/*` (`PID`, `User`, `Cards`, `FDs`, `Threads`, `RSS`, `CPU(s)`, `Command`) · Full wrapped command-line & memory inspector · `tt-kmd` driver status & host context · Scrollable `/sys/module/tenstorrent/parameters/*` table |
| **`7`** | **Alerts** *(Health & Diagnostics)* | Automated **Hardware Health Audit Matrix** (`Thermal`, `Power`, `VCore`, `PCIe Link`, `AER`, `FW`, `Overall` per card) · Scrollable timestamped event stream tracking PCIe degradation, thermal alerts, AER jumps, process attach/detach, theme switches, and JSON exports |

---

## Installation & Building

### Prerequisites

- **Rust 1.88+** (Edition 2024) — install via [rustup.rs](https://rustup.rs/)
- **Linux** with the official [`tt-kmd`](https://github.com/tenstorrent/tt-kmd) kernel module loaded *(or run anywhere with `--demo` without hardware!)*

### Build from Source

```bash
git clone https://github.com/danindiana/tt-top.git
cd tt-top
cargo build --release
```

The optimized LTO binary is created at `./target/release/tt-top`.

### Install to PATH

```bash
cargo install --path .
# or copy the release binary directly:
sudo install -m 755 target/release/tt-top /usr/local/bin/tt-top
```

### Permissions Note

Because `tt-top` uses passive `sysfs`/`hwmon`/`procfs` reads:
- **No root privileges are required** for all hardware telemetry, clocks, thermals, power, PCIe link/BAR/AER stats, `tt-kmd` parameters, and inspecting your own user's Tenstorrent processes.
- To see Tenstorrent processes owned by *other* users in `/proc/<pid>/fd`, run with `sudo tt-top` (or grant `CAP_DAC_READ_SEARCH`).

---

## CLI Usage & Scripting

```text
Usage: tt-top [OPTIONS]

Options:
  -t, --theme <THEME>        Initial color scheme for the TUI [default: tenstorrent]
                             [possible values: tenstorrent, cyberpunk, phosphor, amber,
                              nord, gruvbox, dracula, high-contrast]
  -i, --interval <INTERVAL>  Telemetry polling interval in milliseconds (100 - 10000) [default: 500]
  -d, --demo                 Run with simulated 4-card Tenstorrent fleet
                             (Grayskull e150/e75, Wormhole n300, Blackhole p150)
      --once                 Print a utilitarian one-shot hardware telemetry summary table and exit
      --json                 Output exhaustive fleet telemetry snapshot as pretty JSON and exit
      --list-themes          List all built-in color schemes and exit
  -c, --card <CARD>          Initial selected card index (0-based) [default: 0]
  -h, --help                 Print help
  -V, --version              Print version
```

### Common Examples

```bash
# Launch live interactive TUI with default Tenstorrent Teal theme
tt-top

# Launch with Cyberpunk Neon theme at a fast 250ms polling rate
tt-top --theme cyberpunk --interval 250

# Preview all 6 views and 8 themes without physical cards (4-card Grayskull/Wormhole/Blackhole sim)
tt-top --demo

# Fast one-shot hardware status table (great over SSH or with watch)
tt-top --once
watch -n 1 tt-top --once

# Pipe full structured JSON telemetry into jq for automation / CI / monitoring
tt-top --json | jq '.cards[] | {ordinal, card_type, temp: .sensors.asic_temp_c, power_w: .sensors.power_w, aiclk: .clocks.aiclk_mhz, link_degraded: .pcie.link_degraded}'

# Print all built-in color scheme slugs and descriptions
tt-top --list-themes
```

---

## Interactive Keybindings

| Key | Action |
| :--- | :--- |
| **`1` – `7`** | Jump directly to view (`1` Overview, `2` Telemetry, `3` Tensix, `4` Silicon, `5` PCIe, `6` Procs/KMD, `7` Alerts) |
| **`Tab` / `Shift+Tab`** | Cycle forward / backward through views |
| **`↑` / `↓`** or **`j` / `k`** | Switch selected Tenstorrent card (or scroll active list in Procs / Alerts tabs) |
| **`←` / `→`** or **`h` / `l`** | Switch previous / next Tenstorrent card from any tab |
| **`PgUp` / `PgDn`** | Scroll `tt-kmd` kernel parameters table (Tab 6) or Event log (Tab 7) |
| **`v` / `g`** | Toggle `%` numeric labels / Full (`4×2`) vs Compact (`2×1`) filling squares in Tab 3 (`Tensix`) |
| **`c`** | Open interactive **Color Scheme Picker** modal with live preview |
| **`t` / `T`** | Instantly cycle next / previous color scheme |
| **`Space`** | Pause / resume live polling (freeze oscilloscopes to inspect spikes) |
| **`a`** | Toggle **Fleet Overlay** vs Single-Card charts in Tab 2 (`Telemetry`) |
| **`+` / `-`** | Adjust polling speed live (`100ms`, `250ms`, `500ms`, `1000ms`, `2000ms`, `5000ms`) |
| **`f`** | Force an immediate telemetry refresh |
| **`s`** | Export complete JSON snapshot to `tt-top-snapshot-YYYYMMDD-HHMMSS.json` |
| **`r`** | Reset telemetry history ring buffers and Min/Avg/Max statistics |
| **`?`** | Toggle Help & Keybindings modal |
| **`q`** / **`Ctrl+C`** | Cleanly restore terminal and exit |

---

## Live Hardware Output Example

Captured directly on a dual-Grayskull Linux workstation (`spinoza`, `tt-kmd v1.33`) running a live `python3 benchmark_long_context.py` workload across an **e150** and an **e75**:

```text
TT-TOP v0.1.0 [LIVE]  Host: spinoza (6.8.0-149-generic)  tt-kmd v1.33 (live)  Time: 2026-12-13 16:47:45
Fleet: 2 card(s) | Total Power: 80.0W / 226W | Peak ASIC Temp: 53.2°C | Active Procs: 1
──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
ID    CARD    ARCH       STATUS     TEMP       POWER/TDP      CURRENT   VCORE    AICLK      PCIE LINK     BDF
──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
TT0   e150    Grayskull  ACTIVE     36.6°C     45.0/170W      53.0A     0.860V   1202 MHz   Gen4 x16      0000:01:00.0
      Serial: 010000361171A0FE | FW Bundle: 80.17.0.0 | ARC FW: 1.7.0.0 | AER Errs: 0 | Max Link: Gen4 x16 (31.5/31.5 GB/s)
TT1   e75     Grayskull  ACTIVE     53.2°C     35.0/56W       44.0A     0.760V   1000 MHz   !Gen3 x4      0000:10:00.0
      Serial: 010000741171F143 | FW Bundle: 80.17.0.0 | ARC FW: 1.7.0.0 | AER Errs: 0 | Max Link: Gen4 x16 (3.9/31.5 GB/s)
──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
Active Processes:
  PID 797497  user=baruch     cards=[TT0,TT1] rss=3.88 GiB   cmd=python3 benchmark_long_context.py
```

Notice how `tt-top` immediately flags **`!Gen3 x4`** on `TT1` (`3.9/31.5 GB/s` vs `Gen4 x16` max) while passively attributing `PID 797497` (`3.88 GiB` RSS) to both cards!

---

## Passive Zero-Side-Effect Architecture

In Tenstorrent's Linux kernel module (`tt-kmd`, `chardev.c` / `grayskull.c`), opening and closing `/dev/tenstorrent/N` invokes `first_open_cb` / `last_release_cb` — which on Grayskull sends `GS_FW_MSG_GO_LONG_IDLE` and releases the ARC PCIe mutex when the last file descriptor closes.

To guarantee **`tt-top` can be kept running 24/7 alongside production inference or training without ever perturbing ARC state, clocks, or device locks**, `tt-top` performs **100% passive, read-only Linux `sysfs`, `hwmon`, PCIe sysfs, and `procfs` reads** and never opens `/dev/tenstorrent/*`.

<p align="center">
  <img src="./diagrams/architecture.svg" alt="tt-top System Architecture" width="100%" />
</p>

<p align="center">
  <img src="./diagrams/data-flow.svg" alt="tt-top Runtime Data Flow and Passive Safety Loop" width="100%" />
</p>

---

## Diagrams

All architecture, data-flow, UI layout, and palette diagrams live in [`diagrams/`](./diagrams/README.md) in both standalone vector **SVG** and editable **Mermaid (`.mmd`)** source formats:

- [`diagrams/architecture.svg`](./diagrams/architecture.svg) · [`diagrams/architecture.mmd`](./diagrams/architecture.mmd)
- [`diagrams/data-flow.svg`](./diagrams/data-flow.svg) · [`diagrams/data-flow.mmd`](./diagrams/data-flow.mmd)
- [`diagrams/tui-layout.svg`](./diagrams/tui-layout.svg) · [`diagrams/tui-layout.mmd`](./diagrams/tui-layout.mmd)
- [`diagrams/tensix-grid.svg`](./diagrams/tensix-grid.svg)
- [`diagrams/theme-palettes.svg`](./diagrams/theme-palettes.svg)

---

## Project Layout

```text
tt-top/
├── Cargo.toml                  # Rust 2024 crate manifest (ratatui 0.30.2, crossterm 0.29, clap 4)
├── Cargo.lock                  # Locked reproducible dependency graph
├── .github/workflows/ci.yml    # GitHub Actions: rustfmt, clippy -D warnings, tests, release smoke test
├── diagrams/                   # Vector SVG + Mermaid architecture, data-flow, TUI & palette diagrams
│   ├── README.md
│   ├── architecture.{mmd,svg}
│   ├── data-flow.{mmd,svg}
│   ├── tui-layout.{mmd,svg}
│   └── theme-palettes.svg
├── src/
│   ├── main.rs                 # Terminal lifecycle, panic-safe restore, non-blocking event loop
│   ├── lib.rs                  # Public module exports for integration & TestBackend testing
│   ├── cli.rs                  # Clap CLI parser, --once formatter, --list-themes
│   ├── app.rs                  # App state, 240-pt history ingestion, health auditor, JSON export
│   ├── theme.rs                # 8 built-in color schemes with semantic tokens & swatch previews
│   ├── telemetry/
│   │   ├── mod.rs              # TelemetrySource abstraction (Sysfs vs Demo)
│   │   ├── types.rs            # Strongly typed Serde telemetry models & silicon arch specs
│   │   ├── sysfs.rs            # Passive Linux sysfs, hwmon, PCIe, /proc & tt-kmd collector
│   │   └── demo.rs             # Realistic 4-card multi-generation fleet simulator (--demo)
│   └── ui/
│       ├── mod.rs              # Root frame, header bar, tab bar, gauges, footer & toasts
│       ├── overview.rs         # Tab 1: Mission Control overview
│       ├── telemetry.rs        # Tab 2: 4-panel Braille oscilloscopes & fleet overlay
│       ├── tensix.rs           # Tab 3: Per-core Tensix utilization filling squares matrix
│       ├── silicon.rs          # Tab 4: Tensix die floorplan, clocks, FW & raw sysfs
│       ├── pcie.rs             # Tab 5: PCIe link/lanes, BARs, AER, IRQ/IOMMU/NUMA
│       ├── processes.rs        # Tab 6: Live client processes & tt-kmd parameters
│       ├── events.rs           # Tab 7: Health audit matrix & live event log
│       └── modals.rs           # Live-preview Theme Picker & Help modals
└── tests/
    └── integration_tests.rs    # Parser, theme, demo & Ratatui TestBackend rendering tests (all 6 tabs × 8 themes)
```

---

## Testing & Quality Checks

Run the full verification suite (including Ratatui `TestBackend` rendering across **all 6 tabs × all 8 color schemes** + both modals + Fleet Overlay mode):

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

---

## Troubleshooting

| Symptom | Cause & Fix |
| :--- | :--- |
| **"No Tenstorrent Hardware Detected"** | Confirm the `tt-kmd` kernel module is loaded (`lsmod \| grep tenstorrent`) and cards are enumerated (`lspci -d 1e52:`, `ls /sys/class/tenstorrent`). Run `tt-top --demo` to verify the TUI without hardware. |
| **Hwmon sensors show `N/A`** | Older ARC firmware (`<= 1.3.0.0` on Grayskull) does not expose hwmon telemetry registers. Update card firmware via `tt-flash` and reload `tt-kmd`. |
| **Other users' processes are hidden** | Linux restricts `/proc/<pid>/fd` symlink reads to the owning user or root. Run `sudo tt-top` to inspect system-wide Tenstorrent processes. |
| **Card shows `⚠ Gen3 x4` link warning** | The card is seated in a chipset/x4 slot or negotiated below its rated PCIe Gen/Width. Check Tab **`4` (PCIe & Bus)** for current vs max link speed, lane count, and theoretical bandwidth. |
| **Colors look muted in tmux/SSH** | Ensure truecolor (`24-bit RGB`) is enabled in your terminal (`COLORTERM=truecolor`) and `tmux` (`set -ga terminal-overrides ",*256col*:Tc"`). |

---

## Contributing & License

- See [CONTRIBUTING.md](./CONTRIBUTING.md) for guidelines on adding themes, silicon SKUs, or telemetry collectors.
- See [CHANGELOG.md](./CHANGELOG.md) for release history.
- Licensed under the **MIT License** — see [LICENSE](./LICENSE).
