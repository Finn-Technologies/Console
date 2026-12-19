//! Persistent terminal preferences (`~/.config/finn/finn-terminal.conf`).

use std::{collections::HashMap, fs, path::{Path, PathBuf}};
use crate::theme;

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub config_version: i32,
    pub color_scheme: i32,
    pub font_family: String,
    pub font_size: i32,
    pub cursor_blink: bool,
    pub copy_on_select: bool,
    pub scrollback_limit: i32,
    pub paste_guard: bool,
    pub smart_predictions: bool,
    pub background: String,
    pub blur_background: bool,
    pub transparency: f64,
    pub tab_position: String,
    pub tab_show_icons: bool,
    pub tab_icon: String,
    pub show_status_bar: bool,
    pub status_cpu: bool,
    pub status_ram: bool,
    pub status_disk: bool,
    pub status_gpu: bool,
    pub status_clock: bool,
    pub status_load: bool,
    pub status_cmd: bool,
    pub close_confirm: bool,
    pub fetch_banner: bool,
    pub fetch_extended: bool,
    pub fetch_rain: i32,
    pub hacker_rain: bool,
    pub hacker_scanlines: bool,
    pub hacker_vignette: bool,
    pub hacker_wanderband: bool,
    pub hacker_glitch: bool,
    pub hacker_cursor_glow: bool,
    pub search_case_sensitive: bool,
    pub broadcast: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            config_version: 2,
            color_scheme: 0,
            font_family: String::new(),
            font_size: 13,
            cursor_blink: true,
            copy_on_select: true,
            scrollback_limit: 5000,
            paste_guard: true,
            smart_predictions: true,
            background: "blurred".into(),
            blur_background: true,
            transparency: 18.0,
            tab_position: "horizontal".into(),
            tab_show_icons: true,
            tab_icon: "terminal".into(),
            show_status_bar: true,
            status_cpu: true,
            status_ram: true,
            status_disk: true,
            status_gpu: true,
            status_clock: true,
            status_load: true,
            status_cmd: true,
            close_confirm: true,
            fetch_banner: true,
            fetch_extended: false,
            fetch_rain: 0,
            hacker_rain: true,
            hacker_scanlines: true,
            hacker_vignette: true,
            hacker_wanderband: true,
            hacker_glitch: false,
            hacker_cursor_glow: true,
            search_case_sensitive: false,
            broadcast: false,
        }
    }
}

pub fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").filter(|p| !p.is_empty()).map(PathBuf::from)
        .unwrap_or_else(|| std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp")).join(".config"))
}
pub fn terminal_conf_path() -> PathBuf { config_home().join("finn/finn-terminal.conf") }
pub fn fetch_conf_path() -> PathBuf { config_home().join("finn/fetch.conf") }
pub fn agents_env_path() -> PathBuf { config_home().join("finn/agents.env") }
pub fn session_path() -> PathBuf { config_home().join("finn/terminal-session") }

fn parse_ini(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('[') { continue; }
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_owned(), v.trim().trim_matches('"').trim_matches('\'').to_owned());
        }
    }
    map
}
fn pb(v: Option<&String>, d: bool) -> bool {
    match v.map(|s| s.to_ascii_lowercase()) {
        Some(s) if matches!(s.as_str(), "true" | "1" | "yes" | "on") => true,
        Some(s) if matches!(s.as_str(), "false" | "0" | "no" | "off") => false,
        _ => d,
    }
}

