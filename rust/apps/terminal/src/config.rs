//! Persistent terminal preferences, compatible with FinnOS' existing
//! `~/.config/finn/finn-terminal.conf` and `~/.config/finn/fetch.conf`.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use crate::theme;

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub color_scheme: i32,
    pub font_family: String,
    pub font_size: i32,
    pub cursor_blink: bool,
    pub copy_on_select: bool,
    pub scrollback_limit: i32,
    pub paste_guard: bool,
    pub background: String, // "black" | "blurred"
    pub transparency: f64,  // 0.86..1.0
    pub tab_position: String, // "horizontal" | "vertical"
    pub show_status_bar: bool,
    pub close_confirm: bool,
    pub fetch_banner: bool,
    pub fetch_extended: bool,
    pub fetch_rain: i32,
    pub hacker_rain: bool,
    pub hacker_scanlines: bool,
    pub hacker_vignette: bool,
    pub hacker_glow: bool,
    pub search_case_sensitive: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            color_scheme: 0,
            font_family: String::new(),
            font_size: 13,
            cursor_blink: true,
            copy_on_select: false,
            scrollback_limit: 5000,
            paste_guard: true,
            background: "black".into(),
            transparency: 0.88,
            tab_position: "horizontal".into(),
            show_status_bar: true,
            close_confirm: true,
            fetch_banner: true,
            fetch_extended: false,
            fetch_rain: 0,
            hacker_rain: true,
            hacker_scanlines: false,
            hacker_vignette: true,
            hacker_glow: false,
            search_case_sensitive: false,
        }
    }
}

pub fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/tmp"))
                .join(".config")
        })
}

pub fn terminal_conf_path() -> PathBuf {
    config_home().join("finn/finn-terminal.conf")
}

pub fn fetch_conf_path() -> PathBuf {
    config_home().join("finn/fetch.conf")
}

fn parse_ini(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let v = v.trim().trim_matches('"').trim_matches('\'').to_owned();
            map.insert(k.trim().to_owned(), v);
        }
    }
    map
}

fn parse_bool(v: Option<&String>, default: bool) -> bool {
    match v.map(|s| s.to_ascii_lowercase()) {
        Some(s) if s == "true" || s == "1" || s == "yes" || s == "on" => true,
        Some(s) if s == "false" || s == "0" || s == "no" || s == "off" => false,
        _ => default,
    }
}

impl Config {
    pub fn load() -> Self {
        let mut cfg = Self::default();
        if let Ok(text) = fs::read_to_string(terminal_conf_path()) {
            let m = parse_ini(&text);
            if let Some(v) = m.get("colorScheme").and_then(|s| s.parse::<i32>().ok()) {
                cfg.color_scheme = v;
            }
            if let Some(v) = m.get("fontFamily") {
                cfg.font_family = v.clone();
            }
            if let Some(v) = m.get("fontSize").and_then(|s| s.parse::<i32>().ok()) {
                cfg.font_size = v.clamp(9, 28);
            }
            cfg.cursor_blink = parse_bool(m.get("cursorBlink"), cfg.cursor_blink);
            cfg.copy_on_select = parse_bool(m.get("copyOnSelect"), cfg.copy_on_select);
            if let Some(v) = m.get("scrollbackLimit").and_then(|s| s.parse::<i32>().ok()) {
                cfg.scrollback_limit = v.clamp(500, 50_000);
            }
            cfg.paste_guard = parse_bool(m.get("pasteGuard"), cfg.paste_guard);
            if let Some(v) = m.get("background").or_else(|| m.get("terminalBackground")) {
                cfg.background = if v.eq_ignore_ascii_case("blurred") { "blurred".into() } else { "black".into() };
            }
            if let Some(v) = m.get("transparency").and_then(|s| s.parse::<f64>().ok()) {
                cfg.transparency = v.clamp(0.55, 1.0);
            }
            if let Some(v) = m.get("tabPosition") {
                cfg.tab_position = if v.eq_ignore_ascii_case("vertical") { "vertical".into() } else { "horizontal".into() };
            }
            cfg.show_status_bar = parse_bool(m.get("showStatusBar"), cfg.show_status_bar);
            cfg.close_confirm = parse_bool(m.get("closeConfirm"), cfg.close_confirm);
            cfg.fetch_banner = parse_bool(m.get("fetchBanner"), cfg.fetch_banner);
            cfg.fetch_extended = parse_bool(m.get("fetchExtended"), cfg.fetch_extended);
            cfg.hacker_rain = parse_bool(m.get("hackerRain"), cfg.hacker_rain);
            cfg.hacker_scanlines = parse_bool(m.get("hackerScanlines"), cfg.hacker_scanlines);
            cfg.hacker_vignette = parse_bool(m.get("hackerVignette"), cfg.hacker_vignette);
            cfg.hacker_glow = parse_bool(m.get("hackerGlow"), cfg.hacker_glow);
            cfg.search_case_sensitive = parse_bool(m.get("searchCaseSensitive"), cfg.search_case_sensitive);
        }
        if let Ok(text) = fs::read_to_string(fetch_conf_path()) {
            let m = parse_ini(&text);
            // `banner` in fetch.conf controls the external finn-fetch tool;
            // this standalone terminal owns its own banner setting above.
            if let Some(v) = m.get("rain").and_then(|s| s.parse::<i32>().ok()) {
                cfg.fetch_rain = v.clamp(0, 2);
            }
        }
        let schemes = theme::scheme_names();
        if cfg.color_scheme < 0 || cfg.color_scheme as usize >= schemes.len() {
            cfg.color_scheme = 0;
        }
        cfg
    }

