//! Compact light Settings window for the v6 terminal.

use std::{cell::{Cell, RefCell}, collections::{HashMap, HashSet}, fs, os::unix::fs::PermissionsExt, rc::{Rc, Weak}, time::Instant};

use finn_ui::glass::rounded_rect_path;
use gtk::{cairo, gdk, glib, prelude::*};

use crate::{
    config::{self, Config},
    render::{brand_mark, draw_icon, draw_tab_icon, fill_round, stroke_round, text_mono, text_mono_vcenter, text_ui, text_ui_vcenter, ui_width, mono_width},
    state::AppState,
    theme::Rgb,
};

const WIN_W: i32 = 920;
const WIN_H: i32 = 560;
const INK: u32 = 0x0F141A;
const DIM: u32 = 0x525866;
const MUTE: u32 = 0x868E9B;
const ACCENT: u32 = 0x007BFF;
const SIDE: f64 = 208.0;
const SX: f64 = 232.0;
const SW: f64 = 664.0;
const RX: f64 = 880.0;
const TX: f64 = 842.0;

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
    let glass = finn_ui::glass::GlassWindow::new("Terminal settings", WIN_W, WIN_H, 18.0);
    glass.set_tint_alpha(0.96);
    let area = gtk::DrawingArea::new();
    area.set_size_request(WIN_W, WIN_H);
    area.set_can_focus(true);
    area.add_events(gdk::EventMask::BUTTON_PRESS_MASK | gdk::EventMask::BUTTON_RELEASE_MASK
        | gdk::EventMask::POINTER_MOTION_MASK | gdk::EventMask::KEY_PRESS_MASK);
    glass.set_child(&area);
    glass.show_all();

    let providers = vec![
        Provider { name: "Anthropic".into(), env: "ANTHROPIC_API_KEY".into(), note: String::new(), letter: "A".into() },
        Provider { name: "OpenAI".into(), env: "OPENAI_API_KEY".into(), note: String::new(), letter: "O".into() },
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
    fn toggle_progress(&self, id: &'static str, on: bool) -> f64 {
        let map = self.toggle_anim.borrow();
        if let Some((from, to, started)) = map.get(id).copied() {
            let t = (started.elapsed().as_secs_f64() / 0.16).clamp(0.0, 1.0);
            let e = 1.0 - (1.0 - t) * (1.0 - t);
            from + (to - from) * e
        } else if on { 1.0 } else { 0.0 }
    }
    fn animate_toggle(&self, id: &'static str, from: bool, to: bool) {
        if self.anim_running.replace(true) {
            self.toggle_anim.borrow_mut().insert(id, (if from { 1.0 } else { 0.0 }, if to { 1.0 } else { 0.0 }, Instant::now()));
            return;
        }
        self.toggle_anim.borrow_mut().insert(id, (if from { 1.0 } else { 0.0 }, if to { 1.0 } else { 0.0 }, Instant::now()));
        let area = self.area.clone();
        let anim = self.toggle_anim.clone();
        let running = self.anim_running.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
            let now = Instant::now();
            anim.borrow_mut().retain(|_, (_, _, start)| now.duration_since(*start).as_secs_f64() < 0.18);
            area.queue_draw();
            if anim.borrow().is_empty() { running.set(false); glib::ControlFlow::Break } else { glib::ControlFlow::Continue }
        });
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
            if ev.button() != 1 { return glib::Propagation::Stop; }
            if w.provider_modal.get() {
                handle_provider_modal_click(&w, width, height, x, y);
                return glib::Propagation::Stop;
            }
            let cx = width - 112.0;
            if x >= cx && x <= cx + 100.0 && y >= 12.0 && y <= 44.0 {
                let third = (x - cx) / (100.0 / 3.0);
                if third < 1.0 { w.window.iconify(); }
                else if third < 2.0 { if w.window.is_maximized() { w.window.unmaximize(); } else { w.window.maximize(); } }
                else { w.close(); }
                return glib::Propagation::Stop;
            }
            if x >= 12.0 && x <= 196.0 && y >= 52.0 && y <= 84.0 {
                w.search_focus.set(true);
                *w.key_focus.borrow_mut() = None;
                a.grab_focus(); w.queue_draw();
                return glib::Propagation::Stop;
            }
            w.search_focus.set(false);
            if x >= 8.0 && x <= 200.0 {
                for i in 0..7 {
                    let ny = 100.0 + i as f64 * 34.0;
                    if y >= ny && y <= ny + 32.0 {
                        w.page.set(i);
                        *w.key_focus.borrow_mut() = None;
                        w.queue_draw();
                        return glib::Propagation::Stop;
                    }
                }
            }
            if y < 48.0 && x > 208.0 {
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
    fill_round(cr, x, y, w, h, 11.0, dark(0xFFFFFF), 1.0);
    stroke_round(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, 11.0, dark(0x0F141A), 0.06, 1.0);
}
fn divider(cr: &cairo::Context, x: f64, y: f64, w: f64) {
    fill_round(cr, x, y, w, 1.0, 0.0, dark(0x0F141A), 0.055);
}
fn setting_label(cr: &cairo::Context, x: f64, cy: f64, label: &str) {
    text_ui_vcenter(cr, x, cy, label, 13.0, 500, dark(INK), 1.0, "left");
}
fn toggle_light(cr: &cairo::Context, x: f64, y: f64, progress: f64) {
    let t = progress.clamp(0.0, 1.0);
    let track = dark(0xD5DAE3).mix(dark(ACCENT), t);
    fill_round(cr, x, y, 36.0, 20.0, 10.0, track, 1.0);
    let kx = x + 3.0 + 13.0 * t;
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.10 * (1.0 - t) + 0.04);
    cr.arc(kx + 8.5, y + 10.5, 8.0, 0.0, std::f64::consts::TAU);
    let _ = cr.fill(); cr.new_path();
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.arc(kx + 8.5, y + 10.0, 8.0, 0.0, std::f64::consts::TAU);
    let _ = cr.fill(); cr.new_path();
}
fn draw_toggle(w: &SettingsWindow, cr: &cairo::Context, x: f64, y: f64, id: &'static str, on: bool) {
    toggle_light(cr, x, y, w.toggle_progress(id, on));
}
fn button_light(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, label: &str, primary: bool, enabled: bool) {
    if primary {
        fill_round(cr, x, y, w, h, 8.0, dark(if enabled { ACCENT } else { 0x9AA3B2 }), 1.0);
        text_ui_vcenter(cr, x + w * 0.5, y + h * 0.5, label, 12.0, 500, dark(0xFFFFFF), 1.0, "center");
    } else {
        fill_round(cr, x, y, w, h, 8.0, dark(0xF1F3F7), 1.0);
        stroke_round(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, 8.0, dark(0x0F141A), 0.08, 1.0);
        text_ui_vcenter(cr, x + w * 0.5, y + h * 0.5, label, 12.0, 500, dark(INK), 1.0, "center");
    }
}
fn segmented_light(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, labels: &[&str], active: usize) {
    fill_round(cr, x, y, w, h, 8.0, dark(0xEEF1F5), 1.0);
    let n = labels.len().max(1);
    let sw = (w - 4.0 - (n as f64 - 1.0) * 2.0) / n as f64;
    for (i, label) in labels.iter().enumerate() {
        let sx = x + 2.0 + i as f64 * (sw + 2.0);
        let sel = i == active;
        if sel {
            fill_round(cr, sx, y + 2.0, sw, h - 4.0, 6.0, dark(0xFFFFFF), 1.0);
            stroke_round(cr, sx + 0.5, y + 2.5, sw - 1.0, h - 5.0, 6.0, dark(0x0F141A), 0.07, 1.0);
        }
        text_ui_vcenter(cr, sx + sw * 0.5, y + h * 0.5, label, 11.5, 500, if sel { dark(INK) } else { dark(DIM) }, 1.0, "center");
    }
}
fn stepper(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, text: &str, mono: &str) {
    fill_round(cr, x, y, w, h, 8.0, dark(0xF1F3F7), 1.0);
    stroke_round(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, 8.0, dark(0x0F141A), 0.08, 1.0);
    draw_icon(cr, "minus", x + 8.0, y + (h - 12.0) * 0.5, 12.0, dark(DIM), 0.9);
    text_mono_vcenter(cr, mono, x + w * 0.5, y + h * 0.5, text, 11.5, 500, dark(INK), 1.0, "center");
    draw_icon(cr, "plus", x + w - 20.0, y + (h - 12.0) * 0.5, 12.0, dark(DIM), 0.9);
}

