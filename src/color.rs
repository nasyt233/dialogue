//! Colours, colour parsing and the UI theme.

use std::fmt;

/// A colour as understood by the canvas and the terminal backend.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Color {
    #[default]
    Default,
    /// A colour from the 256 colour ANSI palette. This keeps the terminal's
    /// own palette intact, which is important for piped output such as neofetch.
    Indexed(u8),
    Rgb(u8, u8, u8),
}

impl Color {
    /// Mix two colours. `t` is the amount of `b` (0.0..=1.0).
    pub fn mix(self, other: Color, t: f32) -> Color {
        let (r1, g1, b1) = self.rgb_or((255, 255, 255));
        let (r2, g2, b2) = other.rgb_or((0, 0, 0));
        let t = t.clamp(0.0, 1.0);
        Color::Rgb(
            (r1 as f32 + (r2 as f32 - r1 as f32) * t).round() as u8,
            (g1 as f32 + (g2 as f32 - g1 as f32) * t).round() as u8,
            (b1 as f32 + (b2 as f32 - b1 as f32) * t).round() as u8,
        )
    }

    pub fn darken(self, amount: f32) -> Color {
        self.mix(Color::Rgb(0, 0, 0), amount)
    }

    pub fn lighten(self, amount: f32) -> Color {
        self.mix(Color::Rgb(255, 255, 255), amount)
    }

    fn rgb_or(self, fallback: (u8, u8, u8)) -> (u8, u8, u8) {
        match self {
            Color::Rgb(r, g, b) => (r, g, b),
            Color::Indexed(i) => xterm_rgb(i),
            Color::Default => fallback,
        }
    }

    /// A rough perceived luminance, used to choose readable foregrounds.
    pub fn luminance(self) -> f32 {
        let (r, g, b) = self.rgb_or((0, 0, 0));
        0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Color::Default => write!(f, "default"),
            Color::Indexed(i) => write!(f, "#{i}"),
            Color::Rgb(r, g, b) => write!(f, "#{r:02x}{g:02x}{b:02x}"),
        }
    }
}

/// Standard xterm palette approximation, used for gradients and blending.
pub fn xterm_rgb(i: u8) -> (u8, u8, u8) {
    const BASE: [(u8, u8, u8); 16] = [
        (0, 0, 0),
        (128, 0, 0),
        (0, 128, 0),
        (128, 128, 0),
        (0, 0, 128),
        (128, 0, 128),
        (0, 128, 128),
        (192, 192, 192),
        (128, 128, 128),
        (255, 0, 0),
        (0, 255, 0),
        (255, 255, 0),
        (0, 0, 255),
        (255, 0, 255),
        (0, 255, 255),
        (255, 255, 255),
    ];
    match i {
        0..=15 => BASE[i as usize],
        16..=231 => {
            let n = i - 16;
            let r = n / 36;
            let g = (n % 36) / 6;
            let b = n % 6;
            let conv = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            (conv(r), conv(g), conv(b))
        }
        _ => {
            let v = 8 + (i - 232) * 10;
            (v, v, v)
        }
    }
}

