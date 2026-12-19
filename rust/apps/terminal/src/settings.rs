//! Separate light Settings window matching the v6 Settings frames.

use std::{cell::{Cell, RefCell}, collections::{HashMap, HashSet}, fs, os::unix::fs::PermissionsExt, rc::{Rc, Weak}, time::Instant};

use finn_ui::glass::rounded_rect_path;
use gtk::{cairo, gdk, glib, prelude::*};

use crate::{
    config::{self, Config},
    render::{brand_mark, draw_icon, draw_tab_icon, fill_round, stroke_round, text_mono, text_ui, text_mono_vcenter, text_ui_vcenter, ui_width, mono_width},
    state::AppState,
    theme::Rgb,
};

const INK: u32 = 0x0F141A;
const DIM: u32 = 0x525866;
const MUTE: u32 = 0x868E9B;
const ACCENT: u32 = 0x007BFF;

#[derive(Clone)]
struct Provider {
    name: String,
    env: String,
    note: String,
    letter: String,
}

pub struct SettingsWindow {
    pub window: gtk::Window,
    area: gtk::DrawingArea,
    app: Weak<RefCell<AppState>>,
    page: Cell<usize>,
    search: RefCell<String>,
    search_focus: Cell<bool>,
    key_focus: RefCell<Option<usize>>,
    key_values: RefCell<HashMap<String, String>>,
    reveal: RefCell<HashSet<String>>,
    provider_modal: Cell<bool>,
    provider_query: RefCell<String>,
    providers: RefCell<Vec<Provider>>,
    toggle_anim: Rc<RefCell<HashMap<&'static str, (f64, f64, Instant)>>>,
    anim_running: Rc<Cell<bool>>,
}

pub fn open_settings(app: &Rc<RefCell<AppState>>) {
    if let Some(w) = app.borrow().settings_window.clone() {
        w.window.present();
        return;
    }
    let glass = finn_ui::glass::GlassWindow::new("Terminal settings", 1120, 740, 18.0);
    glass.set_tint_alpha(0.96);
    let area = gtk::DrawingArea::new();
    area.set_size_request(1120, 740);
    area.set_can_focus(true);
    area.add_events(gdk::EventMask::BUTTON_PRESS_MASK | gdk::EventMask::BUTTON_RELEASE_MASK
        | gdk::EventMask::POINTER_MOTION_MASK | gdk::EventMask::KEY_PRESS_MASK);
    glass.set_child(&area);
    glass.show_all();

    let providers = vec![
        Provider { name: "Anthropic".into(), env: "ANTHROPIC_API_KEY".into(), note: "Stored locally · chmod 600 · never uploaded".into(), letter: "A".into() },
        Provider { name: "OpenAI".into(), env: "OPENAI_API_KEY".into(), note: "Used by agents that call OpenAI models.".into(), letter: "O".into() },
    ];
    let mut key_values = HashMap::new();
    if let Ok(text) = fs::read_to_string(config::agents_env_path()) {
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('=') {
                key_values.insert(k.trim().to_owned(), v.trim().to_owned());
            }
        }
    }
    let win = Rc::new(SettingsWindow {
        window: glass.window().clone(),
        area: area.clone(),
        app: Rc::downgrade(app),
        page: Cell::new(0),
        search: RefCell::new(String::new()),
        search_focus: Cell::new(false),
        key_focus: RefCell::new(None),
        key_values: RefCell::new(key_values),
        reveal: RefCell::new(HashSet::new()),
        provider_modal: Cell::new(false),
        provider_query: RefCell::new(String::new()),
        providers: RefCell::new(providers),
        toggle_anim: Rc::new(RefCell::new(HashMap::new())),
        anim_running: Rc::new(Cell::new(false)),
    });
    app.borrow_mut().settings_window = Some(win.clone());
    setup_window(&win);
    area.grab_focus();
    win.queue_draw();
}

impl SettingsWindow {
    pub fn queue_draw(&self) { self.area.queue_draw(); }
    fn toggle_progress(&self, id: &'static str, on: bool) -> f64 {
        let map = self.toggle_anim.borrow();
        if let Some((from, to, started)) = map.get(id).copied() {
            let t = (started.elapsed().as_secs_f64() / 0.16).clamp(0.0, 1.0);
            let e = 1.0 - (1.0 - t) * (1.0 - t);
            from + (to - from) * e
        } else if on { 1.0 } else { 0.0 }
    }
    fn animate_toggle(&self, id: &'static str, from: bool, to: bool) {
        self.toggle_anim.borrow_mut().insert(id, (if from { 1.0 } else { 0.0 }, if to { 1.0 } else { 0.0 }, Instant::now()));
        if self.anim_running.replace(true) { return; }
        let area = self.area.clone();
        let anim = self.toggle_anim.clone();
        let running = self.anim_running.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
            let now = Instant::now();
            { anim.borrow_mut().retain(|_, (_, _, start)| now.duration_since(*start).as_secs_f64() < 0.18); }
            area.queue_draw();
            if anim.borrow().is_empty() {
                running.set(false);
                glib::ControlFlow::Break
            } else { glib::ControlFlow::Continue }
        });
    }
    fn app(&self) -> Option<Rc<RefCell<AppState>>> { self.app.upgrade() }
    fn close(&self) {
        if let Some(a) = self.app() {
            let same = a.borrow().settings_window.as_ref().map(|w| std::ptr::eq(w.as_ref(), self)).unwrap_or(false);
            if same { a.borrow_mut().settings_window = None; }
        }
        self.window.close();
    }
    fn save_keys(&self) {
        let mut keys: Vec<(String, String)> = self.key_values.borrow().iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        keys.sort();
        let text: String = keys.into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| format!("{k}={v}\n")).collect();
        let path = config::agents_env_path();
        if let Some(parent) = path.parent() { let _ = fs::create_dir_all(parent); }
        if fs::write(&path, text).is_ok() {
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        }
    }
}

fn setup_window(win: &Rc<SettingsWindow>) {
    {
        let w = win.clone();
        win.area.connect_draw(move |a, cr| {
            let (ww, hh) = (f64::from(a.allocated_width()), f64::from(a.allocated_height()));
            draw_settings(cr, &w, ww, hh);
            glib::Propagation::Proceed
        });
    }
    {
        let w = win.clone();
        win.area.connect_button_press_event(move |a, ev| {
            let width = f64::from(a.allocated_width());
            let height = f64::from(a.allocated_height());
            let (x, y) = ev.position();
            let button = ev.button();
            if button != 1 {
                return glib::Propagation::Stop;
            }
            if w.provider_modal.get() {
                handle_provider_modal_click(&w, width, height, x, y);
                return glib::Propagation::Stop;
            }
            // Window controls
            let (cx, cy, cw, ch) = (1004.0, 14.0, 100.0, 32.0);
            if x >= cx && x <= cx + cw && y >= cy && y <= cy + ch {
                let third = (x - cx) / (cw / 3.0);
                if third < 1.0 { w.window.iconify(); }
                else if third < 2.0 { if w.window.is_maximized() { w.window.unmaximize(); } else { w.window.maximize(); } }
                else { w.close(); }
                return glib::Propagation::Stop;
            }
            // Sidebar search
            if x >= 16.0 && x <= 236.0 && y >= 64.0 && y <= 98.0 {
                w.search_focus.set(true);
                *w.key_focus.borrow_mut() = None;
                a.grab_focus(); w.queue_draw();
                return glib::Propagation::Stop;
            }
            w.search_focus.set(false);
            // Nav items
            if x >= 12.0 && x <= 240.0 {
                let mut nav_y = 136.0;
                for i in 0..7 {
                    if y >= nav_y && y <= nav_y + 36.0 {
                        w.page.set(i);
                        *w.key_focus.borrow_mut() = None;
                        w.queue_draw();
                        return glib::Propagation::Stop;
                    }
                    nav_y += 38.0;
                }
            }
            if y < 48.0 && x > 252.0 {
                let (rx, ry) = ev.root();
                w.window.begin_move_drag(1, rx as i32, ry as i32, ev.time());
                return glib::Propagation::Stop;
            }
            handle_page_click(&w, width, height, x, y);
            glib::Propagation::Stop
        });
    }
    {
        let w = win.clone();
        win.area.connect_key_press_event(move |_, ev| {
            use gdk::keys::constants as k;
            let key = ev.keyval();
            if w.provider_modal.get() {
                if key == k::Escape { w.provider_modal.set(false); w.provider_query.borrow_mut().clear(); w.queue_draw(); return glib::Propagation::Stop; }
                if key == k::BackSpace { w.provider_query.borrow_mut().pop(); w.queue_draw(); return glib::Propagation::Stop; }
                if key == k::Return || key == k::KP_Enter {
                    let q = w.provider_query.borrow().trim().to_lowercase();
                    let list = filtered_providers(&w, &q);
                    if let Some(first) = list.first() { add_provider(&w, first); }
                    return glib::Propagation::Stop;
                }
                if let Some(ch) = key.to_unicode() {
                    if !ch.is_control() { w.provider_query.borrow_mut().push(ch); w.queue_draw(); return glib::Propagation::Stop; }
                }
                return glib::Propagation::Stop;
            }
            if w.search_focus.get() {
                if key == k::Escape { w.search_focus.set(false); w.queue_draw(); return glib::Propagation::Stop; }
                if key == k::BackSpace { w.search.borrow_mut().pop(); w.queue_draw(); return glib::Propagation::Stop; }
                if let Some(ch) = key.to_unicode() {
                    if !ch.is_control() { w.search.borrow_mut().push(ch); w.queue_draw(); return glib::Propagation::Stop; }
                }
                return glib::Propagation::Stop;
            }
            if let Some(idx) = *w.key_focus.borrow() {
                let env = provider_env_at(&w, idx);
                if key == k::Escape || key == k::Return || key == k::KP_Enter {
                    if key != k::Escape { w.save_keys(); }
                    *w.key_focus.borrow_mut() = None;
                    w.queue_draw();
                    return glib::Propagation::Stop;
                }
                if key == k::BackSpace {
                    if let Some(v) = w.key_values.borrow_mut().get_mut(&env) { v.pop(); }
                    w.queue_draw();
                    return glib::Propagation::Stop;
                }
                if let Some(ch) = key.to_unicode() {
                    if !ch.is_control() {
                        w.key_values.borrow_mut().entry(env.clone()).or_default().push(ch);
                        w.queue_draw();
                        return glib::Propagation::Stop;
                    }
                }
                return glib::Propagation::Stop;
            }
            if key == k::Escape { w.close(); return glib::Propagation::Stop; }
            glib::Propagation::Proceed
        });
    }
    let weak = Rc::downgrade(win);
    win.window.connect_destroy(move |_| {
        if let Some(w) = weak.upgrade() {
            if let Some(a) = w.app() {
                let same = a.borrow().settings_window.as_ref().map(|x| std::ptr::eq(x.as_ref(), w.as_ref())).unwrap_or(false);
                if same { a.borrow_mut().settings_window = None; }
            }
        }
    });
}

