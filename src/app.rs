use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::Result;
use chrono::Local;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

use crate::config::UserConfig;
use crate::prometheus::PrometheusExporter;
use crate::recorder::FlightRecorder;
use crate::telemetry::TelemetrySource;
use crate::telemetry::types::{
    CardHistory, CardSnapshot, EventEntry, EventSeverity, FleetSnapshot, HISTORY_CAPACITY,
    TensixCoreGrid,
};
use crate::theme::{Theme, ThemeId};

pub const POLL_INTERVALS_MS: [u64; 8] = [50, 100, 200, 250, 500, 1000, 2000, 5000];
const MAX_EVENTS: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Overview,
    Telemetry,
    Tensix,
    Silicon,
    Pcie,
    NetSys,
    Processes,
    Events,
}

impl ActiveTab {
    pub const ALL: [ActiveTab; 8] = [
        ActiveTab::Overview,
        ActiveTab::Telemetry,
        ActiveTab::Tensix,
        ActiveTab::Silicon,
        ActiveTab::Pcie,
        ActiveTab::NetSys,
        ActiveTab::Processes,
        ActiveTab::Events,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&t| t == self).unwrap_or(0)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Overview => "1 Overview",
            Self::Telemetry => "2 Telemetry",
            Self::Tensix => "3 Tensix",
            Self::Silicon => "4 Silicon",
            Self::Pcie => "5 PCIe",
            Self::NetSys => "6 Net/Sys",
            Self::Processes => "7 Procs/KMD",
            Self::Events => "8 Alerts",
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modal {
    None,
    ThemePicker { cursor: usize, original: ThemeId },
    Help,
}

#[derive(Debug, Default, Clone)]
pub struct UiHitRegions {
    pub tab_bar: Option<Rect>,
    pub tab_rects: Vec<(Rect, ActiveTab)>,
    pub overview_card_rows: Vec<(Rect, usize)>,
    pub tensix_core_cells: Vec<(Rect, usize, usize)>,
}

pub struct App {
    pub source: TelemetrySource,
    pub snapshot: FleetSnapshot,
    pub histories: HashMap<u32, CardHistory>,
    pub tensix_grids: HashMap<u32, TensixCoreGrid>,
    pub energy_wh: HashMap<u32, f64>,
    pub net_rx_mbps_history: VecDeque<f64>,
    pub net_tx_mbps_history: VecDeque<f64>,
    pub host_cpu_history: VecDeque<f64>,
    pub events: VecDeque<EventEntry>,
    pub active_tab: ActiveTab,
    pub modal: Modal,
    pub theme_id: ThemeId,
    pub selected_card: usize,
    pub selected_proc: usize,
    pub selected_core: Option<(usize, usize)>,
    pub kmd_scroll: usize,
    pub event_scroll: usize,
    pub compare_fleet: bool,
    pub tensix_show_pct: bool,
    pub tensix_compact: bool,
    pub paused: bool,
    pub poll_interval_ms: u64,
    pub kwh_rate_usd: f64,
    pub warn_temp_margin_c: f64,
    pub warn_power_pct: f64,
    pub persist_config: bool,
    pub recorder: Option<FlightRecorder>,
    pub prometheus: Option<PrometheusExporter>,
    pub hit_regions: RefCell<UiHitRegions>,
    pub tick_count: u64,
    pub should_quit: bool,
    pub toast: Option<(String, Instant)>,

    // Integration & alert deduplication state
    last_energy_ts: Instant,
    known_pids: HashSet<u32>,
    warned_degraded_cards: HashSet<u32>,
    warned_hot_cards: HashSet<u32>,
    prev_aer_totals: HashMap<u32, u64>,
    prev_simplex_veto: HashMap<u32, u32>,
    prev_arc2_active: HashMap<u32, bool>,
    prev_ooo_errors: HashMap<u32, u64>,
}

impl App {
    pub fn new(
        source: TelemetrySource,
        theme_id: ThemeId,
        poll_interval_ms: u64,
        initial_card: usize,
    ) -> Self {
        let cfg = UserConfig {
            theme: theme_id.slug().to_string(),
            poll_interval_ms,
            ..Default::default()
        };
        Self::from_config(source, cfg, initial_card, false)
    }