/// Parse a colour from the command line or from `<color=...>` markup.
///
/// Supported forms:
///   * names: red, green, bright-red, lightblue, ...
///   * short names / numeric ANSI palette: `0`..`255`
///   * hex: `#rgb`, `#rrggbb`
///   * rgb(...) / rgb(r,g,b)
pub fn parse_color(input: &str) -> Option<Color> {
    let s = input.trim().trim_start_matches("color=").trim();
    if s.is_empty() {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    if lower == "default" || lower == "auto" || lower == "none" {
        return Some(Color::Default);
    }
    if let Some(hex) = s.strip_prefix('#') {
        return parse_hex(hex);
    }
    if lower.starts_with("rgb(") && lower.ends_with(')') {
        let inner = &s[4..s.len() - 1];
        let parts: Vec<&str> = inner.split(',').collect();
        if parts.len() == 3 {
            let r = parts[0].trim().parse::<u8>().ok()?;
            let g = parts[1].trim().parse::<u8>().ok()?;
            let b = parts[2].trim().parse::<u8>().ok()?;
            return Some(Color::Rgb(r, g, b));
        }
        return None;
    }
    if let Ok(n) = s.parse::<u8>() {
        return Some(Color::Indexed(n));
    }
    // ANSI SGR shortcuts such as `38;5;196` are accepted for convenience.
    let normalized = lower.replace(['_', ' '], "-");
    let name = normalized.trim();
    let idx = match name {
        "black" | "k" | "bk" => 0,
        "red" | "r" => 9,
        "green" | "g" => 10,
        "yellow" | "y" => 11,
        "blue" | "b" | "bl" => 12,
        "magenta" | "m" | "purple" => 13,
        "cyan" | "c" => 14,
        "white" | "w" => 15,
        "gray" | "grey" | "silver" => 7,
        "darkgray" | "dark-grey" | "dim" => 8,
        "bright-red" | "light-red" | "brred" => 9,
        "bright-green" | "light-green" | "brgreen" => 10,
        "bright-yellow" | "light-yellow" | "bryellow" => 11,
        "bright-blue" | "light-blue" | "brblue" => 12,
        "bright-magenta" | "light-magenta" | "bright-purple" | "brpurple" => 13,
        "bright-cyan" | "light-cyan" | "brcyan" => 14,
        "bright-white" | "light-white" => 15,
        "orange" => return Some(Color::Rgb(255, 165, 64)),
        "deep-orange" => return Some(Color::Rgb(255, 109, 40)),
        "pink" => return Some(Color::Rgb(255, 121, 198)),
        "hot-pink" => return Some(Color::Rgb(255, 64, 160)),
        "violet" => return Some(Color::Rgb(160, 120, 255)),
        "indigo" => return Some(Color::Rgb(99, 102, 241)),
        "teal" => return Some(Color::Rgb(45, 212, 191)),
        "aqua" => return Some(Color::Rgb(34, 211, 238)),
        "lime" => return Some(Color::Rgb(163, 230, 53)),
        "gold" => return Some(Color::Rgb(255, 199, 89)),
        "brown" => return Some(Color::Rgb(180, 120, 80)),
        "navy" => return Some(Color::Rgb(30, 58, 138)),
        "maroon" => return Some(Color::Rgb(127, 29, 29)),
        "olive" => return Some(Color::Rgb(120, 120, 40)),
        "skyblue" | "sky-blue" => return Some(Color::Rgb(86, 182, 255)),
        "transparent" => return Some(Color::Default),
        _ => return None,
    };
    Some(Color::Indexed(idx))
}

fn parse_hex(hex: &str) -> Option<Color> {
    let h = hex.trim();
    match h.len() {
        3 => {
            let r = u8::from_str_radix(&h[0..1].repeat(2), 16).ok()?;
            let g = u8::from_str_radix(&h[1..2].repeat(2), 16).ok()?;
            let b = u8::from_str_radix(&h[2..3].repeat(2), 16).ok()?;
            Some(Color::Rgb(r, g, b))
        }
        6 => {
            let r = u8::from_str_radix(&h[0..2], 16).ok()?;
            let g = u8::from_str_radix(&h[2..4], 16).ok()?;
            let b = u8::from_str_radix(&h[4..6], 16).ok()?;
            Some(Color::Rgb(r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&h[0..2], 16).ok()?;
            let g = u8::from_str_radix(&h[2..4], 16).ok()?;
            let b = u8::from_str_radix(&h[4..6], 16).ok()?;
            Some(Color::Rgb(r, g, b))
        }
        _ => None,
    }
}

/// The complete visual theme. The default is a calm, modern dark theme with
/// a teal accent. A custom screen background tints the panel accordingly.
#[derive(Clone, Debug)]
pub struct Theme {
    pub screen_bg: Color,
    pub screen_bg2: Color,
    pub panel_bg: Color,
    pub panel_bg_alt: Color,
    pub panel_bg_hover: Color,
    pub border: Color,
    pub border_dim: Color,
    pub accent: Color,
    pub accent2: Color,
    pub text: Color,
    pub muted: Color,
    pub dim: Color,
    pub shadow: Color,
    pub selection_bg: Color,
    pub selection_fg: Color,
    pub button_bg: Color,
    pub button_fg: Color,
    pub primary_bg: Color,
    pub primary_fg: Color,
    pub danger: Color,
    pub success: Color,
    pub today: Color,
}

impl Theme {
    pub fn new(screen_bg: Color) -> Self {
        let screen_bg = if screen_bg == Color::Default {
            Color::Rgb(7, 11, 20)
        } else {
            screen_bg
        };
        // A lighter companion colour for the subtle vertical gradient.
        let glow = if screen_bg.luminance() < 40.0 {
            screen_bg.lighten(0.10)
        } else {
            screen_bg.darken(0.15)
        };
        // The panel should always be readable, even on a bright background.
        let panel_bg = screen_bg.darken(0.55).mix(Color::Rgb(15, 23, 42), 0.45);
        let panel_bg_alt = panel_bg.lighten(0.07);
        let accent = Color::Rgb(45, 212, 191); // teal
        Self {
            screen_bg,
            screen_bg2: glow,
            panel_bg,
            panel_bg_alt,
            panel_bg_hover: panel_bg.lighten(0.12),
            border: panel_bg.lighten(0.30),
            border_dim: panel_bg.lighten(0.16),
            accent,
            accent2: Color::Rgb(251, 191, 36), // amber
            text: Color::Rgb(226, 232, 240),
            muted: Color::Rgb(148, 163, 184),
            dim: Color::Rgb(100, 116, 139),
            shadow: Color::Rgb(0, 0, 0),
            selection_bg: accent.darken(0.55).mix(panel_bg, 0.35),
            selection_fg: Color::Rgb(236, 254, 255),
            button_bg: panel_bg_alt.lighten(0.04),
            button_fg: Color::Rgb(203, 213, 225),
            primary_bg: accent,
            primary_fg: Color::Rgb(4, 32, 33),
            danger: Color::Rgb(251, 113, 133),
            success: Color::Rgb(74, 222, 128),
            today: Color::Rgb(251, 191, 36),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_colors() {
        assert_eq!(parse_color("red"), Some(Color::Indexed(9)));
        assert_eq!(parse_color("RED"), Some(Color::Indexed(9)));
        assert_eq!(parse_color("bright-blue"), Some(Color::Indexed(12)));
        assert_eq!(parse_color("#ff8800"), Some(Color::Rgb(255, 136, 0)));
        assert_eq!(parse_color("#f80"), Some(Color::Rgb(255, 136, 0)));
        assert_eq!(parse_color("196"), Some(Color::Indexed(196)));
        assert_eq!(parse_color("rgb(1,2,3)"), Some(Color::Rgb(1, 2, 3)));
        assert_eq!(parse_color("nonsense"), None);
    }
}

/// Text attributes supported by the renderer and by markup.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Attrs {
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub reverse: bool,
    pub strikethrough: bool,
}

/// A resolved (or partially resolved) text style. `None` means "use the
/// surrounding theme default", which is how piped ANSI output keeps working.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct TextStyle {
    pub fg: Option<Color>,
    pub bg: Option<Color>,
    pub attrs: Attrs,
}