impl Config {
    pub fn load() -> Self {
        let mut cfg = Self::default();
        if let Ok(text) = fs::read_to_string(terminal_conf_path()) {
            let m = parse_ini(&text);
            if let Some(v) = m.get("colorScheme").and_then(|s| s.parse::<i32>().ok()) { cfg.color_scheme = v; }
            if let Some(v) = m.get("fontFamily") { cfg.font_family = v.clone(); }
            if let Some(v) = m.get("fontSize").and_then(|s| s.parse::<i32>().ok()) { cfg.font_size = v.clamp(10, 28); }
            cfg.cursor_blink = pb(m.get("cursorBlink"), cfg.cursor_blink);
            cfg.copy_on_select = pb(m.get("copyOnSelect"), cfg.copy_on_select);
            if let Some(v) = m.get("scrollbackLimit").and_then(|s| s.parse::<i32>().ok()) { cfg.scrollback_limit = v.clamp(500, 50_000); }
            cfg.paste_guard = pb(m.get("pasteGuard"), cfg.paste_guard);
            cfg.smart_predictions = pb(m.get("smartPredictions"), cfg.smart_predictions);
            if let Some(v) = m.get("background").or_else(|| m.get("terminalBackground")) {
                cfg.background = if v.eq_ignore_ascii_case("blurred") { "blurred".into() } else { "black".into() };
            }
            cfg.blur_background = pb(m.get("blurBackground"), cfg.blur_background);
            if let Some(v) = m.get("transparency").and_then(|s| s.parse::<f64>().ok()) {
                cfg.transparency = if v > 0.0 && v <= 1.0 { v * 100.0 } else { v }.clamp(0.0, 100.0);
            }
            if let Some(v) = m.get("tabPosition") {
                cfg.tab_position = if v.eq_ignore_ascii_case("vertical") { "vertical".into() } else { "horizontal".into() };
            }
            cfg.tab_show_icons = pb(m.get("tabShowIcons"), cfg.tab_show_icons);
            if let Some(v) = m.get("tabIcon") { cfg.tab_icon = crate::render::normalize_tab_icon(v); }
            cfg.show_status_bar = pb(m.get("showStatusBar"), cfg.show_status_bar);
            for (key, field) in [
                ("statusCpu", &mut cfg.status_cpu), ("statusRam", &mut cfg.status_ram),
                ("statusDisk", &mut cfg.status_disk), ("statusGpu", &mut cfg.status_gpu),
                ("statusClock", &mut cfg.status_clock), ("statusLoad", &mut cfg.status_load),
                ("statusCmd", &mut cfg.status_cmd),
            ] { *field = pb(m.get(key), *field); }
            cfg.close_confirm = pb(m.get("closeConfirm"), cfg.close_confirm);
            cfg.fetch_banner = pb(m.get("fetchBanner"), cfg.fetch_banner);
            cfg.fetch_extended = pb(m.get("fetchExtended"), cfg.fetch_extended);
            cfg.hacker_rain = pb(m.get("hackerRain"), cfg.hacker_rain);
            cfg.hacker_scanlines = pb(m.get("hackerScanlines"), cfg.hacker_scanlines);
            cfg.hacker_vignette = pb(m.get("hackerVignette"), cfg.hacker_vignette);
            cfg.hacker_wanderband = pb(m.get("hackerWanderband"), cfg.hacker_wanderband);
            cfg.hacker_glitch = pb(m.get("hackerGlitch"), cfg.hacker_glitch);
            cfg.hacker_cursor_glow = pb(m.get("hackerCursorGlow"), cfg.hacker_cursor_glow);
            cfg.search_case_sensitive = pb(m.get("searchCaseSensitive"), cfg.search_case_sensitive);
            cfg.broadcast = pb(m.get("broadcast"), cfg.broadcast);
        }
        if let Ok(text) = fs::read_to_string(fetch_conf_path()) {
            let m = parse_ini(&text);
            if let Some(v) = m.get("rain").and_then(|s| s.parse::<i32>().ok()) { cfg.fetch_rain = v.clamp(0, 2); }
        }
        if fs::read_to_string(terminal_conf_path()).is_ok() {
            if let Ok(text) = fs::read_to_string(terminal_conf_path()) {
                let m = parse_ini(&text);
                if !m.contains_key("configVersion") {
                    cfg.config_version = 2;
                    cfg.background = "blurred".into();
                    cfg.blur_background = true;
                    cfg.transparency = 18.0;
                    cfg.hacker_rain = true;
                    cfg.hacker_scanlines = true;
                    cfg.hacker_vignette = true;
                    cfg.hacker_wanderband = true;
                    cfg.hacker_glitch = false;
                    cfg.hacker_cursor_glow = true;
                } else if let Some(v) = m.get("configVersion").and_then(|s| s.parse::<i32>().ok()) {
                    cfg.config_version = v;
                }
            }
        }
        cfg.tab_icon = crate::render::normalize_tab_icon(&cfg.tab_icon);
        let schemes = theme::scheme_names();
        if cfg.color_scheme < 0 || cfg.color_scheme as usize >= schemes.len() { cfg.color_scheme = 0; }
        cfg
    }
    pub fn save(&self) {
        let mut out = String::new();
        out.push_str(&format!("configVersion={}\n", 2));
        out.push_str(&format!("colorScheme={}\n", self.color_scheme));
        out.push_str(&format!("fontFamily={}\n", self.font_family));
        out.push_str(&format!("fontSize={}\n", self.font_size));
        out.push_str(&format!("cursorBlink={}\n", self.cursor_blink));
        out.push_str(&format!("copyOnSelect={}\n", self.copy_on_select));
        out.push_str(&format!("scrollbackLimit={}\n", self.scrollback_limit));
        out.push_str(&format!("pasteGuard={}\n", self.paste_guard));
        out.push_str(&format!("smartPredictions={}\n", self.smart_predictions));
        out.push_str(&format!("background={}\n", self.background));
        out.push_str(&format!("blurBackground={}\n", self.blur_background));
        out.push_str(&format!("transparency={:.0}\n", self.transparency));
        out.push_str(&format!("tabPosition={}\n", self.tab_position));
        out.push_str(&format!("tabShowIcons={}\n", self.tab_show_icons));
        out.push_str(&format!("tabIcon={}\n", self.tab_icon));
        out.push_str(&format!("showStatusBar={}\n", self.show_status_bar));
        out.push_str(&format!("statusCpu={}\nstatusRam={}\nstatusDisk={}\nstatusGpu={}\nstatusClock={}\nstatusLoad={}\nstatusCmd={}\n",
            self.status_cpu, self.status_ram, self.status_disk, self.status_gpu, self.status_clock, self.status_load, self.status_cmd));
        out.push_str(&format!("closeConfirm={}\n", self.close_confirm));
        out.push_str(&format!("fetchBanner={}\n", self.fetch_banner));
        out.push_str(&format!("fetchExtended={}\n", self.fetch_extended));
        out.push_str(&format!("hackerRain={}\n", self.hacker_rain));
        out.push_str(&format!("hackerScanlines={}\n", self.hacker_scanlines));
        out.push_str(&format!("hackerVignette={}\n", self.hacker_vignette));
        out.push_str(&format!("hackerWanderband={}\n", self.hacker_wanderband));
        out.push_str(&format!("hackerGlitch={}\n", self.hacker_glitch));
        out.push_str(&format!("hackerCursorGlow={}\n", self.hacker_cursor_glow));
        out.push_str(&format!("searchCaseSensitive={}\n", self.search_case_sensitive));
        out.push_str(&format!("broadcast={}\n", self.broadcast));
        write_atomic(&terminal_conf_path(), &out);
        write_atomic(&fetch_conf_path(), &format!("banner=0\nrain={}\n", self.fetch_rain));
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
    if let Some(parent) = path.parent() { let _ = fs::create_dir_all(parent); }
    let tmp = path.with_extension("tmp");
    if fs::write(&tmp, content).is_ok() { let _ = fs::rename(&tmp, path); }
}

pub fn monospace_fonts() -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    if let Ok(output) = std::process::Command::new("fc-list").args([":spacing=mono", "family"]).output() {
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            for fam in line.split(',') {
                let fam = fam.trim();
                if fam.is_empty() || fam.eq_ignore_ascii_case("monospace") { continue; }
                if fam.contains("Emoji") || fam.contains("Symbols") || fam.contains("Icons") || fam.contains("Color") { continue; }
                if !found.iter().any(|f| f.eq_ignore_ascii_case(fam)) { found.push(fam.to_owned()); }
            }
        }
    }
    let preferred = ["JetBrains Mono", "Noto Sans Mono", "DejaVu Sans Mono", "Fira Code", "Liberation Mono", "Cascadia Mono"];
    let mut ordered = Vec::new();
    for p in preferred {
        if let Some(pos) = found.iter().position(|f| f.eq_ignore_ascii_case(p)) { ordered.push(found.remove(pos)); }
    }
    found.sort_by_key(|a| a.to_ascii_lowercase());
    ordered.extend(found);
    if ordered.is_empty() { ordered.push("DejaVu Sans Mono".into()); }
    ordered
}