    pub fn from_config(
        mut source: TelemetrySource,
        cfg: UserConfig,
        initial_card: usize,
        persist_config: bool,
    ) -> Self {
        let snapshot = source.collect();
        let now = Instant::now();
        let theme_id = cfg.theme_id();
        let poll_interval_ms = cfg.poll_interval_ms.clamp(50, 10_000);

        let mut app = Self {
            source,
            snapshot,
            histories: HashMap::new(),
            tensix_grids: HashMap::new(),
            energy_wh: HashMap::new(),
            net_rx_mbps_history: VecDeque::with_capacity(HISTORY_CAPACITY),
            net_tx_mbps_history: VecDeque::with_capacity(HISTORY_CAPACITY),
            host_cpu_history: VecDeque::with_capacity(HISTORY_CAPACITY),
            events: VecDeque::with_capacity(MAX_EVENTS),
            active_tab: ActiveTab::Overview,
            modal: Modal::None,
            theme_id,
            selected_card: initial_card,
            selected_proc: 0,
            selected_core: None,
            kmd_scroll: 0,
            event_scroll: 0,
            compare_fleet: false,
            tensix_show_pct: cfg.tensix_show_pct,
            tensix_compact: cfg.tensix_compact,
            paused: false,
            poll_interval_ms,
            kwh_rate_usd: cfg.kwh_rate_usd.max(0.0),
            warn_temp_margin_c: cfg.warn_temp_margin_c.clamp(1.0, 30.0),
            warn_power_pct: cfg.warn_power_pct.clamp(50.0, 100.0),
            persist_config,
            recorder: None,
            prometheus: None,
            hit_regions: RefCell::new(UiHitRegions::default()),
            tick_count: 0,
            should_quit: false,
            toast: None,
            last_energy_ts: now,
            known_pids: HashSet::new(),
            warned_degraded_cards: HashSet::new(),
            warned_hot_cards: HashSet::new(),
            prev_aer_totals: HashMap::new(),
            prev_simplex_veto: HashMap::new(),
            prev_arc2_active: HashMap::new(),
            prev_ooo_errors: HashMap::new(),
        };

        let mode_label = if app.source.is_replay() {
            "FLIGHT RECORDER REPLAY"
        } else if app.snapshot.demo_mode {
            "SIMULATED DEMO FLEET"
        } else if app.snapshot.bar0_probe_enabled {
            "LIVE SYSFS/HWMON + RO-BAR0"
        } else {
            "LIVE SYSFS/HWMON"
        };
        let fw_note = if app.snapshot.damned_fw.detected {
            format!(
                ", damned-fw {}",
                app.snapshot
                    .damned_fw
                    .abi_version
                    .as_deref()
                    .unwrap_or("detected")
            )
        } else {
            String::new()
        };
        app.push_event(
            None,
            EventSeverity::Info,
            format!(
                "tt-top v{} started in {} mode — {} card(s), tt-kmd {}{}, refresh {}",
                env!("CARGO_PKG_VERSION"),
                mode_label,
                app.snapshot.cards.len(),
                if app.snapshot.kmd.loaded {
                    app.snapshot.kmd.version.as_str()
                } else {
                    "not loaded"
                },
                fw_note,
                app.refresh_rate_label()
            ),
        );
        if !app.snapshot.kmd.active_overrides.is_empty() {
            let ovr = app
                .snapshot
                .kmd
                .active_overrides
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(", ");
            app.push_event(
                None,
                EventSeverity::Warn,
                format!("tt-kmd active firmware/hardware overrides: {ovr}"),
            );
        }

        app.clamp_selections();
        app.ingest_snapshot();
        app
    }

    pub fn attach_recorder(&mut self, path: Option<PathBuf>) -> Result<PathBuf> {
        let rec = FlightRecorder::start(path)?;
        let out_path = rec.path.clone();
        self.recorder = Some(rec);
        self.set_toast(format!("● REC started -> {}", out_path.display()));
        self.push_event(
            None,
            EventSeverity::Info,
            format!("Flight recorder started: {}", out_path.display()),
        );
        Ok(out_path)
    }

    pub fn toggle_recording(&mut self) {
        if let Some(rec) = self.recorder.take() {
            let msg = format!(
                "Stopped flight recorder ({} rows saved to {})",
                rec.rows_written,
                rec.path.display()
            );
            self.set_toast(msg.clone());
            self.push_event(None, EventSeverity::Info, msg);
        } else if let Err(err) = self.attach_recorder(None) {
            self.set_toast(format!("Recorder error: {err}"));
        }
    }

    pub fn attach_prometheus(&mut self, bind_addr: &str) -> Result<String> {
        let exporter = PrometheusExporter::start(bind_addr)?;
        let addr = exporter.bind_addr.clone();
        exporter.update(&self.snapshot, &self.tensix_grids, &self.energy_wh);
        self.prometheus = Some(exporter);
        self.push_event(
            None,
            EventSeverity::Info,
            format!("Prometheus /metrics endpoint listening on http://{addr}/metrics"),
        );
        Ok(addr)
    }

