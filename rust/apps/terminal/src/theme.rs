//! Colour schemes and v6 "Clarity layers" chrome tokens.

use std::{fs, path::PathBuf};

use crate::{config, vt::Color};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self { Self { r, g, b } }
    pub const fn hex(v: u32) -> Self { Self::new(((v >> 16) & 0xff) as u8, ((v >> 8) & 0xff) as u8, (v & 0xff) as u8) }
    pub fn from_str(s: &str) -> Option<Self> {
        let h = s.trim().trim_start_matches('#');
        if h.len() != 6 { return None; }
        u32::from_str_radix(h, 16).ok().map(Self::hex)
    }
    pub fn css(self) -> String { format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b) }
    pub fn cssa(self, a: f64) -> String {
        format!("rgba({},{},{},{:.3})", self.r, self.g, self.b, a.clamp(0.0, 1.0))
    }
    pub fn f(self) -> (f64, f64, f64) {
        (f64::from(self.r) / 255.0, f64::from(self.g) / 255.0, f64::from(self.b) / 255.0)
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
pub struct Chrome {
    pub light: bool,
    pub title_fill: (Rgb, f64),
    pub title_stroke: (Rgb, f64),
    pub hairline: (Rgb, f64),
    pub ink: Rgb,
    pub dim: Rgb,
    pub icon: Rgb,
    pub tab_active_fill: Rgb,
    pub tab_active_stroke: (Rgb, f64),
    pub tab_active_text: Rgb,
    pub tab_inactive_text: Rgb,
    pub tab_dot_inactive: Rgb,
    pub stepper_fill: (Rgb, f64),
    pub stepper_stroke: (Rgb, f64),
    pub control_fill: (Rgb, f64),
    pub control_stroke: (Rgb, f64),
    pub control_icon: Rgb,
    pub status_bg: Rgb,
    pub status_hairline: (Rgb, f64),
    pub status_label: Rgb,
    pub status_value: Rgb,
    pub status_good: Rgb,
    pub status_bad: Rgb,
    pub status_accent: Rgb,
    pub status_track: Rgb,
    pub fetch_header: Rgb,
    pub fetch_rule: Rgb,
    pub fetch_key: Rgb,
    pub fetch_value: Rgb,
    pub fetch_scheme: Rgb,
    pub fetch_dot: Rgb,
    pub brand: [(Rgb, Rgb); 4],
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
    pub palette: [Rgb; 8],
    pub swatch: [Rgb; 4],
    pub light: bool,
    pub chrome: Chrome,
}

const BRAND_DEFAULT: [(Rgb, Rgb); 4] = [
    (Rgb::hex(0x73A7C7), Rgb::hex(0x3B79C4)),
    (Rgb::hex(0x8BCDB4), Rgb::hex(0x3D9C7D)),
    (Rgb::hex(0xE2CC8D), Rgb::hex(0xC69544)),
    (Rgb::hex(0xCBA4B4), Rgb::hex(0xAB6B80)),
];
const BRAND_HACKER: [(Rgb, Rgb); 4] = [
    (Rgb::hex(0x7DFFB8), Rgb::hex(0x0E7A3D)),
    (Rgb::hex(0x39FF88), Rgb::hex(0x0A3B20)),
    (Rgb::hex(0xD9FFE6), Rgb::hex(0x39FF88)),
    (Rgb::hex(0x22C55E), Rgb::hex(0x0A3B20)),
];

fn scheme_brand(scheme: &Scheme, hacker: bool) -> [(Rgb, Rgb); 4] {
    if hacker { return BRAND_HACKER; }
    let white = Rgb::new(255, 255, 255);
    let black = Rgb::new(0, 0, 0);
    let pair = |c: Rgb, light: f64, dark: f64| -> (Rgb, Rgb) {
        (c.mix(white, light), c.mix(black, dark))
    };
    [
        pair(scheme.normal[4].mix(scheme.accent, 0.35), 0.34, 0.26),
        pair(scheme.normal[2], 0.34, 0.22),
        pair(scheme.normal[3], 0.30, 0.24),
        pair(scheme.normal[5], 0.34, 0.26),
    ]
}

fn placeholder_chrome() -> Chrome {
    let z = Rgb::new(0, 0, 0);
    Chrome {
        light: true, title_fill: (z, 0.0), title_stroke: (z, 0.0), hairline: (z, 0.0),
        ink: z, dim: z, icon: z,
        tab_active_fill: z, tab_active_stroke: (z, 0.0), tab_active_text: z, tab_inactive_text: z,
        tab_dot_inactive: z, stepper_fill: (z, 0.0), stepper_stroke: (z, 0.0),
        control_fill: (z, 0.0), control_stroke: (z, 0.0), control_icon: z,
        status_bg: z, status_hairline: (z, 0.0), status_label: z, status_value: z,
        status_good: z, status_bad: z, status_accent: z, status_track: z,
        fetch_header: z, fetch_rule: z, fetch_key: z, fetch_value: z, fetch_scheme: z, fetch_dot: z,
        brand: [(z, z); 4],
    }
}

fn light_chrome(scheme: &Scheme, solarized: bool) -> Chrome {
    let ink = if solarized { Rgb::hex(0x27343A) } else { Rgb::hex(0x0F141A) };
    let dim = if solarized { Rgb::hex(0x4A5E66) } else { Rgb::hex(0x343B48) };
    let icon = if solarized { Rgb::hex(0x3B4E55) } else { Rgb::hex(0x2E3440) };
    Chrome {
        light: true,
        title_fill: (if solarized { Rgb::hex(0xFBF7EC) } else { Rgb::hex(0xF4F7FB) }, 0.86),
        title_stroke: (Rgb::hex(0xFFFFFF), 0.55),
        hairline: (ink, 0.09),
        ink,
        dim,
        icon,
        tab_active_fill: if solarized { Rgb::hex(0xFFFDF6) } else { Rgb::hex(0xFFFFFF) },
        tab_active_stroke: (ink, 0.12),
        tab_active_text: ink,
        tab_inactive_text: dim,
        tab_dot_inactive: scheme.accent,
        stepper_fill: (Rgb::hex(0xFFFFFF), if solarized { 0.52 } else { 0.44 }),
        stepper_stroke: (Rgb::hex(0xFFFFFF), 0.78),
        control_fill: (if solarized { Rgb::hex(0xFFFDF5) } else { Rgb::hex(0xFFFFFF) }, 0.72),
        control_stroke: (Rgb::hex(0xFFFFFF), 0.88),
        control_icon: Rgb::hex(0x161B23),
        status_bg: if solarized { Rgb::hex(0xF1E7CE) } else { Rgb::hex(0x080D14) },
        status_hairline: (if solarized { Rgb::hex(0x0F141A) } else { Rgb::hex(0xFFFFFF) }, 0.08),
        status_label: if solarized { Rgb::hex(0x5F7177) } else { Rgb::hex(0x8493A8) },
        status_value: if solarized { Rgb::hex(0x42545A) } else { Rgb::hex(0xE1E7F0) },
        status_good: if solarized { Rgb::hex(0x6A7B34) } else { Rgb::hex(0x72BDA0) },
        status_bad: if solarized { Rgb::hex(0xAE4B44) } else { Rgb::hex(0xDD8C8C) },
        status_accent: scheme.accent,
        status_track: if solarized { Rgb::hex(0xDED2B8) } else { Rgb::hex(0x222C3A) },
        fetch_header: scheme.accent,
        fetch_rule: if solarized { Rgb::hex(0xDDD3BD) } else { Rgb::hex(0x232D3C) },
        fetch_key: if solarized { Rgb::hex(0x5F7177) } else { Rgb::hex(0x8493A8) },
        fetch_value: if solarized { Rgb::hex(0x42545A) } else { Rgb::hex(0xE1E7F0) },
        fetch_scheme: if solarized { Rgb::hex(0x5F7177) } else { Rgb::hex(0x8493A8) },
        fetch_dot: if solarized { Rgb::hex(0x6A7B34) } else { Rgb::hex(0x72BDA0) },
        brand: scheme_brand(scheme, false),
    }
}

fn dark_chrome(scheme: &Scheme, hacker: bool) -> Chrome {
    if hacker {
        return Chrome {
            light: false,
            title_fill: (Rgb::hex(0x0A1A0F), 0.88),
            title_stroke: (Rgb::hex(0x39FF88), 0.20),
            hairline: (Rgb::hex(0x39FF88), 0.14),
            ink: Rgb::hex(0xCFFFE2),
            dim: Rgb::hex(0x57B985),
            icon: Rgb::hex(0xB8FFD4),
            tab_active_fill: Rgb::hex(0x123B22),
            tab_active_stroke: (Rgb::hex(0x39FF88), 0.35),
            tab_active_text: Rgb::hex(0xCFFFE2),
            tab_inactive_text: Rgb::hex(0x57B985),
            tab_dot_inactive: Rgb::hex(0x39FF88),
            stepper_fill: (Rgb::hex(0x39FF88), 0.10),
            stepper_stroke: (Rgb::hex(0x39FF88), 0.24),
            control_fill: (Rgb::hex(0x0A1A0F), 0.86),
            control_stroke: (Rgb::hex(0x39FF88), 0.26),
            control_icon: Rgb::hex(0xB8FFD4),
            status_bg: Rgb::hex(0x051008),
            status_hairline: (Rgb::hex(0x39FF88), 0.14),
            status_label: Rgb::hex(0x57B985),
            status_value: Rgb::hex(0xB8FFD4),
            status_good: Rgb::hex(0x39FF88),
            status_bad: Rgb::hex(0xDD8C8C),
            status_accent: Rgb::hex(0x39FF88),
            status_track: Rgb::hex(0x123B22),
            fetch_header: Rgb::hex(0x7DFFB8),
            fetch_rule: Rgb::hex(0x1E5E3A),
            fetch_key: Rgb::hex(0x57B985),
            fetch_value: Rgb::hex(0xB8FFD4),
            fetch_scheme: Rgb::hex(0x7BD9A4),
            fetch_dot: Rgb::hex(0x39FF88),
            brand: BRAND_HACKER,
        };
    }
    let ink = Rgb::hex(0xF2F4F8);
    let dim = Rgb::hex(0xC3CBDD);
    Chrome {
        light: false,
        title_fill: (scheme.panel.mix(scheme.bg, 0.35), 0.86),
        title_stroke: (Rgb::hex(0xFFFFFF), 0.12),
        hairline: (Rgb::hex(0xFFFFFF), 0.08),
        ink,
        dim,
        icon: Rgb::hex(0xC9D3E2),
        tab_active_fill: scheme.panel.mix(Rgb::hex(0xFFFFFF), 0.08),
        tab_active_stroke: (Rgb::hex(0xFFFFFF), 0.10),
        tab_active_text: ink,
        tab_inactive_text: dim,
        tab_dot_inactive: scheme.accent,
        stepper_fill: (Rgb::hex(0xFFFFFF), 0.06),
        stepper_stroke: (Rgb::hex(0xFFFFFF), 0.12),
        control_fill: (Rgb::hex(0xFFFFFF), 0.08),
        control_stroke: (Rgb::hex(0xFFFFFF), 0.18),
        control_icon: ink,
        status_bg: scheme.panel.mix(scheme.bg, 0.35),
        status_hairline: (Rgb::hex(0xFFFFFF), 0.07),
        status_label: scheme.dim,
        status_value: scheme.ink,
        status_good: scheme.normal[2],
        status_bad: scheme.normal[1],
        status_accent: scheme.accent,
        status_track: scheme.line.mix(scheme.bg, 0.4),
        fetch_header: scheme.accent,
        fetch_rule: scheme.line,
        fetch_key: scheme.dim,
        fetch_value: scheme.ink,
        fetch_scheme: scheme.dim,
        fetch_dot: scheme.normal[2],
        brand: scheme_brand(scheme, false),
    }
}

impl Scheme {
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
    pub fn is_hacker(&self) -> bool { self.name.to_ascii_lowercase().contains("hacker") }
}

fn make_scheme(
    name: &str,
    bg: u32, panel: u32, line: u32, ink: u32, dim: u32, accent: u32,
    normal: [u32; 8], bright: [u32; 8],
    palette: [u32; 8], swatch: [u32; 4],
    light: bool, chrome: fn(&Scheme) -> Chrome,
) -> Scheme {
    let mut s = Scheme {
        name: name.into(),
        bg: Rgb::hex(bg),
        panel: Rgb::hex(panel),
        line: Rgb::hex(line),
        ink: Rgb::hex(ink),
        dim: Rgb::hex(dim),
        accent: Rgb::hex(accent),
        normal: normal.map(Rgb::hex),
        bright: bright.map(Rgb::hex),
        palette: palette.map(Rgb::hex),
        swatch: swatch.map(Rgb::hex),
        light,
        chrome: placeholder_chrome(),
    };
    s.chrome = chrome(&s);
    s
}



fn chrome_finnos(s: &Scheme) -> Chrome { dark_chrome(s, false) }
fn chrome_dracula(s: &Scheme) -> Chrome { dark_chrome(s, false) }
fn chrome_solar(s: &Scheme) -> Chrome { light_chrome(s, true) }
fn chrome_hacker(s: &Scheme) -> Chrome { dark_chrome(s, true) }

fn builtins() -> Vec<Scheme> {
    vec![
        make_scheme(
            "FinnOS", 0x070B10, 0x0F1724, 0x232D3C, 0xE1E7F0, 0x8493A8, 0x7FA8D4,
            [0x0F1724, 0xDD8C8C, 0x72BDA0, 0xD6B274, 0x7FA8D4, 0xA39BC6, 0x7AB2C6, 0xE1E7F0],
            [0x3A4658, 0xF0A6A6, 0x8FD8BC, 0xE8C88F, 0xA3C4E8, 0xB9B2D8, 0x96CADB, 0xFFFFFF],
            [0x7FA8D4, 0x72BDA0, 0xD6B274, 0xC39AB4, 0xA39BC6, 0x7AB2C6, 0xDD8C8C, 0x8E9CAD],
            [0x7FA8D4, 0x72BDA0, 0xD6B274, 0xC39AB4],
            false, chrome_finnos,
        ),
        make_scheme(
            "Dracula", 0x252731, 0x272A35, 0x3E4452, 0xE8E9EE, 0x8792A4, 0x82B7C4,
            [0x272A35, 0xD27C7C, 0x74C48F, 0xD2A272, 0x7E9CD8, 0x9E92C5, 0x82B7C4, 0xE8E9EE],
            [0x4A5064, 0xE89A9A, 0x95D8AC, 0xE4BC91, 0xA9BDEB, 0xB9AFDB, 0xA5D1DB, 0xFFFFFF],
            [0x82B7C4, 0x74C48F, 0xD2A272, 0xC484A8, 0x9E92C5, 0xD27C7C, 0xE8E9EE, 0x8792A4],
            [0x9E92C5, 0xC484A8, 0x74C48F, 0xD2A272],
            false, chrome_dracula,
        ),
        make_scheme(
            "Nord", 0x2E3440, 0x3B4252, 0x4C566A, 0xECEFE4, 0xA3ABB9, 0x88C0D0,
            [0x3B4252, 0xBF616A, 0xA3BE8C, 0xEBCB8B, 0x81A1C1, 0xB48EAD, 0x88C0D0, 0xE5E9F0],
            [0x4C566A, 0xD08770, 0xB9D0A0, 0xF2D79B, 0x8FBCBB, 0xC9A6C4, 0x9DD7E4, 0xF4F6F9],
            [0x88C0D0, 0x81A1C1, 0xA3BE8C, 0xEBCB8B, 0xB48EAD, 0xBF616A, 0xECEFE4, 0xA3ABB9],
            [0x88C0D0, 0x81A1C1, 0xA3BE8C, 0xEBCB8B],
            false, chrome_dracula,
        ),
        make_scheme(
            "Gruvbox Dark", 0x282828, 0x3C3836, 0x504945, 0xEBDBB2, 0xA89984, 0x83A598,
            [0x3C3836, 0xCC241D, 0x98971A, 0xD79921, 0x458588, 0xB16286, 0x689D6A, 0xA89984],
            [0x928374, 0xFB4934, 0xB8BB26, 0xFABD2F, 0x83A598, 0xD3869B, 0x8EC07C, 0xEBDBB2],
            [0xFABD2F, 0xFB4934, 0xB8BB26, 0x83A598, 0x83A598, 0xD3869B, 0xEBDBB2, 0xA89984],
            [0xFABD2F, 0xFB4934, 0xB8BB26, 0x83A598],
            false, chrome_dracula,
        ),
        make_scheme(
            "Tokyo Night", 0x1A1B26, 0x24283B, 0x414868, 0xC0CAF5, 0x9AA5CE, 0x7AA2F7,
            [0x15161E, 0xF7768E, 0x9ECE6A, 0xE0AF68, 0x7AA2F7, 0xBB9AF7, 0x7DCFDF, 0xA9B1D6],
            [0x414868, 0xFF7A93, 0xB9F27C, 0xFF9E64, 0x7DA6FF, 0xBB9AF7, 0x0DB9BD, 0xC0CAF5],
            [0x7AA2F7, 0xBB9AF7, 0x9ECE6A, 0xF7768E, 0x7DCFDF, 0xE0AF68, 0xC0CAF5, 0x9AA5CE],
            [0x7AA2F7, 0xBB9AF7, 0x9ECE6A, 0xF7768E],
            false, chrome_dracula,
        ),
        make_scheme(
            "Solarized Light", 0xF8F3E7, 0xF1EBDD, 0xDDD3BD, 0x42545A, 0x5F7177, 0x2F6B90,
            [0x073642, 0xAE4B44, 0x6A7B34, 0x8A6B24, 0x2F6B90, 0x984B71, 0x3D807B, 0xDDD3BD],
            [0x42545A, 0xC46A62, 0x8A9A54, 0xA98D4A, 0x4A8CB0, 0xB16C92, 0x5FA39E, 0xFFFDF5],
            [0x2F6B90, 0x6A7B34, 0x8A6B24, 0x984B71, 0x3D807B, 0x6263A0, 0xAE4B44, 0x5F7177],
            [0x427FA6, 0x7D8E48, 0xB1668A, 0xA48945],
            true, chrome_solar,
        ),
        make_scheme(
            "Hacker", 0x061009, 0x0A1A0F, 0x1E5E3A, 0xB8FFD4, 0x57B985, 0x39FF88,
            [0x0A1A0F, 0x39FF88, 0x39FF88, 0x7DFFB8, 0x39FF88, 0x57B985, 0x7DFFB8, 0xB8FFD4],
            [0x1E5E3A, 0x7DFFB8, 0x7DFFB8, 0xB8FFD4, 0x7DFFB8, 0xB8FFD4, 0xB8FFD4, 0xFFFFFF],
            [0x39FF88, 0x7DFFB8, 0x4FD98A, 0x2BB36A, 0x6FE39B, 0x3FA46A, 0xB8FFD4, 0x1E5E3A],
            [0x39FF88, 0x22C55E, 0x7DFFB8, 0x14532D],
            false, chrome_hacker,
        ),
    ]
}

fn parse_custom(path: &PathBuf) -> Option<Scheme> {
    let text = fs::read_to_string(path).ok()?;
    let mut name = String::new();
    let mut bg = None; let mut fg = None;
    let mut normal: Vec<Rgb> = Vec::new(); let mut bright: Vec<Rgb> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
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
    if name.is_empty() || normal.len() != 8 || bright.len() != 8 { return None; }
    let bg = bg?; let fg = fg?;
    let light = bg.luminance() > 140.0;
    let n: [Rgb; 8] = normal.try_into().ok()?;
    let b: [Rgb; 8] = bright.try_into().ok()?;
    let mut s = Scheme {
        name: name.clone(), bg, panel: bg.mix(fg, 0.08), line: bg.mix(fg, 0.22),
        ink: fg, dim: fg.mix(bg, 0.35), accent: n[4], normal: n, bright: b,
        palette: [n[4], n[2], n[3], n[5], n[6], n[1], fg, fg.mix(bg, 0.4)],
        swatch: [n[4], n[2], n[3], n[5]], light,
        chrome: placeholder_chrome(),
    };
    s.chrome = if s.is_hacker() { dark_chrome(&s, true) } else if light { light_chrome(&s, false) } else { dark_chrome(&s, false) };
    Some(s)
}

pub fn load_schemes() -> Vec<Scheme> {
    let mut out = builtins();
    let dir = config::config_home().join("finn/terminal-themes");
    if let Ok(entries) = fs::read_dir(dir) {
        let mut files: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("conf")).collect();
        files.sort();
        for path in files {
            if let Some(custom) = parse_custom(&path) {
                if let Some(existing) = out.iter_mut().find(|s| s.name == custom.name) { *existing = custom; }
                else { out.push(custom); }
            }
        }
    }
    out
}

