use ratatui::style::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeKind {
    TokyoNight,
    NvidiaMatrix,
    Catppuccin,
    Nord,
}

impl ThemeKind {
    pub fn next(self) -> Self {
        match self {
            ThemeKind::TokyoNight => ThemeKind::NvidiaMatrix,
            ThemeKind::NvidiaMatrix => ThemeKind::Catppuccin,
            ThemeKind::Catppuccin => ThemeKind::Nord,
            ThemeKind::Nord => ThemeKind::TokyoNight,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ThemeKind::TokyoNight => "TokyoNight",
            ThemeKind::NvidiaMatrix => "NVIDIA",
            ThemeKind::Catppuccin => "Catppuccin",
            ThemeKind::Nord => "Nord",
        }
    }

    pub fn from_name(name: &str) -> Self {
        match name.to_lowercase().as_str() {
            "nvidia" | "nvidiamatrix" => ThemeKind::NvidiaMatrix,
            "catppuccin" => ThemeKind::Catppuccin,
            "nord" => ThemeKind::Nord,
            _ => ThemeKind::TokyoNight,
        }
    }

    pub fn palette(self) -> Palette {
        match self {
            ThemeKind::TokyoNight => Palette {
                accent: Color::Rgb(122, 162, 247),
                accent_alt: Color::Rgb(187, 154, 247),
                ok: Color::Rgb(158, 206, 106),
                warn: Color::Rgb(224, 175, 104),
                crit: Color::Rgb(247, 118, 142),
                vram: Color::Rgb(125, 207, 255),
                border: Color::Rgb(65, 72, 104),
                muted: Color::Rgb(115, 122, 162),
                text: Color::Rgb(192, 202, 245),
                highlight_bg: Color::Rgb(41, 46, 66),
                badge_fg: Color::Rgb(26, 27, 38),
            },
            ThemeKind::NvidiaMatrix => Palette {
                accent: Color::Rgb(118, 185, 0),
                accent_alt: Color::Rgb(0, 229, 160),
                ok: Color::Rgb(118, 185, 0),
                warn: Color::Rgb(255, 196, 0),
                crit: Color::Rgb(255, 82, 82),
                vram: Color::Rgb(0, 212, 255),
                border: Color::Rgb(54, 82, 42),
                muted: Color::Rgb(110, 130, 105),
                text: Color::Rgb(224, 242, 218),
                highlight_bg: Color::Rgb(28, 46, 24),
                badge_fg: Color::Rgb(12, 16, 12),
            },
            ThemeKind::Catppuccin => Palette {
                accent: Color::Rgb(137, 180, 250),
                accent_alt: Color::Rgb(203, 166, 247),
                ok: Color::Rgb(166, 227, 161),
                warn: Color::Rgb(249, 226, 175),
                crit: Color::Rgb(243, 139, 168),
                vram: Color::Rgb(148, 226, 213),
                border: Color::Rgb(88, 91, 112),
                muted: Color::Rgb(127, 132, 156),
                text: Color::Rgb(205, 214, 244),
                highlight_bg: Color::Rgb(49, 50, 68),
                badge_fg: Color::Rgb(30, 30, 46),
            },
            ThemeKind::Nord => Palette {
                accent: Color::Rgb(136, 192, 208),
                accent_alt: Color::Rgb(129, 161, 193),
                ok: Color::Rgb(163, 190, 140),
                warn: Color::Rgb(235, 203, 139),
                crit: Color::Rgb(191, 97, 106),
                vram: Color::Rgb(180, 142, 173),
                border: Color::Rgb(76, 86, 106),
                muted: Color::Rgb(126, 138, 158),
                text: Color::Rgb(229, 233, 240),
                highlight_bg: Color::Rgb(59, 66, 82),
                badge_fg: Color::Rgb(46, 52, 64),
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub accent: Color,
    pub accent_alt: Color,
    pub ok: Color,
    pub warn: Color,
    pub crit: Color,
    pub vram: Color,
    pub border: Color,
    pub muted: Color,
    pub text: Color,
    pub highlight_bg: Color,
    pub badge_fg: Color,
}

impl Palette {
    pub fn level(&self, val: f64, warn: f64, crit: f64) -> Color {
        if val >= crit {
            self.crit
        } else if val >= warn {
            self.warn
        } else {
            self.ok
        }
    }
}
