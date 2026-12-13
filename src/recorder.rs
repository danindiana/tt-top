use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::PathBuf;

use anyhow::Result;
use chrono::Local;

use crate::telemetry::types::{FleetSnapshot, TensixCoreGrid};

pub struct FlightRecorder {
    pub path: PathBuf,
    writer: BufWriter<File>,
    pub rows_written: u64,
}

impl FlightRecorder {
    pub fn start(path: Option<PathBuf>) -> Result<Self> {
        let path = path.unwrap_or_else(|| {
            PathBuf::from(format!(
                "tt-top-trace-{}.csv",
                Local::now().format("%Y%m%d-%H%M%S")
            ))
        });

        let exists = path.exists() && path.metadata().is_ok_and(|m| m.len() > 0);
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let mut writer = BufWriter::new(file);

        if !exists {
            writeln!(
                writer,
                "timestamp,ordinal,card_type,arch,status,asic_temp_c,power_w,power_max_w,current_a,vcore_v,aiclk_mhz,pcie_gen,pcie_width,pcie_degraded,aer_errors,tensix_avg_pct,session_wh,host_cpu_pct,net_rx_mbps,net_tx_mbps"
            )?;
            writer.flush()?;
        }

        Ok(Self {
            path,
            writer,
            rows_written: 0,
        })
    }

    pub fn record(
        &mut self,
        snap: &FleetSnapshot,
        grids: &HashMap<u32, TensixCoreGrid>,
        energy_wh: &HashMap<u32, f64>,
    ) -> Result<()> {
        let ts = snap.timestamp.to_rfc3339();
        let host_cpu = snap.host.cpu_util_pct;
        let net_rx_mbps: f64 = snap
            .network
            .interfaces
            .iter()
            .filter(|i| !i.is_loopback)
            .map(|i| i.rx_bytes_per_sec * 8.0 / 1_000_000.0)
            .sum();
        let net_tx_mbps: f64 = snap
            .network
            .interfaces
            .iter()
            .filter(|i| !i.is_loopback)
            .map(|i| i.tx_bytes_per_sec * 8.0 / 1_000_000.0)
            .sum();

        for card in &snap.cards {
            let tensix_pct = grids
                .get(&card.ordinal)
                .map(|g| g.avg_util() * 100.0)
                .unwrap_or(0.0);
            let wh = energy_wh.get(&card.ordinal).copied().unwrap_or(0.0);
            writeln!(
                self.writer,
                "{},{},{},{},{},{:.2},{:.2},{:.2},{:.2},{:.4},{},{},{},{},{},{:.2},{:.5},{:.1},{:.3},{:.3}",
                ts,
                card.ordinal,
                card.card_type,
                card.arch.as_str(),
                card.status.label(),
                card.sensors.asic_temp_c.unwrap_or(0.0),
                card.sensors.power_w.unwrap_or(0.0),
                card.sensors.power_max_w.unwrap_or(0.0),
                card.sensors.current_a.unwrap_or(0.0),
                card.sensors.vcore_v.unwrap_or(0.0),
                card.clocks.aiclk_mhz.unwrap_or(0),
                card.pcie.current_gen,
                card.pcie.current_link_width,
                card.pcie.link_degraded,
                card.pcie.aer.total_errors(),
                tensix_pct,
                wh,
                host_cpu,
                net_rx_mbps,
                net_tx_mbps,
            )?;
            self.rows_written += 1;
        }
        self.writer.flush()?;
        Ok(())
    }
}
