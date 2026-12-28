pub mod bar0;
pub mod demo;
pub mod firmware;
pub mod live_fw;
pub mod replay;
pub mod sysfs;
pub mod types;

use std::path::{Path, PathBuf};

use anyhow::Result;

use demo::DemoCollector;
use replay::ReplayCollector;
use sysfs::SysfsCollector;
use types::FleetSnapshot;

#[derive(Debug, Clone, Default)]
pub struct CollectorOptions {
    pub bar0_probe: bool,
    pub fw_dir: Option<PathBuf>,
    pub watch_metrics: Option<PathBuf>,
}

pub enum TelemetrySource {
    Sysfs(Box<SysfsCollector>),
    Demo(DemoCollector),
    Replay(Box<ReplayCollector>),
}

impl TelemetrySource {
    pub fn new(demo_mode: bool) -> Self {
        Self::with_options(demo_mode, CollectorOptions::default())
    }

    pub fn with_options(demo_mode: bool, options: CollectorOptions) -> Self {
        if demo_mode {
            Self::Demo(DemoCollector::new())
        } else {
            Self::Sysfs(Box::new(SysfsCollector::with_options(options)))
        }
    }

    pub fn from_replay_csv(path: &Path) -> Result<Self> {
        Ok(Self::Replay(Box::new(ReplayCollector::from_csv_path(
            path,
        )?)))
    }

    pub fn from_replay_str(raw: &str, label: &str) -> Result<Self> {
        Ok(Self::Replay(Box::new(ReplayCollector::from_csv_str(
            raw, label,
        )?)))
    }

    pub fn collect(&mut self) -> FleetSnapshot {
        match self {
            Self::Sysfs(c) => c.collect(),
            Self::Demo(c) => c.collect(),
            Self::Replay(c) => c.collect(),
        }
    }

    pub fn step_forward(&mut self) -> Option<FleetSnapshot> {
        match self {
            Self::Replay(c) => Some(c.step_forward()),
            _ => None,
        }
    }

    pub fn step_backward(&mut self) -> Option<FleetSnapshot> {
        match self {
            Self::Replay(c) => Some(c.step_backward()),
            _ => None,
        }
    }

    pub fn replay_progress(&self) -> Option<(usize, usize)> {
        match self {
            Self::Replay(c) => Some((c.current_frame_index() + 1, c.total_frames())),
            _ => None,
        }
    }

    pub fn is_demo(&self) -> bool {
        matches!(self, Self::Demo(_))
    }

    pub fn is_replay(&self) -> bool {
        matches!(self, Self::Replay(_))
    }
}
