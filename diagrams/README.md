# `tt-top` Diagrams

This directory contains architectural, data-flow, UI layout, and color-scheme diagrams for **`tt-top`** in both standalone vector **SVG** (rendered natively on GitHub) and editable **Mermaid** (`.mmd`) source formats.

| Diagram | SVG Preview | Mermaid Source | Description |
| :--- | :--- | :--- | :--- |
| **Project Logo** | [`logo.svg`](./logo.svg) | — | Vector silicon-die emblem featuring a 4×4 filling Tensix core matrix, oscilloscope trace, and `TT-TOP` wordmark |
| **System Architecture** | [`architecture.svg`](./architecture.svg) | [`architecture.mmd`](./architecture.mmd) | End-to-end architecture from Linux `sysfs`/`hwmon`/`PCIe`/`procfs` & `tt-kmd` through the Rust telemetry engine to Ratatui TUI & CLI exporters |
| **Data Flow & Safety Loop** | [`data-flow.svg`](./data-flow.svg) | [`data-flow.mmd`](./data-flow.mmd) | Decoupled 50ms input / 100–5000ms polling loop, live theme preview state machine, and zero-side-effect passive read guarantee |
| **TUI Layout & Wireframe** | [`tui-layout.svg`](./tui-layout.svg) | [`tui-layout.mmd`](./tui-layout.mmd) | Terminal layout hierarchy across all 8 views (`Overview`, `Telemetry`, `Tensix`, `Silicon`, `PCIe`, `Net/Sys`, `Procs/KMD`, `Alerts`) and modals |
| **Tensix Core Squares Matrix** | [`tensix-grid.svg`](./tensix-grid.svg) | — | Tab 3 per-core utilization matrix showing 16-level filling geometric squares, rising/draining stats, and load histogram |
| **Color Scheme Palettes** | [`theme-palettes.svg`](./theme-palettes.svg) | — | Visual swatch reference for all 8 built-in color schemes with hex codes and CLI `--theme` slugs |

## Regenerating Mermaid Sources

You can render any `.mmd` file locally using [`mermaid-cli`](https://github.com/mermaid-js/mermaid-cli):

```bash
mmdc -i diagrams/architecture.mmd -o diagrams/architecture-mmdc.svg -t dark
```
