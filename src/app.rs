use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::time::{Duration, Instant};

use anyhow::Result;
use chrono::Local;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::telemetry::TelemetrySource;
use crate::telemetry::types::{
    CardHistory, CardSnapshot, EventEntry, EventSeverity, FleetSnapshot, TensixCoreGrid,
};
use crate::theme::{Theme, ThemeId};

pub const POLL_INTERVALS_MS: [u64; 6] = [100, 250, 500, 1000, 2000, 5000];
const MAX_EVENTS: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Overview,
    Telemetry,
    Tensix,
    Silicon,
    Pcie,
    Processes,
    Events,
}

impl ActiveTab {
    pub const ALL: [ActiveTab; 7] = [
        ActiveTab::Overview,
        ActiveTab::Telemetry,
        ActiveTab::Tensix,
        ActiveTab::Silicon,
        ActiveTab::Pcie,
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
            Self::Processes => "6 Procs/KMD",
            Self::Events => "7 Alerts",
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

pub struct App {
    pub source: TelemetrySource,
    pub snapshot: FleetSnapshot,
    pub histories: HashMap<u32, CardHistory>,
    pub tensix_grids: HashMap<u32, TensixCoreGrid>,
    pub events: VecDeque<EventEntry>,
    pub active_tab: ActiveTab,
    pub modal: Modal,
    pub theme_id: ThemeId,
    pub selected_card: usize,
    pub selected_proc: usize,
    pub kmd_scroll: usize,
    pub event_scroll: usize,
    pub compare_fleet: bool,
    pub tensix_show_pct: bool,
    pub tensix_compact: bool,
    pub paused: bool,
    pub poll_interval_ms: u64,
    pub tick_count: u64,
    pub should_quit: bool,
    pub toast: Option<(String, Instant)>,

    // Alert deduplication state
    known_pids: HashSet<u32>,
    warned_degraded_cards: HashSet<u32>,
    warned_hot_cards: HashSet<u32>,
    prev_aer_totals: HashMap<u32, u64>,
}

impl App {
    pub fn new(
        mut source: TelemetrySource,
        theme_id: ThemeId,
        poll_interval_ms: u64,
        initial_card: usize,
    ) -> Self {
        let snapshot = source.collect();
        let mut app = Self {
            source,
            snapshot,
            histories: HashMap::new(),
            tensix_grids: HashMap::new(),
            events: VecDeque::with_capacity(MAX_EVENTS),
            active_tab: ActiveTab::Overview,
            modal: Modal::None,
            theme_id,
            selected_card: initial_card,
            selected_proc: 0,
            kmd_scroll: 0,
            event_scroll: 0,
            compare_fleet: false,
            tensix_show_pct: false,
            tensix_compact: false,
            paused: false,
            poll_interval_ms,
            tick_count: 0,
            should_quit: false,
            toast: None,
            known_pids: HashSet::new(),
            warned_degraded_cards: HashSet::new(),
            warned_hot_cards: HashSet::new(),
            prev_aer_totals: HashMap::new(),
        };

        let mode_label = if app.snapshot.demo_mode {
            "SIMULATED DEMO FLEET"
        } else {
            "LIVE SYSFS/HWMON"
        };
        app.push_event(
            None,
            EventSeverity::Info,
            format!(
                "tt-top started in {} mode — discovered {} Tenstorrent card(s), tt-kmd {}",
                mode_label,
                app.snapshot.cards.len(),
                if app.snapshot.kmd.loaded {
                    app.snapshot.kmd.version.as_str()
                } else {
                    "not loaded"
                }
            ),
        );

        app.clamp_selections();
        app.ingest_snapshot();
        app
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

    fn clamp_selections(&mut self) {
        if self.snapshot.cards.is_empty() {
            self.selected_card = 0;
        } else if self.selected_card >= self.snapshot.cards.len() {
            self.selected_card = self.snapshot.cards.len() - 1;
        }

        if self.snapshot.processes.is_empty() {
            self.selected_proc = 0;
        } else if self.selected_proc >= self.snapshot.processes.len() {
            self.selected_proc = self.snapshot.processes.len() - 1;
        }
    }

    fn ingest_snapshot(&mut self) {
        let cards = self.snapshot.cards.clone();
        for card in &cards {
            self.histories.entry(card.ordinal).or_default().record(card);

            self.tensix_grids
                .entry(card.ordinal)
                .and_modify(|g| g.update(card))
                .or_insert_with(|| TensixCoreGrid::from_card(card));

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

            // Thermal alerts
            if let (Some(temp), Some(max_t)) =
                (card.sensors.asic_temp_c, card.sensors.asic_temp_max_c)
            {
                if temp >= max_t - 5.0 {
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
                } else if temp < max_t - 10.0 {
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
        }
    }

    pub fn prev_card(&mut self) {
        if !self.snapshot.cards.is_empty() {
            self.selected_card =
                (self.selected_card + self.snapshot.cards.len() - 1) % self.snapshot.cards.len();
        }
    }

    pub fn cycle_theme_next(&mut self) {
        self.theme_id = self.theme_id.next();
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
        self.set_toast(if self.paused {
            "Telemetry PAUSED (Space to resume)"
        } else {
            "Telemetry LIVE"
        });
    }

    pub fn faster_poll(&mut self) {
        let idx = POLL_INTERVALS_MS
            .iter()
            .position(|&ms| ms >= self.poll_interval_ms)
            .unwrap_or(POLL_INTERVALS_MS.len() - 1);
        let new_idx = idx.saturating_sub(1);
        self.poll_interval_ms = POLL_INTERVALS_MS[new_idx];
        self.set_toast(format!("Poll interval: {}ms", self.poll_interval_ms));
    }

    pub fn slower_poll(&mut self) {
        let idx = POLL_INTERVALS_MS
            .iter()
            .position(|&ms| ms >= self.poll_interval_ms)
            .unwrap_or(0);
        let new_idx = (idx + 1).min(POLL_INTERVALS_MS.len() - 1);
        self.poll_interval_ms = POLL_INTERVALS_MS[new_idx];
        self.set_toast(format!("Poll interval: {}ms", self.poll_interval_ms));
    }

    pub fn reset_history(&mut self) {
        for hist in self.histories.values_mut() {
            hist.reset();
        }
        self.tensix_grids.clear();
        self.ingest_snapshot();
        self.set_toast("Cleared telemetry history & min/max stats");
        self.push_event(
            None,
            EventSeverity::Info,
            "Telemetry ring buffers and min/max statistics reset by user".into(),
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
            KeyCode::Char('a') => {
                self.compare_fleet = !self.compare_fleet;
                self.set_toast(if self.compare_fleet {
                    "Telemetry charts: Fleet Overlay mode"
                } else {
                    "Telemetry charts: Single Card mode"
                });
            }
            KeyCode::Char('v') => {
                self.tensix_show_pct = !self.tensix_show_pct;
                self.set_toast(if self.tensix_show_pct {
                    "Tensix squares: % numeric overlay ON"
                } else {
                    "Tensix squares: pure 16-level fill mode"
                });
            }
            KeyCode::Char('g') => {
                self.tensix_compact = !self.tensix_compact;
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
            KeyCode::Char('+') | KeyCode::Char('=') => self.faster_poll(),
            KeyCode::Char('-') | KeyCode::Char('_') => self.slower_poll(),
            KeyCode::Char('1') => self.active_tab = ActiveTab::Overview,
            KeyCode::Char('2') => self.active_tab = ActiveTab::Telemetry,
            KeyCode::Char('3') => self.active_tab = ActiveTab::Tensix,
            KeyCode::Char('4') => self.active_tab = ActiveTab::Silicon,
            KeyCode::Char('5') => self.active_tab = ActiveTab::Pcie,
            KeyCode::Char('6') => self.active_tab = ActiveTab::Processes,
            KeyCode::Char('7') => self.active_tab = ActiveTab::Events,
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