fn dark(hex: u32) -> Rgb { Rgb::hex(hex) }

fn card(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64) {
    fill_round(cr, x, y, w, h, 12.0, dark(0xFFFFFF), 1.0);
    stroke_round(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, 12.0, dark(0x0F141A), 0.06, 1.0);
}
fn divider(cr: &cairo::Context, x: f64, y: f64, w: f64) {
    fill_round(cr, x, y, w, 1.0, 0.0, dark(0x0F141A), 0.05);
}
fn label_detail(cr: &cairo::Context, x: f64, y: f64, label: &str, detail: &str) {
    text_ui(cr, x, y, label, 13.5, 500, dark(INK), 1.0, "left");
    text_ui(cr, x, y + 20.0, detail, 11.5, 400, dark(DIM), 1.0, "left");
}
fn row_label(cr: &cairo::Context, x: f64, cy: f64, label: &str, detail: &str) {
    text_ui_vcenter(cr, x, cy - 8.5, label, 13.5, 500, dark(INK), 1.0, "left");
    text_ui_vcenter(cr, x, cy + 11.0, detail, 11.5, 400, dark(DIM), 1.0, "left");
}
fn toggle_light(cr: &cairo::Context, x: f64, y: f64, progress: f64) {
    let t = progress.clamp(0.0, 1.0);
    let track = dark(0xD5DAE3).mix(dark(ACCENT), t);
    fill_round(cr, x, y, 38.0, 22.0, 11.0, track, 1.0);
    let kx = x + 3.0 + 14.0 * t;
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.10 * (1.0 - t) + 0.04);
    cr.arc(kx + 9.0, y + 11.6, 9.0, 0.0, std::f64::consts::TAU);
    let _ = cr.fill(); cr.new_path();
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.arc(kx + 9.0, y + 11.0, 9.0, 0.0, std::f64::consts::TAU);
    let _ = cr.fill(); cr.new_path();
}

fn draw_toggle(w: &SettingsWindow, cr: &cairo::Context, x: f64, y: f64, id: &'static str, on: bool) {
    toggle_light(cr, x, y, w.toggle_progress(id, on));
}
fn button_light(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, label: &str, primary: bool, enabled: bool) {
    if primary {
        fill_round(cr, x, y, w, h, 9.0, dark(if enabled { ACCENT } else { 0x9AA3B2 }), 1.0);
        text_ui_vcenter(cr, x + w * 0.5, y + h * 0.5, label, 12.5, 500, dark(0xFFFFFF), 1.0, "center");
    } else {
        fill_round(cr, x, y, w, h, 9.0, dark(0xF4F6FA), 1.0);
        stroke_round(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, 9.0, dark(0x0F141A), 0.08, 1.0);
        text_ui_vcenter(cr, x + w * 0.5, y + h * 0.5, label, 12.5, 500, dark(INK), 1.0, "center");
    }
}
fn segmented_light(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, labels: &[&str], active: usize) {
    fill_round(cr, x, y, w, h, 9.0, dark(0xEEF1F5), 1.0);
    let n = labels.len().max(1);
    let sw = (w - 4.0 - (n as f64 - 1.0) * 2.0) / n as f64;
    for (i, label) in labels.iter().enumerate() {
        let sx = x + 2.0 + i as f64 * (sw + 2.0);
        let sel = i == active;
        if sel {
            fill_round(cr, sx, y + 2.0, sw, h - 4.0, 7.0, dark(0xFFFFFF), 1.0);
            stroke_round(cr, sx + 0.5, y + 2.5, sw - 1.0, h - 5.0, 7.0, dark(0x0F141A), 0.07, 1.0);
        }
        text_ui_vcenter(cr, sx + sw * 0.5, y + h * 0.5, label, 12.0, 500, if sel { dark(INK) } else { dark(DIM) }, 1.0, "center");
    }
}
fn page_title(cr: &cairo::Context, title: &str, subtitle: &str) {
    text_ui_vcenter(cr, 284.0, 34.0, title, 26.0, 600, dark(INK), 1.0, "left");
    text_ui_vcenter(cr, 284.0, 65.0, subtitle, 12.5, 400, dark(DIM), 1.0, "left");
}
fn footnote(cr: &cairo::Context, y: f64, text: &str) {
    fill_round(cr, 284.0, y, 808.0, 34.0, 10.0, dark(0xFFFFFF), 0.68);
    stroke_round(cr, 284.5, y + 0.5, 807.0, 33.0, 10.0, dark(0x0F141A), 0.05, 1.0);
    draw_icon(cr, "info", 296.0, y + 10.0, 14.0, dark(MUTE), 0.95);
    text_ui_vcenter(cr, 318.0, y + 17.0, text, 11.5, 400, dark(DIM), 1.0, "left");
}

