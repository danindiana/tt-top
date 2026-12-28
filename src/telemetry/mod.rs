pub mod bar0;
pub mod demo;
pub mod firmware;
pub mod sysfs;
pub mod types;

use std::path::PathBuf;

use demo::DemoCollector;
use sysfs::SysfsCollector;
use types::FleetSnapshot;

#[derive(Debug, Clone, Default)]
pub struct CollectorOptions {
    pub bar0_probe: bool,
    pub fw_dir: Option<PathBuf>,
}

pub enum TelemetrySource {
    Sysfs(Box<SysfsCollector>),
    Demo(DemoCollector),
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

    pub fn collect(&mut self) -> FleetSnapshot {
        match self {
            Self::Sysfs(c) => c.collect(),
            Self::Demo(c) => c.collect(),
        }
    }

    pub fn is_demo(&self) -> bool {
        matches!(self, Self::Demo(_))
    }
}
