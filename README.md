<div align="center">

<img src="./diagrams/logo.svg" alt="tt-top — Tenstorrent Silicon Telemetry TUI Logo" width="760" />

<br/>

**Cool, utilitarian, and exhaustive terminal hardware monitor for Tenstorrent AI accelerators — built in Rust with [Ratatui](https://ratatui.rs/).**

[![CI](https://github.com/danindiana/tt-top/actions/workflows/ci.yml/badge.svg)](https://github.com/danindiana/tt-top/actions/workflows/ci.yml)
[![Release](https://img.shields.io/badge/Version-0.3.0-00e6d8)](./CHANGELOG.md)
[![Rust](https://img.shields.io/badge/Rust-1.88%2B%20(Edition%202024)-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Ratatui](https://img.shields.io/badge/Ratatui-0.30.2-00d4c8?logo=rust&logoColor=white)](https://ratatui.rs/)
[![Tenstorrent Silicon](https://img.shields.io/badge/Tenstorrent-Grayskull%20%7C%20Wormhole%20%7C%20Blackhole-00b8b0)](https://tenstorrent.com/)
[![Color Schemes](https://img.shields.io/badge/Color%20Schemes-8%20Built--in%20Themes-ff2a85)](#color-schemes)
[![Prometheus](https://img.shields.io/badge/Prometheus-%2Fmetrics%20Built--in-e6522c?logo=prometheus&logoColor=white)](#cli-usage--scripting)
[![License: MIT](https://img.shields.io/badge/License-MIT-2ed88a.svg)](./LICENSE)

*Real-time Braille telemetry oscilloscopes · Clickable 16-level filling Tensix core squares · Live PCIe bus topology & switch bottleneck tree · Host networking, TCP sockets & CPU/chassis thermal correlation · Continuous CSV Flight Recorder · Built-in Prometheus `/metrics` exporter · Session energy (`Wh`/`$`) · 8 live-switchable color schemes · Zero-side-effect passive reads*

</div>

---

## Table of Contents

- [Why `tt-top`?](#why-tt-top)
- [Quick Install (Single `curl`)](#quick-install-single-curl)
- [Live TUI Screenshots & Color Theme Gallery](#live-tui-screenshots--color-theme-gallery)
- [Exhaustive Telemetry Coverage](#exhaustive-telemetry-coverage)
- [Color Schemes](#color-schemes)
- [The 8 Interactive TUI Views](#the-8-interactive-tui-views)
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

## Quick Install (Single `curl`)

Install the latest Linux binary (with SHA256 verification and automatic Cargo fallback) in one command:

```bash
curl -fsSL https://raw.githubusercontent.com/danindiana/tt-top/main/install.sh | sh
```

Optional overrides:
```bash
# Pin a specific version or custom destination directory
TT_TOP_VERSION=v0.2.0 TT_TOP_INSTALL_DIR=~/.local/bin \
  curl -fsSL https://raw.githubusercontent.com/danindiana/tt-top/main/install.sh | sh
```

---

## Live TUI Screenshots & Color Theme Gallery

Every screenshot below is **captured directly from `tt-top`'s live Ratatui 0.30 renderer** (`cargo run --example render_screenshots`) — showcasing all **8 built-in color schemes** and key interactive tabs. See [`screenshots/`](./screenshots/README.md) for the full gallery.

### Tab 1 — Overview · `Tenstorrent Teal` (`--theme tenstorrent`)
<p align="center">
  <img src="./screenshots/01-overview-tenstorrent.svg" alt="tt-top Tab 1 Overview — Tenstorrent Teal" width="100%" />
</p>

### Tab 3 — Filling Tensix Core Squares & Locked Core Inspector · `Cyberpunk Neon` (`--theme cyberpunk`)
<p align="center">
  <img src="./screenshots/02-tensix-cyberpunk.svg" alt="tt-top Tab 3 Tensix Core Squares — Cyberpunk Neon" width="100%" />
</p>

### Tab 2 — Telemetry 4-Panel Braille Fleet Overlay · `Dracula Night` (`--theme dracula`)
<p align="center">
  <img src="./screenshots/03-telemetry-dracula.svg" alt="tt-top Tab 2 Telemetry Fleet Overlay — Dracula Night" width="100%" />
</p>

### Tab 5 — PCIe Link Health & Live Bus Topology Tree · `VT220 Amber Scope` (`--theme amber`)
<p align="center">
  <img src="./screenshots/04-pcie-amber.svg" alt="tt-top Tab 5 PCIe Topology Tree — VT220 Amber Scope" width="100%" />
</p>

### Tab 6 — Net/Sys (Host NICs, RX/TX Scope, Sockets, CPU & Chassis Thermals) · `CRT Green Phosphor` (`--theme phosphor`)
<p align="center">
  <img src="./screenshots/05-netsys-phosphor.svg" alt="tt-top Tab 6 Net/Sys — CRT Green Phosphor" width="100%" />
</p>

#### Tab 4 — Grayskull `e75` 13×12 NoC, `ARC2` Simplex & `tt-damned-fw v50.0` · `Tenstorrent Teal`
<p align="center">
  <img src="./screenshots/09-silicon-grayskull-damned.svg" alt="tt-top Tab 4 Grayskull e75 2-Tier Firmware — Tenstorrent Teal" width="100%" />
</p>

<details>
<summary><b>View 3 more screenshots (Wormhole Silicon in Nord · Theme Picker in Gruvbox · Procs/KMD in High-Contrast)</b></summary>

#### Tab 4 — Silicon Die Floorplan & Firmware Manifest · `Arctic Nord` (`--theme nord`)
<p align="center">
  <img src="./screenshots/06-silicon-nord.svg" alt="tt-top Tab 4 Silicon — Arctic Nord" width="100%" />
</p>

#### Interactive Live-Preview Theme Picker Modal (`c`) · `Gruvbox Dark` (`--theme gruvbox`)
<p align="center">
  <img src="./screenshots/07-theme-picker-gruvbox.svg" alt="tt-top Theme Picker Modal — Gruvbox Dark" width="100%" />
</p>

#### Tab 7 — Active Processes, `tt-metal` Watcher & `tt-kmd` Parameters · `High-Contrast Mono` (`--theme high-contrast`)
<p align="center">
  <img src="./screenshots/08-procs-high-contrast.svg" alt="tt-top Tab 7 Procs/KMD — High-Contrast Mono" width="100%" />
</p>

</details>

---

## Exhaustive Telemetry Coverage

| Subsystem | Kernel / Hardware Source | Telemetry & Diagnostics Collected |
| :--- | :--- | :--- |
| **Clocks & Identity** | `/sys/class/tenstorrent/tenstorrent!N/tt_*` | `AICLK` (dynamic AI clock MHz), `AXICLK` (AXI bus MHz), `ARCCLK` (ARC management MHz), board SKU (`e150`, `e75`, `n150`, `n300`, `p150`, etc.), 64-bit board serial, device node & char `major:minor`, all raw `tt_*` sysfs attributes |
| **Firmware Manifest & 2-Tier Stack** | `/sys/class/tenstorrent/.../tt_*_ver`, `--fw-dir`, optional `--bar0` | Tier-1 SPI/ARC0..3 versions, optional read-only BAR0 `ARC2` clean-room Simplex supervisor (`0x1FEF0000`) & hardware harvesting fuses (`0x1FEF836C`), plus Tier-2 **`tt-damned-fw`** binary SRAM/IRAM/ICCM budgets (`BRISC`, `NCRISC`, `TRISC0..2`, `SFPU`, `ARC2`) & `/proc/locks` hardware `flock` status |
| **Simplex Thermal & Power Guardrail** | `ARC2` CSM hardware block or bit-exact passive evaluator | Board-profile hysteresis-latched guardrails (`e75` passive: `68/74 °C`, `50 W`; `e150` active: `72/78 °C`, `145 W`, `2 °C`/`3 W` clear bands), live veto badges, alerts, CSV columns, and Prometheus `tt_simplex_veto_flags` |
| **Hwmon Power & Thermals** | `/sys/class/tenstorrent/.../device/hwmon/hwmon*` | ASIC temperature (`°C` + max limit + thermal headroom `Δ°C`), board power (`W` + TDP limit + `%`), current (`A` + TDC limit + `%`), VCore rail (`mV` + max + `%`), optional fan RPM & extra rails |
| **Derived Efficiency Metrics** | Computed live per tick | Instantaneous `MHz/W` clock efficiency, apparent core rail `V × I` power vs reported board power, 240-sample rolling **Min / Avg / Max** across all channels |
| **PCIe Link, Topology & AER** | `/sys/bus/pci/devices/<BDF>/*`, `resource`, `aer_dev_*` | BDF, Vendor/Device/Subsys IDs, negotiated vs max PCIe Gen/Width & GB/s, **live upstream PCIe Root Port & Switch topology tree** flagging shared NIC switches & bottleneck hops, `BAR0`–`BAR5` regions, AER Correctable/Non-Fatal/Fatal breakdown, MSI IRQ count & `IRQ/s`, IOMMU, NUMA, DMA mask |
| **Networking & Mesh Fabric** | `/sys/class/net/*`, `/proc/net/tcp{,6}` | Host NICs (`operstate`, link speed, live RX/TX MB/s & pkts/s, errors/drops, PCIe BDF, dual-trace Braille throughput chart), active TCP listening sockets attributed to Tenstorrent workloads (`:8000`, `:29500`, etc.), and Wormhole 100GbE / Blackhole 400GbE mesh fabric status |
| **Host Bottlenecks & Thermals** | `/proc/stat`, `/proc/meminfo`, `/proc/diskstats`, `/sys/class/hwmon` | Per-core host CPU utilization bars, RAM/Swap pressure, NVMe/block disk read/write MB/s, and host chassis `hwmon` thermal correlation (`k10temp`, `nvme`, `amdgpu`, motherboard/VRM) vs Tenstorrent peak ASIC temp |
| **Energy, Recorder & Prometheus** | Real-time integrator, CSV writer, HTTP server | Session cumulative energy (`Wh` / `kWh`) & USD cost estimator (`--kwh-rate`), toggleable continuous CSV **Flight Recorder** (`W` / `--record`), built-in **Prometheus `/metrics`** HTTP server (`--prometheus`), and `~/.config/tt-top/config.toml` persistence |
| **Live Client Processes** | `/proc/<pid>/fd/*`, `status`, `stat`, `cmdline` | Every process holding `/dev/tenstorrent/N`, PID, user, mapped cards, FDs, threads, RSS/VmSize, CPU time, cmdline, and **auto-detected `tt-metal` watcher files** (`watcher/kernel_names.txt`, `watcher.log`) |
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

## The 8 Interactive TUI Views

<p align="center">
  <img src="./diagrams/tensix-grid.svg" alt="tt-top Tab 3 Tensix Core Utilization Squares Matrix" width="100%" />
</p>

| Key | View | What You Get |
| :---: | :--- | :--- |
| **`1`** | **Overview** *(Mission Control)* | Clickable multi-card Fleet Summary table · 5-rail horizontal gauges (`ASIC Temp`, `Board Power`, `Current/TDC`, `VCore`, `AICLK`) + `MHz/W`, `V×I`, and session energy (`⚡ Wh` & `$` cost) · Real-time Braille Power & Thermal trace · `AICLK` sparkline · Hardware identity & active processes |
| **`2`** | **Telemetry** *(Deep Oscilloscope)* | 4 high-resolution Braille `Chart` oscilloscopes (`Power`, `Temperature`, `Current`, `AICLK` + VCore readout) · Press **`a`** for **Fleet Overlay Mode** · Exhaustive **Current / Min / Avg / Max / Limit / Headroom / Samples** stats table |
| **`3`** | **Tensix** *(Clickable Core Squares)* | Every Tensix core rendered as an individual geometric small square (`4×2`) filling/draining across **16 vertical levels** (`▁`–`█`) · **Click any core square** (or step via `w/a/x/d`, `Esc` clears) to lock the **Core Inspector** with a 48-tick per-core sparkline, `▲/▼` trend, and L1 SRAM info · Toggle **`v`** for `%` overlays and **`g`** for compact (`2×1`) mode |
| **`4`** | **Silicon** *(Die & Firmware)* | Thermal-tinted Unicode **Tensix Core Die Floorplan** · Clock domains · Complete firmware manifest · Silicon specs (`L1 SRAM`, `DRAM`, `NoC`, `Matrix precisions`) · Raw `/sys/class/tenstorrent/tenstorrent!N/*` attributes |
| **`5`** | **PCIe** *(Link, Topology Tree & AER)* | Visual per-lane PCIe link visualizer + bandwidth gauge · **Live PCIe Bus Topology & Switch Bottleneck Tree** walking CPU Root Ports → switches → card endpoint & flagging shared NICs · `BAR0`–`BAR5` map · Full **AER** breakdown · IRQ/IOMMU/NUMA/DMA |
| **`6`** | **Net/Sys** *(Network, Fabric & Host)* | Live host NICs table (`RX`/`TX` rate, pkts/s, errors/drops, PCIe BDF) · Dual-trace Braille **Network Throughput Oscilloscope** · Tenstorrent 100GbE/400GbE mesh fabric status · Active TCP listening ports attributed to Tenstorrent workloads · **Per-core host CPU load bars**, RAM/Swap, Disk R/W MB/s, and **host `hwmon` chassis thermal correlation** |
| **`7`** | **Procs/KMD** *(Workloads & Driver)* | Live `/dev/tenstorrent/*` processes · Full command-line inspector + auto-detected **`tt-metal` Watcher files** · `tt-kmd` driver status & scrollable `/sys/module/tenstorrent/parameters/*` |
| **`8`** | **Alerts** *(Health & Diagnostics)* | Automated **Hardware Health Audit Matrix** per card · Scrollable timestamped event stream for PCIe degradation, thermal alerts, AER jumps, process attach/detach, Flight Recorder, and Prometheus events |

---

## Installation & Building

### Option 1: Single-`curl` Installer (Recommended)

```bash
curl -fsSL https://raw.githubusercontent.com/danindiana/tt-top/main/install.sh | sh
```

Downloads the prebuilt Linux release tarball from GitHub Releases, verifies its `SHA256SUMS` checksum, installs into `/usr/local/bin` (if writable) or `~/.local/bin`, and automatically falls back to `cargo install` if a prebuilt archive is unavailable for your CPU architecture.

### Option 2: Build from Source

**Prerequisites**: Rust **1.88+** (Edition 2024, via [rustup.rs](https://rustup.rs/)) on Linux with [`tt-kmd`](https://github.com/tenstorrent/tt-kmd) loaded *(or run anywhere with `--demo`!)*.

```bash
git clone https://github.com/danindiana/tt-top.git
cd tt-top
cargo build --release
cargo install --path .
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
  -t, --theme <THEME>        Initial color scheme (overrides ~/.config/tt-top/config.toml)
                             [tenstorrent, cyberpunk, phosphor, amber, nord, gruvbox, dracula, high-contrast]
  -i, --interval <INTERVAL>  Telemetry polling interval in milliseconds (50 - 10000; adjust live with +/-)
  -d, --demo                   Run with simulated 4-card Tenstorrent fleet (GS e150/e75, WH n300, BH p150)
      --bar0                   Opt-in read-only PCIe BAR0 CSM probe on idle Grayskull cards (fuses + ARC2)
      --fw-dir <DIR>           Optional path to tt-damned-fw repo or build/ dir for Tier-2 FW inspection
      --watch-metrics <PATH>   Optional live tt-damned-fw sidecar JSON file or dir (auto-checks /dev/shm)
      --replay <CSV_PATH>      Replay a Flight Recorder CSV trace in the full TUI (scrub with [ and ])
      --check                  Run non-interactive CI/soak hardware health gate (exit 0=PASS, 2=FAIL)
      --max-temp <CELSIUS>     Override ASIC temperature ceiling (°C) for --check
      --allow-degraded-link    Do not fail --check on degraded PCIe links (e.g. secondary x4 slot)
      --once                   Print a utilitarian one-shot hardware telemetry summary table and exit
      --json                 Output exhaustive fleet telemetry snapshot as pretty JSON and exit
      --list-themes          List all built-in color schemes and exit
  -c, --card <CARD>          Initial selected card index (0-based) [default: 0]
      --record <CSV_PATH>    Stream continuous CSV telemetry (Flight Recorder; also toggleable via 'W')
      --prometheus <ADDR>    Start built-in Prometheus /metrics HTTP exporter (e.g. 127.0.0.1:9108)
      --prometheus-only      Run headless Prometheus exporter without TUI (requires --prometheus)
      --kwh-rate <USD>       Electricity rate in USD/kWh for live session energy cost estimation
      --no-config            Do not read or save ~/.config/tt-top/config.toml
  -h, --help                 Print help
  -V, --version              Print version
```

### Common Examples

```bash
# Launch live interactive TUI (auto-saves theme & refresh rate to ~/.config/tt-top/config.toml)
tt-top

# Launch with Cyberpunk Neon theme at 10 Hz (100ms) and record a benchmark trace to CSV
tt-top --theme cyberpunk --interval 100 --record run1.csv

# Run TUI with a live Prometheus /metrics server for Grafana dashboards simultaneously
tt-top --prometheus 0.0.0.0:9108 --kwh-rate 0.14

# Run headless Prometheus exporter daemon only (see deploy/ for systemd unit & Grafana dashboard)
tt-top --prometheus 0.0.0.0:9108 --prometheus-only

# Preview all 8 views and 8 themes without physical cards (4-card Grayskull/Wormhole/Blackhole sim)
tt-top --demo

# Fast one-shot hardware status table (passive or with opt-in read-only BAR0 fuse/ARC2 probe)
tt-top --once
tt-top --bar0 --once
tt-top --json | jq '.cards[] | {ordinal, card_type, tiles: (.harvesting.active_tiles // null), simplex: .simplex.veto_flags, temp: .sensors.asic_temp_c}'

# CI / silicon soak hardware health gate (exits 0 on PASS, 2 on FAIL)
tt-top --check --bar0 --allow-degraded-link
tt-top --check --allow-degraded-link --json

# Replay a recorded Flight Recorder CSV trace interactively inside the 8-tab TUI ([ and ] step frames)
tt-top --replay tt-top-trace-20261228.csv
```

---

## Interactive Keybindings

| Key | Action |
| :--- | :--- |
| **`1` – `8`** | Jump directly to view (`1` Overview, `2` Telemetry, `3` Tensix, `4` Silicon, `5` PCIe, `6` Net/Sys, `7` Procs/KMD, `8` Alerts) |
| **`Tab` / Mouse Click** | Cycle views or click any tab, Overview card row, or Tensix core square |
| **`↑` / `↓` / Scroll Wheel** | Switch selected card (or scroll active list in Procs / Alerts tabs) |
| **`←` / `→`** or **`h` / `l`** | Switch previous / next Tenstorrent card from any tab |
| **`PgUp` / `PgDn`** | Scroll `tt-kmd` kernel parameters (Tab 7) or Event log (Tab 8) |
| **`+` / `-`** | Increase / decrease live refresh rate (`0.2 Hz / 5000ms` … `20 Hz / 50ms`) |
| **`c` (then `1`–`8`)** | Open interactive **Color Scheme Picker** modal with live preview |
| **`t` / `T`** | Instantly cycle next / previous color scheme (auto-saved to `config.toml`) |
| **`v` / `g` / `w,a,x,d`** | Tab 3 (`Tensix`): toggle `%` overlays / tile size / step locked core (`Esc` clears) |
| **`W`** | Start / stop continuous CSV **Flight Recorder** (`● REC`) |
| **`Space` / `f`** | Pause-resume live polling / Force immediate telemetry poll |
| **`a`** | Toggle **Fleet Overlay** vs Single-Card charts in Tab 2 (`Telemetry`) |
| **`s` / `r`** | Export JSON snapshot / Reset telemetry history, energy (`Wh`), & stats |
| **`?` / `q` / `Ctrl+C`** | Toggle Help modal / Cleanly restore terminal & exit |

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
│   ├── cli.rs                  # Clap CLI parser (--once, --json, --record, --prometheus, --kwh-rate)
│   ├── config.rs               # Persistent ~/.config/tt-top/config.toml loader & saver
│   ├── prometheus.rs           # Built-in zero-dep HTTP /metrics & /healthz Prometheus exporter
│   ├── recorder.rs             # Continuous CSV Flight Recorder ('W' / --record)
│   ├── app.rs                  # App state, 240-pt histories, energy integrator, mouse & key handler
│   ├── theme.rs                # 8 built-in color schemes with semantic tokens & swatch previews
│   ├── telemetry/
│   │   ├── mod.rs              # TelemetrySource abstraction (Sysfs vs Demo)
│   │   ├── types.rs            # Strongly typed Serde telemetry models, PCIe hops, Net/Host & Tensix grid
│   │   ├── sysfs.rs            # Passive Linux sysfs, hwmon, PCIe topology, /sys/class/net, /proc & tt-kmd
│   │   └── demo.rs             # Realistic 4-card multi-generation fleet + network/CPU simulator (--demo)
│   └── ui/
│       ├── mod.rs              # Root frame, Hz/REC/Wh header, clickable tabs, footer & resize guard
│       ├── overview.rs         # Tab 1: Mission Control overview + energy readout
│       ├── telemetry.rs        # Tab 2: 4-panel Braille oscilloscopes & fleet overlay
│       ├── tensix.rs           # Tab 3: Clickable 16-level filling Tensix core squares + Core Inspector
│       ├── silicon.rs          # Tab 4: Tensix die floorplan, clocks, FW & raw sysfs
│       ├── pcie.rs             # Tab 5: PCIe link/lanes, live Bus Topology Tree, BARs, AER, IRQ/IOMMU
│       ├── netsys.rs           # Tab 6: Host NICs, RX/TX scope, TCP sockets, mesh fabric, CPU & chassis hwmon
│       ├── processes.rs        # Tab 7: Live client processes, tt-metal watcher & tt-kmd parameters
│       ├── events.rs           # Tab 8: Health audit matrix & live event log
│       └── modals.rs           # Live-preview Theme Picker (1-8) & Help modals
└── tests/
    └── integration_tests.rs    # 17 unit, adversarial, mouse, Prometheus, recorder & TestBackend tests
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