fn draw_settings(cr: &cairo::Context, w: &SettingsWindow, width: f64, height: f64) {
    let Some(app_rc) = w.app() else { return };
    let s = app_rc.borrow();
    cr.save().ok();
    rounded_rect_path(cr, 0.0, 0.0, width, height, 18.0);
    cr.clip();
    fill_round(cr, 0.0, 0.0, width, height, 0.0, dark(0xF4F4F6), 1.0);
    // Sidebar glass
    let (r, g, b) = dark(0xFFFFFF).f();
    let grad = cairo::LinearGradient::new(0.0, 0.0, 0.0, height);
    grad.add_color_stop_rgba(0.0, r, g, b, 0.68);
    grad.add_color_stop_rgba(1.0, r, g, b, 0.42);
    let _ = cr.set_source(&grad);
    cr.rectangle(0.0, 0.0, 252.0, height);
    let _ = cr.fill(); cr.new_path();
    fill_round(cr, 251.0, 0.0, 1.0, height, 0.0, dark(0x0F141A), 0.10);
    let chrome = render_chrome();
    brand_mark(cr, 18.0, 20.0, 22.0, &chrome, 1.0);
    text_ui_vcenter(cr, 50.0, 31.0, "Terminal settings", 15.0, 600, dark(INK), 1.0, "left");
    // search
    fill_round(cr, 16.0, 64.0, 220.0, 34.0, 10.0, dark(0xFFFFFF), if w.search_focus.get() { 0.92 } else { 0.72 });
    stroke_round(cr, 16.5, 64.5, 219.0, 33.0, 10.0, if w.search_focus.get() { dark(ACCENT) } else { dark(0x0F141A) }, if w.search_focus.get() { 0.8 } else { 0.08 }, 1.0);
    draw_icon(cr, "search", 26.0, 74.0, 14.0, dark(DIM), 0.9);
    let sq = w.search.borrow();
    let shown = if sq.is_empty() { "Search settings" } else { sq.as_str() };
    text_ui_vcenter(cr, 48.0, 81.0, shown, 12.5, 400, if sq.is_empty() { dark(MUTE) } else { dark(INK) }, 1.0, "left");
    text_mono_vcenter(cr, "JetBrains Mono", 226.0, 81.0, "Ctrl+,", 10.0, 400, dark(MUTE), 0.9, "right");
    text_ui_vcenter(cr, 18.0, 122.0, "TERMINAL", 10.5, 600, dark(0x6B7280), 1.0, "left");
    let navs = [
        (0, "Appearance", "palette"), (1, "Tabs", "panel-left"), (2, "Status bar", "activity"),
        (3, "API Keys", "key-round"), (4, "Fetch", "monitor"), (5, "Behaviour", "sliders-horizontal"),
        (6, "Configuration", "file-text"),
    ];
    for (i, label, icon) in navs {
        let y = 136.0 + i as f64 * 38.0;
        let active = w.page.get() == i;
        if active {
            fill_round(cr, 12.0, y, 228.0, 36.0, 10.0, dark(0xDCEBFF), 1.0);
            stroke_round(cr, 12.5, y + 0.5, 227.0, 35.0, 10.0, dark(ACCENT), 0.20, 1.0);
        }
        draw_icon(cr, icon, 22.0, y + 10.0, 16.0, if active { dark(ACCENT) } else { dark(0x525866) }, 0.95);
        text_ui_vcenter(cr, 48.0, y + 18.0, label, 13.5, if active { 600 } else { 500 }, if active { dark(ACCENT) } else { dark(0x2F3644) }, 1.0, "left");
    }
    // version card
    fill_round(cr, 12.0, 624.0, 228.0, 100.0, 12.0, dark(0xFFFFFF), 0.65);
    stroke_round(cr, 12.5, 624.5, 227.0, 99.0, 12.0, dark(0xFFFFFF), 0.85, 1.0);
    text_ui_vcenter(cr, 28.0, 646.0, "FinnOS Terminal", 12.5, 600, dark(INK), 1.0, "left");
    text_ui_vcenter(cr, 28.0, 666.0, "1.1.0 · Beta build 2026.12", 11.0, 400, dark(DIM), 1.0, "left");
    fill_round(cr, 168.0, 636.0, 56.0, 24.0, 8.0, dark(0xFFFFFF), 1.0);
    stroke_round(cr, 168.5, 636.5, 55.0, 23.0, 8.0, dark(0x0F141A), 0.08, 1.0);
    text_ui_vcenter(cr, 196.0, 648.0, "Update", 11.0, 500, dark(INK), 1.0, "center");
    cr.set_source_rgb(0x16 as f64 / 255.0, 0xA3 as f64 / 255.0, 0x4A as f64 / 255.0);
    cr.arc(31.0, 690.0, 3.0, 0.0, std::f64::consts::TAU); let _ = cr.fill(); cr.new_path();
    text_mono_vcenter(cr, "JetBrains Mono", 40.0, 690.0, "Saved automatically", 11.0, 400, dark(DIM), 1.0, "left");

    // Page headers
    let titles = [
        ("Appearance", "Typography, window glass and terminal background"),
        ("Tabs", "Tab bar, icons and session restore"),
        ("Status bar", "Glanceable system telemetry in the bottom bar"),
        ("API Keys", "Keys for local agent tools · stored in agents.env (0600)"),
        ("Fetch", "System banner, extended report and Hacker rain"),
        ("Behaviour", "Cursor, clipboard, suggestions and scrollback"),
        ("Configuration", "Config file and keyboard shortcuts"),
    ];
    let (title, subtitle) = titles[w.page.get().min(titles.len() - 1)];
    page_title(cr, title, subtitle);
    // Autosave chip
    fill_round(cr, 776.0, 20.0, 216.0, 28.0, 9.0, dark(0xFFFFFF), 0.70);
    stroke_round(cr, 776.5, 20.5, 215.0, 27.0, 9.0, dark(0x0F141A), 0.05, 1.0);
    cr.set_source_rgb(0x16 as f64 / 255.0, 0xA3 as f64 / 255.0, 0x4A as f64 / 255.0);
    cr.arc(789.0, 34.0, 3.0, 0.0, std::f64::consts::TAU); let _ = cr.fill(); cr.new_path();
    text_mono_vcenter(cr, "JetBrains Mono", 799.0, 34.0, "Saved · finn-terminal.conf", 11.0, 500, dark(DIM), 1.0, "left");
    // Window controls
    fill_round(cr, 1004.0, 14.0, 100.0, 32.0, 11.0, dark(0xFFFFFF), 0.72);
    stroke_round(cr, 1004.5, 14.5, 99.0, 31.0, 11.0, dark(0xFFFFFF), 0.88, 1.0);
    draw_icon(cr, "minus", 1016.5, 22.5, 15.0, dark(0x161B23), 0.95);
    draw_icon(cr, "maximize-2", 1044.5, 22.5, 15.0, dark(0x161B23), 0.95);
    draw_icon(cr, "x", 1072.5, 22.5, 15.0, dark(0x161B23), 0.95);

    match w.page.get() {
        0 => draw_page_appearance(cr, w, &s),
        1 => draw_page_tabs(cr, w, &s),
        2 => draw_page_status(cr, w, &s),
        3 => draw_page_api(cr, w, &s),
        4 => draw_page_fetch(cr, w, &s),
        5 => draw_page_behaviour(cr, w, &s),
        _ => draw_page_configuration(cr, w, &s),
    }
    if w.provider_modal.get() { draw_provider_modal(cr, w, width, height); }
    cr.restore().ok();
}

fn render_chrome() -> crate::theme::Chrome {
    let schemes = crate::theme::load_schemes();
    schemes.first().unwrap().chrome.clone()
}

fn scheme_desc(name: &str) -> &'static str {
    match name {
        "FinnOS" => "deep navy with blue accent",
        "Dracula" => "muted purple night palette",
        "Nord" => "arctic blue-grey palette",
        "Gruvbox Dark" => "warm retro palette",
        "Tokyo Night" => "neon city night palette",
        "Solarized Light" => "warm light paper palette",
        "Hacker" => "phosphor green on near-black",
        _ => "custom terminal palette",
    }
}

