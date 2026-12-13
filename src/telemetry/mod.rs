pub mod demo;
pub mod sysfs;
pub mod types;

use demo::DemoCollector;
use sysfs::SysfsCollector;
use types::FleetSnapshot;

pub enum TelemetrySource {
    Sysfs(SysfsCollector),
    Demo(DemoCollector),
}

impl TelemetrySource {
    pub fn new(demo_mode: bool) -> Self {
        if demo_mode {
            Self::Demo(DemoCollector::new())
        } else {
            Self::Sysfs(SysfsCollector::new())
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