fn draw_settings(cr: &cairo::Context, w: &SettingsWindow, width: f64, height: f64) {
    let Some(app_rc) = w.app() else { return };
    let s = app_rc.borrow();
    cr.save().ok();
    rounded_rect_path(cr, 0.0, 0.0, width, height, 18.0);
    cr.clip();
    fill_round(cr, 0.0, 0.0, width, height, 0.0, dark(0xF4F4F6), 1.0);
    // sidebar
    let grad = cairo::LinearGradient::new(0.0, 0.0, 0.0, height);
    grad.add_color_stop_rgba(0.0, 1.0, 1.0, 1.0, 0.66);
    grad.add_color_stop_rgba(1.0, 1.0, 1.0, 1.0, 0.40);
    let _ = cr.set_source(&grad);
    cr.rectangle(0.0, 0.0, SIDE, height);
    let _ = cr.fill(); cr.new_path();
    fill_round(cr, SIDE - 1.0, 0.0, 1.0, height, 0.0, dark(0x0F141A), 0.10);
    let chrome = render_chrome();
    brand_mark(cr, 16.0, 18.0, 20.0, &chrome, 1.0);
    text_ui_vcenter(cr, 44.0, 28.0, "Terminal settings", 14.0, 600, dark(INK), 1.0, "left");
    // search
    fill_round(cr, 12.0, 52.0, 184.0, 32.0, 9.0, dark(0xFFFFFF), if w.search_focus.get() { 0.94 } else { 0.72 });
    stroke_round(cr, 12.5, 52.5, 183.0, 31.0, 9.0, if w.search_focus.get() { dark(ACCENT) } else { dark(0x0F141A) }, if w.search_focus.get() { 0.8 } else { 0.08 }, 1.0);
    draw_icon(cr, "search", 21.0, 62.0, 13.0, dark(DIM), 0.9);
    let sq = w.search.borrow();
    text_ui_vcenter(cr, 41.0, 68.0, if sq.is_empty() { "Search settings" } else { sq.as_str() }, 12.0, 400, if sq.is_empty() { dark(MUTE) } else { dark(INK) }, 1.0, "left");
    let navs = [
        (0, "Appearance", "palette"), (1, "Tabs", "panel-left"), (2, "Status bar", "activity"),
        (3, "API Keys", "key-round"), (4, "Fetch", "monitor"), (5, "Behaviour", "sliders-horizontal"),
        (6, "Configuration", "file-text"),
    ];
    for (i, label, icon) in navs {
        let y = 100.0 + i as f64 * 34.0;
        let active = w.page.get() == i;
        if active {
            fill_round(cr, 8.0, y, 192.0, 32.0, 9.0, dark(0xDCEBFF), 1.0);
            stroke_round(cr, 8.5, y + 0.5, 191.0, 31.0, 9.0, dark(ACCENT), 0.18, 1.0);
        }
        draw_icon(cr, icon, 18.0, y + 8.0, 16.0, if active { dark(ACCENT) } else { dark(0x525866) }, 0.95);
        text_ui_vcenter(cr, 42.0, y + 16.0, label, 12.8, if active { 600 } else { 500 }, if active { dark(ACCENT) } else { dark(0x2F3644) }, 1.0, "left");
    }
    // compact version card
    fill_round(cr, 12.0, height - 74.0, 184.0, 60.0, 10.0, dark(0xFFFFFF), 0.62);
    stroke_round(cr, 12.5, height - 73.5, 183.0, 59.0, 10.0, dark(0xFFFFFF), 0.82, 1.0);
    text_ui_vcenter(cr, 24.0, height - 56.0, "FinnOS Terminal", 12.0, 600, dark(INK), 1.0, "left");
    text_ui_vcenter(cr, 24.0, height - 38.0, "1.1.0", 10.5, 400, dark(DIM), 1.0, "left");
    cr.set_source_rgb(0x16 as f64 / 255.0, 0xA3 as f64 / 255.0, 0x4A as f64 / 255.0);
    cr.arc(114.0, height - 38.0, 2.8, 0.0, std::f64::consts::TAU); let _ = cr.fill(); cr.new_path();
    text_ui_vcenter(cr, 122.0, height - 38.0, "Saved", 10.5, 400, dark(DIM), 1.0, "left");

    let titles = ["Appearance", "Tabs", "Status bar", "API Keys", "Fetch", "Behaviour", "Configuration"];
    let title = titles[w.page.get().min(titles.len() - 1)];
    text_ui_vcenter(cr, SX, 30.0, title, 21.0, 600, dark(INK), 1.0, "left");
    // window controls
    let cxp = width - 112.0;
    fill_round(cr, cxp, 12.0, 100.0, 32.0, 10.0, dark(0xFFFFFF), 0.78);
    stroke_round(cr, cxp + 0.5, 12.5, 99.0, 31.0, 10.0, dark(0xFFFFFF), 0.90, 1.0);
    draw_icon(cr, "minus", cxp + 12.5, 20.5, 15.0, dark(0x161B23), 0.95);
    draw_icon(cr, "maximize-2", cxp + 40.5, 20.5, 15.0, dark(0x161B23), 0.95);
    draw_icon(cr, "x", cxp + 68.5, 20.5, 15.0, dark(0x161B23), 0.95);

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
    crate::theme::load_schemes().first().unwrap().chrome.clone()
}

