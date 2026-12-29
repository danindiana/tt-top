# `tt-top` Production Monitoring Deployment (`systemd` + Prometheus + Grafana)

This directory contains ready-to-use deployment templates for running `tt-top` as a zero-side-effect headless Prometheus exporter daemon alongside Grafana.

## 1. Install the `systemd` Service

```bash
sudo install -m 0755 target/release/tt-top /usr/local/bin/tt-top
sudo cp deploy/tt-top-exporter.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now tt-top-exporter.service

# Verify endpoint health & metrics
curl -s http://127.0.0.1:9108/healthz
curl -s http://127.0.0.1:9108/metrics | head -n 30
```

> **Passive Safety:** The default service runs unprivileged (`DynamicUser=true`, `ProtectSystem=strict`, `MemoryMax=64M`) and never opens `/dev/tenstorrent/*`. If you wish to add `--bar0` for idle Grayskull fuse/ARC2 probing, also set `SupplementaryGroups=tenstorrent`.

## 2. Prometheus Scrape Configuration

Add the following job to `prometheus.yml`:

```yaml
scrape_configs:
  - job_name: "tt-top"
    scrape_interval: 2s
    static_configs:
      - targets: ["127.0.0.1:9108"]
```

## 3. Import the Grafana Dashboard

In Grafana, navigate to **Dashboards → New → Import** and upload [`grafana-dashboard.json`](./grafana-dashboard.json). It includes panels for:

- Fleet summary (Active cards, total power draw, total active RV32 cores, max Simplex veto flags, total PCIe AER errors)
- Per-card ASIC temperature, Board power vs. TDP limit, `AICLK`, Tensix utilization, Core current, and `ARC2` heartbeat rate
- Live `tt-damned-fw` sidecar metrics (`tt_damned_waves_per_sec`, `tt_damned_chip_p50_us`)
- Host NIC RX/TX throughput, cumulative session energy (`Wh`), and host CPU utilization
