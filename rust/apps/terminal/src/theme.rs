//! Terminal colour schemes for the v6 "Clarity layers" design language.
//!
//! Built-ins: FinnOS (muted), Dracula (muted), Solarized Light (darkened
//! contrast), Hacker, plus the community favourites from the Qt terminal
//! (Nord, Gruvbox Dark, Tokyo Night). User themes in
//! `~/.config/finn/terminal-themes/*.conf` override or extend the list.

use std::{fs, path::PathBuf};

use crate::{config, vt::Color};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn hex(v: u32) -> Self {
        Self::new(((v >> 16) & 0xff) as u8, ((v >> 8) & 0xff) as u8, (v & 0xff) as u8)
    }

    pub fn from_str(s: &str) -> Option<Self> {
        let h = s.trim().trim_start_matches('#');
        if h.len() != 6 {
            return None;
        }
        u32::from_str_radix(h, 16).ok().map(Self::hex)
    }

    pub fn css(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub fn cssa(self, a: f64) -> String {
        format!("rgba({},{},{},{:.3})", self.r, self.g, self.b, a.clamp(0.0, 1.0))
    }

    pub fn f(self) -> (f64, f64, f64) {
        (
            f64::from(self.r) / 255.0,
            f64::from(self.g) / 255.0,
            f64::from(self.b) / 255.0,
        )
    }

    pub fn mix(self, other: Rgb, t: f64) -> Rgb {
        let f = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * t).round() as u8;
        Rgb::new(f(self.r, other.r), f(self.g, other.g), f(self.b, other.b))
    }

    pub fn luminance(self) -> f64 {
        0.2126 * f64::from(self.r) + 0.7152 * f64::from(self.g) + 0.0722 * f64::from(self.b)
    }
}

#[derive(Clone, Debug)]
pub struct Scheme {
    pub name: String,
    pub bg: Rgb,
    pub panel: Rgb,
    pub line: Rgb,
    pub ink: Rgb,
    pub dim: Rgb,
    pub accent: Rgb,
    pub normal: [Rgb; 8],
    pub bright: [Rgb; 8],
    pub light: bool,
}

impl Scheme {
    fn dark(name: &str, bg: Rgb, panel: Rgb, line: Rgb, ink: Rgb, dim: Rgb, accent: Rgb, normal: [Rgb; 8], bright: [Rgb; 8]) -> Self {
        Self { name: name.into(), bg, panel, line, ink, dim, accent, normal, bright, light: false }
    }

    pub fn ansi(&self, idx: u8) -> Rgb {
        match idx {
            0..=7 => self.normal[idx as usize],
            8..=15 => self.bright[(idx - 8) as usize],
            16..=231 => {
                let n = idx - 16;
                let steps = [0u8, 95, 135, 175, 215, 255];
                Rgb::new(
                    steps[(n / 36) as usize % 6],
                    steps[((n % 36) / 6) as usize % 6],
                    steps[(n % 6) as usize],
                )
            }
            _ => {
                let v = 8 + (idx - 232) * 10;
                Rgb::new(v, v, v)
            }
        }
    }

    pub fn resolve(&self, color: Color, _is_fg: bool) -> Rgb {
        match color {
            Color::DefaultFg => self.ink,
            Color::DefaultBg => self.bg,
            Color::Rgb(r, g, b) => Rgb::new(r, g, b),
            Color::Ansi(i) => self.ansi(i),
        }
    }

    pub fn is_hacker(&self) -> bool {
        self.name.to_ascii_lowercase().contains("hacker")
    }

    pub fn swatch(&self) -> Vec<Rgb> {
        vec![self.normal[1], self.normal[2], self.normal[3], self.normal[4], self.normal[5], self.normal[6], self.ink]
    }
}