fn draw_page_appearance(cr: &cairo::Context, w: &SettingsWindow, s: &AppState) {
    let sch = s.current_scheme();
    card(cr, SX, 62.0, SW, 76.0);
    setting_label(cr, SX + 16.0, 100.0, "Colour scheme");
    text_ui_vcenter(cr, SX + 150.0, 100.0, &sch.name, 12.0, 500, dark(DIM), 1.0, "left");
    for (i, col) in sch.palette.iter().take(8).enumerate() {
        fill_round(cr, RX - 176.0 + i as f64 * 10.5, 93.0, 8.0, 14.0, 3.0, *col, 1.0);
    }
    button_light(cr, RX - 72.0, 85.0, 72.0, 30.0, "Change…", false, true);

    card(cr, SX, 150.0, SW, 104.0);
    setting_label(cr, SX + 16.0, 176.0, "Appearance panel");
    button_light(cr, RX - 76.0, 161.0, 76.0, 30.0, "Open", false, true);
    divider(cr, SX + 16.0, 202.0, SW - 32.0);
    setting_label(cr, SX + 16.0, 228.0, "Font size");
    stepper(cr, RX - 110.0, 213.0, 110.0, 30.0, &format!("{} px", s.config.font_size), &s.font_family);

    card(cr, SX, 266.0, SW, 174.0);
    setting_label(cr, SX + 16.0, 290.0, "Blur background");
    draw_toggle(w, cr, TX, 279.0, "blur", s.config.blur_background);
    divider(cr, SX + 16.0, 312.0, SW - 32.0);
    setting_label(cr, SX + 16.0, 327.0, "Transparency");
    text_mono_vcenter(cr, &s.font_family, RX, 327.0, &format!("{:.0}%", s.config.transparency), 11.5, 400, dark(DIM), 1.0, "right");
    fill_round(cr, SX + 16.0, 342.0, SW - 32.0, 8.0, 4.0, dark(0xDDE2EA), 1.0);
    let fw = (SW - 32.0) * (s.config.transparency / 100.0).clamp(0.0, 1.0);
    if fw > 0.0 { fill_round(cr, SX + 16.0, 342.0, fw, 8.0, 4.0, dark(ACCENT), 1.0); }
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.arc(SX + 16.0 + fw, 346.0, 8.0, 0.0, std::f64::consts::TAU); let _ = cr.fill(); cr.new_path();
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.13); cr.set_line_width(1.0);
    cr.arc(SX + 16.0 + fw, 346.0, 8.0, 0.0, std::f64::consts::TAU); let _ = cr.stroke(); cr.new_path();
    divider(cr, SX + 16.0, 364.0, SW - 32.0);
    setting_label(cr, SX + 16.0, 386.0, "Cursor blink");
    draw_toggle(w, cr, TX, 375.0, "cursor_blink", s.config.cursor_blink);
    divider(cr, SX + 16.0, 406.0, SW - 32.0);
    setting_label(cr, SX + 16.0, 426.0, "Copy on select");
    draw_toggle(w, cr, TX, 415.0, "copy_on_select", s.config.copy_on_select);

    card(cr, SX, 456.0, SW, 64.0);
    setting_label(cr, SX + 16.0, 488.0, "Terminal background");
    segmented_light(cr, RX - 154.0, 473.0, 154.0, 30.0, &["Black", "Blurred"], if s.config.background == "blurred" { 1 } else { 0 });
}

fn draw_page_tabs(cr: &cairo::Context, w: &SettingsWindow, s: &AppState) {
    card(cr, SX, 62.0, SW, 96.0);
    setting_label(cr, SX + 16.0, 84.0, "Vertical tab rail");
    draw_toggle(w, cr, TX, 73.0, "tab_vertical", s.config.tab_position == "vertical");
    divider(cr, SX + 16.0, 106.0, SW - 32.0);
    setting_label(cr, SX + 16.0, 128.0, "Show icons in tabs");
    draw_toggle(w, cr, TX, 117.0, "tab_icons", s.config.tab_show_icons);

    card(cr, SX, 168.0, SW, 60.0);
    setting_label(cr, SX + 16.0, 198.0, "Tab icon");
    let icon = crate::render::normalize_tab_icon(&s.tab_icon(s.active_id));
    fill_round(cr, RX - 142.0, 184.0, 28.0, 28.0, 8.0, dark(0xF1F3F7), 1.0);
    if icon != "none" { draw_tab_icon(cr, &icon, RX - 136.0, 190.0, 16.0, dark(INK), 0.95); }
    else { text_ui_vcenter(cr, RX - 128.0, 198.0, "None", 11.0, 500, dark(MUTE), 1.0, "center"); }
    button_light(cr, RX - 76.0, 183.0, 76.0, 30.0, "Choose", false, true);

    card(cr, SX, 238.0, SW, 198.0);
    setting_label(cr, SX + 16.0, 262.0, "Saved session");
    button_light(cr, RX - 64.0, 248.0, 64.0, 28.0, "Clear", false, true);
    let tabs: Vec<_> = s.tabs.clone();
    for (i, tab) in tabs.iter().take(3).enumerate() {
        let y = 282.0 + i as f64 * 34.0;
        let p = tab.borrow();
        if i % 2 == 1 { fill_round(cr, SX + 16.0, y, SW - 32.0, 30.0, 7.0, dark(0xF4F6FA), 0.8); }
        draw_tab_icon(cr, &s.tab_icon(p.id), SX + 24.0, y + 8.0, 14.0, dark(INK), 0.85);
        text_mono_vcenter(cr, &s.font_family, SX + 50.0, y + 15.0, &p.title, 12.0, 500, dark(INK), 1.0, "left");
        let state = if p.id == s.active_id { "active" } else if p.dead.get() { "finished" } else { "open" };
        text_ui_vcenter(cr, RX - 8.0, y + 15.0, state, 10.5, 500, if p.id == s.active_id { dark(ACCENT) } else { dark(MUTE) }, 1.0, "right");
    }
}