fn draw_page_appearance(cr: &cairo::Context, w: &SettingsWindow, s: &AppState) {
    let sch = s.current_scheme();
    let c = &sch.chrome;
    let _ = c;
    card(cr, 284.0, 92.0, 808.0, 136.0);
    row_label(cr, 304.0, 126.0, "Colour scheme", &format!("{} · {}", sch.name, scheme_desc(&sch.name)));
    for (i, col) in sch.palette.iter().take(8).enumerate() {
        fill_round(cr, 882.0 + i as f64 * 12.0, 119.0, 8.0, 14.0, 3.0, *col, 1.0);
    }
    button_light(cr, 980.0, 111.0, 92.0, 30.0, "Change…", false, true);
    divider(cr, 304.0, 160.0, 768.0);
    row_label(cr, 304.0, 194.0, "Appearance panel", "Font, transparency, blur and effects");
    button_light(cr, 996.0, 179.0, 76.0, 30.0, "Open", false, true);

    card(cr, 284.0, 240.0, 808.0, 72.0);
    row_label(cr, 304.0, 276.0, "Font size", "10–28 px · Ctrl + scroll");
    fill_round(cr, 960.0, 261.0, 112.0, 30.0, 9.0, dark(0xF4F6FA), 1.0);
    stroke_round(cr, 960.5, 261.5, 111.0, 29.0, 9.0, dark(0x0F141A), 0.08, 1.0);
    draw_icon(cr, "minus", 970.0, 269.5, 13.0, dark(DIM), 0.9);
    text_mono_vcenter(cr, "JetBrains Mono", 1016.0, 276.0, &format!("{} px", s.config.font_size), 12.5, 500, dark(INK), 1.0, "center");
    draw_icon(cr, "plus", 1049.0, 269.5, 13.0, dark(DIM), 0.9);

    card(cr, 284.0, 324.0, 808.0, 260.0);
    row_label(cr, 304.0, 352.0, "Blur background", "Blur the desktop behind the window");
    draw_toggle(w, cr, 1034.0, 341.0, "blur", s.config.blur_background);
    divider(cr, 304.0, 379.0, 768.0);
    row_label(cr, 304.0, 400.0, "Transparency", "0 % = opaque, 100 % = wallpaper only.");
    text_mono_vcenter(cr, "JetBrains Mono", 858.0, 400.0, &format!("{:.0}%", s.config.transparency), 12.0, 400, dark(DIM), 1.0, "left");
    fill_round(cr, 304.0, 434.0, 540.0, 8.0, 4.0, dark(0xDDE2EA), 1.0);
    let fw = 540.0 * (s.config.transparency / 100.0).clamp(0.0, 1.0);
    if fw > 0.0 { fill_round(cr, 304.0, 434.0, fw, 8.0, 4.0, dark(ACCENT), 1.0); }
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.arc(304.0 + fw, 438.0, 9.0, 0.0, std::f64::consts::TAU); let _ = cr.fill(); cr.new_path();
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.13); cr.set_line_width(1.0);
    cr.arc(304.0 + fw, 438.0, 9.0, 0.0, std::f64::consts::TAU); let _ = cr.stroke(); cr.new_path();
    divider(cr, 304.0, 471.0, 768.0);
    row_label(cr, 304.0, 499.0, "Cursor blink", "Blink the block cursor in the terminal");
    draw_toggle(w, cr, 1034.0, 488.0, "cursor_blink", s.config.cursor_blink);
    divider(cr, 304.0, 527.0, 768.0);
    row_label(cr, 304.0, 555.0, "Copy on select", "Copy the selection to the clipboard at once");
    draw_toggle(w, cr, 1034.0, 544.0, "copy_on_select", s.config.copy_on_select);

    card(cr, 284.0, 596.0, 808.0, 76.0);
    row_label(cr, 304.0, 634.0, "Terminal background", "Solid black for maximum contrast, or a soft blurred desktop tint behind the text.");
    segmented_light(cr, 918.0, 619.0, 154.0, 30.0, &["Black", "Blurred"], if s.config.background == "blurred" { 1 } else { 0 });
    footnote(cr, 686.0, "Changes apply live to every open tab and split pane.");
}

fn draw_page_tabs(cr: &cairo::Context, w: &SettingsWindow, s: &AppState) {
    card(cr, 284.0, 92.0, 808.0, 136.0);
    row_label(cr, 304.0, 126.0, "Vertical tab rail", "Tabs as a list on the left instead of the top");
    draw_toggle(w, cr, 1034.0, 115.0, "tab_vertical", s.config.tab_position == "vertical");
    divider(cr, 304.0, 160.0, 768.0);
    row_label(cr, 304.0, 194.0, "Show icons in tabs", "Symbol left of the tab title");
    draw_toggle(w, cr, 1034.0, 183.0, "tab_icons", s.config.tab_show_icons);
    card(cr, 284.0, 240.0, 808.0, 84.0);
    row_label(cr, 304.0, 282.0, "Symbol for the active tab", "Also with Ctrl+Shift+E or right-click on a tab");
    let icon = crate::render::normalize_tab_icon(&s.tab_icon(s.active_id));
    fill_round(cr, 894.0, 265.0, 34.0, 34.0, 10.0, dark(0xF4F6FA), 1.0);
    if icon != "none" { draw_tab_icon(cr, &icon, 903.0, 274.0, 16.0, dark(INK), 0.95); }
    else { text_ui_vcenter(cr, 911.0, 282.0, "—", 13.0, 500, dark(MUTE), 1.0, "center"); }
    button_light(cr, 980.0, 267.0, 92.0, 30.0, "Choose", false, true);
    fill_round(cr, 284.0, 336.0, 808.0, 96.0, 14.0, dark(0xF0F7FF), 1.0);
    stroke_round(cr, 284.5, 336.5, 807.0, 95.0, 14.0, dark(ACCENT), 0.12, 1.0);
    draw_icon(cr, "info", 304.0, 352.0, 18.0, dark(ACCENT), 0.9);
    text_ui(cr, 334.0, 352.0, "Sessions are remembered automatically", 13.5, 600, dark(0x123A66), 1.0, "left");
    let body1 = "Tabs, titles, symbols, working folders, the active tab and the split layout save every 5 seconds and on close.";
    let lines = wrap_help(cr, body1, 12.0, 400, 740.0);
    for (i, l) in lines.iter().enumerate() { text_ui(cr, 334.0, 376.0 + i as f64 * 16.0, l, 12.0, 400, dark(0x3C5675), 1.0, "left"); }
    card(cr, 284.0, 448.0, 808.0, 196.0);
    row_label(cr, 304.0, 478.0, "Saved session", "Restores on next launch · saved session");
    button_light(cr, 1000.0, 464.0, 72.0, 28.0, "Clear", false, true);
    let tabs: Vec<_> = s.tabs.clone();
    for (i, tab) in tabs.iter().take(3).enumerate() {
        let y = 516.0 + i as f64 * 36.0;
        let p = tab.borrow();
        if i % 2 == 1 { fill_round(cr, 304.0, y, 768.0, 34.0, 8.0, dark(0xF4F6FA), 0.75); }
        draw_tab_icon(cr, &s.tab_icon(p.id), 314.0, y + 10.0, 14.0, dark(INK), 0.85);
        text_mono_vcenter(cr, &s.font_family, 342.0, y + 17.0, &p.title, 12.5, 500, dark(INK), 1.0, "left");
        let state = if p.id == s.active_id { "active tab" } else if p.dead.get() { "finished" } else { "open" };
        text_ui_vcenter(cr, 964.0, y + 17.0, state, 10.5, 500, if p.id == s.active_id { dark(ACCENT) } else { dark(MUTE) }, 1.0, "left");
    }
    footnote(cr, 686.0, "Right-click any tab for Rename, Choose icon…, Split Screen and Close.");
}

fn draw_page_status(cr: &cairo::Context, w: &SettingsWindow, s: &AppState) {
    card(cr, 284.0, 92.0, 808.0, 72.0);
    row_label(cr, 304.0, 128.0, "Show status bar", "Switch the whole bottom bar on or off");
    draw_toggle(w, cr, 1034.0, 117.0, "show_status", s.config.show_status_bar);
    text_ui_vcenter(cr, 284.0, 178.0, "SEGMENTS", 10.5, 600, dark(0x6B7280), 1.0, "left");
    card(cr, 284.0, 200.0, 808.0, 392.0);
    let rows = [
        ("CPU", "Load bar and percentage · click opens top", s.config.status_cpu),
        ("RAM", "Used / total in GB · click opens top", s.config.status_ram),
        ("Disk", "Usage percentage · click opens df -h", s.config.status_disk),
        ("GPU", "Utilisation percentage · — without GPU · click opens finn-fetch", s.config.status_gpu),
        ("Clock", "HH:MM in local system time", s.config.status_clock),
        ("System load", "Load average for the last minute", s.config.status_load),
        ("Command status", "Duration and exit code · green on 0, red on error", s.config.status_cmd),
    ];
    let ids: [&'static str; 7] = ["status_cpu", "status_ram", "status_disk", "status_gpu", "status_clock", "status_load", "status_cmd"];
    for (i, (label, detail, on)) in rows.iter().enumerate() {
        let y = 200.0 + i as f64 * 56.0;
        let cy = y + 28.0;
        if i > 0 { divider(cr, 304.0, y, 768.0); }
        row_label(cr, 304.0, cy, label, detail);
        draw_toggle(w, cr, 1034.0, cy - 11.0, ids[i], *on);
    }
    footnote(cr, 616.0, "Segments that no longer fit hide themselves in the order CPU, RAM, Disk, GPU. The fetch banner redraws after every change.");
}

fn wrap_help(cr: &cairo::Context, text: &str, size: f64, weight: u16, max_w: f64) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let cand = if cur.is_empty() { word.to_owned() } else { format!("{cur} {word}") };
        if ui_width(cr, &cand, size, weight) > max_w && !cur.is_empty() { lines.push(cur); cur = word.to_owned(); }
        else { cur = cand; }
    }
    if !cur.is_empty() { lines.push(cur); }
    lines
}

