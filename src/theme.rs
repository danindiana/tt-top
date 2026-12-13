use clap::ValueEnum;
use ratatui::style::{Color, Modifier, Style};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ThemeId {
    Tenstorrent,
    Cyberpunk,
    Phosphor,
    Amber,
    Nord,
    Gruvbox,
    Dracula,
    HighContrast,
}

impl ThemeId {
    pub const ALL: [ThemeId; 8] = [
        ThemeId::Tenstorrent,
        ThemeId::Cyberpunk,
        ThemeId::Phosphor,
        ThemeId::Amber,
        ThemeId::Nord,
        ThemeId::Gruvbox,
        ThemeId::Dracula,
        ThemeId::HighContrast,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::Tenstorrent => "tenstorrent",
            Self::Cyberpunk => "cyberpunk",
            Self::Phosphor => "phosphor",
            Self::Amber => "amber",
            Self::Nord => "nord",
            Self::Gruvbox => "gruvbox",
            Self::Dracula => "dracula",
            Self::HighContrast => "high-contrast",
        }
    }

    pub fn from_slug(s: &str) -> Option<Self> {
        let norm = s.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|t| t.slug() == norm)
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Tenstorrent => "Tenstorrent Teal",
            Self::Cyberpunk => "Cyberpunk Neon",
            Self::Phosphor => "CRT Green Phosphor",
            Self::Amber => "VT220 Amber Scope",
            Self::Nord => "Arctic Nord",
            Self::Gruvbox => "Gruvbox Dark",
            Self::Dracula => "Dracula Night",
            Self::HighContrast => "High-Contrast Mono",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Tenstorrent => {
                "Signature obsidian dark with electric teal, cyan, and ember thermal accents"
            }
            Self::Cyberpunk => {
                "Midnight void with neon magenta, electric cyan, and acid yellow alerts"
            }
            Self::Phosphor => "Classic utilitarian P31 green phosphor CRT monitor palette",
            Self::Amber => "Industrial VT220 amber oscilloscope aesthetic with warm copper tones",
            Self::Nord => "Calm polar night dark with icy frost blues and aurora highlights",
            Self::Gruvbox => "Warm retro dark charcoal with sage, mustard, aqua, and terracotta",
            Self::Dracula => "Rich violet, neon pink, cyan, and bright emerald on deep slate",
            Self::HighContrast => {
                "Maximum legibility pure black & crisp white with vivid semantic alerts"
            }
        }
    }

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&t| t == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        let idx = Self::ALL.iter().position(|&t| t == self).unwrap_or(0);
        Self::ALL[(idx + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&t| t == self).unwrap_or(0)
    }

    pub fn palette(self) -> Theme {
        match self {
            Self::Tenstorrent => Theme {
                id: self,
                bg: Color::Rgb(11, 16, 22),
                surface: Color::Rgb(17, 25, 34),
                header_bg: Color::Rgb(14, 34, 42),
                border: Color::Rgb(38, 72, 84),
                border_focused: Color::Rgb(0, 212, 200),
                title: Color::Rgb(0, 230, 216),
                text: Color::Rgb(226, 236, 242),
                text_muted: Color::Rgb(126, 150, 164),
                accent: Color::Rgb(0, 212, 200),
                accent_alt: Color::Rgb(86, 178, 255),
                ok: Color::Rgb(46, 216, 138),
                warn: Color::Rgb(255, 190, 62),
                crit: Color::Rgb(255, 82, 96),
                info: Color::Rgb(92, 196, 255),
                gauge_bg: Color::Rgb(28, 42, 52),
                chart_temp: Color::Rgb(255, 118, 86),
                chart_power: Color::Rgb(0, 212, 200),
                chart_current: Color::Rgb(255, 196, 74),
                chart_vcore: Color::Rgb(168, 136, 255),
                chart_clock: Color::Rgb(86, 196, 255),
                die_active: Color::Rgb(0, 196, 184),
                die_warm: Color::Rgb(245, 178, 54),
                die_hot: Color::Rgb(245, 84, 92),
                die_harvested: Color::Rgb(54, 68, 78),
                die_dram: Color::Rgb(86, 156, 255),
                die_arc: Color::Rgb(208, 128, 255),
                die_eth: Color::Rgb(64, 218, 134),
                selection_bg: Color::Rgb(20, 66, 76),
                selection_fg: Color::Rgb(245, 255, 255),
            },
            Self::Cyberpunk => Theme {
                id: self,
                bg: Color::Rgb(12, 8, 24),
                surface: Color::Rgb(20, 14, 38),
                header_bg: Color::Rgb(36, 14, 58),
                border: Color::Rgb(94, 42, 138),
                border_focused: Color::Rgb(255, 42, 133),
                title: Color::Rgb(0, 240, 255),
                text: Color::Rgb(240, 236, 255),
                text_muted: Color::Rgb(148, 132, 184),
                accent: Color::Rgb(255, 42, 133),
                accent_alt: Color::Rgb(0, 240, 255),
                ok: Color::Rgb(57, 255, 168),
                warn: Color::Rgb(255, 232, 48),
                crit: Color::Rgb(255, 46, 99),
                info: Color::Rgb(0, 224, 255),
                gauge_bg: Color::Rgb(36, 24, 62),
                chart_temp: Color::Rgb(255, 42, 133),
                chart_power: Color::Rgb(0, 240, 255),
                chart_current: Color::Rgb(255, 232, 48),
                chart_vcore: Color::Rgb(192, 108, 255),
                chart_clock: Color::Rgb(57, 255, 168),
                die_active: Color::Rgb(0, 226, 242),
                die_warm: Color::Rgb(255, 214, 42),
                die_hot: Color::Rgb(255, 42, 133),
                die_harvested: Color::Rgb(62, 46, 94),
                die_dram: Color::Rgb(176, 88, 255),
                die_arc: Color::Rgb(255, 232, 48),
                die_eth: Color::Rgb(57, 255, 168),
                selection_bg: Color::Rgb(78, 20, 74),
                selection_fg: Color::Rgb(255, 250, 255),
            },
            Self::Phosphor => Theme {
                id: self,
                bg: Color::Rgb(5, 12, 7),
                surface: Color::Rgb(9, 20, 12),
                header_bg: Color::Rgb(12, 34, 18),
                border: Color::Rgb(30, 96, 48),
                border_focused: Color::Rgb(51, 255, 102),
                title: Color::Rgb(98, 255, 138),
                text: Color::Rgb(176, 255, 192),
                text_muted: Color::Rgb(72, 146, 90),
                accent: Color::Rgb(51, 255, 102),
                accent_alt: Color::Rgb(140, 255, 168),
                ok: Color::Rgb(51, 255, 102),
                warn: Color::Rgb(208, 255, 76),
                crit: Color::Rgb(255, 92, 76),
                info: Color::Rgb(118, 240, 152),
                gauge_bg: Color::Rgb(16, 42, 22),
                chart_temp: Color::Rgb(210, 255, 86),
                chart_power: Color::Rgb(51, 255, 102),
                chart_current: Color::Rgb(128, 240, 154),
                chart_vcore: Color::Rgb(76, 204, 114),
                chart_clock: Color::Rgb(168, 255, 186),
                die_active: Color::Rgb(42, 224, 92),
                die_warm: Color::Rgb(186, 240, 72),
                die_hot: Color::Rgb(255, 92, 76),
                die_harvested: Color::Rgb(24, 62, 34),
                die_dram: Color::Rgb(94, 212, 128),
                die_arc: Color::Rgb(192, 255, 132),
                die_eth: Color::Rgb(66, 240, 148),
                selection_bg: Color::Rgb(20, 74, 34),
                selection_fg: Color::Rgb(220, 255, 226),
            },
            Self::Amber => Theme {
                id: self,
                bg: Color::Rgb(16, 11, 5),
                surface: Color::Rgb(24, 17, 8),
                header_bg: Color::Rgb(44, 28, 10),
                border: Color::Rgb(122, 78, 22),
                border_focused: Color::Rgb(255, 176, 0),
                title: Color::Rgb(255, 204, 72),
                text: Color::Rgb(255, 224, 164),
                text_muted: Color::Rgb(168, 122, 62),
                accent: Color::Rgb(255, 176, 0),
                accent_alt: Color::Rgb(255, 216, 102),
                ok: Color::Rgb(255, 198, 56),
                warn: Color::Rgb(255, 136, 36),
                crit: Color::Rgb(255, 72, 48),
                info: Color::Rgb(240, 194, 112),
                gauge_bg: Color::Rgb(48, 32, 14),
                chart_temp: Color::Rgb(255, 98, 46),
                chart_power: Color::Rgb(255, 176, 0),
                chart_current: Color::Rgb(255, 218, 102),
                chart_vcore: Color::Rgb(224, 146, 64),
                chart_clock: Color::Rgb(255, 196, 78),
                die_active: Color::Rgb(238, 162, 18),
                die_warm: Color::Rgb(255, 124, 36),
                die_hot: Color::Rgb(255, 68, 48),
                die_harvested: Color::Rgb(74, 52, 24),
                die_dram: Color::Rgb(255, 208, 96),
                die_arc: Color::Rgb(255, 146, 56),
                die_eth: Color::Rgb(226, 182, 86),
                selection_bg: Color::Rgb(84, 52, 14),
                selection_fg: Color::Rgb(255, 244, 214),
            },
            Self::Nord => Theme {
                id: self,
                bg: Color::Rgb(36, 41, 51),
                surface: Color::Rgb(46, 52, 64),
                header_bg: Color::Rgb(59, 66, 82),
                border: Color::Rgb(76, 86, 106),
                border_focused: Color::Rgb(136, 192, 208),
                title: Color::Rgb(143, 188, 187),
                text: Color::Rgb(236, 239, 244),
                text_muted: Color::Rgb(146, 158, 178),
                accent: Color::Rgb(136, 192, 208),
                accent_alt: Color::Rgb(129, 161, 193),
                ok: Color::Rgb(163, 190, 140),
                warn: Color::Rgb(235, 203, 139),
                crit: Color::Rgb(191, 97, 106),
                info: Color::Rgb(136, 192, 208),
                gauge_bg: Color::Rgb(59, 66, 82),
                chart_temp: Color::Rgb(208, 135, 112),
                chart_power: Color::Rgb(136, 192, 208),
                chart_current: Color::Rgb(235, 203, 139),
                chart_vcore: Color::Rgb(180, 142, 173),
                chart_clock: Color::Rgb(163, 190, 140),
                die_active: Color::Rgb(136, 192, 208),
                die_warm: Color::Rgb(235, 203, 139),
                die_hot: Color::Rgb(191, 97, 106),
                die_harvested: Color::Rgb(76, 86, 106),
                die_dram: Color::Rgb(129, 161, 193),
                die_arc: Color::Rgb(180, 142, 173),
                die_eth: Color::Rgb(163, 190, 140),
                selection_bg: Color::Rgb(67, 76, 94),
                selection_fg: Color::Rgb(236, 239, 244),
            },
            Self::Gruvbox => Theme {
                id: self,
                bg: Color::Rgb(29, 32, 33),
                surface: Color::Rgb(40, 40, 40),
                header_bg: Color::Rgb(60, 56, 54),
                border: Color::Rgb(102, 92, 84),
                border_focused: Color::Rgb(250, 189, 47),
                title: Color::Rgb(254, 128, 25),
                text: Color::Rgb(235, 219, 178),
                text_muted: Color::Rgb(168, 153, 132),
                accent: Color::Rgb(250, 189, 47),
                accent_alt: Color::Rgb(142, 192, 124),
                ok: Color::Rgb(184, 187, 38),
                warn: Color::Rgb(254, 128, 25),
                crit: Color::Rgb(251, 73, 52),
                info: Color::Rgb(131, 165, 152),
                gauge_bg: Color::Rgb(60, 56, 54),
                chart_temp: Color::Rgb(251, 73, 52),
                chart_power: Color::Rgb(250, 189, 47),
                chart_current: Color::Rgb(254, 128, 25),
                chart_vcore: Color::Rgb(211, 134, 155),
                chart_clock: Color::Rgb(142, 192, 124),
                die_active: Color::Rgb(142, 192, 124),
                die_warm: Color::Rgb(250, 189, 47),
                die_hot: Color::Rgb(251, 73, 52),
                die_harvested: Color::Rgb(80, 73, 69),
                die_dram: Color::Rgb(131, 165, 152),
                die_arc: Color::Rgb(211, 134, 155),
                die_eth: Color::Rgb(184, 187, 38),
                selection_bg: Color::Rgb(80, 73, 69),
                selection_fg: Color::Rgb(251, 241, 199),
            },
            Self::Dracula => Theme {
                id: self,
                bg: Color::Rgb(30, 32, 42),
                surface: Color::Rgb(40, 42, 54),
                header_bg: Color::Rgb(56, 58, 80),
                border: Color::Rgb(98, 114, 164),
                border_focused: Color::Rgb(189, 147, 249),
                title: Color::Rgb(255, 121, 198),
                text: Color::Rgb(248, 248, 242),
                text_muted: Color::Rgb(148, 162, 204),
                accent: Color::Rgb(189, 147, 249),
                accent_alt: Color::Rgb(139, 233, 253),
                ok: Color::Rgb(80, 250, 123),
                warn: Color::Rgb(241, 250, 140),
                crit: Color::Rgb(255, 85, 85),
                info: Color::Rgb(139, 233, 253),
                gauge_bg: Color::Rgb(68, 71, 90),
                chart_temp: Color::Rgb(255, 121, 198),
                chart_power: Color::Rgb(139, 233, 253),
                chart_current: Color::Rgb(255, 184, 108),
                chart_vcore: Color::Rgb(189, 147, 249),
                chart_clock: Color::Rgb(80, 250, 123),
                die_active: Color::Rgb(139, 233, 253),
                die_warm: Color::Rgb(255, 184, 108),
                die_hot: Color::Rgb(255, 85, 85),
                die_harvested: Color::Rgb(68, 71, 90),
                die_dram: Color::Rgb(189, 147, 249),
                die_arc: Color::Rgb(255, 121, 198),
                die_eth: Color::Rgb(80, 250, 123),
                selection_bg: Color::Rgb(68, 71, 90),
                selection_fg: Color::Rgb(248, 248, 242),
            },
            Self::HighContrast => Theme {
                id: self,
                bg: Color::Rgb(0, 0, 0),
                surface: Color::Rgb(10, 10, 10),
                header_bg: Color::Rgb(24, 24, 24),
                border: Color::Rgb(130, 130, 130),
                border_focused: Color::Rgb(255, 255, 255),
                title: Color::Rgb(255, 255, 255),
                text: Color::Rgb(255, 255, 255),
                text_muted: Color::Rgb(176, 176, 176),
                accent: Color::Rgb(255, 255, 255),
                accent_alt: Color::Rgb(0, 255, 255),
                ok: Color::Rgb(0, 255, 102),
                warn: Color::Rgb(255, 230, 0),
                crit: Color::Rgb(255, 51, 51),
                info: Color::Rgb(0, 224, 255),
                gauge_bg: Color::Rgb(42, 42, 42),
                chart_temp: Color::Rgb(255, 64, 64),
                chart_power: Color::Rgb(255, 255, 255),
                chart_current: Color::Rgb(255, 230, 0),
                chart_vcore: Color::Rgb(0, 255, 255),
                chart_clock: Color::Rgb(0, 255, 102),
                die_active: Color::Rgb(240, 240, 240),
                die_warm: Color::Rgb(255, 230, 0),
                die_hot: Color::Rgb(255, 51, 51),
                die_harvested: Color::Rgb(70, 70, 70),
                die_dram: Color::Rgb(0, 224, 255),
                die_arc: Color::Rgb(255, 0, 255),
                die_eth: Color::Rgb(0, 255, 102),
                selection_bg: Color::Rgb(255, 255, 255),
                selection_fg: Color::Rgb(0, 0, 0),
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub id: ThemeId,
    pub bg: Color,
    pub surface: Color,
    pub header_bg: Color,
    pub border: Color,
    pub border_focused: Color,
    pub title: Color,
    pub text: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_alt: Color,
    pub ok: Color,
    pub warn: Color,
    pub crit: Color,
    pub info: Color,
    pub gauge_bg: Color,
    pub chart_temp: Color,
    pub chart_power: Color,
    pub chart_current: Color,
    pub chart_vcore: Color,
    pub chart_clock: Color,
    pub die_active: Color,
    pub die_warm: Color,
    pub die_hot: Color,
    pub die_harvested: Color,
    pub die_dram: Color,
    pub die_arc: Color,
    pub die_eth: Color,
    pub selection_bg: Color,
    pub selection_fg: Color,
}

impl Theme {
    pub fn ratio_color(&self, ratio: f64) -> Color {
        if ratio >= 0.85 {
            self.crit
        } else if ratio >= 0.65 {
            self.warn
        } else {
            self.ok
        }
    }

    pub fn base_style(&self) -> Style {
        Style::default().fg(self.text).bg(self.bg)
    }

    pub fn panel_style(&self) -> Style {
        Style::default().fg(self.text).bg(self.surface)
    }

    pub fn title_style(&self) -> Style {
        Style::default().fg(self.title).add_modifier(Modifier::BOLD)
    }

    pub fn muted_style(&self) -> Style {
        Style::default().fg(self.text_muted)
    }

    pub fn border_style(&self, focused: bool) -> Style {
        Style::default().fg(if focused {
            self.border_focused
        } else {
            self.border
        })
    }

    pub fn swatch_colors(&self) -> [Color; 6] {
        [
            self.bg,
            self.accent,
            self.accent_alt,
            self.ok,
            self.warn,
            self.crit,
        ]
    }
}