    pub fn refresh_hz(&self) -> f64 {
        1000.0 / self.poll_interval_ms.max(1) as f64
    }

    pub fn refresh_rate_label(&self) -> String {
        let hz = self.refresh_hz();
        if hz >= 10.0 {
            format!("{hz:.0}Hz·{}ms", self.poll_interval_ms)
        } else {
            format!("{hz:.1}Hz·{}ms", self.poll_interval_ms)
        }
    }

    pub fn total_energy_wh(&self) -> f64 {
        self.energy_wh.values().sum()
    }

    pub fn session_cost_usd(&self) -> f64 {
        (self.total_energy_wh() / 1000.0) * self.kwh_rate_usd
    }

    pub fn save_config_if_enabled(&self) {
        if !self.persist_config {
            return;
        }
        let cfg = UserConfig {
            theme: self.theme_id.slug().to_string(),
            poll_interval_ms: self.poll_interval_ms,
            tensix_show_pct: self.tensix_show_pct,
            tensix_compact: self.tensix_compact,
            kwh_rate_usd: self.kwh_rate_usd,
            warn_temp_margin_c: self.warn_temp_margin_c,
            warn_power_pct: self.warn_power_pct,
        };
        let _ = cfg.save();
    }

    pub fn theme(&self) -> Theme {
        self.theme_id.palette()
    }

    pub fn selected_card(&self) -> Option<&CardSnapshot> {
        self.snapshot.cards.get(self.selected_card)
    }

    pub fn selected_card_history(&self) -> Option<&CardHistory> {
        let card = self.selected_card()?;
        self.histories.get(&card.ordinal)
    }

    pub fn selected_tensix_grid(&self) -> Option<&TensixCoreGrid> {
        let card = self.selected_card()?;
        self.tensix_grids.get(&card.ordinal)
    }

    pub fn refresh(&mut self) {
        if self.paused {
            self.last_energy_ts = Instant::now();
            return;
        }
        self.snapshot = self.source.collect();
        self.tick_count += 1;
        self.clamp_selections();
        self.ingest_snapshot();
    }

    pub fn force_refresh(&mut self) {
        self.snapshot = self.source.collect();
        self.tick_count += 1;
        self.clamp_selections();
        self.ingest_snapshot();
        self.set_toast("Forced telemetry refresh");
    }

    pub fn replay_step_forward(&mut self) {
        if let Some(snap) = self.source.step_forward() {
            self.snapshot = snap;
            self.tick_count += 1;
            self.clamp_selections();
            self.ingest_snapshot();
            if let Some((cur, tot)) = self.source.replay_progress() {
                self.set_toast(format!("Replay frame {cur}/{tot}"));
            }
        }
    }

    pub fn replay_step_backward(&mut self) {
        if let Some(snap) = self.source.step_backward() {
            self.snapshot = snap;
            self.tick_count += 1;
            self.clamp_selections();
            self.ingest_snapshot();
            if let Some((cur, tot)) = self.source.replay_progress() {
                self.set_toast(format!("Replay frame {cur}/{tot}"));
            }
        }
    }

    fn clamp_selections(&mut self) {
        if self.snapshot.cards.is_empty() {
            self.selected_card = 0;
            self.selected_core = None;
        } else if self.selected_card >= self.snapshot.cards.len() {
            self.selected_card = self.snapshot.cards.len() - 1;
        }

        if let Some((r, c)) = self.selected_core
            && let Some(card) = self.snapshot.cards.get(self.selected_card)
        {
            let specs = card.arch_specs();
            if r >= specs.tensix_rows || c >= specs.tensix_cols {
                self.selected_core = None;
            }
        }

        if self.snapshot.processes.is_empty() {
            self.selected_proc = 0;
        } else if self.selected_proc >= self.snapshot.processes.len() {
            self.selected_proc = self.snapshot.processes.len() - 1;
        }
    }