    pub fn save(&self) {
        let mut out = String::new();
        out.push_str(&format!("colorScheme={}\n", self.color_scheme));
        out.push_str(&format!("fontFamily={}\n", self.font_family));
        out.push_str(&format!("fontSize={}\n", self.font_size));
        out.push_str(&format!("cursorBlink={}\n", self.cursor_blink));
        out.push_str(&format!("copyOnSelect={}\n", self.copy_on_select));
        out.push_str(&format!("scrollbackLimit={}\n", self.scrollback_limit));
        out.push_str(&format!("pasteGuard={}\n", self.paste_guard));
        out.push_str(&format!("background={}\n", self.background));
        out.push_str(&format!("transparency={:.2}\n", self.transparency));
        out.push_str(&format!("tabPosition={}\n", self.tab_position));
        out.push_str(&format!("showStatusBar={}\n", self.show_status_bar));
        out.push_str(&format!("closeConfirm={}\n", self.close_confirm));
        out.push_str(&format!("fetchBanner={}\n", self.fetch_banner));
        out.push_str(&format!("fetchExtended={}\n", self.fetch_extended));
        out.push_str(&format!("hackerRain={}\n", self.hacker_rain));
        out.push_str(&format!("hackerScanlines={}\n", self.hacker_scanlines));
        out.push_str(&format!("hackerVignette={}\n", self.hacker_vignette));
        out.push_str(&format!("hackerGlow={}\n", self.hacker_glow));
        out.push_str(&format!("searchCaseSensitive={}\n", self.search_case_sensitive));
        write_atomic(&terminal_conf_path(), &out);

        // Shared fetch config (also read by the standalone finn-fetch tool).
        // The terminal draws its own flat fetch banner; keep the shell's
        // external auto-fetch quiet so the prompt is not preceded twice.
        let fetch = format!("banner=0\nrain={}\n", self.fetch_rain);
        write_atomic(&fetch_conf_path(), &fetch);
    }

    pub fn save_runtime_theme(&self) {
        let name = theme::scheme_name(self.color_scheme as usize);
        let dir = match std::env::var_os("XDG_RUNTIME_DIR") {
            Some(d) if !d.is_empty() => PathBuf::from(d).join("finn"),
            _ => config_home().parent().map(|p| p.join(".cache/finn")).unwrap_or_else(|| PathBuf::from("/tmp/finn")),
        };
        let _ = fs::create_dir_all(&dir);
        let _ = fs::write(dir.join("terminal-theme"), format!("{name}\n"));
    }
}

fn write_atomic(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("tmp");
    if fs::write(&tmp, content).is_ok() {
        let _ = fs::rename(&tmp, path);
    }
}

/// Curated monospace families, installed ones first, keeping the design's
/// free-licensed favourites at the top.
pub fn monospace_fonts() -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    if let Ok(output) = std::process::Command::new("fc-list")
        .args([":spacing=mono", "family"])
        .output()
    {
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            for fam in line.split(',') {
                let fam = fam.trim();
                if fam.is_empty() || fam.eq_ignore_ascii_case("monospace") {
                    continue;
                }
                if fam.contains("Emoji")
                    || fam.contains("Symbols")
                    || fam.contains("Icons")
                    || fam.contains("Color")
                {
                    continue;
                }
                if !found.iter().any(|f| f.eq_ignore_ascii_case(fam)) {
                    found.push(fam.to_owned());
                }
            }
        }
    }
    let preferred = [
        "JetBrains Mono",
        "DejaVu Sans Mono",
        "Fira Code",
        "Noto Sans Mono",
        "Liberation Mono",
        "Cascadia Mono",
    ];
    let mut ordered: Vec<String> = Vec::new();
    for p in preferred {
        if let Some(pos) = found.iter().position(|f| f.eq_ignore_ascii_case(p)) {
            ordered.push(found.remove(pos));
        }
    }
    found.sort_by_key(|a| a.to_ascii_lowercase());
    ordered.extend(found);
    if ordered.is_empty() {
        ordered.push("DejaVu Sans Mono".into());
        ordered.push("monospace".into());
    }
    ordered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_and_bool_parsing() {
        let m = parse_ini("[General]\ncolorScheme=3\ncursorBlink=false\nbackground=blurred\n");
        assert_eq!(m.get("colorScheme").map(String::as_str), Some("3"));
        assert_eq!(m.get("background").map(String::as_str), Some("blurred"));
        assert!(parse_bool(m.get("cursorBlink"), true) == false);
        assert!(parse_bool(m.get("missing"), true));
    }

    #[test]
    fn monospace_fonts_has_entries() {
        let fonts = monospace_fonts();
        assert!(!fonts.is_empty());
        assert!(fonts.iter().all(|f| !f.is_empty()));
    }
}
