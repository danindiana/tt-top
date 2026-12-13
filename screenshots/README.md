# `tt-top` Live TUI Screenshots Gallery

All screenshots in this directory are **captured directly from `tt-top`'s Ratatui 0.30 renderer** (`cargo run --example render_screenshots`) at `136×38`, showcasing all **8 built-in color schemes** and key interactive views.

| Screenshot | View | Color Scheme (`--theme`) |
| :--- | :--- | :--- |
| [`01-overview-tenstorrent.svg`](./01-overview-tenstorrent.svg) | **Tab 1 — Overview** (Fleet, 5 gauges, Braille trace, AICLK sparkline, energy Wh) | `tenstorrent` *(default)* |
| [`02-tensix-cyberpunk.svg`](./02-tensix-cyberpunk.svg) | **Tab 3 — Tensix** (16-level filling core squares + locked Core Inspector) | `cyberpunk` |
| [`03-telemetry-dracula.svg`](./03-telemetry-dracula.svg) | **Tab 2 — Telemetry** (4-panel Braille scopes in Fleet Overlay mode) | `dracula` |
| [`04-pcie-amber.svg`](./04-pcie-amber.svg) | **Tab 5 — PCIe** (Link lanes + Live Bus Topology Tree showing Gen3×4 bottleneck) | `amber` |
| [`05-netsys-phosphor.svg`](./05-netsys-phosphor.svg) | **Tab 6 — Net/Sys** (NICs, RX/TX Braille scope, sockets, per-core CPU & chassis hwmon) | `phosphor` |
| [`06-silicon-nord.svg`](./06-silicon-nord.svg) | **Tab 4 — Silicon** (Wormhole `n300` die floorplan, clocks, FW & raw sysfs) | `nord` |
| [`07-theme-picker-gruvbox.svg`](./07-theme-picker-gruvbox.svg) | **Theme Picker Modal** (`c` — live preview across all 8 schemes) | `gruvbox` |
| [`08-procs-high-contrast.svg`](./08-procs-high-contrast.svg) | **Tab 7 — Procs/KMD** (Live client workloads, `tt-metal` watcher & `tt-kmd` params) | `high-contrast` |

### Regenerating Screenshots

```bash
cargo run --example render_screenshots
```