fn mask_key(v: &str) -> String {
    let chars: Vec<char> = v.chars().collect();
    if chars.len() <= 8 { return "•".repeat(chars.len()); }
    let prefix: String = chars.iter().take(7).collect();
    let suffix: String = chars.iter().skip(chars.len() - 4).collect();
    format!("{prefix}{}{suffix}", "•".repeat(12))
}

fn provider_env_at(w: &SettingsWindow, idx: usize) -> String {
    w.providers.borrow().get(idx).map(|p| p.env.clone()).unwrap_or_default()
}

fn filtered_providers(w: &SettingsWindow, q: &str) -> Vec<Provider> {
    let mut list = w.providers.borrow().clone();
    let extras = [
        Provider { name: "Anthropic Bedrock".into(), env: "ANTHROPIC_BEDROCK_API_KEY".into(), note: "AWS-hosted Claude models".into(), letter: "A".into() },
        Provider { name: "Anthropic Vertex".into(), env: "ANTHROPIC_VERTEX_API_KEY".into(), note: "Google Cloud-hosted Claude".into(), letter: "A".into() },
        Provider { name: "Google Gemini".into(), env: "GEMINI_API_KEY".into(), note: "Google Gemini models".into(), letter: "G".into() },
        Provider { name: "OpenRouter".into(), env: "OPENROUTER_API_KEY".into(), note: "Multi-provider gateway".into(), letter: "O".into() },
        Provider { name: "DeepSeek".into(), env: "DEEPSEEK_API_KEY".into(), note: "DeepSeek models".into(), letter: "D".into() },
        Provider { name: "Groq".into(), env: "GROQ_API_KEY".into(), note: "Fast inference".into(), letter: "G".into() },
        Provider { name: "Mistral".into(), env: "MISTRAL_API_KEY".into(), note: "Mistral models".into(), letter: "M".into() },
    ];
    for e in extras { if !list.iter().any(|p| p.name == e.name) { list.push(e); } }
    if q.is_empty() { return list; }
    list.into_iter().filter(|p| p.name.to_lowercase().contains(q) || p.env.to_lowercase().contains(q) || p.note.to_lowercase().contains(q)).collect()
}

fn add_provider(w: &SettingsWindow, p: &Provider) {
    {
        let mut list = w.providers.borrow_mut();
        if !list.iter().any(|x| x.name == p.name) { list.push(p.clone()); }
    }
    w.provider_modal.set(false);
    w.provider_query.borrow_mut().clear();
    w.queue_draw();
}

fn draw_page_api(cr: &cairo::Context, w: &SettingsWindow, s: &AppState) {
    let _ = s;
    fill_round(cr, 284.0, 92.0, 808.0, 54.0, 14.0, dark(0xE8F3FF), 1.0);
    stroke_round(cr, 284.5, 92.5, 807.0, 53.0, 14.0, dark(ACCENT), 0.12, 1.0);
    draw_icon(cr, "info", 302.0, 108.0, 16.0, dark(ACCENT), 0.95);
    text_ui_vcenter(cr, 326.0, 119.0, "Keys live in ~/.config/finn/agents.env (0600). The eye reveals the saved key; saving replaces it.", 12.0, 400, dark(0x33465C), 1.0, "left");
    let providers: Vec<Provider> = w.providers.borrow().clone();
    let focus_idx = *w.key_focus.borrow();
    for (i, p) in providers.iter().take(3).enumerate() {
        let cy = 160.0 + i as f64 * 166.0;
        card(cr, 284.0, cy, 808.0, 152.0);
        fill_round(cr, 304.0, cy + 16.0, 34.0, 34.0, 10.0, if i == 0 { dark(0xE8F3FF) } else { dark(0xEEF1F5) }, 1.0);
        text_ui_vcenter(cr, 321.0, cy + 33.0, &p.letter, 15.0, 600, dark(INK), 1.0, "center");
        text_ui_vcenter(cr, 350.0, cy + 24.0, &p.name, 14.0, 600, dark(INK), 1.0, "left");
        text_mono_vcenter(cr, "JetBrains Mono", 350.0, cy + 44.0, &p.env, 11.5, 400, dark(DIM), 1.0, "left");
        let val = w.key_values.borrow().get(&p.env).cloned().unwrap_or_default();
        let has_key = !val.is_empty();
        let chip_bg = if has_key { dark(0xDCFCE7) } else { dark(0xEEF1F5) };
        let chip_fg = if has_key { dark(0x15803D) } else { dark(0x6B7280) };
        let chip_w = 62.0;
        fill_round(cr, 1072.0 - chip_w, cy + 14.0, chip_w, 22.0, 11.0, chip_bg, 1.0);
        text_ui_vcenter(cr, 1072.0 - chip_w * 0.5, cy + 25.0, if has_key { "saved" } else { "no key" }, 10.5, 500, chip_fg, 1.0, "center");
        // key field
        fill_round(cr, 350.0, cy + 64.0, 600.0, 34.0, 9.0, dark(0xF4F6FA), 1.0);
        stroke_round(cr, 350.5, cy + 64.5, 599.0, 33.0, 9.0, if focus_idx == Some(i) { dark(ACCENT) } else { dark(0x0F141A) }, if focus_idx == Some(i) { 0.8 } else { 0.07 }, 1.0);
        let reveal = w.reveal.borrow().contains(&p.env);
        let shown = if focus_idx == Some(i) { if val.is_empty() { "Paste API key…".to_owned() } else { val.clone() } }
            else if has_key { if reveal { val.clone() } else { mask_key(&val) } } else { "Paste API key…".to_owned() };
        let tcol = if (focus_idx == Some(i) || has_key) && !(focus_idx != Some(i) && !has_key) { dark(INK) } else { dark(MUTE) };
        text_mono_vcenter(cr, "JetBrains Mono", 362.0, cy + 81.0, &shown, 12.5, 400, tcol, 1.0, "left");
        if has_key { draw_icon(cr, "eye", 920.0, cy + 73.0, 16.0, dark(DIM), if reveal { 1.0 } else { 0.7 }); }
        button_light(cr, 964.0, cy + 72.0, 96.0, 30.0, "Save", true, has_key);
        text_ui_vcenter(cr, 304.0, cy + 126.0, &p.note, 11.0, 400, dark(DIM), 1.0, "left");
    }
    fill_round(cr, 284.0, 492.0, 808.0, 64.0, 14.0, dark(0xFFFFFF), 0.72);
    stroke_round(cr, 284.5, 492.5, 807.0, 63.0, 14.0, dark(0x0F141A), 0.05, 1.0);
    text_ui_vcenter(cr, 304.0, 514.0, "Add provider", 13.5, 500, dark(INK), 1.0, "left");
    text_ui_vcenter(cr, 304.0, 534.0, "307 providers searchable · models.dev (MIT)", 11.5, 400, dark(DIM), 1.0, "left");
    button_light(cr, 976.0, 511.0, 96.0, 30.0, "Add…", false, true);
    footnote(cr, 686.0, "There is no AI assistant and no AI command in the terminal — this page only manages API keys.");
}