    fn ingest_snapshot(&mut self) {
        let now = Instant::now();
        let dt_hours = now
            .duration_since(self.last_energy_ts)
            .as_secs_f64()
            .min(10.0)
            / 3600.0;
        self.last_energy_ts = now;

        // Record network & host CPU history
        let rx_mbps = self.snapshot.network.total_rx_bytes_per_sec * 8.0 / 1_000_000.0;
        let tx_mbps = self.snapshot.network.total_tx_bytes_per_sec * 8.0 / 1_000_000.0;
        push_ring(&mut self.net_rx_mbps_history, rx_mbps);
        push_ring(&mut self.net_tx_mbps_history, tx_mbps);
        push_ring(&mut self.host_cpu_history, self.snapshot.host.cpu_util_pct);

        let cards = self.snapshot.cards.clone();
        for card in &cards {
            self.histories.entry(card.ordinal).or_default().record(card);

            self.tensix_grids
                .entry(card.ordinal)
                .and_modify(|g| g.update(card))
                .or_insert_with(|| TensixCoreGrid::from_card(card));

            if let Some(p) = card.sensors.power_w
                && p.is_finite()
                && p > 0.0
            {
                *self.energy_wh.entry(card.ordinal).or_insert(0.0) += p * dt_hours;
            }

            // Detect PCIe link degradation once per card
            if card.pcie.link_degraded && self.warned_degraded_cards.insert(card.ordinal) {
                self.push_event(
                    Some(card.ordinal),
                    EventSeverity::Warn,
                    format!(
                        "Card {} ({}) PCIe link degraded: {} ({:.1} GB/s) vs max {} ({:.1} GB/s)",
                        card.ordinal,
                        card.card_type,
                        card.pcie.link_summary(),
                        card.pcie.current_bw_gbs,
                        card.pcie.max_link_summary(),
                        card.pcie.max_bw_gbs
                    ),
                );
            }

            // Thermal alerts (respects configurable warn_temp_margin_c)
            if let (Some(temp), Some(max_t)) =
                (card.sensors.asic_temp_c, card.sensors.asic_temp_max_c)
            {
                if temp >= max_t - self.warn_temp_margin_c {
                    if self.warned_hot_cards.insert(card.ordinal) {
                        self.push_event(
                            Some(card.ordinal),
                            EventSeverity::Crit,
                            format!(
                                "Card {} ({}) ASIC temp critical: {:.1}°C (limit {:.0}°C)",
                                card.ordinal, card.card_type, temp, max_t
                            ),
                        );
                    }
                } else if temp < max_t - (self.warn_temp_margin_c + 5.0) {
                    self.warned_hot_cards.remove(&card.ordinal);
                }
            }

            // AER error count increases
            let aer_total = card.pcie.aer.total_errors();
            if let Some(&prev) = self.prev_aer_totals.get(&card.ordinal) {
                if aer_total > prev {
                    self.push_event(
                        Some(card.ordinal),
                        EventSeverity::Warn,
                        format!(
                            "Card {} PCIe AER errors increased: {} -> {} (cor={}, nonfatal={}, fatal={})",
                            card.ordinal,
                            prev,
                            aer_total,
                            card.pcie.aer.correctable_total,
                            card.pcie.aer.nonfatal_total,
                            card.pcie.aer.fatal_total
                        ),
                    );
                }
            } else if aer_total > 0 {
                self.push_event(
                    Some(card.ordinal),
                    EventSeverity::Warn,
                    format!(
                        "Card {} has {} recorded PCIe AER error(s) (cor={}, nonfatal={}, fatal={})",
                        card.ordinal,
                        aer_total,
                        card.pcie.aer.correctable_total,
                        card.pcie.aer.nonfatal_total,
                        card.pcie.aer.fatal_total
                    ),
                );
            }
            self.prev_aer_totals.insert(card.ordinal, aer_total);

            // Simplex guardrail veto state transitions (ARC2 HW or passive bit-exact evaluator)
            let cur_veto = card.simplex.veto_flags.bits();
            let prev_veto = self
                .prev_simplex_veto
                .insert(card.ordinal, cur_veto)
                .unwrap_or(0);
            if cur_veto != prev_veto {
                if cur_veto == 0 {
                    self.push_event(
                        Some(card.ordinal),
                        EventSeverity::Info,
                        format!(
                            "Card {} ({}) Simplex guardrail cleared -> NOMINAL [{}]",
                            card.ordinal,
                            card.card_type,
                            card.simplex.source.label()
                        ),
                    );
                } else {
                    let sev = if card.simplex.veto_flags.has_thermal_crit()
                        || card.simplex.veto_flags.has_watchdog()
                    {
                        EventSeverity::Crit
                    } else {
                        EventSeverity::Warn
                    };
                    self.push_event(
                        Some(card.ordinal),
                        sev,
                        format!(
                            "Card {} ({}) Simplex guardrail active: {} [{}]",
                            card.ordinal,
                            card.card_type,
                            card.simplex.veto_flags.detail_list(),
                            card.simplex.source.label()
                        ),
                    );
                }
            }

            // ARC2 clean-room supervisor activation transitions
            let prev_arc2 = self.prev_arc2_active.insert(card.ordinal, card.arc2.active);
            if card.arc2.active && prev_arc2 != Some(true) {
                self.push_event(
                    Some(card.ordinal),
                    EventSeverity::Info,
                    format!(
                        "Card {} ({}) ARC2 clean-room supervisor active (CSM 0x1FEF0000, profile={}, hb={})",
                        card.ordinal,
                        card.card_type,
                        card.arc2.board_profile.label(),
                        card.arc2.heartbeat
                    ),
                );
            }

            // Live tt-damned-fw sidecar OOO causal error alerts
            if let Some(ref live) = card.live_fw {
                let prev_ooo = self
                    .prev_ooo_errors
                    .insert(card.ordinal, live.ooo_errors)
                    .unwrap_or(0);
                if live.ooo_errors > prev_ooo {
                    self.push_event(
                        Some(card.ordinal),
                        EventSeverity::Crit,
                        format!(
                            "Card {} ({}) damned-fw OOO causal error detected: {} -> {} ({} [{}])",
                            card.ordinal,
                            card.card_type,
                            prev_ooo,
                            live.ooo_errors,
                            live.scenario,
                            live.guard_mode
                        ),
                    );
                }
            }
        }

        // Track process attach / detach
        let current_pids: HashSet<u32> = self.snapshot.processes.iter().map(|p| p.pid).collect();
        let attached: Vec<_> = self
            .snapshot
            .processes
            .iter()
            .filter(|p| !self.known_pids.contains(&p.pid))
            .cloned()
            .collect();
        for p in attached {
            let card_list = p
                .card_ordinals
                .iter()
                .map(|c| format!("TT{c}"))
                .collect::<Vec<_>>()
                .join(",");
            self.push_event(
                p.card_ordinals.first().copied(),
                EventSeverity::Info,
                format!(
                    "Process attached: PID {} ({}) user={} on [{}]",
                    p.pid, p.comm, p.user, card_list
                ),
            );
        }
        let detached: Vec<u32> = self
            .known_pids
            .iter()
            .copied()
            .filter(|pid| !current_pids.contains(pid))
            .collect();
        for pid in detached {
            self.push_event(
                None,
                EventSeverity::Info,
                format!("Process detached: PID {pid} closed Tenstorrent device FD(s)"),
            );
        }
        self.known_pids = current_pids;

        // Stream to flight recorder & Prometheus if enabled
        if let Some(ref mut rec) = self.recorder
            && let Err(err) = rec.record(&self.snapshot, &self.tensix_grids, &self.energy_wh)
        {
            self.toast = Some((format!("Recorder write failed: {err}"), Instant::now()));
        }
        if let Some(ref prom) = self.prometheus {
            prom.update(&self.snapshot, &self.tensix_grids, &self.energy_wh);
        }
    }