fn builtins() -> Vec<Scheme> {
    vec![
        Scheme::dark(
            "FinnOS",
            Rgb::hex(0x070B10),
            Rgb::hex(0x0F1724),
            Rgb::hex(0x232D3C),
            Rgb::hex(0xE1E7F0),
            Rgb::hex(0x8493A8),
            Rgb::hex(0x7FA8D4),
            [
                Rgb::hex(0x0F1724), Rgb::hex(0xDD8C8C), Rgb::hex(0x72BDA0), Rgb::hex(0xD6B274),
                Rgb::hex(0x7FA8D4), Rgb::hex(0xA39BC6), Rgb::hex(0x7AB2C6), Rgb::hex(0xE1E7F0),
            ],
            [
                Rgb::hex(0x3A4658), Rgb::hex(0xF0A6A6), Rgb::hex(0x8FD8BC), Rgb::hex(0xE8C88F),
                Rgb::hex(0xA3C4E8), Rgb::hex(0xB9B2D8), Rgb::hex(0x96CADB), Rgb::hex(0xFFFFFF),
            ],
        ),
        Scheme::dark(
            "Dracula",
            Rgb::hex(0x252731),
            Rgb::hex(0x272A35),
            Rgb::hex(0x3E4452),
            Rgb::hex(0xE8E9EE),
            Rgb::hex(0x8792A4),
            Rgb::hex(0x82B7C4),
            [
                Rgb::hex(0x272A35), Rgb::hex(0xD27C7C), Rgb::hex(0x74C48F), Rgb::hex(0xD2A272),
                Rgb::hex(0x7E9CD8), Rgb::hex(0x9E92C5), Rgb::hex(0x82B7C4), Rgb::hex(0xE8E9EE),
            ],
            [
                Rgb::hex(0x4A5064), Rgb::hex(0xE89A9A), Rgb::hex(0x95D8AC), Rgb::hex(0xE4BC91),
                Rgb::hex(0xA9BDEB), Rgb::hex(0xB9AFDB), Rgb::hex(0xA5D1DB), Rgb::hex(0xFFFFFF),
            ],
        ),
        Scheme {
            name: "Solarized Light".into(),
            bg: Rgb::hex(0xF8F3E7),
            panel: Rgb::hex(0xF1EBDD),
            line: Rgb::hex(0xDDD3BD),
            ink: Rgb::hex(0x42545A),
            dim: Rgb::hex(0x5F7177),
            accent: Rgb::hex(0x2F6B90),
            normal: [
                Rgb::hex(0x073642), Rgb::hex(0xAE4B44), Rgb::hex(0x6A7B34), Rgb::hex(0x8A6B24),
                Rgb::hex(0x2F6B90), Rgb::hex(0x984B71), Rgb::hex(0x3D807B), Rgb::hex(0xDDD3BD),
            ],
            bright: [
                Rgb::hex(0x42545A), Rgb::hex(0xC46A62), Rgb::hex(0x8A9A54), Rgb::hex(0xA98D4A),
                Rgb::hex(0x4A8CB0), Rgb::hex(0xB16C92), Rgb::hex(0x5FA39E), Rgb::hex(0xFFFDF5),
            ],
            light: true,
        },
        Scheme::dark(
            "Hacker",
            Rgb::hex(0x061009),
            Rgb::hex(0x0A1A0F),
            Rgb::hex(0x1E5E3A),
            Rgb::hex(0xB8FFD4),
            Rgb::hex(0x57B985),
            Rgb::hex(0x39FF88),
            [
                Rgb::hex(0x0A1A0F), Rgb::hex(0x39FF88), Rgb::hex(0x39FF88), Rgb::hex(0x7DFFB8),
                Rgb::hex(0x39FF88), Rgb::hex(0x57B985), Rgb::hex(0x7DFFB8), Rgb::hex(0xB8FFD4),
            ],
            [
                Rgb::hex(0x1E5E3A), Rgb::hex(0x7DFFB8), Rgb::hex(0x7DFFB8), Rgb::hex(0xB8FFD4),
                Rgb::hex(0x7DFFB8), Rgb::hex(0xB8FFD4), Rgb::hex(0xB8FFD4), Rgb::hex(0xFFFFFF),
            ],
        ),
        Scheme::dark(
            "Nord",
            Rgb::hex(0x2E3440),
            Rgb::hex(0x3B4252),
            Rgb::hex(0x4C566A),
            Rgb::hex(0xECEFE4),
            Rgb::hex(0xA3ABB9),
            Rgb::hex(0x88C0D0),
            [
                Rgb::hex(0x3B4252), Rgb::hex(0xBF616A), Rgb::hex(0xA3BE8C), Rgb::hex(0xEBCB8B),
                Rgb::hex(0x81A1C1), Rgb::hex(0xB48EAD), Rgb::hex(0x88C0D0), Rgb::hex(0xE5E9F0),
            ],
            [
                Rgb::hex(0x4C566A), Rgb::hex(0xD08770), Rgb::hex(0xB9D0A0), Rgb::hex(0xF2D79B),
                Rgb::hex(0x8FBCBB), Rgb::hex(0xC9A6C4), Rgb::hex(0x9DD7E4), Rgb::hex(0xF4F6F9),
            ],
        ),
        Scheme::dark(
            "Gruvbox Dark",
            Rgb::hex(0x282828),
            Rgb::hex(0x3C3836),
            Rgb::hex(0x504945),
            Rgb::hex(0xEBDBB2),
            Rgb::hex(0xA89984),
            Rgb::hex(0x83A598),
            [
                Rgb::hex(0x3C3836), Rgb::hex(0xCC241D), Rgb::hex(0x98971A), Rgb::hex(0xD79921),
                Rgb::hex(0x458588), Rgb::hex(0xB16286), Rgb::hex(0x689D6A), Rgb::hex(0xA89984),
            ],
            [
                Rgb::hex(0x928374), Rgb::hex(0xFB4934), Rgb::hex(0xB8BB26), Rgb::hex(0xFABD2F),
                Rgb::hex(0x83A598), Rgb::hex(0xD3869B), Rgb::hex(0x8EC07C), Rgb::hex(0xEBDBB2),
            ],
        ),
        Scheme::dark(
            "Tokyo Night",
            Rgb::hex(0x1A1B26),
            Rgb::hex(0x24283B),
            Rgb::hex(0x414868),
            Rgb::hex(0xC0CAF5),
            Rgb::hex(0x9AA5CE),
            Rgb::hex(0x7AA2F7),
            [
                Rgb::hex(0x15161E), Rgb::hex(0xF7768E), Rgb::hex(0x9ECE6A), Rgb::hex(0xE0AF68),
                Rgb::hex(0x7AA2F7), Rgb::hex(0xBB9AF7), Rgb::hex(0x7DCFDF), Rgb::hex(0xA9B1D6),
            ],
            [
                Rgb::hex(0x414868), Rgb::hex(0xFF7A93), Rgb::hex(0xB9F27C), Rgb::hex(0xFF9E64),
                Rgb::hex(0x7DA6FF), Rgb::hex(0xBB9AF7), Rgb::hex(0x0DB9BD), Rgb::hex(0xC0CAF5),
            ],
        ),
    ]
}

