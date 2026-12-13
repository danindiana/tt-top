use std::env;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::theme::ThemeId;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UserConfig {
    pub theme: String,
    pub poll_interval_ms: u64,
    pub tensix_show_pct: bool,
    pub tensix_compact: bool,
    pub kwh_rate_usd: f64,
    pub warn_temp_margin_c: f64,
    pub warn_power_pct: f64,
}

impl Default for UserConfig {
    fn default() -> Self {
        Self {
            theme: ThemeId::Tenstorrent.slug().to_string(),
            poll_interval_ms: 500,
            tensix_show_pct: false,
            tensix_compact: false,
            kwh_rate_usd: 0.15,
            warn_temp_margin_c: 5.0,
            warn_power_pct: 90.0,
        }
    }
}

impl UserConfig {
    pub fn config_path() -> Option<PathBuf> {
        if let Ok(xdg) = env::var("XDG_CONFIG_HOME")
            && !xdg.trim().is_empty()
        {
            return Some(PathBuf::from(xdg).join("tt-top").join("config.toml"));
        }
        let home = env::var("HOME").ok()?;
        Some(
            PathBuf::from(home)
                .join(".config")
                .join("tt-top")
                .join("config.toml"),
        )
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        let mut cfg: Self = toml::from_str(&raw).unwrap_or_default();
        cfg.sanitize();
        cfg
    }

    pub fn sanitize(&mut self) {
        self.poll_interval_ms = self.poll_interval_ms.clamp(50, 10_000);
        if !self.kwh_rate_usd.is_finite() || self.kwh_rate_usd < 0.0 {
            self.kwh_rate_usd = 0.15;
        }
        if !self.warn_temp_margin_c.is_finite() {
            self.warn_temp_margin_c = 5.0;
        } else {
            self.warn_temp_margin_c = self.warn_temp_margin_c.clamp(1.0, 30.0);
        }
        if !self.warn_power_pct.is_finite() {
            self.warn_power_pct = 90.0;
        } else {
            self.warn_power_pct = self.warn_power_pct.clamp(50.0, 100.0);
        }
    }

    /// Atomically persists config via temp-file + rename to avoid corruption across concurrent sessions.
    pub fn save(&self) -> std::io::Result<PathBuf> {
        let path = Self::config_path().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "HOME/XDG_CONFIG_HOME unset")
        })?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let content = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp_path = path.with_extension(format!("toml.tmp.{}", std::process::id()));
        fs::write(&tmp_path, content)?;
        fs::rename(&tmp_path, &path)?;
        Ok(path)
    }

    pub fn theme_id(&self) -> ThemeId {
        ThemeId::from_slug(&self.theme).unwrap_or(ThemeId::Tenstorrent)
    }
}