    pub fn push_event(
        &mut self,
        card_ordinal: Option<u32>,
        severity: EventSeverity,
        message: String,
    ) {
        if self.events.len() >= MAX_EVENTS {
            self.events.pop_back();
        }
        self.events.push_front(EventEntry {
            timestamp: Local::now(),
            card_ordinal,
            severity,
            message,
        });
    }

    pub fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    pub fn active_toast(&self) -> Option<&str> {
        let (msg, ts) = self.toast.as_ref()?;
        if ts.elapsed() < Duration::from_secs(3) {
            Some(msg.as_str())
        } else {
            None
        }
    }

    pub fn next_card(&mut self) {
        if !self.snapshot.cards.is_empty() {
            self.selected_card = (self.selected_card + 1) % self.snapshot.cards.len();
            self.clamp_selections();
        }
    }

    pub fn prev_card(&mut self) {
        if !self.snapshot.cards.is_empty() {
            self.selected_card =
                (self.selected_card + self.snapshot.cards.len() - 1) % self.snapshot.cards.len();
            self.clamp_selections();
        }
    }

    pub fn cycle_theme_next(&mut self) {
        self.theme_id = self.theme_id.next();
        self.save_config_if_enabled();
        let name = self.theme_id.display_name();
        self.set_toast(format!("Theme: {name}"));
        self.push_event(
            None,
            EventSeverity::Info,
            format!("Color scheme switched to {name}"),
        );
    }

    pub fn cycle_theme_prev(&mut self) {
        self.theme_id = self.theme_id.prev();
        self.save_config_if_enabled();
        let name = self.theme_id.display_name();
        self.set_toast(format!("Theme: {name}"));
        self.push_event(
            None,
            EventSeverity::Info,
            format!("Color scheme switched to {name}"),
        );
    }