fn wrap_help(cr: &cairo::Context, text: &str, size: f64, weight: u16, max_w: f64) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let cand = if cur.is_empty() { word.to_owned() } else { format!("{cur} {word}") };
        if ui_width(cr, &cand, size, weight) > max_w && !cur.is_empty() { lines.push(cur); cur = word.to_owned(); } else { cur = cand; }
    }
    if !cur.is_empty() { lines.push(cur); }
    lines
}

fn draw_page_status(cr: &cairo::Context, w: &SettingsWindow, s: &AppState) {
    card(cr, SX, 62.0, SW, 56.0);
    setting_label(cr, SX + 16.0, 90.0, "Show status bar");
    draw_toggle(w, cr, TX, 79.0, "show_status", s.config.show_status_bar);
    text_ui_vcenter(cr, SX, 138.0, "Segments", 11.5, 600, dark(DIM), 1.0, "left");
    card(cr, SX, 152.0, SW, 280.0);
    let rows = [
        ("CPU", s.config.status_cpu, "status_cpu"),
        ("RAM", s.config.status_ram, "status_ram"),
        ("Disk", s.config.status_disk, "status_disk"),
        ("GPU", s.config.status_gpu, "status_gpu"),
        ("Clock", s.config.status_clock, "status_clock"),
        ("System load", s.config.status_load, "status_load"),
        ("Command status", s.config.status_cmd, "status_cmd"),
    ];
    for (i, (label, on, id)) in rows.iter().enumerate() {
        let y = 152.0 + i as f64 * 40.0;
        let cy = y + 20.0;
        if i > 0 { divider(cr, SX + 16.0, y, SW - 32.0); }
        setting_label(cr, SX + 16.0, cy, label);
        draw_toggle(w, cr, TX, cy - 10.0, id, *on);
    }
}

fn mask_key(v: &str) -> String {
    let chars: Vec<char> = v.chars().collect();
    if chars.len() <= 8 { return "•".repeat(chars.len()); }
    let prefix: String = chars.iter().take(7).collect();
    let suffix: String = chars.iter().skip(chars.len() - 4).collect();
    format!("{prefix}{}{suffix}", "•".repeat(10))
}
fn provider_env_at(w: &SettingsWindow, idx: usize) -> String {
    w.providers.borrow().get(idx).map(|p| p.env.clone()).unwrap_or_default()
}
fn filtered_providers(w: &SettingsWindow, q: &str) -> Vec<Provider> {
    let mut list = w.providers.borrow().clone();
    let extras = [
        Provider { name: "Anthropic Bedrock".into(), env: "ANTHROPIC_BEDROCK_API_KEY".into(), note: String::new(), letter: "A".into() },
        Provider { name: "Anthropic Vertex".into(), env: "ANTHROPIC_VERTEX_API_KEY".into(), note: String::new(), letter: "A".into() },
        Provider { name: "Google Gemini".into(), env: "GEMINI_API_KEY".into(), note: String::new(), letter: "G".into() },
        Provider { name: "OpenRouter".into(), env: "OPENROUTER_API_KEY".into(), note: String::new(), letter: "O".into() },
        Provider { name: "DeepSeek".into(), env: "DEEPSEEK_API_KEY".into(), note: String::new(), letter: "D".into() },
        Provider { name: "Groq".into(), env: "GROQ_API_KEY".into(), note: String::new(), letter: "G".into() },
        Provider { name: "Mistral".into(), env: "MISTRAL_API_KEY".into(), note: String::new(), letter: "M".into() },
    ];
    for e in extras { if !list.iter().any(|p| p.name == e.name) { list.push(e); } }
    if q.is_empty() { return list; }
    list.into_iter().filter(|p| p.name.to_lowercase().contains(q) || p.env.to_lowercase().contains(q)).collect()
}
fn add_provider(w: &SettingsWindow, p: &Provider) {
    { let mut list = w.providers.borrow_mut(); if !list.iter().any(|x| x.name == p.name) { list.push(p.clone()); } }
    w.provider_modal.set(false);
    w.provider_query.borrow_mut().clear();
    w.queue_draw();
}

fn draw_page_api(cr: &cairo::Context, w: &SettingsWindow, s: &AppState) {
    fill_round(cr, SX, 62.0, SW, 36.0, 10.0, dark(0xE8F3FF), 1.0);
    stroke_round(cr, SX + 0.5, 62.5, SW - 1.0, 35.0, 10.0, dark(ACCENT), 0.10, 1.0);
    draw_icon(cr, "info", SX + 14.0, 73.0, 14.0, dark(ACCENT), 0.95);
    text_ui_vcenter(cr, SX + 36.0, 80.0, "Stored in agents.env (mode 0600)", 11.5, 400, dark(0x33465C), 1.0, "left");
    let providers: Vec<Provider> = w.providers.borrow().clone();
    let focus_idx = *w.key_focus.borrow();
    for (i, p) in providers.iter().take(3).enumerate() {
        let cy = 108.0 + i as f64 * 114.0;
        card(cr, SX, cy, SW, 106.0);
        fill_round(cr, SX + 16.0, cy + 13.0, 28.0, 28.0, 8.0, if i == 0 { dark(0xE8F3FF) } else { dark(0xEEF1F5) }, 1.0);
        text_ui_vcenter(cr, SX + 30.0, cy + 27.0, &p.letter, 13.0, 600, dark(INK), 1.0, "center");
        text_ui_vcenter(cr, SX + 56.0, cy + 20.0, &p.name, 13.0, 600, dark(INK), 1.0, "left");
        text_mono_vcenter(cr, "JetBrains Mono", SX + 56.0, cy + 38.0, &p.env, 10.5, 400, dark(DIM), 1.0, "left");
        let val = w.key_values.borrow().get(&p.env).cloned().unwrap_or_default();
        let has_key = !val.is_empty();
        let chip_w = 58.0;
        fill_round(cr, RX - chip_w, cy + 13.0, chip_w, 20.0, 10.0, if has_key { dark(0xDCFCE7) } else { dark(0xEEF1F5) }, 1.0);
        text_ui_vcenter(cr, RX - chip_w * 0.5, cy + 23.0, if has_key { "saved" } else { "no key" }, 10.0, 500, if has_key { dark(0x15803D) } else { dark(0x6B7280) }, 1.0, "center");
        fill_round(cr, SX + 16.0, cy + 54.0, 540.0, 30.0, 8.0, dark(0xF1F3F7), 1.0);
        stroke_round(cr, SX + 16.5, cy + 54.5, 539.0, 29.0, 8.0, if focus_idx == Some(i) { dark(ACCENT) } else { dark(0x0F141A) }, if focus_idx == Some(i) { 0.8 } else { 0.07 }, 1.0);
        let reveal = w.reveal.borrow().contains(&p.env);
        let shown = if focus_idx == Some(i) { if val.is_empty() { "Paste API key…".to_owned() } else { val.clone() } }
            else if has_key { if reveal { val.clone() } else { mask_key(&val) } } else { "Paste API key…".to_owned() };
        let tcol = if focus_idx == Some(i) || has_key { dark(INK) } else { dark(MUTE) };
        text_mono_vcenter(cr, "JetBrains Mono", SX + 26.0, cy + 69.0, &shown, 12.0, 400, tcol, 1.0, "left");
        if has_key { draw_icon(cr, "eye", SX + 520.0, cy + 61.0, 16.0, dark(DIM), if reveal { 1.0 } else { 0.7 }); }
        button_light(cr, RX - 76.0, cy + 54.0, 76.0, 30.0, "Save", true, has_key);
    }
    let add_y = 108.0 + providers.len().min(3) as f64 * 114.0;
    if add_y + 52.0 <= 520.0 {
        card(cr, SX, add_y, SW, 52.0);
        setting_label(cr, SX + 16.0, add_y + 26.0, "Add provider");
        button_light(cr, RX - 76.0, add_y + 11.0, 76.0, 30.0, "Add…", false, true);
    }
    let _ = s;
}