pub fn scheme_names() -> Vec<String> { load_schemes().into_iter().map(|s| s.name).collect() }
pub fn scheme_name(idx: usize) -> String {
    load_schemes().get(idx).map(|s| s.name.clone()).unwrap_or_else(|| "FinnOS".into())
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
        assert!(!schemes[0].chrome.light);
        assert!(!schemes[1].chrome.light);
        assert!(schemes.iter().find(|s| s.name == "Solarized Light").is_some_and(|s| s.chrome.light));
    }
    #[test]
    fn resolves_ansi_cube_and_truecolor() {
        let sch = &builtins()[0];
        assert_eq!(sch.resolve(Color::DefaultFg, true), sch.ink);
        assert_eq!(sch.resolve(Color::DefaultBg, false), sch.bg);
        assert_eq!(sch.resolve(Color::Rgb(1, 2, 3), true), Rgb::new(1, 2, 3));
        assert_eq!(sch.ansi(16), Rgb::new(0, 0, 0));
        assert_eq!(sch.ansi(231), Rgb::new(255, 255, 255));
    }
    #[test]
    fn hex_roundtrip() {
        let c = Rgb::from_str("#7FA8D4").unwrap();
        assert_eq!(c, Rgb::new(0x7F, 0xA8, 0xD4));
        assert_eq!(c.css(), "#7fa8d4");
    }
}