fn parse_custom(path: &PathBuf) -> Option<Scheme> {
    let text = fs::read_to_string(path).ok()?;
    let mut name = String::new();
    let mut bg = None;
    let mut fg = None;
    let mut normal: Vec<Rgb> = Vec::new();
    let mut bright: Vec<Rgb> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        match k.trim() {
            "name" => name = v.trim().to_owned(),
            "bg" => bg = Rgb::from_str(v),
            "fg" => fg = Rgb::from_str(v),
            "normal" => normal = v.split(',').filter_map(Rgb::from_str).collect(),
            "bright" => bright = v.split(',').filter_map(Rgb::from_str).collect(),
            _ => {}
        }
    }
    if name.is_empty() || normal.len() != 8 || bright.len() != 8 {
        return None;
    }
    let bg = bg?;
    let fg = fg?;
    let light = bg.luminance() > 140.0;
    let panel = bg.mix(fg, 0.08);
    let line = bg.mix(fg, 0.22);
    let dim = fg.mix(bg, 0.35);
    let n: [Rgb; 8] = normal.try_into().ok()?;
    let b: [Rgb; 8] = bright.try_into().ok()?;
    Some(Scheme {
        name,
        bg,
        panel,
        line,
        ink: fg,
        dim,
        accent: n[4],
        normal: n,
        bright: b,
        light,
    })
}

pub fn load_schemes() -> Vec<Scheme> {
    let mut out = builtins();
    let dir = config::config_home().join("finn/terminal-themes");
    if let Ok(entries) = fs::read_dir(dir) {
        let mut files: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("conf"))
            .collect();
        files.sort();
        for path in files {
            if let Some(custom) = parse_custom(&path) {
                if let Some(existing) = out.iter_mut().find(|s| s.name == custom.name) {
                    *existing = custom;
                } else {
                    out.push(custom);
                }
            }
        }
    }
    out
}

pub fn scheme_names() -> Vec<String> {
    load_schemes().into_iter().map(|s| s.name).collect()
}

pub fn scheme_name(idx: usize) -> String {
    let schemes = load_schemes();
    schemes
        .get(idx)
        .map(|s| s.name.clone())
        .unwrap_or_else(|| "FinnOS".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_cover_v6_palettes() {
        let schemes = builtins();
        let names: Vec<&str> = schemes.iter().map(|s| s.name.as_str()).collect();
        for wanted in ["FinnOS", "Dracula", "Solarized Light", "Hacker", "Nord", "Gruvbox Dark", "Tokyo Night"] {
            assert!(names.contains(&wanted), "missing scheme {wanted}");
        }
        assert!(schemes.iter().any(|s| s.light));
        assert!(schemes.iter().any(|s| s.is_hacker()));
    }

    #[test]
    fn resolves_ansi_cube_and_truecolor() {
        let sch = &builtins()[0];
        assert_eq!(sch.resolve(Color::DefaultFg, true), sch.ink);
        assert_eq!(sch.resolve(Color::DefaultBg, false), sch.bg);
        assert_eq!(sch.resolve(Color::Rgb(1, 2, 3), true), Rgb::new(1, 2, 3));
        assert_eq!(sch.ansi(16), Rgb::new(0, 0, 0));
        assert_eq!(sch.ansi(231), Rgb::new(255, 255, 255));
        assert_eq!(sch.ansi(232), Rgb::new(8, 8, 8));
    }

    #[test]
    fn hex_roundtrip() {
        let c = Rgb::from_str("#7FA8D4").unwrap();
        assert_eq!(c, Rgb::new(0x7F, 0xA8, 0xD4));
        assert_eq!(c.css(), "#7fa8d4");
    }
}