fn draw_page_fetch(cr: &cairo::Context, w: &SettingsWindow, s: &AppState) {
    card(cr, 284.0, 92.0, 808.0, 136.0);
    row_label(cr, 304.0, 126.0, "Banner on open", "System info above the first prompt");
    draw_toggle(w, cr, 1034.0, 115.0, "fetch_banner", s.config.fetch_banner);
    divider(cr, 304.0, 160.0, 768.0);
    row_label(cr, 304.0, 194.0, "Refresh fetch", "Redraw the banner in the current width (Ctrl+Shift+R)");
    button_light(cr, 986.0, 179.0, 86.0, 30.0, "Reload", false, true);
    card(cr, 284.0, 240.0, 808.0, 72.0);
    row_label(cr, 304.0, 276.0, "Fetch Extended", "System, drivers, storage, network and services");
    button_light(cr, 996.0, 261.0, 76.0, 30.0, "Open", false, true);
    card(cr, 284.0, 324.0, 808.0, 140.0);
    row_label(cr, 304.0, 360.0, "Fetch rain", "Matrix rain behind the fetch banner · Hacker scheme only");
    segmented_light(cr, 832.0, 344.0, 240.0, 32.0, &["Off", "Subtle", "Strong"], s.config.fetch_rain.clamp(0, 2) as usize);
    divider(cr, 304.0, 396.0, 768.0);
    text_ui(cr, 304.0, 412.0, "Applies only while the Hacker colour scheme is active. Off · Subtle · Strong.", 11.5, 400, dark(DIM), 1.0, "left");
    card(cr, 284.0, 476.0, 808.0, 180.0);
    fill_round(cr, 304.0, 492.0, 768.0, 118.0, 10.0, dark(0x070B10), 1.0);
    let chrome = render_chrome();
    brand_mark(cr, 320.0, 528.0, 46.0, &chrome, 1.0);
    let info = &s.fetch_info;
    text_mono(cr, &s.font_family, 382.0, 506.0, &format!("{}@{}", info.user, info.host), 12.0, 700, dark(0x7FA8D4), 1.0, "left");
    text_mono(cr, &s.font_family, 474.0, 507.0, &format!("● {}", info.session), 10.5, 400, dark(0x72BDA0), 1.0, "left");
    let rows = [("OS", info.os.clone()), ("Session", "finn-comp · Wayland".into()), ("Shell", info.shell.clone())];
    for (i, (k, v)) in rows.iter().enumerate() {
        let y = 530.0 + i as f64 * 16.0;
        text_mono(cr, &s.font_family, 382.0, y, k, 10.5, 400, dark(0x8493A8), 1.0, "left");
        text_mono(cr, &s.font_family, 434.0, y, v, 10.5, 400, dark(0xE1E7F0), 1.0, "left");
    }
    let rows2 = [("Display", info.display.clone()), ("Boot", info.boot.clone()), ("Dir", info.dir.clone())];
    for (i, (k, v)) in rows2.iter().enumerate() {
        let y = 530.0 + i as f64 * 16.0;
        text_mono(cr, &s.font_family, 634.0, y, k, 10.5, 400, dark(0x8493A8), 1.0, "left");
        text_mono(cr, &s.font_family, 686.0, y, v, 10.5, 400, dark(0xE1E7F0), 1.0, "left");
    }
    for (i, col) in s.current_scheme().palette.iter().take(8).enumerate() {
        fill_round(cr, 382.0 + i as f64 * 14.0, 584.0, 10.0, 4.0, 2.0, *col, 1.0);
    }
    text_ui(cr, 304.0, 624.0, "Live preview · flat fastfetch output · follows the active colour scheme and redraws with F5", 11.0, 400, dark(DIM), 1.0, "left");
    footnote(cr, 686.0, "Fetch follows the status bar: after every change the banner is redrawn in the current width.");
}

fn draw_page_behaviour(cr: &cairo::Context, w: &SettingsWindow, s: &AppState) {
    card(cr, 284.0, 92.0, 808.0, 224.0);
    let rows = [
        ("Cursor blink", "Blink the block cursor in the terminal", s.config.cursor_blink, "beh_cursor"),
        ("Copy on select", "Copy the selection to the clipboard at once", s.config.copy_on_select, "beh_copy"),
        ("Smart predictions", "Completion list for commands and paths · Tab opens", s.config.smart_predictions, "beh_smart"),
        ("Warning for multi-line paste", "Ask before pasting more than one line", s.config.paste_guard, "beh_paste"),
    ];
    for (i, (label, detail, on, id)) in rows.iter().enumerate() {
        let y = 92.0 + i as f64 * 56.0;
        let cy = y + 28.0;
        if i > 0 { divider(cr, 304.0, y, 768.0); }
        row_label(cr, 304.0, cy, label, detail);
        draw_toggle(w, cr, 1034.0, cy - 11.0, id, *on);
    }
    card(cr, 284.0, 328.0, 808.0, 72.0);
    row_label(cr, 304.0, 364.0, "Scrollback lines", "History kept per tab · 1,000 to 50,000");
    let steps = [1000, 5000, 10000, 50000];
    let active = steps.iter().position(|v| *v >= s.config.scrollback_limit).unwrap_or(1);
    segmented_light(cr, 752.0, 348.0, 320.0, 32.0, &["1,000", "5,000", "10,000", "50,000"], active);
    card(cr, 284.0, 412.0, 808.0, 72.0);
    row_label(cr, 304.0, 448.0, "Type into both panes", "Broadcast in split view · Ctrl+Shift+B");
    draw_toggle(w, cr, 1034.0, 437.0, "beh_broadcast", s.broadcast);
    footnote(cr, 686.0, "Own suggestions live in ~/.config/finn/terminal-suggestions — one command per line.");
}

fn draw_page_configuration(cr: &cairo::Context, w: &SettingsWindow, s: &AppState) {
    let _ = w;
    card(cr, 284.0, 92.0, 808.0, 176.0);
    fill_round(cr, 304.0, 108.0, 768.0, 38.0, 9.0, dark(0xF4F6FA), 1.0);
    draw_icon(cr, "folder", 318.0, 119.0, 16.0, dark(DIM), 0.9);
    text_mono_vcenter(cr, &s.font_family, 344.0, 127.0, "~/.config/finn/finn-terminal.conf", 12.5, 500, dark(INK), 1.0, "left");
    draw_icon(cr, "copy", 1048.0, 119.0, 15.0, dark(MUTE), 0.9);
    let detail = "All app switches live here: [General], [fx], [tabs], [statusBar], [agents] and [session]. Manual edits apply after Reload.";
    let lines = wrap_help(cr, detail, 12.0, 400, 760.0);
    for (i, l) in lines.iter().enumerate() { text_ui(cr, 304.0, 158.0 + i as f64 * 16.0, l, 12.0, 400, dark(DIM), 1.0, "left"); }
    button_light(cr, 304.0, 208.0, 120.0, 30.0, "Open folder", true, true);
    button_light(cr, 434.0, 208.0, 92.0, 30.0, "Reload", false, true);
    card(cr, 284.0, 280.0, 808.0, 316.0);
    text_ui(cr, 304.0, 296.0, "KEYBOARD SHORTCUTS", 10.5, 600, dark(0x6B7280), 1.0, "left");
    let left = [
        ("Ctrl+Shift+T", "New tab"), ("Ctrl+Shift+W", "Close tab"), ("Ctrl+Shift+E", "Tab icon"),
        ("Ctrl+PgUp · PgDn", "Previous / next tab"), ("Ctrl+Shift+D", "Split screen"),
        ("Ctrl+Shift+B", "Broadcast input"), ("Ctrl+Shift+F", "Scrollback search"),
    ];
    let right = [
        ("Ctrl+Shift+A", "Appearance"), ("Ctrl+,", "Settings"), ("Ctrl+Shift+H", "Hacker scheme"),
        ("F5 · Ctrl+Shift+R", "Redraw fetch"), ("Ctrl+Shift+C", "Copy selection"),
        ("Ctrl+Shift+V", "Paste"), ("Ctrl+0", "Reset font size to 13"),
    ];
    for (i, (key, label)) in left.iter().enumerate() {
        let y = 328.0 + i as f64 * 36.0;
        let kw = mono_width(cr, &s.font_family, key, 10.5, 500) + 18.0;
        fill_round(cr, 304.0, y, kw, 24.0, 6.0, dark(0xF4F6FA), 1.0);
        text_mono_vcenter(cr, &s.font_family, 304.0 + kw * 0.5, y + 12.0, key, 10.5, 500, dark(INK), 1.0, "center");
        text_ui_vcenter(cr, 456.0, y + 12.0, label, 12.5, 400, dark(DIM), 1.0, "left");
    }
    for (i, (key, label)) in right.iter().enumerate() {
        let y = 328.0 + i as f64 * 36.0;
        let kw = mono_width(cr, &s.font_family, key, 10.5, 500) + 18.0;
        fill_round(cr, 700.0, y, kw, 24.0, 6.0, dark(0xF4F6FA), 1.0);
        text_mono_vcenter(cr, &s.font_family, 700.0 + kw * 0.5, y + 12.0, key, 10.5, 500, dark(INK), 1.0, "center");
        text_ui_vcenter(cr, 852.0, y + 12.0, label, 12.5, 400, dark(DIM), 1.0, "left");
    }
    footnote(cr, 612.0, "Every setting lives in finn-terminal.conf and is written the moment you change it.");
}