fn draw_page_fetch(cr: &cairo::Context, w: &SettingsWindow, s: &AppState) {
    card(cr, SX, 62.0, SW, 96.0);
    setting_label(cr, SX + 16.0, 84.0, "Banner on open");
    draw_toggle(w, cr, TX, 73.0, "fetch_banner", s.config.fetch_banner);
    divider(cr, SX + 16.0, 106.0, SW - 32.0);
    setting_label(cr, SX + 16.0, 128.0, "Refresh fetch");
    button_light(cr, RX - 82.0, 113.0, 82.0, 30.0, "Reload", false, true);
    card(cr, SX, 168.0, SW, 56.0);
    setting_label(cr, SX + 16.0, 196.0, "Fetch Extended");
    button_light(cr, RX - 76.0, 181.0, 76.0, 30.0, "Open", false, true);
    card(cr, SX, 234.0, SW, 56.0);
    setting_label(cr, SX + 16.0, 262.0, "Fetch rain");
    segmented_light(cr, RX - 240.0, 246.0, 240.0, 32.0, &["Off", "Subtle", "Strong"], s.config.fetch_rain.clamp(0, 2) as usize);
    card(cr, SX, 300.0, SW, 196.0);
    fill_round(cr, SX + 16.0, 316.0, SW - 32.0, 164.0, 10.0, dark(0x070B10), 1.0);
    let chrome = render_chrome();
    brand_mark(cr, SX + 32.0, 336.0, 44.0, &chrome, 1.0);
    let info = &s.fetch_info;
    text_mono(cr, &s.font_family, SX + 90.0, 326.0, &format!("{}@{}", info.user, info.host), 12.0, 700, dark(0x7FA8D4), 1.0, "left");
    text_mono(cr, &s.font_family, SX + 300.0, 326.0, &format!("● {}", info.session), 10.5, 400, dark(0x72BDA0), 1.0, "left");
    let rows = [("OS", info.os.clone()), ("Session", "finn-comp · Wayland".into()), ("Shell", info.shell.clone())];
    for (i, (k, v)) in rows.iter().enumerate() {
        let y = 352.0 + i as f64 * 18.0;
        text_mono(cr, &s.font_family, SX + 90.0, y, k, 10.5, 400, dark(0x8493A8), 1.0, "left");
        text_mono(cr, &s.font_family, SX + 140.0, y, v, 10.5, 400, dark(0xE1E7F0), 1.0, "left");
    }
    let cols2 = [("Display", info.display.clone()), ("Boot", info.boot.clone()), ("Dir", info.dir.clone())];
    for (i, (k, v)) in cols2.iter().enumerate() {
        let y = 352.0 + i as f64 * 18.0;
        text_mono(cr, &s.font_family, SX + 360.0, y, k, 10.5, 400, dark(0x8493A8), 1.0, "left");
        text_mono(cr, &s.font_family, SX + 410.0, y, v, 10.5, 400, dark(0xE1E7F0), 1.0, "left");
    }
    for (i, col) in s.current_scheme().palette.iter().take(8).enumerate() {
        fill_round(cr, SX + 90.0 + i as f64 * 15.0, 414.0, 11.0, 4.0, 2.0, *col, 1.0);
    }
    text_mono(cr, &s.font_family, SX + 224.0, 413.0, &info.scheme, 10.5, 400, dark(0x8493A8), 1.0, "left");
    text_mono(cr, &s.font_family, SX + 520.0, 413.0, "Preview", 10.0, 400, dark(0x5B6B80), 1.0, "right");
}

fn draw_page_behaviour(cr: &cairo::Context, w: &SettingsWindow, s: &AppState) {
    card(cr, SX, 62.0, SW, 176.0);
    let rows = [
        ("Cursor blink", s.config.cursor_blink, "beh_cursor"),
        ("Copy on select", s.config.copy_on_select, "beh_copy"),
        ("Command completion", s.config.smart_predictions, "beh_smart"),
        ("Multi-line paste warning", s.config.paste_guard, "beh_paste"),
    ];
    for (i, (label, on, id)) in rows.iter().enumerate() {
        let y = 62.0 + i as f64 * 44.0;
        let cy = y + 22.0;
        if i > 0 { divider(cr, SX + 16.0, y, SW - 32.0); }
        setting_label(cr, SX + 16.0, cy, label);
        draw_toggle(w, cr, TX, cy - 10.0, id, *on);
    }
    card(cr, SX, 250.0, SW, 56.0);
    setting_label(cr, SX + 16.0, 278.0, "Scrollback lines");
    let steps = [1000, 5000, 10000, 50000];
    let active = steps.iter().position(|v| *v >= s.config.scrollback_limit).unwrap_or(1);
    segmented_light(cr, RX - 280.0, 262.0, 280.0, 32.0, &["1,000", "5,000", "10,000", "50,000"], active);
    card(cr, SX, 318.0, SW, 56.0);
    setting_label(cr, SX + 16.0, 346.0, "Broadcast input");
    draw_toggle(w, cr, TX, 335.0, "beh_broadcast", s.broadcast);
}