pub fn preferred_mono_font() -> String {
    let fonts = monospace_fonts();
    for want in ["JetBrains Mono", "Noto Sans Mono", "DejaVu Sans Mono"] {
        if let Some(f) = fonts.iter().find(|f| f.eq_ignore_ascii_case(want)) { return f.clone(); }
    }
    fonts.first().cloned().unwrap_or_else(|| "DejaVu Sans Mono".into())
}

pub fn ui_font_family(weight: u16) -> &'static str {
    // Fixel Display is the FinnOS product typeface; variants are separate families.
    match weight {
        700.. => "Fixel Display Bold",
        600 => "Fixel Display SemiBold",
        500 => "Fixel Display Medium",
        _ => "Fixel Display",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ini_and_bool_parsing() {
        let m = parse_ini("[General]\ncolorScheme=3\ncursorBlink=false\nbackground=blurred\n");
        assert_eq!(m.get("colorScheme").map(String::as_str), Some("3"));
        assert!(pb(m.get("cursorBlink"), true) == false);
        assert!(pb(m.get("missing"), true));
    }
    #[test]
    fn monospace_fonts_has_entries() {
        let fonts = monospace_fonts();
        assert!(!fonts.is_empty());
    }
    #[test]
    fn defaults_use_glass_and_vector_tab_icons() {
        let cfg = Config::default();
        assert_eq!(cfg.config_version, 2);
        assert_eq!(cfg.background, "blurred");
        assert!(cfg.blur_background);
        assert_eq!(cfg.transparency, 18.0);
        assert_eq!(cfg.tab_icon, "terminal");
        assert!(cfg.hacker_scanlines);
    }
    #[test]
    fn legacy_emoji_tab_icons_normalize() {
        assert_eq!(crate::render::normalize_tab_icon("🚀"), "rocket");
        assert_eq!(crate::render::normalize_tab_icon("🐍"), "code");
        assert_eq!(crate::render::normalize_tab_icon("database"), "database");
    }
}