    pub fn open_theme_picker(&mut self) {
        self.modal = Modal::ThemePicker {
            cursor: self.theme_id.index(),
            original: self.theme_id,
        };
    }

    pub fn toggle_help(&mut self) {
        self.modal = match self.modal {
            Modal::Help => Modal::None,
            _ => Modal::Help,
        };
    }

    pub fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        self.last_energy_ts = Instant::now();
        self.set_toast(if self.paused {
            "Telemetry PAUSED (Space to resume)"
        } else {
            "Telemetry LIVE"
        });
    }

    /// Increases refresh rate (shorter poll interval). Bound to `+` / `=`.
    pub fn increase_refresh_rate(&mut self) {
        let idx = POLL_INTERVALS_MS
            .iter()
            .position(|&ms| ms >= self.poll_interval_ms)
            .unwrap_or(POLL_INTERVALS_MS.len() - 1);
        let new_idx = idx.saturating_sub(1);
        self.poll_interval_ms = POLL_INTERVALS_MS[new_idx];
        self.save_config_if_enabled();
        self.set_toast(format!("Refresh rate: {}", self.refresh_rate_label()));
    }

    /// Decreases refresh rate (longer poll interval). Bound to `-` / `_`.
    pub fn decrease_refresh_rate(&mut self) {
        let idx = POLL_INTERVALS_MS
            .iter()
            .position(|&ms| ms >= self.poll_interval_ms)
            .unwrap_or(0);
        let new_idx = (idx + 1).min(POLL_INTERVALS_MS.len() - 1);
        self.poll_interval_ms = POLL_INTERVALS_MS[new_idx];
        self.save_config_if_enabled();
        self.set_toast(format!("Refresh rate: {}", self.refresh_rate_label()));
    }

    pub fn reset_history(&mut self) {
        for hist in self.histories.values_mut() {
            hist.reset();
        }
        self.tensix_grids.clear();
        self.energy_wh.clear();
        self.net_rx_mbps_history.clear();
        self.net_tx_mbps_history.clear();
        self.host_cpu_history.clear();
        self.last_energy_ts = Instant::now();
        self.ingest_snapshot();
        self.set_toast("Cleared telemetry history, energy & min/max stats");
        self.push_event(
            None,
            EventSeverity::Info,
            "Telemetry ring buffers, session energy, and statistics reset by user".into(),
        );
    }

    pub fn export_snapshot(&mut self) -> Result<String> {
        let filename = format!(
            "tt-top-snapshot-{}.json",
            Local::now().format("%Y%m%d-%H%M%S-%3f")
        );
        let json = serde_json::to_string_pretty(&self.snapshot)?;
        fs::write(&filename, json)?;
        self.set_toast(format!("Saved snapshot -> {filename}"));
        self.push_event(
            None,
            EventSeverity::Info,
            format!("Exported JSON telemetry snapshot to {filename}"),
        );
        Ok(filename)
    }

    pub fn move_selected_core(&mut self, dr: isize, dc: isize) {
        let Some(grid) = self.selected_tensix_grid() else {
            return;
        };
        let rows = grid.rows;
        let cols = grid.cols;
        if rows == 0 || cols == 0 {
            return;
        }
        let (cur_r, cur_c) = self.selected_core.unwrap_or((0, 0));
        let nr = ((cur_r as isize + dr).rem_euclid(rows as isize)) as usize;
        let nc = ((cur_c as isize + dc).rem_euclid(cols as isize)) as usize;
        self.selected_core = Some((nr, nc));
    }

    pub fn handle_mouse(&mut self, mouse: MouseEvent) {
        if self.modal != Modal::None {
            if matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) {
                if let Modal::ThemePicker { original, .. } = self.modal {
                    self.theme_id = original;
                }
                self.modal = Modal::None;
            }
            return;
        }