fn draw_page_configuration(cr: &cairo::Context, _w: &SettingsWindow, s: &AppState) {
    card(cr, SX, 62.0, SW, 104.0);
    fill_round(cr, SX + 16.0, 78.0, SW - 32.0, 34.0, 8.0, dark(0xF1F3F7), 1.0);
    draw_icon(cr, "folder", SX + 26.0, 87.0, 16.0, dark(DIM), 0.9);
    text_mono_vcenter(cr, &s.font_family, SX + 50.0, 95.0, "~/.config/finn/finn-terminal.conf", 12.0, 500, dark(INK), 1.0, "left");
    draw_icon(cr, "copy", RX - 32.0, 87.0, 15.0, dark(MUTE), 0.9);
    button_light(cr, SX + 16.0, 124.0, 112.0, 30.0, "Open folder", true, true);
    button_light(cr, SX + 138.0, 124.0, 84.0, 30.0, "Reload", false, true);
    card(cr, SX, 176.0, SW, 320.0);
    text_ui_vcenter(cr, SX + 16.0, 198.0, "Keyboard shortcuts", 12.0, 600, dark(DIM), 1.0, "left");
    let left = [("Ctrl+Shift+T", "New tab"), ("Ctrl+Shift+W", "Close tab"), ("Ctrl+Shift+E", "Tab icon"), ("Ctrl+PgUp / PgDn", "Previous / next tab"), ("Ctrl+Shift+D", "Split screen"), ("Ctrl+Shift+B", "Broadcast input"), ("Ctrl+Shift+F", "Search")];
    let right = [("Ctrl+Shift+A", "Appearance"), ("Ctrl+,", "Settings"), ("Ctrl+Shift+H", "Hacker scheme"), ("F5", "Fetch Extended"), ("Ctrl+Shift+C", "Copy"), ("Ctrl+Shift+V", "Paste"), ("Ctrl+0", "Reset font size")];
    for (i, (key, label)) in left.iter().enumerate() {
        let y = 222.0 + i as f64 * 34.0;
        let kw = mono_width(cr, &s.font_family, key, 10.0, 500) + 14.0;
        fill_round(cr, SX + 16.0, y, kw, 24.0, 6.0, dark(0xEEF1F5), 1.0);
        text_mono_vcenter(cr, &s.font_family, SX + 16.0 + kw * 0.5, y + 12.0, key, 10.0, 500, dark(INK), 1.0, "center");
        text_ui_vcenter(cr, SX + 152.0, y + 12.0, label, 12.0, 400, dark(DIM), 1.0, "left");
    }
    for (i, (key, label)) in right.iter().enumerate() {
        let y = 222.0 + i as f64 * 34.0;
        let kw = mono_width(cr, &s.font_family, key, 10.0, 500) + 14.0;
        fill_round(cr, SX + 360.0, y, kw, 24.0, 6.0, dark(0xEEF1F5), 1.0);
        text_mono_vcenter(cr, &s.font_family, SX + 360.0 + kw * 0.5, y + 12.0, key, 10.0, 500, dark(INK), 1.0, "center");
        text_ui_vcenter(cr, SX + 480.0, y + 12.0, label, 12.0, 400, dark(DIM), 1.0, "left");
    }
}

fn provider_modal_rect(width: f64, height: f64) -> (f64, f64, f64, f64) {
    let pw = 500.0; let ph = 350.0;
    ((width - pw) * 0.5, (height - ph) * 0.5, pw, ph)
}

fn draw_provider_modal(cr: &cairo::Context, w: &SettingsWindow, width: f64, height: f64) {
    let (px, py, pw, ph) = provider_modal_rect(width, height);
    let (r, g, b) = dark(0x050A12).f();
    cr.set_source_rgba(r, g, b, 0.62);
    cr.rectangle(0.0, 0.0, width, height);
    let _ = cr.fill(); cr.new_path();
    fill_round(cr, px, py, pw, ph, 16.0, dark(0xF8FAFD), 1.0);
    stroke_round(cr, px + 0.5, py + 0.5, pw - 1.0, ph - 1.0, 16.0, dark(0x0F141A), 0.08, 1.0);
    text_ui_vcenter(cr, px + 20.0, py + 28.0, "Add provider", 16.0, 600, dark(INK), 1.0, "left");
    draw_icon(cr, "x", px + pw - 38.0, py + 20.0, 16.0, dark(DIM), 0.9);
    fill_round(cr, px + 20.0, py + 52.0, pw - 40.0, 36.0, 9.0, dark(0xFFFFFF), 1.0);
    stroke_round(cr, px + 20.5, py + 52.5, pw - 41.0, 35.0, 9.0, dark(0x0F141A), 0.09, 1.0);
    draw_icon(cr, "search", px + 32.0, py + 63.0, 14.0, dark(DIM), 0.9);
    let q = w.provider_query.borrow();
    text_ui_vcenter(cr, px + 56.0, py + 70.0, if q.is_empty() { "Search providers…" } else { q.as_str() }, 12.5, 400, if q.is_empty() { dark(MUTE) } else { dark(INK) }, 1.0, "left");
    let filtered = filtered_providers(w, q.trim().to_lowercase().as_str());
    text_ui_vcenter(cr, px + 20.0, py + 106.0, &format!("{} providers", filtered.len()), 10.5, 400, dark(DIM), 1.0, "left");
    text_ui_vcenter(cr, px + pw - 20.0, py + 106.0, "Enter adds the first result", 10.5, 400, dark(MUTE), 1.0, "right");
    fill_round(cr, px + 20.0, py + 118.0, pw - 40.0, 176.0, 10.0, dark(0xFFFFFF), 0.75);
    stroke_round(cr, px + 20.5, py + 118.5, pw - 41.0, 175.0, 10.0, dark(0x0F141A), 0.06, 1.0);
    if filtered.is_empty() {
        text_ui_vcenter(cr, px + pw * 0.5, py + 200.0, "No providers found.", 12.0, 400, dark(MUTE), 1.0, "center");
    }
    for (i, p) in filtered.iter().take(3).enumerate() {
        let ry = py + 122.0 + i as f64 * 56.0;
        if i == 0 {
            fill_round(cr, px + 26.0, ry, pw - 52.0, 52.0, 9.0, dark(0xEAF3FF), 1.0);
            stroke_round(cr, px + 26.5, ry + 0.5, pw - 53.0, 51.0, 9.0, dark(ACCENT), 0.24, 1.0);
        }
        fill_round(cr, px + 38.0, ry + 10.0, 32.0, 32.0, 8.0, dark(0xEEF1F5), 1.0);
        text_ui_vcenter(cr, px + 54.0, ry + 26.0, &p.letter, 13.0, 600, dark(INK), 1.0, "center");
        text_ui_vcenter(cr, px + 82.0, ry + 18.0, &p.name, 13.0, 600, dark(INK), 1.0, "left");
        text_mono_vcenter(cr, "JetBrains Mono", px + 82.0, ry + 36.0, &p.env, 10.5, 400, dark(DIM), 1.0, "left");
    }
    let by = py + ph - 44.0;
    button_light(cr, px + pw - 20.0 - 80.0 - 8.0 - 112.0, by, 80.0, 30.0, "Cancel", false, true);
    let add_label = filtered.first().map(|p| format!("Add {}", p.name)).unwrap_or_else(|| "Add".into());
    button_light(cr, px + pw - 20.0 - 112.0, by, 112.0, 30.0, &add_label, true, !filtered.is_empty());
}