fn draw_provider_modal(cr: &cairo::Context, w: &SettingsWindow, width: f64, height: f64) {
    let (r, g, b) = dark(0x050A12).f();
    cr.set_source_rgba(r, g, b, 0.72);
    cr.rectangle(0.0, 0.0, width, height);
    let _ = cr.fill(); cr.new_path();
    let (px, py, pw, ph) = (280.0, 160.0, 560.0, 420.0);
    fill_round(cr, px, py, pw, ph, 18.0, dark(0xF8FAFD), 1.0);
    stroke_round(cr, px + 0.5, py + 0.5, pw - 1.0, ph - 1.0, 18.0, dark(0x0F141A), 0.08, 1.0);
    text_ui_vcenter(cr, px + 24.0, py + 32.0, "Add provider", 17.0, 600, dark(INK), 1.0, "left");
    text_ui_vcenter(cr, px + 24.0, py + 56.0, "Set an API key for a provider · keys stay in agents.env (0600)", 12.0, 400, dark(DIM), 1.0, "left");
    draw_icon(cr, "x", px + pw - 40.0, py + 20.0, 16.0, dark(DIM), 0.9);
    fill_round(cr, px + 24.0, py + 72.0, pw - 48.0, 40.0, 10.0, dark(0xFFFFFF), 1.0);
    stroke_round(cr, px + 24.5, py + 72.5, pw - 49.0, 39.0, 10.0, dark(0x0F141A), 0.09, 1.0);
    draw_icon(cr, "search", px + 38.0, py + 84.0, 16.0, dark(DIM), 0.9);
    let q = w.provider_query.borrow();
    text_ui_vcenter(cr, px + 64.0, py + 92.0, if q.is_empty() { "Search 307 providers…" } else { q.as_str() }, 13.0, 400, if q.is_empty() { dark(MUTE) } else { dark(INK) }, 1.0, "left");
    let filtered = filtered_providers(w, &q.trim().to_lowercase());
    text_ui_vcenter(cr, px + 24.0, py + 130.0, &format!("{} of 307 providers", filtered.len().max(1)), 11.0, 400, dark(DIM), 1.0, "left");
    text_ui_vcenter(cr, px + pw - 24.0, py + 130.0, "Enter adds the first result · Esc closes", 11.0, 400, dark(MUTE), 1.0, "right");
    fill_round(cr, px + 24.0, py + 140.0, pw - 48.0, 192.0, 12.0, dark(0xFFFFFF), 0.72);
    stroke_round(cr, px + 24.5, py + 140.5, pw - 49.0, 191.0, 12.0, dark(0x0F141A), 0.06, 1.0);
    if filtered.is_empty() {
        text_ui(cr, px + pw * 0.5, py + 220.0, "No providers match your search.", 12.5, 400, dark(MUTE), 1.0, "center");
    }
    for (i, p) in filtered.iter().take(3).enumerate() {
        let ry = py + 146.0 + i as f64 * 60.0;
        if i == 0 {
            fill_round(cr, px + 30.0, ry, pw - 60.0, 54.0, 10.0, dark(0xEAF3FF), 1.0);
            stroke_round(cr, px + 30.5, ry + 0.5, pw - 61.0, 53.0, 10.0, dark(ACCENT), 0.25, 1.0);
        }
        fill_round(cr, px + 42.0, ry + 8.0, 38.0, 38.0, 10.0, dark(0xEEF1F5), 1.0);
        text_ui_vcenter(cr, px + 61.0, ry + 27.0, &p.letter, 15.0, 600, dark(INK), 1.0, "center");
        text_ui_vcenter(cr, px + 94.0, ry + 19.0, &p.name, 13.5, 600, dark(INK), 1.0, "left");
        text_mono_vcenter(cr, "JetBrains Mono", px + 94.0, ry + 38.0, &p.env, 11.0, 400, dark(DIM), 1.0, "left");
        let chip = "models.dev";
        let cw = ui_width(cr, chip, 10.5, 500) + 18.0;
        fill_round(cr, px + pw - 56.0 - cw, ry + 17.0, cw, 22.0, 11.0, dark(0xE8F3FF), 1.0);
        text_ui_vcenter(cr, px + pw - 56.0 - cw * 0.5, ry + 28.0, chip, 10.5, 500, dark(0x1D5FA8), 1.0, "center");
    }
    draw_icon(cr, "info", px + 24.0, py + 346.0, 14.0, dark(MUTE), 0.9);
    text_ui_vcenter(cr, px + 46.0, py + 352.0, "No key is checked or sent here. A provider is only added to the list.", 11.0, 400, dark(DIM), 1.0, "left");
    button_light(cr, px + 300.0, py + 372.0, 96.0, 30.0, "Cancel", false, true);
    let add_label = filtered.first().map(|p| format!("Add {}", p.name)).unwrap_or_else(|| "Add".into());
    button_light(cr, px + 408.0, py + 372.0, 128.0, 30.0, &add_label, true, !filtered.is_empty());
}

fn handle_provider_modal_click(w: &Rc<SettingsWindow>, _width: f64, _height: f64, x: f64, y: f64) {
    let (px, py, pw) = (280.0, 160.0, 560.0);
    if x >= px + pw - 52.0 && x <= px + pw - 16.0 && y >= py + 10.0 && y <= py + 48.0 {
        w.provider_modal.set(false);
        w.provider_query.borrow_mut().clear();
        w.queue_draw();
        return;
    }
    let q = w.provider_query.borrow().trim().to_lowercase();
    let filtered = filtered_providers(w, &q);
    if x >= px + 24.0 && x <= px + pw - 24.0 {
        for (i, p) in filtered.iter().take(3).enumerate() {
            let ry = py + 146.0 + i as f64 * 60.0;
            if y >= ry && y <= ry + 54.0 {
                add_provider(w, p);
                return;
            }
        }
    }
    if y >= py + 372.0 && y <= py + 402.0 {
        if x >= px + 300.0 && x <= px + 396.0 {
            w.provider_modal.set(false);
            w.provider_query.borrow_mut().clear();
            w.queue_draw();
        } else if x >= px + 408.0 && x <= px + 536.0 {
            if let Some(first) = filtered.first() { add_provider(w, first); }
        }
    }
}

fn persist(a: &Rc<RefCell<AppState>>) {
    let cfg = a.borrow().config.clone();
    cfg.save();
}