        let x = mouse.column;
        let y = mouse.row;
        let hit = self.hit_regions.borrow().clone();

        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                // Click on tabs
                for (rect, tab) in &hit.tab_rects {
                    if rect_contains(*rect, x, y) {
                        self.active_tab = *tab;
                        return;
                    }
                }
                // Click on Overview card rows
                if self.active_tab == ActiveTab::Overview {
                    for (rect, card_idx) in &hit.overview_card_rows {
                        if rect_contains(*rect, x, y) {
                            self.selected_card = *card_idx;
                            self.clamp_selections();
                            return;
                        }
                    }
                }
                // Click on Tensix core squares
                if self.active_tab == ActiveTab::Tensix {
                    for (rect, r, c) in &hit.tensix_core_cells {
                        if rect_contains(*rect, x, y) {
                            self.selected_core = Some((*r, *c));
                            self.set_toast(format!("Inspecting Tensix Core (X{c:02}, Y{r:02})"));
                            return;
                        }
                    }
                }
            }
            MouseEventKind::ScrollUp => match self.active_tab {
                ActiveTab::Processes => {
                    if !self.snapshot.processes.is_empty() {
                        self.selected_proc = (self.selected_proc + self.snapshot.processes.len()
                            - 1)
                            % self.snapshot.processes.len();
                    }
                }
                ActiveTab::Events => {
                    self.event_scroll = self.event_scroll.saturating_sub(2);
                }
                _ => self.prev_card(),
            },
            MouseEventKind::ScrollDown => match self.active_tab {
                ActiveTab::Processes => {
                    if !self.snapshot.processes.is_empty() {
                        self.selected_proc =
                            (self.selected_proc + 1) % self.snapshot.processes.len();
                    }
                }
                ActiveTab::Events => {
                    if self.event_scroll + 1 < self.events.len() {
                        self.event_scroll = (self.event_scroll + 2).min(self.events.len() - 1);
                    }
                }
                _ => self.next_card(),
            },
            _ => {}
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.should_quit = true;
            return;
        }

        // Handle active modals first
        match self.modal {
            Modal::ThemePicker { cursor, original } => {
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => {
                        self.theme_id = original;
                        self.modal = Modal::None;
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        let next = (cursor + ThemeId::ALL.len() - 1) % ThemeId::ALL.len();
                        self.theme_id = ThemeId::ALL[next];
                        self.modal = Modal::ThemePicker {
                            cursor: next,
                            original,
                        };
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        let next = (cursor + 1) % ThemeId::ALL.len();
                        self.theme_id = ThemeId::ALL[next];
                        self.modal = Modal::ThemePicker {
                            cursor: next,
                            original,
                        };
                    }
                    KeyCode::Char(d @ '1'..='8') => {
                        let idx = (d as u8 - b'1') as usize;
                        if let Some(&chosen) = ThemeId::ALL.get(idx) {
                            self.theme_id = chosen;
                            self.modal = Modal::None;
                            self.save_config_if_enabled();
                            let name = chosen.display_name();
                            self.set_toast(format!("Applied color scheme: {name}"));
                            self.push_event(
                                None,
                                EventSeverity::Info,
                                format!("Color scheme switched to {name}"),
                            );
                        }
                    }
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        let chosen = ThemeId::ALL
                            .get(cursor)
                            .copied()
                            .unwrap_or(ThemeId::Tenstorrent);
                        self.theme_id = chosen;
                        self.modal = Modal::None;
                        self.save_config_if_enabled();
                        let name = chosen.display_name();
                        self.set_toast(format!("Applied color scheme: {name}"));
                        self.push_event(
                            None,
                            EventSeverity::Info,
                            format!("Color scheme switched to {name}"),
                        );
                    }
                    _ => {}
                }
                return;
            }
            Modal::Help => {
                match key.code {
                    KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter => {
                        self.modal = Modal::None;
                    }
                    _ => {}
                }
                return;
            }
            Modal::None => {}
        }

        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char('?') => self.toggle_help(),
            KeyCode::Char('c') => self.open_theme_picker(),
            KeyCode::Char('t') => self.cycle_theme_next(),
            KeyCode::Char('T') => self.cycle_theme_prev(),
            KeyCode::Char(' ') => self.toggle_pause(),
            KeyCode::Char('f') => self.force_refresh(),
            KeyCode::Char('r') => self.reset_history(),
            KeyCode::Char('W') => self.toggle_recording(),
            KeyCode::Esc => {
                if self.active_tab == ActiveTab::Tensix && self.selected_core.is_some() {
                    self.selected_core = None;
                    self.set_toast("Cleared Tensix core lock");
                }
            }
            KeyCode::Char('a') => {
                if self.active_tab == ActiveTab::Tensix {
                    self.move_selected_core(0, -1);
                } else {
                    self.compare_fleet = !self.compare_fleet;
                    self.set_toast(if self.compare_fleet {
                        "Telemetry charts: Fleet Overlay mode"
                    } else {
                        "Telemetry charts: Single Card mode"
                    });
                }
            }
            KeyCode::Char('w') if self.active_tab == ActiveTab::Tensix => {
                self.move_selected_core(-1, 0);
            }
            KeyCode::Char('d') if self.active_tab == ActiveTab::Tensix => {
                self.move_selected_core(0, 1);
            }
            KeyCode::Char('x') if self.active_tab == ActiveTab::Tensix => {
                self.move_selected_core(1, 0);
            }
            KeyCode::Char('v') => {
                self.tensix_show_pct = !self.tensix_show_pct;
                self.save_config_if_enabled();
                self.set_toast(if self.tensix_show_pct {
                    "Tensix squares: % numeric overlay ON"
                } else {
                    "Tensix squares: pure 16-level fill mode"
                });
            }
            KeyCode::Char('g') => {
                self.tensix_compact = !self.tensix_compact;
                self.save_config_if_enabled();
                self.set_toast(if self.tensix_compact {
                    "Tensix grid: Compact 2×1 squares"
                } else {
                    "Tensix grid: Full 4×2 geometric squares"
                });
            }
            KeyCode::Char('s') => match self.export_snapshot() {
                Ok(_) => {}
                Err(err) => self.set_toast(format!("Snapshot export failed: {err}")),
            },
            KeyCode::Char('+') | KeyCode::Char('=') => self.increase_refresh_rate(),
            KeyCode::Char('-') | KeyCode::Char('_') => self.decrease_refresh_rate(),
            KeyCode::Char('[') => self.replay_step_backward(),
            KeyCode::Char(']') => self.replay_step_forward(),
            KeyCode::Char('1') => self.active_tab = ActiveTab::Overview,
            KeyCode::Char('2') => self.active_tab = ActiveTab::Telemetry,
            KeyCode::Char('3') => self.active_tab = ActiveTab::Tensix,
            KeyCode::Char('4') => self.active_tab = ActiveTab::Silicon,
            KeyCode::Char('5') => self.active_tab = ActiveTab::Pcie,
            KeyCode::Char('6') => self.active_tab = ActiveTab::NetSys,
            KeyCode::Char('7') => self.active_tab = ActiveTab::Processes,
            KeyCode::Char('8') => self.active_tab = ActiveTab::Events,
            KeyCode::Tab => self.active_tab = self.active_tab.next(),
            KeyCode::BackTab => self.active_tab = self.active_tab.prev(),
            KeyCode::Left | KeyCode::Char('h') => self.prev_card(),
            KeyCode::Right | KeyCode::Char('l') => self.next_card(),
            KeyCode::Up | KeyCode::Char('k') => match self.active_tab {
                ActiveTab::Processes => {
                    if !self.snapshot.processes.is_empty() {
                        self.selected_proc = (self.selected_proc + self.snapshot.processes.len()
                            - 1)
                            % self.snapshot.processes.len();
                    }
                }
                ActiveTab::Events => {
                    self.event_scroll = self.event_scroll.saturating_sub(1);
                }
                _ => self.prev_card(),
            },
            KeyCode::Down | KeyCode::Char('j') => match self.active_tab {
                ActiveTab::Processes => {
                    if !self.snapshot.processes.is_empty() {
                        self.selected_proc =
                            (self.selected_proc + 1) % self.snapshot.processes.len();
                    }
                }
                ActiveTab::Events => {
                    if self.event_scroll + 1 < self.events.len() {
                        self.event_scroll += 1;
                    }
                }
                _ => self.next_card(),
            },
            KeyCode::PageUp => {
                if self.active_tab == ActiveTab::Processes {
                    self.kmd_scroll = self.kmd_scroll.saturating_sub(5);
                } else if self.active_tab == ActiveTab::Events {
                    self.event_scroll = self.event_scroll.saturating_sub(5);
                }
            }
            KeyCode::PageDown => {
                if self.active_tab == ActiveTab::Processes {
                    let max = self.snapshot.kmd.parameters.len().saturating_sub(1);
                    self.kmd_scroll = (self.kmd_scroll + 5).min(max);
                } else if self.active_tab == ActiveTab::Events {
                    let max = self.events.len().saturating_sub(1);
                    self.event_scroll = (self.event_scroll + 5).min(max);
                }
            }
            _ => {}
        }
    }
}

fn push_ring(buf: &mut VecDeque<f64>, val: f64) {
    if !val.is_finite() {
        return;
    }
    if buf.len() >= HISTORY_CAPACITY {
        buf.pop_front();
    }
    buf.push_back(val);
}

fn rect_contains(r: Rect, x: u16, y: u16) -> bool {
    x >= r.x && x < r.x.saturating_add(r.width) && y >= r.y && y < r.y.saturating_add(r.height)
}