fn handle_provider_modal_click(w: &Rc<SettingsWindow>, width: f64, height: f64, x: f64, y: f64) {
    let (px, py, pw, ph) = provider_modal_rect(width, height);
    if x >= px + pw - 52.0 && x <= px + pw - 16.0 && y >= py + 10.0 && y <= py + 48.0 {
        w.provider_modal.set(false);
        w.provider_query.borrow_mut().clear();
        w.queue_draw();
        return;
    }
    let q = w.provider_query.borrow().trim().to_lowercase();
    let filtered = filtered_providers(w, &q);
    if x >= px + 20.0 && x <= px + pw - 20.0 {
        for (i, p) in filtered.iter().take(3).enumerate() {
            let ry = py + 122.0 + i as f64 * 56.0;
            if y >= ry && y <= ry + 52.0 { add_provider(w, p); return; }
        }
    }
    let by = py + ph - 44.0;
    if y >= by && y <= by + 30.0 {
        if x >= px + pw - 20.0 - 80.0 - 8.0 - 112.0 && x <= px + pw - 20.0 - 8.0 - 112.0 + 80.0 {
            w.provider_modal.set(false);
            w.provider_query.borrow_mut().clear();
            w.queue_draw();
        } else if x >= px + pw - 20.0 - 112.0 && x <= px + pw - 20.0 {
            if let Some(first) = filtered.first() { add_provider(w, first); }
        }
    }
}

fn persist(a: &Rc<RefCell<AppState>>) {
    let cfg = a.borrow().config.clone();
    cfg.save();
}

fn set_toggle(w: &Rc<SettingsWindow>, a: &Rc<RefCell<AppState>>, id: &'static str, before: bool, new: bool) {
    w.animate_toggle(id, before, new);
    let cfg = a.borrow().config.clone();
    cfg.save();
}