fn handle_page_click(w: &Rc<SettingsWindow>, _width: f64, _height: f64, x: f64, y: f64) {
    let Some(a) = w.app() else { return };
    let page = w.page.get();
    let hit = |hx: f64, hy: f64, hw: f64, hh: f64| x >= hx && x <= hx + hw && y >= hy && y <= hy + hh;
    match page {
        0 => {
            if hit(980.0, 111.0, 92.0, 30.0) {
                let n = a.borrow().schemes.len().max(1) as i32;
                let next = (a.borrow().config.color_scheme + 1) % n;
                crate::ui::set_scheme(&a, next);
            } else if hit(996.0, 179.0, 76.0, 30.0) {
                crate::ui::open_appearance(&a);
                let win = a.borrow().window.clone();
                win.present();
            } else if hit(960.0, 261.0, 112.0, 30.0) {
                crate::ui::zoom_font(&a, if x < 1016.0 { -1 } else { 1 });
            } else if hit(1034.0, 340.0, 38.0, 24.0) {
                let before = a.borrow().config.blur_background;
                { let mut s = a.borrow_mut(); s.config.blur_background = !before; }
                w.animate_toggle("blur", before, !before);
                persist(&a);
                a.borrow().queue_draw_all();
            } else if y >= 426.0 && y <= 452.0 && x >= 292.0 && x <= 856.0 {
                let frac = ((x - 304.0) / 540.0).clamp(0.0, 1.0);
                { let mut s = a.borrow_mut(); s.config.transparency = (frac * 100.0).round(); }
                persist(&a);
                a.borrow().queue_draw_all();
            } else if hit(1034.0, 487.0, 38.0, 24.0) {
                let before = a.borrow().config.cursor_blink;
                { let mut s = a.borrow_mut(); s.config.cursor_blink = !before; }
                w.animate_toggle("cursor_blink", before, !before);
                persist(&a);
                a.borrow().queue_draw_all();
            } else if hit(1034.0, 543.0, 38.0, 24.0) {
                let before = a.borrow().config.copy_on_select;
                { let mut s = a.borrow_mut(); s.config.copy_on_select = !before; }
                w.animate_toggle("copy_on_select", before, !before);
                persist(&a);
            } else if hit(918.0, 619.0, 154.0, 30.0) {
                let val = if x < 918.0 + 77.0 { "black" } else { "blurred" };
                { let mut s = a.borrow_mut(); s.config.background = val.into(); }
                persist(&a);
                a.borrow().queue_draw_all();
            }
        }
        1 => {
            if hit(1034.0, 114.0, 38.0, 24.0) {
                let before = a.borrow().config.tab_position == "vertical";
                { let mut s = a.borrow_mut(); s.config.tab_position = if before { "horizontal".into() } else { "vertical".into() }; }
                w.animate_toggle("tab_vertical", before, !before);
                persist(&a);
                crate::ui::apply_layout(&a, true);
            } else if hit(1034.0, 182.0, 38.0, 24.0) {
                let before = a.borrow().config.tab_show_icons;
                { let mut s = a.borrow_mut(); s.config.tab_show_icons = !before; }
                w.animate_toggle("tab_icons", before, !before);
                persist(&a);
                crate::ui::refresh_tabs(&a);
                a.borrow().queue_draw_all();
            } else if hit(980.0, 267.0, 92.0, 30.0) {
                a.borrow_mut().reopen_settings = true;
                if let Some(sw) = a.borrow().settings_window.clone() { sw.window.hide(); }
                crate::ui::open_icon_picker(&a, None);
                let win = a.borrow().window.clone();
                win.present();
            } else if hit(1000.0, 464.0, 72.0, 28.0) {
                let _ = fs::remove_file(config::session_path());
                crate::ui::notify(&a, "Saved session cleared", "info", "Tabs will start fresh on next launch");
            }
        }
        2 => {
            if hit(1034.0, 116.0, 38.0, 24.0) {
                let before = a.borrow().config.show_status_bar;
                { let mut s = a.borrow_mut(); s.config.show_status_bar = !before; }
                w.animate_toggle("show_status", before, !before);
                persist(&a);
                crate::ui::apply_layout(&a, true);
            } else if x >= 1034.0 && x <= 1072.0 && y >= 200.0 && y <= 592.0 {
                let row = ((y - 200.0) / 56.0).floor() as usize;
                if row < 7 && y - (200.0 + row as f64 * 56.0) >= 6.0 && y - (200.0 + row as f64 * 56.0) <= 50.0 {
                    let ids: [&'static str; 7] = ["status_cpu", "status_ram", "status_disk", "status_gpu", "status_clock", "status_load", "status_cmd"];
                    let before = {
                        let s = a.borrow();
                        match row { 0 => s.config.status_cpu, 1 => s.config.status_ram, 2 => s.config.status_disk, 3 => s.config.status_gpu, 4 => s.config.status_clock, 5 => s.config.status_load, _ => s.config.status_cmd }
                    };
                    {
                        let mut s = a.borrow_mut();
                        match row {
                            0 => s.config.status_cpu = !before,
                            1 => s.config.status_ram = !before,
                            2 => s.config.status_disk = !before,
                            3 => s.config.status_gpu = !before,
                            4 => s.config.status_clock = !before,
                            5 => s.config.status_load = !before,
                            _ => s.config.status_cmd = !before,
                        }
                    }
                    w.animate_toggle(ids[row], before, !before);
                    persist(&a);
                    crate::ui::update_status(&a);
                    a.borrow().queue_draw_all();
                }
            }
        }
        3 => {
            let providers: Vec<Provider> = w.providers.borrow().clone();
            if hit(976.0, 511.0, 96.0, 30.0) || hit(284.0, 492.0, 808.0, 64.0) {
                w.provider_query.borrow_mut().clear();
                w.provider_modal.set(true);
                w.queue_draw();
                return;
            }
            for (i, p) in providers.iter().enumerate().take(3) {
                let cy = 160.0 + i as f64 * 166.0;
                if hit(350.0, cy + 64.0, 600.0, 34.0) {
                    if !hit(902.0, cy + 64.0, 44.0, 34.0) {
                        *w.key_focus.borrow_mut() = Some(i);
                        w.reveal.borrow_mut().insert(p.env.clone());
                        w.queue_draw();
                    }
                }
                if hit(902.0, cy + 64.0, 44.0, 34.0) {
                    let mut r = w.reveal.borrow_mut();
                    if r.contains(&p.env) { r.remove(&p.env); } else { r.insert(p.env.clone()); }
                    drop(r);
                    w.queue_draw();
                }
                if hit(964.0, cy + 72.0, 96.0, 30.0) {
                    let has = w.key_values.borrow().get(&p.env).map(|v| !v.is_empty()).unwrap_or(false);
                    if has {
                        w.save_keys();
                        *w.key_focus.borrow_mut() = None;
                        crate::ui::notify(&a, &format!("{} key saved", p.name), "key-round", "Stored in agents.env · chmod 600");
                    }
                    w.queue_draw();
                }
            }
        }
        4 => {
            if hit(1034.0, 114.0, 38.0, 24.0) {
                let before = a.borrow().config.fetch_banner;
                { let mut s = a.borrow_mut(); s.config.fetch_banner = !before; }
                w.animate_toggle("fetch_banner", before, !before);
                persist(&a);
                crate::ui::refresh_fetch(&a);
            } else if hit(986.0, 179.0, 86.0, 30.0) {
                crate::ui::refresh_fetch(&a);
                a.borrow().overlay_canvas.queue_draw();
            } else if hit(996.0, 261.0, 76.0, 30.0) {
                crate::ui::open_fetch_extended(&a);
                let win = a.borrow().window.clone();
                win.present();
            } else if hit(832.0, 344.0, 240.0, 32.0) {
                let idx = if x < 832.0 + 80.0 { 0 } else if x < 832.0 + 160.0 { 1 } else { 2 };
                { let mut s = a.borrow_mut(); s.config.fetch_rain = idx; if idx > 0 { s.config.hacker_rain = true; } }
                persist(&a);
                a.borrow().queue_draw_all();
                a.borrow().overlay_canvas.queue_draw();
            }
        }
        5 => {
            if x >= 1034.0 && x <= 1072.0 && y >= 108.0 && y <= 292.0 {
                let row = ((y - 109.0) / 56.0).floor() as usize;
                if row < 4 {
                    let ids: [&'static str; 4] = ["beh_cursor", "beh_copy", "beh_smart", "beh_paste"];
                    let before = {
                        let s = a.borrow();
                        match row { 0 => s.config.cursor_blink, 1 => s.config.copy_on_select, 2 => s.config.smart_predictions, _ => s.config.paste_guard }
                    };
                    {
                        let mut s = a.borrow_mut();
                        match row {
                            0 => s.config.cursor_blink = !before,
                            1 => s.config.copy_on_select = !before,
                            2 => s.config.smart_predictions = !before,
                            _ => s.config.paste_guard = !before,
                        }
                    }
                    w.animate_toggle(ids[row], before, !before);
                    persist(&a);
                    a.borrow().queue_draw_all();
                }
            } else if hit(752.0, 348.0, 320.0, 32.0) {
                let steps = [1000, 5000, 10000, 50000];
                let idx = (((x - 752.0) / 80.0).floor() as usize).min(3);
                { let mut s = a.borrow_mut(); s.config.scrollback_limit = steps[idx]; }
                persist(&a);
                let tabs = a.borrow().tabs.clone();
                for t in tabs {
                    let mut p = t.borrow_mut();
                    p.grid.borrow_mut().set_scrollback_limit(steps[idx] as usize);
                }
            } else if hit(1034.0, 436.0, 38.0, 24.0) {
                let before = a.borrow().broadcast;
                { let mut s = a.borrow_mut(); s.broadcast = !before; s.config.broadcast = s.broadcast; }
                w.animate_toggle("beh_broadcast", before, !before);
                persist(&a);
                crate::ui::update_status(&a);
            }
        }
        _ => {
            if hit(304.0, 208.0, 120.0, 30.0) {
                let path = config::terminal_conf_path();
                if let Some(dir) = path.parent() { let _ = std::process::Command::new("xdg-open").arg(dir).spawn(); }
            } else if hit(434.0, 208.0, 92.0, 30.0) {
                let fresh = Config::load();
                let has_visible = a.borrow().window.is_visible();
                let _ = has_visible;
                {
                    let mut s = a.borrow_mut();
                    s.font_family = fresh.font_family.clone();
                    s.font_size = fresh.font_size as f64;
                    s.config = fresh;
                    s.schemes = crate::theme::load_schemes();
                }
                crate::ui::apply_layout(&a, true);
                crate::ui::refresh_fetch(&a);
                crate::ui::update_status(&a);
                a.borrow().queue_draw_all();
                crate::ui::notify(&a, "Settings reloaded", "refresh-cw", "finn-terminal.conf applied");
            } else if hit(1040.0, 110.0, 34.0, 34.0) {
                gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_text("~/.config/finn/finn-terminal.conf");
                crate::ui::notify(&a, "Config path copied", "copy", "~/.config/finn/finn-terminal.conf");
            }
        }
    }
    w.queue_draw();
}