fn handle_page_click(w: &Rc<SettingsWindow>, _width: f64, _height: f64, x: f64, y: f64) {
    let Some(a) = w.app() else { return };
    let page = w.page.get();
    let hit = |hx: f64, hy: f64, hw: f64, hh: f64| x >= hx && x <= hx + hw && y >= hy && y <= hy + hh;
    match page {
        0 => {
            if hit(RX - 72.0, 85.0, 72.0, 30.0) {
                let n = a.borrow().schemes.len().max(1) as i32;
                let next = (a.borrow().config.color_scheme + 1) % n;
                crate::ui::set_scheme(&a, next);
            } else if hit(RX - 76.0, 161.0, 76.0, 30.0) {
                crate::ui::open_appearance(&a);
                a.borrow().window.present();
            } else if hit(RX - 110.0, 213.0, 110.0, 30.0) {
                crate::ui::zoom_font(&a, if x < RX - 55.0 { -1 } else { 1 });
            } else if hit(TX - 6.0, 275.0, 44.0, 28.0) {
                let before = a.borrow().config.blur_background;
                { let mut s = a.borrow_mut(); s.config.blur_background = !before; }
                set_toggle(w, &a, "blur", before, !before);
                a.borrow().queue_draw_all();
            } else if hit(SX + 16.0, 338.0, SW - 32.0, 20.0) {
                let frac = ((x - (SX + 16.0)) / (SW - 32.0)).clamp(0.0, 1.0);
                { let mut s = a.borrow_mut(); s.config.transparency = (frac * 100.0).round(); }
                persist(&a);
                a.borrow().queue_draw_all();
            } else if hit(TX - 6.0, 371.0, 44.0, 28.0) {
                let before = a.borrow().config.cursor_blink;
                { let mut s = a.borrow_mut(); s.config.cursor_blink = !before; }
                set_toggle(w, &a, "cursor_blink", before, !before);
                a.borrow().queue_draw_all();
            } else if hit(TX - 6.0, 411.0, 44.0, 28.0) {
                let before = a.borrow().config.copy_on_select;
                { let mut s = a.borrow_mut(); s.config.copy_on_select = !before; }
                set_toggle(w, &a, "copy_on_select", before, !before);
            } else if hit(RX - 154.0, 473.0, 154.0, 30.0) {
                let val = if x < RX - 77.0 { "black" } else { "blurred" };
                { let mut s = a.borrow_mut(); s.config.background = val.into(); }
                persist(&a);
                a.borrow().queue_draw_all();
            }
        }
        1 => {
            if hit(TX - 6.0, 69.0, 44.0, 28.0) {
                let before = a.borrow().config.tab_position == "vertical";
                { let mut s = a.borrow_mut(); s.config.tab_position = if before { "horizontal".into() } else { "vertical".into() }; }
                set_toggle(w, &a, "tab_vertical", before, !before);
                crate::ui::apply_layout(&a, true);
            } else if hit(TX - 6.0, 113.0, 44.0, 28.0) {
                let before = a.borrow().config.tab_show_icons;
                { let mut s = a.borrow_mut(); s.config.tab_show_icons = !before; }
                set_toggle(w, &a, "tab_icons", before, !before);
                crate::ui::refresh_tabs(&a);
                a.borrow().queue_draw_all();
            } else if hit(RX - 76.0, 183.0, 76.0, 30.0) {
                a.borrow_mut().reopen_settings = true;
                if let Some(sw) = a.borrow().settings_window.clone() { sw.window.hide(); }
                crate::ui::open_icon_picker(&a, None);
                a.borrow().window.present();
            } else if hit(RX - 64.0, 248.0, 64.0, 28.0) {
                let _ = fs::remove_file(config::session_path());
                crate::ui::notify(&a, "Saved session cleared", "Tabs start fresh next launch", "info");
            }
        }
        2 => {
            if hit(TX - 6.0, 75.0, 44.0, 28.0) {
                let before = a.borrow().config.show_status_bar;
                { let mut s = a.borrow_mut(); s.config.show_status_bar = !before; }
                set_toggle(w, &a, "show_status", before, !before);
                crate::ui::apply_layout(&a, true);
            } else if x >= TX - 6.0 && x <= RX && y >= 152.0 && y <= 432.0 {
                let row = ((y - 152.0) / 40.0).floor() as usize;
                if row < 7 {
                    let ids: [&'static str; 7] = ["status_cpu", "status_ram", "status_disk", "status_gpu", "status_clock", "status_load", "status_cmd"];
                    let before = {
                        let s = a.borrow();
                        match row { 0 => s.config.status_cpu, 1 => s.config.status_ram, 2 => s.config.status_disk, 3 => s.config.status_gpu, 4 => s.config.status_clock, 5 => s.config.status_load, _ => s.config.status_cmd }
                    };
                    {
                        let mut s = a.borrow_mut();
                        match row {
                            0 => s.config.status_cpu = !before, 1 => s.config.status_ram = !before, 2 => s.config.status_disk = !before,
                            3 => s.config.status_gpu = !before, 4 => s.config.status_clock = !before, 5 => s.config.status_load = !before,
                            _ => s.config.status_cmd = !before,
                        }
                    }
                    set_toggle(w, &a, ids[row], before, !before);
                    crate::ui::update_status(&a);
                    a.borrow().queue_draw_all();
                }
            }
        }
        3 => {
            let providers: Vec<Provider> = w.providers.borrow().clone();
            let add_y = 108.0 + providers.len().min(3) as f64 * 114.0;
            if add_y + 52.0 <= 520.0 && hit(RX - 76.0, add_y + 11.0, 76.0, 30.0) {
                w.provider_query.borrow_mut().clear();
                w.provider_modal.set(true);
                w.queue_draw();
                return;
            }
            for (i, p) in providers.iter().enumerate().take(3) {
                let cy = 108.0 + i as f64 * 114.0;
                if hit(SX + 16.0, cy + 54.0, 540.0, 30.0) {
                    if hit(SX + 510.0, cy + 54.0, 44.0, 30.0) {
                        let mut r = w.reveal.borrow_mut();
                        if r.contains(&p.env) { r.remove(&p.env); } else { r.insert(p.env.clone()); }
                        drop(r);
                    } else {
                        *w.key_focus.borrow_mut() = Some(i);
                    }
                    w.queue_draw();
                } else if hit(RX - 76.0, cy + 54.0, 76.0, 30.0) {
                    let has = w.key_values.borrow().get(&p.env).map(|v| !v.is_empty()).unwrap_or(false);
                    if has {
                        w.save_keys();
                        *w.key_focus.borrow_mut() = None;
                        crate::ui::notify(&a, "Key saved", &p.name, "key-round");
                    }
                    w.queue_draw();
                }
            }
        }
        4 => {
            if hit(TX - 6.0, 69.0, 44.0, 28.0) {
                let before = a.borrow().config.fetch_banner;
                { let mut s = a.borrow_mut(); s.config.fetch_banner = !before; }
                set_toggle(w, &a, "fetch_banner", before, !before);
                crate::ui::refresh_fetch(&a);
            } else if hit(RX - 82.0, 113.0, 82.0, 30.0) {
                crate::ui::refresh_fetch(&a);
                a.borrow().overlay_canvas.queue_draw();
            } else if hit(RX - 76.0, 181.0, 76.0, 30.0) {
                crate::ui::open_fetch_extended(&a);
                a.borrow().window.present();
            } else if hit(RX - 240.0, 246.0, 240.0, 32.0) {
                let idx = ((x - (RX - 240.0)) / 80.0).floor().clamp(0.0, 2.0) as i32;
                { let mut s = a.borrow_mut(); s.config.fetch_rain = idx; if idx > 0 { s.config.hacker_rain = true; } }
                persist(&a);
                a.borrow().queue_draw_all();
                a.borrow().overlay_canvas.queue_draw();
            }
        }
        5 => {
            if x >= TX - 6.0 && x <= RX && y >= 62.0 && y <= 238.0 {
                let row = ((y - 62.0) / 44.0).floor() as usize;
                if row < 4 {
                    let ids: [&'static str; 4] = ["beh_cursor", "beh_copy", "beh_smart", "beh_paste"];
                    let before = {
                        let s = a.borrow();
                        match row { 0 => s.config.cursor_blink, 1 => s.config.copy_on_select, 2 => s.config.smart_predictions, _ => s.config.paste_guard }
                    };
                    {
                        let mut s = a.borrow_mut();
                        match row {
                            0 => s.config.cursor_blink = !before, 1 => s.config.copy_on_select = !before,
                            2 => s.config.smart_predictions = !before, _ => s.config.paste_guard = !before,
                        }
                    }
                    set_toggle(w, &a, ids[row], before, !before);
                    a.borrow().queue_draw_all();
                }
            } else if hit(RX - 280.0, 262.0, 280.0, 32.0) {
                let steps = [1000, 5000, 10000, 50000];
                let idx = (((x - (RX - 280.0)) / 70.0).floor() as usize).min(3);
                { let mut s = a.borrow_mut(); s.config.scrollback_limit = steps[idx]; }
                persist(&a);
                for t in a.borrow().tabs.clone() { t.borrow().grid.borrow_mut().set_scrollback_limit(steps[idx] as usize); }
            } else if hit(TX - 6.0, 331.0, 44.0, 28.0) {
                let before = a.borrow().broadcast;
                { let mut s = a.borrow_mut(); s.broadcast = !before; s.config.broadcast = s.broadcast; }
                set_toggle(w, &a, "beh_broadcast", before, !before);
                crate::ui::update_status(&a);
            }
        }
        _ => {
            if hit(SX + 16.0, 124.0, 112.0, 30.0) {
                let path = config::terminal_conf_path();
                if let Some(dir) = path.parent() { let _ = std::process::Command::new("xdg-open").arg(dir).spawn(); }
            } else if hit(SX + 138.0, 124.0, 84.0, 30.0) {
                let fresh = Config::load();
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
                crate::ui::notify(&a, "Settings reloaded", "finn-terminal.conf", "refresh-cw");
            } else if hit(RX - 44.0, 78.0, 34.0, 34.0) {
                gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_text("~/.config/finn/finn-terminal.conf");
                crate::ui::notify(&a, "Path copied", "~/.config/finn/finn-terminal.conf", "copy");
            }
        }
    }
    w.queue_draw();
}
