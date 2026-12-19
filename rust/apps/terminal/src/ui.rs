//! v6 UI shell: custom Cairo chrome, overlays, panels and terminal wiring.

use std::{cell::{Cell, RefCell}, rc::Rc, time::Instant};

use finn_ui::glass::{rounded_rect_path, GlassWindow};
use gtk::{cairo, gdk, glib, prelude::*, Align, Box, DrawingArea, Orientation};

use crate::{
    config::{self, Config},
    fetch::{self, FetchInfo},
    render::{self, text_mono, text_ui, fill_round, stroke_round, draw_icon, brand_mark, ui_width, mono_width},
    state::{AppState, MenuEntry, OverlayState},
    system,
    terminal,
    theme::{self, Rgb},
};

fn cfg_rgb(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, color: Rgb, a: f64) {
    fill_round(cr, x, y, w, h, 0.0, color, a);
}

fn top_round_path(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w * 0.5).min(h * 0.5);
    cr.move_to(x + r, y);
    cr.line_to(x + w - r, y);
    cr.arc(x + w - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
    cr.line_to(x + w, y + h);
    cr.line_to(x, y + h);
    cr.line_to(x, y + r);
    cr.arc(x + r, y + r, r, std::f64::consts::PI, std::f64::consts::PI * 1.5);
    cr.close_path();
}

fn bottom_round_path(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w * 0.5).min(h * 0.5);
    cr.move_to(x, y);
    cr.line_to(x + w, y);
    cr.line_to(x + w, y + h - r);
    cr.arc(x + w - r, y + h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
    cr.line_to(x + r, y + h);
    cr.arc(x + r, y + h - r, r, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
    cr.close_path();
}

pub fn build_app(glass: &GlassWindow, start_dir: std::path::PathBuf) -> Rc<RefCell<AppState>> {
    let root_overlay = gtk::Overlay::new();
    let root_box = Box::new(Orientation::Vertical, 0);

    let header = DrawingArea::new();
    header.set_size_request(-1, 48);
    header.set_hexpand(true);
    header.set_can_focus(true);
    header.add_events(gdk::EventMask::BUTTON_PRESS_MASK | gdk::EventMask::BUTTON_RELEASE_MASK
        | gdk::EventMask::POINTER_MOTION_MASK | gdk::EventMask::KEY_PRESS_MASK
        | gdk::EventMask::BUTTON1_MOTION_MASK);

    let status = DrawingArea::new();
    status.set_size_request(-1, 28);
    status.set_hexpand(true);

    let content_holder = Box::new(Orientation::Horizontal, 0);
    content_holder.set_hexpand(true);
    content_holder.set_vexpand(true);

    let rail = DrawingArea::new();
    rail.set_size_request(236, -1);
    rail.set_halign(Align::Start);
    rail.set_valign(Align::Fill);
    rail.set_margin_bottom(28);
    rail.add_events(gdk::EventMask::BUTTON_PRESS_MASK | gdk::EventMask::POINTER_MOTION_MASK);

    let overlay_canvas = DrawingArea::new();
    overlay_canvas.set_hexpand(true);
    overlay_canvas.set_vexpand(true);
    overlay_canvas.set_halign(Align::Fill);
    overlay_canvas.set_valign(Align::Fill);
    overlay_canvas.set_can_focus(true);
    overlay_canvas.add_events(gdk::EventMask::BUTTON_PRESS_MASK | gdk::EventMask::BUTTON_RELEASE_MASK
        | gdk::EventMask::POINTER_MOTION_MASK | gdk::EventMask::KEY_PRESS_MASK | gdk::EventMask::SCROLL_MASK);

    let cfg = config::Config::load();
    let schemes = theme::load_schemes();
    let font_family = if !cfg.font_family.is_empty() && config::monospace_fonts().iter().any(|f| f == &cfg.font_family) {
        cfg.font_family.clone()
    } else { config::preferred_mono_font() };
    let font_size = cfg.font_size as f64;
    let mut cfg = cfg;
    cfg.font_family = font_family.clone();
    let fetch_info = fetch::collect(&schemes.get(cfg.color_scheme.max(0) as usize).unwrap_or(&schemes[0]));
    let window = glass.window().clone();
    let state = AppState {
        config: cfg,
        schemes,
        font_family,
        font_size,
        tabs: Vec::new(),
        tab_icons: std::collections::HashMap::new(),
        active_id: 0,
        next_id: 1,
        split_left: None,
        split_right: None,
        broadcast: false,
        window,
        root_overlay,
        root_box,
        header,
        rail,
        status,
        content_holder,
        overlay_canvas,
        overlay: OverlayState::None,
        menu_hover: None,
        toasts: Vec::new(),
        fetch_info,
        status_data: RefCell::new(crate::state::StatusData::default()),
        cpu: system::CpuSampler::new(),
        editing_tab: None,
        edit_text: String::new(),
        pending_paste: None,
        allow_close: false,
        start_dir,
        rain_tick: 0,
        split_ratio: 0.5,
        drag_tab: None,
        settings_window: None,
        search_focus_tick: 0,
        last_bell: false,
        started: Instant::now(),
        vertical_box: None,
        right_col: None,
    };
    let app = Rc::new(RefCell::new(state));

    {
        let s = app.borrow();
        let root = s.root_box.clone();
        let header = s.header.clone();
        let content_holder = s.content_holder.clone();
        let status = s.status.clone();
        let content_row = Box::new(Orientation::Horizontal, 0);
        content_row.set_vexpand(true);
        content_row.set_hexpand(true);
        content_row.pack_start(&content_holder, true, true, 0);
        root.pack_start(&header, false, false, 0);
        root.pack_start(&content_row, true, true, 0);
        root.pack_start(&status, false, false, 0);
    }

    finn_ui::theme();
    // theme() is idempotent; do not re-run per build.

    setup_header(&app);
    setup_rail(&app);
    setup_status(&app);
    setup_overlay(&app);

    {
        let root_overlay = app.borrow().root_overlay.clone();
        let root_box = app.borrow().root_box.clone();
        let rail = app.borrow().rail.clone();
        let overlay_canvas = app.borrow().overlay_canvas.clone();
        root_overlay.add(&root_box);
        root_overlay.add_overlay(&rail);
        root_overlay.add_overlay(&overlay_canvas);
        root_overlay.set_overlay_pass_through(&rail, false);
        root_overlay.set_overlay_pass_through(&overlay_canvas, true);
    }

    connect_window_events(&app);
    apply_layout(&app, false);
    app
}

pub(crate) fn apply_layout(app: &Rc<RefCell<AppState>>, resize: bool) {
    let (vertical, show_status) = {
        let s = app.borrow();
        (s.config.tab_position == "vertical", s.config.show_status_bar)
    };
    {
        let s = app.borrow();
        s.rail.set_visible(vertical);
        s.rail.set_margin_bottom(if show_status { 28 } else { 0 });
        s.status.set_visible(show_status);
        s.content_holder.set_margin_start(if vertical { 236 } else { 0 });
    }
    app.borrow().header.queue_draw();
    app.borrow().rail.queue_draw();
    app.borrow().status.queue_draw();
    if resize { terminal::resize_all(app); }
    app.borrow().queue_draw_all();
}

fn sync_overlay(app: &Rc<RefCell<AppState>>) {
    let (visible, pass, focus) = {
        let s = app.borrow();
        let active = !matches!(s.overlay, OverlayState::None);
        (active || !s.toasts.is_empty(), !active, active)
    };
    let (canvas, root) = { let s = app.borrow(); (s.overlay_canvas.clone(), s.root_overlay.clone()) };
    canvas.set_visible(visible);
    root.set_overlay_pass_through(&canvas, pass);
    if focus { canvas.grab_focus(); }
    canvas.queue_draw();
}

pub fn start(app: &Rc<RefCell<AppState>>) {
    {
        let mut s = app.borrow_mut();
        s.config.save();
        s.config.save_runtime_theme();
    }
    apply_layout(app, false);
    add_tab(app);
    focus_active(app);
    update_status(app);

    {
        let a = app.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
            let panes: Vec<_> = a.borrow().tabs.clone();
            for pane in panes { terminal::tick_scroll(&pane); }
            glib::ControlFlow::Continue
        });
    }
    {
        let a = app.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(110), move || {
            let (hacker, rain, ticking) = {
                let mut s = a.borrow_mut();
                s.rain_tick = s.rain_tick.wrapping_add(1);
                let sch = s.current_scheme();
                (sch.is_hacker(), s.config.hacker_rain, true)
            };
            if ticking {
                let panes: Vec<_> = a.borrow().tabs.clone();
                for pane in panes {
                    let mut p = pane.borrow_mut();
                    p.rain_tick = p.rain_tick.wrapping_add(1);
                    if hacker { p.area.queue_draw(); }
                }
                if hacker { a.borrow().overlay_canvas.queue_draw(); }
                let _ = rain;
            }
            glib::ControlFlow::Continue
        });
    }
    {
        let a = app.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(530), move || {
            let blink = a.borrow().config.cursor_blink;
            let panes: Vec<_> = a.borrow().tabs.clone();
            for pane in panes {
                let mut p = pane.borrow_mut();
                if blink {
                    if p.has_focus { p.cursor_on = !p.cursor_on; p.area.queue_draw(); }
                } else if !p.cursor_on { p.cursor_on = true; p.area.queue_draw(); }
            }
            glib::ControlFlow::Continue
        });
    }
    {
        let a = app.clone();
        glib::timeout_add_seconds_local(1, move || {
            update_status(&a);
            let now = Instant::now();
            let has_toasts = { let mut s = a.borrow_mut(); let before = s.toasts.len(); s.toasts.retain(|t| t.expires > now); before != s.toasts.len() };
            if has_toasts { sync_overlay(&a); }
            else { let s = a.borrow(); if s.overlay_canvas.is_visible() { s.overlay_canvas.queue_draw(); } }
            glib::ControlFlow::Continue
        });
    }
}

pub fn update_status(app: &Rc<RefCell<AppState>>) {
    let cpu = app.borrow_mut().cpu.sample();
    let (mu, mt, mp) = system::mem_info();
    let (_du, _dt, dp) = system::disk_info();
    let (l1, _l2, _l3) = system::load_avg();
    let gpu = system::gpu_usage();
    let time = system::local_time();
    let elapsed = app.borrow().started.elapsed().as_secs_f32();
    let exit = app.borrow().active_pane().and_then(|p| *p.borrow().exit_code.borrow());
    let sd = crate::state::StatusData {
        cpu, mem_used: mu, mem_total: mt, mem_pct: mp, disk_pct: dp, gpu,
        load: l1, time,
        exit,
        cmd_text: format!("{:.1} s · exit {}", elapsed, exit.unwrap_or(0)),
        cmd_ok: exit.unwrap_or(0) == 0,
    };
    *app.borrow().status_data.borrow_mut() = sd;
    app.borrow().status.queue_draw();
    app.borrow().header.queue_draw();
}

pub fn add_tab(app: &Rc<RefCell<AppState>>) {
    let id = { let mut s = app.borrow_mut(); let id = s.next_id; s.next_id += 1; id };
    let pane = terminal::new_pane(app, id);
    { let mut s = app.borrow_mut(); s.tabs.push(pane); s.active_id = id; }
    show_active(app);
    refresh_tabs(app);
    focus_active(app);
}

pub fn refresh_tabs(app: &Rc<RefCell<AppState>>) {
    let s = app.borrow();
    s.header.queue_draw();
    s.rail.queue_draw();
    s.status.queue_draw();
}

fn select_tab(app: &Rc<RefCell<AppState>>, id: u64) {
    let changed = { let mut s = app.borrow_mut(); if s.active_id == id { false } else { s.active_id = id; true } };
    if changed {
        if let Some(area) = app.borrow().tab_by_id(id).map(|p| p.borrow().area.clone()) { area.grab_focus(); }
        refresh_tabs(app);
        show_active(app);
        app.borrow().queue_draw_all();
        let search_open = matches!(app.borrow().overlay, OverlayState::Search { .. });
        if search_open { update_search(app); }
    }
}

fn show_active(app: &Rc<RefCell<AppState>>) {
    let (content, tabs, sl, sr, active_id) = {
        let s = app.borrow();
        (s.content_holder.clone(), s.tabs.clone(), s.split_left, s.split_right, s.active_id)
    };
    for tab in &tabs {
        let area = tab.borrow().area.clone();
        if let Some(parent) = area.parent() {
            if let Some(c) = parent.downcast_ref::<gtk::Container>() { c.remove(&area); }
        }
    }
    let kids: Vec<gtk::Widget> = content.children();
    for k in kids { content.remove(&k); }
    let left = sl.and_then(|id| tabs.iter().find(|t| t.borrow().id == id).cloned());
    let right = sr.and_then(|id| tabs.iter().find(|t| t.borrow().id == id).cloned());
    if let (Some(left), Some(right)) = (left, right) {
        if left.borrow().id != right.borrow().id {
            let paned = gtk::Paned::new(Orientation::Horizontal);
            paned.set_hexpand(true);
            paned.set_vexpand(true);
            let la = left.borrow().area.clone();
            let ra = right.borrow().area.clone();
            paned.pack1(&la, true, true);
            paned.pack2(&ra, true, true);
            let inited = Rc::new(Cell::new(false));
            paned.connect_size_allocate(move |p, alloc| {
                if !inited.replace(true) { p.set_position(alloc.width() / 2); }
            });
            paned.set_position(520);
            content.pack_start(&paned, true, true, 0);
            paned.show_all();
            la.show(); ra.show();
            return;
        }
    }
    if let Some(tab) = tabs.iter().find(|t| t.borrow().id == active_id).cloned() {
        let area = tab.borrow().area.clone();
        content.pack_start(&area, true, true, 0);
        area.show();
    }
}

pub fn focus_active(app: &Rc<RefCell<AppState>>) {
    if !matches!(app.borrow().overlay, OverlayState::None) { return; }
    if let Some(area) = app.borrow().active_pane().map(|p| p.borrow().area.clone()) { area.grab_focus(); }
}

fn request_close_tab(app: &Rc<RefCell<AppState>>, id: u64) {
    let (count, confirm) = { let s = app.borrow(); (s.tabs.len(), s.config.close_confirm) };
    if count <= 1 {
        if confirm { show_close_last_tab_alert(app); }
        else { app.borrow_mut().allow_close = true; let w = app.borrow().window.clone(); w.close(); }
        return;
    }
    let search_open = matches!(app.borrow().overlay, OverlayState::Search { .. });
    {
        let mut s = app.borrow_mut();
        let Some(pos) = s.tabs.iter().position(|t| t.borrow().id == id) else { return };
        let removed = s.tabs.remove(pos);
        if let Some(src) = removed.borrow().fd_source.borrow_mut().take() { src.remove(); }
        if s.active_id == id {
            let next = s.tabs.get(pos.min(s.tabs.len().saturating_sub(1))).map(|t| t.borrow().id).unwrap_or(0);
            s.active_id = next;
        }
        if s.split_left == Some(id) || s.split_right == Some(id) {
            s.split_left = None; s.split_right = None; s.broadcast = false;
        }
    }
    if search_open { update_search(app); }
    refresh_tabs(app);
    show_active(app);
    focus_active(app);
    terminal::resize_all(app);
}

fn close_other_tabs(app: &Rc<RefCell<AppState>>, keep_id: u64) {
    let removed = {
        let mut s = app.borrow_mut();
        let Some(keep) = s.tabs.iter().find(|t| t.borrow().id == keep_id).cloned() else { return };
        let mut removed = Vec::new();
        for t in s.tabs.drain(..) { if t.borrow().id != keep_id { removed.push(t); } }
        s.tabs = vec![keep];
        s.active_id = keep_id;
        s.split_left = None; s.split_right = None; s.broadcast = false;
        removed
    };
    for t in removed { if let Some(src) = t.borrow().fd_source.borrow_mut().take() { src.remove(); } }
    refresh_tabs(app);
    show_active(app);
    focus_active(app);
    terminal::resize_all(app);
}

pub fn toggle_split(app: &Rc<RefCell<AppState>>) {
    if app.borrow().is_split() {
        {
            let mut s = app.borrow_mut();
            s.split_left = None; s.split_right = None; s.broadcast = false; s.config.broadcast = false; s.config.save();
        }
        show_active(app);
        terminal::resize_all(app);
        refresh_tabs(app);
        focus_active(app);
        return;
    }
    if app.borrow().tabs.len() < 2 { add_tab(app); }
    let (active, ids) = { let s = app.borrow(); (s.active_id, s.tabs.iter().map(|t| t.borrow().id).collect::<Vec<_>>()) };
    let right = ids.iter().copied().find(|id| *id != active).unwrap_or(active);
    {
        let mut s = app.borrow_mut();
        s.split_left = Some(active); s.split_right = Some(right);
        s.config.broadcast = s.broadcast;
    }
    show_active(app);
    terminal::resize_all(app);
    refresh_tabs(app);
    focus_active(app);
}

pub fn toggle_broadcast(app: &Rc<RefCell<AppState>>) {
    let (on, has_split) = {
        let mut s = app.borrow_mut();
        let has = s.is_split();
        if has { s.broadcast = !s.broadcast; }
        let on = s.broadcast; s.config.broadcast = on; s.config.save();
        (on, has)
    };
    if has_split { notify(app, if on { "Broadcast on" } else { "Broadcast off" }, "broadcast", "Ctrl+Shift+B · typed input goes to both panes"); }
    refresh_tabs(app);
}

fn switch_tab(app: &Rc<RefCell<AppState>>, delta: isize) {
    let (ids, active) = { let s = app.borrow(); if s.tabs.len() <= 1 { return; } (s.tabs.iter().map(|t| t.borrow().id).collect::<Vec<_>>(), s.active_id) };
    let Some(pos) = ids.iter().position(|id| *id == active) else { return };
    let len = ids.len() as isize;
    select_tab(app, ids[((pos as isize + delta).rem_euclid(len)) as usize]);
}

pub fn zoom_font(app: &Rc<RefCell<AppState>>, delta: i32) {
    { let mut s = app.borrow_mut(); let next = (s.config.font_size + delta).clamp(10, 28); if next == s.config.font_size { return; } s.config.font_size = next; s.font_size = next as f64; s.config.save(); }
    terminal::resize_all(app);
    app.borrow().queue_draw_all();
    redraw_settings(app);
}

fn reset_zoom(app: &Rc<RefCell<AppState>>) {
    { let mut s = app.borrow_mut(); s.config.font_size = 13; s.font_size = 13.0; s.config.save(); }
    terminal::resize_all(app);
    app.borrow().queue_draw_all();
    redraw_settings(app);
}

pub(crate) fn set_scheme(app: &Rc<RefCell<AppState>>, idx: i32) {
    {
        let mut s = app.borrow_mut();
        if s.config.color_scheme == idx { return; }
        s.config.color_scheme = idx;
        let sch = s.current_scheme();
        s.fetch_info = fetch::collect(&sch);
        s.config.save();
        s.config.save_runtime_theme();
    }
    terminal::resize_all(app);
    app.borrow().queue_draw_all();
    redraw_settings(app);
    notify(app, &format!("Theme · {}", app.borrow().current_scheme().name), "theme", "Applied to every open tab and split pane");
}

pub(crate) fn set_font_family(app: &Rc<RefCell<AppState>>, family: &str) {
    { let mut s = app.borrow_mut(); if s.font_family == family { return; } s.font_family = family.to_owned(); s.config.font_family = family.to_owned(); s.config.save(); }
    terminal::resize_all(app);
    app.borrow().queue_draw_all();
    redraw_settings(app);
}

pub(crate) fn refresh_fetch(app: &Rc<RefCell<AppState>>) {
    {
        let mut s = app.borrow_mut();
        let sch = s.current_scheme();
        s.fetch_info = fetch::collect(&sch);
    }
    let panes: Vec<_> = app.borrow().tabs.clone();
    for pane in panes { terminal::refresh_fetch_pane(app, &pane); }
    app.borrow().queue_draw_all();
}

pub(crate) fn open_fetch_extended(app: &Rc<RefCell<AppState>>) {
    app.borrow_mut().overlay = OverlayState::FetchExtended;
    sync_overlay(app);
}

pub fn notify(app: &Rc<RefCell<AppState>>, title: &str, detail: &str, kind: &str) {
    app.borrow_mut().notify(title, detail, kind);
    sync_overlay(app);
}

pub fn show_paste_dialog(app: &Rc<RefCell<AppState>>, lines: usize) {
    app.borrow_mut().overlay = OverlayState::PasteGuard { lines };
    sync_overlay(app);
}

fn show_close_last_tab_alert(app: &Rc<RefCell<AppState>>) {
    let a = app.clone();
    app.borrow_mut().overlay = OverlayState::Alert {
        title: "Close the last tab?".into(),
        body: "This is the last tab. Closing it will close FinnOS Terminal and end the running command.".into(),
        confirm: "Close Window".into(),
        danger: true,
        on_confirm: Rc::new(move || {
            a.borrow_mut().allow_close = true;
            let w = a.borrow().window.clone();
            w.close();
        }),
    };
    sync_overlay(app);
}

fn show_close_window_alert(app: &Rc<RefCell<AppState>>, tabs: usize, split: bool) {
    let a = app.clone();
    let body = if split {
        format!("{tabs} tabs and a split screen are open. Running shells will receive SIGHUP.")
    } else {
        format!("{tabs} tabs are open. Running shells will receive SIGHUP.")
    };
    app.borrow_mut().overlay = OverlayState::Alert {
        title: "Close Terminal?".into(), body, confirm: "Close Window".into(), danger: true,
        on_confirm: Rc::new(move || { a.borrow_mut().allow_close = true; let w = a.borrow().window.clone(); w.close(); }),
    };
    sync_overlay(app);
}

fn close_overlay(app: &Rc<RefCell<AppState>>) {
    app.borrow_mut().overlay = OverlayState::None;
    sync_overlay(app);
    focus_active(app);
}

fn redraw_settings(app: &Rc<RefCell<AppState>>) {
    if let Some(w) = app.borrow().settings_window.clone() { w.queue_draw(); }
}

struct TabRect {
    id: u64,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    close: Option<(f64, f64, f64, f64)>,
}

struct HeaderLayout {
    brand: (f64, f64, f64, f64),
    tabs: Vec<TabRect>,
    add: Option<(f64, f64, f64, f64)>,
    refresh: (f64, f64, f64, f64),
    split: (f64, f64, f64, f64),
    stepper: (f64, f64, f64, f64),
    clear: (f64, f64, f64, f64),
    overflow: (f64, f64, f64, f64),
    controls: (f64, f64, f64, f64),
}

fn header_layout(cr: &cairo::Context, app: &AppState, width: f64) -> HeaderLayout {
    let vertical = app.config.tab_position == "vertical";
    let mut tabs = Vec::new();
    if !vertical {
        let mut x = 49.0;
        for pane in &app.tabs {
            let p = pane.borrow();
            let active = p.id == app.active_id;
            let mut label = if app.config.tab_show_icons {
                format!("{} {}", app.tab_icon(p.id), p.title)
            } else { p.title.clone() };
            if label.is_empty() { label = "Shell".into(); }
            let tw = mono_width(cr, &app.font_family, &label, 12.5, if active { 600 } else { 400 });
            let pad = if active { 12.0 } else { 10.0 };
            let w = pad + 7.0 + 7.0 + tw + if active { 7.0 + 12.0 } else { 0.0 } + pad;
            let close = if active { Some((x + w - pad - 12.0, 18.0, 12.0, 12.0)) } else { None };
            tabs.push(TabRect { id: p.id, x, y: 7.0, w, h: 34.0, close });
            x += w + 4.0;
        }
    }
    let add_x = tabs.last().map(|t| t.x + t.w + 4.0).unwrap_or(49.0);
    HeaderLayout {
        brand: (17.0, 14.0, 20.0, 20.0),
        tabs,
        add: if vertical { None } else { Some((add_x, 10.0, 28.0, 28.0)) },
        refresh: (width - 382.0, 9.0, 30.0, 30.0),
        split: (width - 348.0, 9.0, 30.0, 30.0),
        stepper: (width - 314.0, 9.0, 96.0, 30.0),
        overflow: (width - 214.0, 9.0, 30.0, 30.0),
        clear: (width - 180.0, 9.0, 54.0, 30.0),
        controls: (width - 116.0, 8.0, 100.0, 32.0),
    }
}

fn hit(r: (f64, f64, f64, f64), x: f64, y: f64) -> bool {
    x >= r.0 && y >= r.1 && x <= r.0 + r.2 && y <= r.1 + r.3
}

fn temp_cr() -> Option<(cairo::ImageSurface, cairo::Context)> {
    let surf = cairo::ImageSurface::create(cairo::Format::ARgb32, 8, 8).ok()?;
    let cr = cairo::Context::new(&surf).ok()?;
    (surf, cr).into()
}

fn draw_header(cr: &cairo::Context, app: &AppState, width: f64, height: f64) {
    let sch = app.current_scheme();
    let ch = &sch.chrome;
    let layout = header_layout(cr, app, width);

    let (fill, fa) = ch.title_fill;
    top_round_path(cr, 0.0, 0.0, width, height, 18.0);
    let (r, g, b) = fill.f();
    let grad = cairo::LinearGradient::new(0.0, 0.0, 0.0, height);
    grad.add_color_stop_rgba(0.0, r, g, b, fa);
    grad.add_color_stop_rgba(1.0, r * 0.94, g * 0.94, b * 0.94, fa);
    let _ = cr.set_source(&grad);
    let _ = cr.fill(); cr.new_path();
    let (sr, sg, sb) = ch.title_stroke.0.f();
    cr.set_source_rgba(sr, sg, sb, ch.title_stroke.1);
    cr.set_line_width(1.0);
    top_round_path(cr, 0.5, 0.5, width - 1.0, height - 1.0, 17.5);
    let _ = cr.stroke(); cr.new_path();
    { let (c, a) = ch.hairline; cfg_rgb(cr, 0.0, 47.0, width, 1.0, c, a); }

    let vertical = app.config.tab_position == "vertical";
    if !vertical {
        brand_mark(cr, layout.brand.0, layout.brand.1, layout.brand.2, ch, 1.0);
        for (i, tab) in layout.tabs.iter().enumerate() {
            let pane = match app.tab_by_id(tab.id) { Some(p) => p, None => continue };
            let p = pane.borrow();
            let active = tab.id == app.active_id;
            if active {
                let (f, a) = (ch.tab_active_fill, if ch.light { 0.98 } else { 1.0 });
                fill_round(cr, tab.x, tab.y, tab.w, tab.h, 10.0, f, a);
                stroke_round(cr, tab.x + 0.5, tab.y + 0.5, tab.w - 1.0, tab.h - 1.0, 10.0, ch.tab_active_stroke.0, ch.tab_active_stroke.1, 1.0);
            }
            let pad = if active { 12.0 } else { 10.0 };
            let dot_color = if active { ch.tab_dot_inactive } else {
                if i % 2 == 0 { sch.palette[(i + 1) % 8] } else { sch.palette[(i + 3) % 8] }
            };
            let (dr, dg, db) = dot_color.f();
            cr.set_source_rgba(dr, dg, db, if active { 1.0 } else { 0.85 });
            cr.arc(tab.x + pad + 3.5, tab.y + 17.0, 3.5, 0.0, std::f64::consts::TAU);
            let _ = cr.fill(); cr.new_path();
            let text_color = if active { ch.tab_active_text } else { ch.tab_inactive_text };
            let label = if app.config.tab_show_icons { format!("{} {}", app.tab_icon(p.id), p.title) } else { p.title.clone() };
            let tx = tab.x + pad + 14.0;
            if app.editing_tab == Some(tab.id) {
                fill_round(cr, tab.x + 2.0, tab.y + 2.0, tab.w - 4.0, tab.h - 4.0, 8.0, if ch.light { Rgb::hex(0xFFFFFF) } else { sch.panel }, 1.0);
                stroke_round(cr, tab.x + 2.5, tab.y + 2.5, tab.w - 5.0, tab.h - 5.0, 8.0, sch.accent, 0.9, 1.0);
                let edit = format!("{}▏", app.edit_text);
                text_mono(cr, &app.font_family, tx, 14.0, &edit, 12.5, 500, ch.ink, 1.0, "left");
            } else {
                text_mono(cr, &app.font_family, tx, 14.0, &label, 12.5, if active { 600 } else { 400 }, text_color, 1.0, "left");
            }
            if let Some(cl) = tab.close {
                draw_icon(cr, "x", cl.0, cl.1, cl.2, if ch.light { Rgb::hex(0x525A67) } else { ch.dim }, 0.9);
            }
        }
        if let Some(a) = layout.add {
            draw_icon(cr, "plus", a.0 + 6.5, a.1 + 6.5, 15.0, ch.icon, 0.95);
        }
    }

    let icon = ch.icon;
    draw_icon(cr, "refresh-cw", layout.refresh.0 + 7.0, layout.refresh.1 + 7.0, 16.0, icon, 0.95);
    if app.is_split() {
        fill_round(cr, layout.split.0, layout.split.1, layout.split.2, layout.split.3, 9.0, if ch.light { Rgb::hex(0xFFFFFF) } else { Rgb::hex(0xFFFFFF) }, if ch.light { 0.62 } else { 0.10 });
    }
    draw_icon(cr, "columns-2", layout.split.0 + 7.0, layout.split.1 + 7.0, 16.0, icon, 0.95);
    {
        let s = layout.stepper;
        fill_round(cr, s.0, s.1, s.2, s.3, 9.0, ch.stepper_fill.0, ch.stepper_fill.1);
        stroke_round(cr, s.0 + 0.5, s.1 + 0.5, s.2 - 1.0, s.3 - 1.0, 9.0, ch.stepper_stroke.0, ch.stepper_stroke.1, 1.0);
        draw_icon(cr, "minus", s.0 + 7.0, s.1 + 8.5, 13.0, icon, 0.9);
        text_mono(cr, &app.font_family, s.0 + s.2 * 0.5, s.1 + 8.0, &format!("{} px", app.config.font_size), 11.5, 400, icon, 1.0, "center");
        draw_icon(cr, "plus", s.0 + s.2 - 20.0, s.1 + 8.5, 13.0, icon, 0.9);
    }
    text_ui(cr, layout.clear.0 + 27.0, layout.clear.1 + 8.0, "Clear", 12.5, 500, icon, 1.0, "center");
    draw_icon(cr, "more-horizontal", layout.overflow.0 + 7.0, layout.overflow.1 + 7.0, 16.0, icon, 0.95);

    let c = layout.controls;
    fill_round(cr, c.0, c.1, c.2, c.3, 11.0, ch.control_fill.0, ch.control_fill.1);
    stroke_round(cr, c.0 + 0.5, c.1 + 0.5, c.2 - 1.0, c.3 - 1.0, 11.0, ch.control_stroke.0, ch.control_stroke.1, 1.0);
    draw_icon(cr, "minus", c.0 + 12.5, c.1 + 8.5, 15.0, ch.control_icon, 0.95);
    draw_icon(cr, "maximize-2", c.0 + 40.5, c.1 + 8.5, 15.0, ch.control_icon, 0.95);
    draw_icon(cr, "x", c.0 + 68.5, c.1 + 8.5, 15.0, ch.control_icon, 0.95);
    let _ = &sch;
}

fn setup_header(app: &Rc<RefCell<AppState>>) {
    {
        let a = app.clone();
        app.borrow().header.connect_draw(move |_w, cr| {
            let (w, h) = { let s = a.borrow(); (f64::from(s.header.allocated_width()), f64::from(s.header.allocated_height())) };
            let s = a.borrow();
            draw_header(cr, &s, w, h);
            glib::Propagation::Proceed
        });
    }
    {
        let a = app.clone();
        app.borrow().header.connect_button_press_event(move |w, ev| {
            let width = f64::from(w.allocated_width());
            let (x, y) = ev.position();
            let button = ev.button();
            let surface_cr = temp_cr();
            let Some((_surf, cr)) = surface_cr else { return glib::Propagation::Proceed };
            let layout = { let s = a.borrow(); header_layout(&cr, &s, width) };
            if button == 1 && ev.event_type() == gdk::EventType::DoubleButtonPress {
                for tab in &layout.tabs {
                    if hit((tab.x, tab.y, tab.w, tab.h), x, y) {
                        let title = a.borrow().tab_by_id(tab.id).map(|p| p.borrow().title.clone()).unwrap_or_default();
                        let mut s = a.borrow_mut();
                        s.editing_tab = Some(tab.id); s.edit_text = title;
                        drop(s);
                        w.grab_focus(); w.queue_draw();
                        return glib::Propagation::Stop;
                    }
                }
            }
            if button == 3 {
                for tab in &layout.tabs {
                    if hit((tab.x, tab.y, tab.w, tab.h), x, y) {
                        show_tab_menu(&a, tab.id, tab.x, 52.0);
                        return glib::Propagation::Stop;
                    }
                }
            }
            if button == 2 {
                for tab in &layout.tabs {
                    if hit((tab.x, tab.y, tab.w, tab.h), x, y) {
                        request_close_tab(&a, tab.id);
                        return glib::Propagation::Stop;
                    }
                }
            }
            if button == 1 {
                for tab in &layout.tabs {
                    if let Some(cl) = tab.close {
                        if hit(cl, x, y) { request_close_tab(&a, tab.id); return glib::Propagation::Stop; }
                    }
                    if hit((tab.x, tab.y, tab.w, tab.h), x, y) {
                        select_tab(&a, tab.id);
                        return glib::Propagation::Stop;
                    }
                }
                if hit(layout.brand, x, y) { show_main_menu(&a, 12.0, 52.0); return glib::Propagation::Stop; }
                if let Some(add) = layout.add { if hit(add, x, y) { add_tab(&a); return glib::Propagation::Stop; } }
                if hit(layout.refresh, x, y) { refresh_fetch(&a); return glib::Propagation::Stop; }
                if hit(layout.split, x, y) { toggle_split(&a); return glib::Propagation::Stop; }
                if hit(layout.stepper, x, y) {
                    zoom_font(&a, if x < layout.stepper.0 + layout.stepper.2 * 0.5 { -1 } else { 1 });
                    return glib::Propagation::Stop;
                }
                if hit(layout.clear, x, y) {
                    let active = a.borrow().active_pane();
                    if let Some(p) = active { terminal::clear_screen(&a, &p); }
                    return glib::Propagation::Stop;
                }
                if hit(layout.overflow, x, y) {
                    show_overflow_menu(&a, layout.overflow.0 + 30.0 - 4.0, 52.0);
                    return glib::Propagation::Stop;
                }
                let c = layout.controls;
                if hit(c, x, y) {
                    let third = (x - c.0) / (c.2 / 3.0);
                    let win = a.borrow().window.clone();
                    if third < 1.0 { win.iconify(); }
                    else if third < 2.0 { if win.is_maximized() { win.unmaximize(); } else { win.maximize(); } }
                    else { win.close(); }
                    return glib::Propagation::Stop;
                }
                if a.borrow().editing_tab.is_some() {
                    commit_rename(&a);
                    return glib::Propagation::Stop;
                }
                let win = a.borrow().window.clone();
                let (rx, ry) = ev.root();
                win.begin_move_drag(1, rx as i32, ry as i32, ev.time());
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
    }
    {
        let a = app.clone();
        app.borrow().header.connect_key_press_event(move |_, ev| {
            if a.borrow().editing_tab.is_none() { return glib::Propagation::Proceed; }
            if handle_rename_key(&a, ev) { glib::Propagation::Stop } else { glib::Propagation::Proceed }
        });
    }
}

fn handle_rename_key(app: &Rc<RefCell<AppState>>, ev: &gdk::EventKey) -> bool {
    use gdk::keys::constants as k;
    let key = ev.keyval();
    match key {
        k::Return | k::KP_Enter => { commit_rename(app); true }
        k::Escape => { app.borrow_mut().editing_tab = None; app.borrow().header.queue_draw(); app.borrow().rail.queue_draw(); focus_active(app); true }
        k::BackSpace => { app.borrow_mut().edit_text.pop(); app.borrow().header.queue_draw(); app.borrow().rail.queue_draw(); true }
        _ => {
            if let Some(ch) = key.to_unicode() {
                if !ch.is_control() {
                    app.borrow_mut().edit_text.push(ch);
                    app.borrow().header.queue_draw(); app.borrow().rail.queue_draw();
                    return true;
                }
            }
            false
        }
    }
}

fn commit_rename(app: &Rc<RefCell<AppState>>) {
    let editing = app.borrow_mut().editing_tab.take();
    let Some(id) = editing else { return };
    let text = app.borrow().edit_text.trim().to_owned();
    if let Some(pane) = app.borrow().tab_by_id(id) {
        if !text.is_empty() { let mut p = pane.borrow_mut(); p.title = text; p.renamed = true; }
    }
    app.borrow().header.queue_draw();
    app.borrow().rail.queue_draw();
    focus_active(app);
}

struct RailLayout {
    tabs: Vec<(u64, f64, f64, f64, f64, Option<(f64, f64, f64, f64)>)>,
    new_tab: (f64, f64, f64, f64),
    split: (f64, f64, f64, f64),
    settings: (f64, f64, f64, f64),
}

fn rail_layout(app: &AppState, height: f64) -> RailLayout {
    let mut tabs = Vec::new();
    let mut y = 80.0;
    for pane in &app.tabs {
        let p = pane.borrow();
        let active = p.id == app.active_id;
        let close = if active { Some((12.0 + 212.0 - 10.0 - 12.0, y + 14.0, 12.0, 12.0)) } else { None };
        tabs.push((p.id, 12.0, y, 212.0, 40.0, close));
        y += 42.0;
    }
    RailLayout {
        tabs,
        new_tab: (12.0, height - 144.0, 212.0, 38.0),
        split: (12.0, height - 98.0, 212.0, 32.0),
        settings: (12.0, height - 64.0, 212.0, 32.0),
    }
}

fn draw_rail(cr: &cairo::Context, app: &AppState, width: f64, height: f64) {
    let sch = app.current_scheme();
    let ch = &sch.chrome;
    let (fill, fa) = ch.title_fill;
    let (r, g, b) = fill.f();
    let grad = cairo::LinearGradient::new(0.0, 0.0, 0.0, height);
    grad.add_color_stop_rgba(0.0, r, g, b, fa);
    grad.add_color_stop_rgba(1.0, r * 0.94, g * 0.94, b * 0.94, fa);
    let _ = cr.set_source(&grad);
    cr.rectangle(0.0, 0.0, width, height);
    let _ = cr.fill(); cr.new_path();
    { let (c, a) = ch.hairline; cfg_rgb(cr, width - 1.0, 0.0, 1.0, height, c, a); }
    brand_mark(cr, 18.0, 20.0, 22.0, ch, 1.0);
    text_ui(cr, 50.0, 16.0, "Tabs", 15.0, 600, ch.ink, 1.0, "left");
    let count = app.tabs.len();
    fill_round(cr, 196.0, 18.0, 24.0, 20.0, 6.0, if ch.light { Rgb::hex(0xFFFFFF) } else { Rgb::hex(0xFFFFFF) }, if ch.light { 0.55 } else { 0.10 });
    text_mono(cr, &app.font_family, 208.0, 22.0, &count.to_string(), 11.0, 500, ch.dim, 1.0, "center");
    text_ui(cr, 18.0, 60.0, "OPEN TABS", 10.0, 600, Rgb::hex(if ch.light { 0x6B7280 } else { 0x8FA0B5 }), 1.0, "left");
    let layout = rail_layout(app, height);
    for (id, x, y, w, h, close) in &layout.tabs {
        let Some(pane) = app.tab_by_id(*id) else { continue };
        let p = pane.borrow();
        let active = *id == app.active_id;
        if active {
            fill_round(cr, *x, *y, *w, *h, 10.0, ch.tab_active_fill, if ch.light { 0.98 } else { 1.0 });
            stroke_round(cr, *x + 0.5, *y + 0.5, *w - 1.0, *h - 1.0, 10.0, ch.tab_active_stroke.0, ch.tab_active_stroke.1, 1.0);
        }
        let text_color = if active { ch.tab_active_text } else { ch.tab_inactive_text };
        text_ui(cr, x + 10.0, y + 11.0, &app.tab_icon(*id), 14.0, 400, text_color, 1.0, "left");
        let title = if app.editing_tab == Some(*id) { format!("{}▏", app.edit_text) } else { p.title.clone() };
        text_mono(cr, &app.font_family, x + 34.0, y + 12.0, &title, 12.5, if active { 600 } else { 400 }, text_color, 1.0, "left");
        if let Some(cl) = close {
            draw_icon(cr, "x", cl.0, cl.1, cl.2, if ch.light { Rgb::hex(0x525A67) } else { ch.dim }, 0.9);
        }
    }
    // Bottom actions
    let nt = layout.new_tab;
    fill_round(cr, nt.0, nt.1, nt.2, nt.3, 10.0, ch.control_fill.0, ch.control_fill.1);
    stroke_round(cr, nt.0 + 0.5, nt.1 + 0.5, nt.2 - 1.0, nt.3 - 1.0, 10.0, ch.control_stroke.0, ch.control_stroke.1, 1.0);
    draw_icon(cr, "plus", nt.0 + 12.0, nt.1 + 11.0, 16.0, ch.icon, 0.95);
    text_ui(cr, nt.0 + 36.0, nt.1 + 11.0, "New tab", 13.0, 500, ch.icon, 0.95, "left");
    let sp = layout.split;
    draw_icon(cr, "columns-2", sp.0 + 12.0, sp.1 + 8.0, 16.0, ch.icon, 0.9);
    text_ui(cr, sp.0 + 36.0, sp.1 + 8.0, "Split screen", 13.0, 500, ch.icon, 0.9, "left");
    let se = layout.settings;
    draw_icon(cr, "sliders-horizontal", se.0 + 12.0, se.1 + 8.0, 16.0, ch.icon, 0.9);
    text_ui(cr, se.0 + 36.0, se.1 + 8.0, "Settings", 13.0, 500, ch.icon, 0.9, "left");
    text_mono(cr, &app.font_family, 18.0, height - 22.0, "FinnOS Terminal 1.1.0", 10.5, 400, ch.dim, 0.8, "left");
}

fn setup_rail(app: &Rc<RefCell<AppState>>) {
    app.borrow().rail.set_can_focus(true);
    {
        let a = app.clone();
        app.borrow().rail.connect_draw(move |w, cr| {
            let (w, h) = { let s = a.borrow(); (f64::from(w.allocated_width()), f64::from(s.rail.allocated_height())) };
            let s = a.borrow();
            draw_rail(cr, &s, w, h);
            glib::Propagation::Proceed
        });
    }
    {
        let a = app.clone();
        app.borrow().rail.connect_button_press_event(move |w, ev| {
            let width = f64::from(w.allocated_width());
            let height = f64::from(w.allocated_height());
            let (x, y) = ev.position();
            let button = ev.button();
            let layout = { let s = a.borrow(); rail_layout(&s, height) };
            if button == 1 && ev.event_type() == gdk::EventType::DoubleButtonPress {
                for (id, tx, ty, tw, th, _) in &layout.tabs {
                    if hit((*tx, *ty, *tw, *th), x, y) {
                        let title = a.borrow().tab_by_id(*id).map(|p| p.borrow().title.clone()).unwrap_or_default();
                        { let mut s = a.borrow_mut(); s.editing_tab = Some(*id); s.edit_text = title; }
                        w.grab_focus(); w.queue_draw();
                        return glib::Propagation::Stop;
                    }
                }
            }
            if button == 3 {
                for (id, tx, ty, tw, th, _) in &layout.tabs {
                    if hit((*tx, *ty, *tw, *th), x, y) { show_tab_menu(&a, *id, *tx, *ty + *th + 4.0); return glib::Propagation::Stop; }
                }
            }
            if button == 2 {
                for (id, tx, ty, tw, th, _) in &layout.tabs {
                    if hit((*tx, *ty, *tw, *th), x, y) { request_close_tab(&a, *id); return glib::Propagation::Stop; }
                }
            }
            if button == 1 {
                for (id, tx, ty, tw, th, close) in &layout.tabs {
                    if let Some(cl) = close { if hit(*cl, x, y) { request_close_tab(&a, *id); return glib::Propagation::Stop; } }
                    if hit((*tx, *ty, *tw, *th), x, y) { select_tab(&a, *id); return glib::Propagation::Stop; }
                }
                if hit(layout.new_tab, x, y) { add_tab(&a); return glib::Propagation::Stop; }
                if hit(layout.split, x, y) { toggle_split(&a); return glib::Propagation::Stop; }
                if hit(layout.settings, x, y) { crate::settings::open_settings(&a.clone()); return glib::Propagation::Stop; }
                if x < 48.0 && y < 48.0 { show_main_menu(&a, 12.0, 52.0); return glib::Propagation::Stop; }
                if a.borrow().editing_tab.is_some() { commit_rename(&a); return glib::Propagation::Stop; }
                let win = a.borrow().window.clone();
                let (rx, ry) = ev.root();
                win.begin_move_drag(1, rx as i32, ry as i32, ev.time());
                return glib::Propagation::Stop;
            }
            let _ = width;
            glib::Propagation::Proceed
        });
    }
    {
        let a = app.clone();
        app.borrow().rail.connect_key_press_event(move |_, ev| {
            if a.borrow().editing_tab.is_none() { return glib::Propagation::Proceed; }
            if handle_rename_key(&a, ev) { glib::Propagation::Stop } else { glib::Propagation::Proceed }
        });
    }
}

fn draw_status(cr: &cairo::Context, app: &AppState, width: f64, height: f64) {
    let sch = app.current_scheme();
    let ch = &sch.chrome;
    let sd = app.status_data.borrow();
    bottom_round_path(cr, 0.0, 0.0, width, height, 18.0);
    let (r, g, b) = ch.status_bg.f();
    cr.set_source_rgba(r, g, b, 1.0);
    let _ = cr.fill(); cr.new_path();
    { let (c, a) = ch.status_hairline; cfg_rgb(cr, 0.0, 0.0, width, 1.0, c, a); }
    let cy = height * 0.5;
    let mut x = 14.0;
    let label_size = 10.5;
    let gap = 14.0;
    let draw_pair = |cr: &cairo::Context, x: &mut f64, label: &str, value: &str, vcolor: Rgb| {
        text_mono(cr, &app.font_family, *x, 7.5, label, label_size, 400, ch.status_label, 1.0, "left");
        *x += mono_width(cr, &app.font_family, label, label_size, 400) + 5.0;
        text_mono(cr, &app.font_family, *x, 7.5, value, label_size, 500, vcolor, 1.0, "left");
        *x += mono_width(cr, &app.font_family, value, label_size, 500) + gap;
    };
    if app.config.status_cpu {
        text_mono(cr, &app.font_family, x, 7.5, "CPU", label_size, 400, ch.status_label, 1.0, "left");
        x += mono_width(cr, &app.font_family, "CPU", label_size, 400) + 5.0;
        let cv = format!("{:.0}%", sd.cpu);
        text_mono(cr, &app.font_family, x, 7.5, &cv, label_size, 500, ch.status_value, 1.0, "left");
        x += mono_width(cr, &app.font_family, &cv, label_size, 500) + 5.0;
        fill_round(cr, x, cy - 2.0, 38.0, 4.0, 2.0, ch.status_track, 1.0);
        let fw = (38.0 * (sd.cpu.clamp(0.0, 100.0) / 100.0)).max(1.0);
        fill_round(cr, x, cy - 2.0, fw, 4.0, 2.0, ch.status_accent, 1.0);
        x += 38.0 + gap;
    }
    if app.config.status_ram {
        let v = format!("{:.1}/{:.0}", sd.mem_used, sd.mem_total);
        draw_pair(cr, &mut x, "RAM", &v, ch.status_value);
    }
    if app.config.status_disk {
        let v = format!("{:.0}%", sd.disk_pct);
        let color = if sd.disk_pct >= 85.0 { ch.status_bad } else { ch.status_value };
        draw_pair(cr, &mut x, "DISK", &v, color);
    }
    if app.config.status_gpu {
        let v = sd.gpu.map(|v| format!("{:.0}%", v)).unwrap_or_else(|| "—".into());
        draw_pair(cr, &mut x, "GPU", &v, ch.status_value);
    }
    // Right cluster
    let mut items: Vec<(String, Rgb, u16, f64)> = Vec::new();
    if app.config.status_cmd {
        items.push(("✓".into(), if sd.cmd_ok { ch.status_good } else { ch.status_bad }, 600, 5.0));
        items.push((sd.cmd_text.clone(), if sd.cmd_ok { ch.status_good } else { ch.status_bad }, 400, gap));
    }
    if app.config.status_load {
        items.push((format!("{:.2}", sd.load), ch.status_label, 400, gap));
    }
    if app.config.status_clock {
        items.push((sd.time.clone(), ch.status_value, 600, 0.0));
    }
    let mut total = 0.0;
    for (txt, _, w, g) in &items { total += mono_width(cr, &app.font_family, txt, label_size, *w) + g; }
    let mut rx = (width - 14.0 - total).max(x);
    for (txt, col, weight, g) in items {
        text_mono(cr, &app.font_family, rx, 7.5, &txt, label_size, weight, col, 1.0, "left");
        rx += mono_width(cr, &app.font_family, &txt, label_size, weight) + g;
    }
}

fn setup_status(app: &Rc<RefCell<AppState>>) {
    {
        let a = app.clone();
        app.borrow().status.connect_draw(move |w, cr| {
            let s = a.borrow();
            draw_status(cr, &s, f64::from(w.allocated_width()), f64::from(w.allocated_height()));
            glib::Propagation::Proceed
        });
    }
}

const PANEL_DARK: u32 = 0x101827;

fn draw_toggle(cr: &cairo::Context, x: f64, y: f64, on: bool, hacker: bool, light_theme: bool) {
    let track = if on {
        if hacker { Rgb::hex(0x39FF88) } else { Rgb::hex(0x007BFF) }
    } else if light_theme { Rgb::hex(0xD5DAE3) } else { Rgb::hex(0xFFFFFF).mix(Rgb::hex(0x101827), 0.82) };
    fill_round(cr, x, y, 38.0, 22.0, 11.0, track, if on { 1.0 } else { 0.45 });
    let knob = if hacker && on { Rgb::hex(0x051008) } else if light_theme { Rgb::hex(0xFFFFFF) } else if on { Rgb::hex(0xEDE9E1) } else { Rgb::hex(0x9FB0C9) };
    let kx = x + if on { 17.0 } else { 3.0 };
    let (r, g, b) = knob.f();
    cr.set_source_rgba(r, g, b, 1.0);
    cr.arc(kx + 9.0, y + 2.0 + 9.0, 9.0, 0.0, std::f64::consts::TAU);
    let _ = cr.fill(); cr.new_path();
}

fn draw_slider(cr: &cairo::Context, x: f64, y: f64, w: f64, frac: f64, color: Rgb, track: Rgb, track_a: f64) {
    fill_round(cr, x, y, w, 8.0, 4.0, track, track_a);
    let fw = (w * frac.clamp(0.0, 1.0)).max(0.0);
    if fw > 0.0 { fill_round(cr, x, y, fw, 8.0, 4.0, color, 1.0); }
    let tx = x + fw - 9.0;
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.arc(tx + 9.0, y + 4.0, 9.0, 0.0, std::f64::consts::TAU);
    let _ = cr.fill(); cr.new_path();
}

fn wrap_lines(cr: &cairo::Context, text: &str, size: f64, weight: u16, max_w: f64) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let candidate = if cur.is_empty() { word.to_owned() } else { format!("{cur} {word}") };
        if ui_width(cr, &candidate, size, weight) > max_w && !cur.is_empty() {
            lines.push(cur);
            cur = word.to_owned();
        } else { cur = candidate; }
    }
    if !cur.is_empty() { lines.push(cur); }
    lines
}

fn draw_appearance(cr: &cairo::Context, app: &AppState, width: f64, height: f64) {
    let _ = height;
    let sch = app.current_scheme();
    let hacker = sch.is_hacker();
    let ch = &sch.chrome;
    let px = width - 376.0;
    let py = if hacker { 52.0 } else { 56.0 };
    let pw = 360.0;
    let ph = if hacker { 626.0 } else { 622.0 };
    let ink = if hacker { Rgb::hex(0xCFFFE2) } else { Rgb::hex(0xF2F4F8) };
    let dim = if hacker { Rgb::hex(0x57B985) } else { Rgb::hex(0x9FB0C9) };
    let section = if hacker { Rgb::hex(0x57B985) } else { Rgb::hex(0xA9BAD2) };
    let border = if hacker { Rgb::hex(0x39FF88) } else { Rgb::hex(0xFFFFFF) };
    let border_a = if hacker { 0.19 } else { 0.15 };
    fill_round(cr, px + 4.0, py + 6.0, pw, ph, 18.0, Rgb::hex(0x000000), 0.35);
    let panel_bg = if hacker { Rgb::hex(0x08140C) } else { Rgb::hex(PANEL_DARK) };
    fill_round(cr, px, py, pw, ph, 18.0, panel_bg, 0.965);
    stroke_round(cr, px + 0.5, py + 0.5, pw - 1.0, ph - 1.0, 18.0, border, border_a, 1.0);
    text_ui(cr, px + 20.0, py + 18.0, "Appearance", 17.0, 600, ink, 1.0, "left");
    draw_icon(cr, "x", px + 324.0, py + 20.0, 16.0, if hacker { Rgb::hex(0x39FF88) } else { Rgb::hex(0x9EA9BC) }, 0.95);
    text_ui(cr, px + 20.0, py + 42.0, "Color, font and window", 12.0, 400, dim, 1.0, "left");
    let scheme_y = if hacker { 88.0 } else { 92.0 };
    text_ui(cr, px + 20.0, py + if hacker { 70.0 } else { 72.0 }, "COLOR SCHEME", 10.5, 600, section, 1.0, "left");
    let schemes: Vec<_> = app.schemes.iter().take(8).collect();
    for (i, s) in schemes.iter().enumerate() {
        let col = i % 2;
        let row = i / 2;
        let step = if hacker { 34.0 } else { 36.0 };
        let x = px + if col == 0 { 16.0 } else { 184.0 };
        let y = py + scheme_y + row as f64 * step;
        let selected = i as i32 == app.config.color_scheme;
        if selected {
            let fill = if hacker { Rgb::hex(0x39FF88) } else { Rgb::hex(0xFFFFFF) };
            fill_round(cr, x, y, 160.0, 30.0, 8.0, fill, if hacker { 0.12 } else { 0.10 });
            stroke_round(cr, x + 0.5, y + 0.5, 159.0, 29.0, 8.0, if hacker { Rgb::hex(0x39FF88) } else { Rgb::hex(0x4DA3FF) }, if hacker { 1.0 } else { 0.6 }, 1.0);
        }
        for (j, dot) in s.swatch.iter().enumerate() {
            let (r, g, b) = dot.f();
            cr.set_source_rgba(r, g, b, 1.0);
            cr.arc(x + 8.0 + 2.5 + j as f64 * 9.0, y + 15.0, 2.5, 0.0, std::f64::consts::TAU);
            let _ = cr.fill(); cr.new_path();
        }
        let (tc, tw) = if selected { (ink, 600) } else if hacker { (Rgb::hex(0x9BD8B2), 400) } else { (Rgb::hex(0xC7D2E2), 400) };
        text_ui(cr, x + 52.0, y + 8.0, &s.name, 11.5, tw, tc, 1.0, "left");
    }
    if !hacker {
        text_ui(cr, px + 20.0, py + 248.0, "FONT", 10.5, 600, section, 1.0, "left");
        fill_round(cr, px + 16.0, py + 266.0, 328.0, 38.0, 10.0, Rgb::hex(0xFFFFFF), 0.07);
        stroke_round(cr, px + 16.5, py + 266.5, 327.0, 37.0, 10.0, Rgb::hex(0xFFFFFF), 0.14, 1.0);
        text_ui(cr, px + 28.0, py + 277.0, &app.font_family, 12.5, 500, ink, 1.0, "left");
        text_ui(cr, px + 132.0, py + 277.0, "· AaBb 0123", 12.5, 400, dim, 1.0, "left");
        draw_icon(cr, "chevron-down", px + 318.0, py + 278.0, 14.0, dim, 0.9);
        text_ui(cr, px + 20.0, py + 323.0, "Font size", 12.5, 400, Rgb::hex(0xD5DEEE), 1.0, "left");
        let sx = px + 244.0; let sy = py + 312.0;
        fill_round(cr, sx, sy, 100.0, 30.0, 9.0, Rgb::hex(0xFFFFFF), 0.07);
        stroke_round(cr, sx + 0.5, sy + 0.5, 99.0, 29.0, 9.0, Rgb::hex(0xFFFFFF), 0.14, 1.0);
        draw_icon(cr, "minus", sx + 8.0, sy + 8.5, 13.0, Rgb::hex(0xC7D2E2), 0.9);
        text_mono(cr, &app.font_family, sx + 50.0, sy + 8.0, &format!("{} px", app.config.font_size), 11.5, 400, ink, 1.0, "center");
        draw_icon(cr, "plus", sx + 79.0, sy + 8.5, 13.0, Rgb::hex(0xC7D2E2), 0.9);
        text_ui(cr, px + 20.0, py + 356.0, "WINDOW", 10.5, 600, section, 1.0, "left");
        text_ui(cr, px + 20.0, py + 380.0, "Blur background", 12.5, 400, Rgb::hex(0xE1E7F0), 1.0, "left");
        draw_toggle(cr, px + 302.0, py + 376.0, app.config.blur_background, false, false);
        text_ui(cr, px + 20.0, py + 414.0, "Transparency", 12.5, 400, Rgb::hex(0xE1E7F0), 1.0, "left");
        text_mono(cr, &app.font_family, px + 334.0, py + 415.0, &format!("{:.0}%", app.config.transparency), 12.0, 400, Rgb::hex(0xDCE5F2), 1.0, "right");
        draw_slider(cr, px + 20.0, py + 444.0, 320.0, app.config.transparency / 100.0, Rgb::hex(0x007BFF), Rgb::hex(0xFFFFFF), 0.15);
        text_ui(cr, px + 20.0, py + 466.0, "0 % = opaque, 100 % = wallpaper only.", 10.5, 400, Rgb::hex(0xC1CEE0), 1.0, "left");
        text_ui(cr, px + 20.0, py + 498.0, "Cursor blink", 12.5, 400, Rgb::hex(0xE1E7F0), 1.0, "left");
        draw_toggle(cr, px + 302.0, py + 494.0, app.config.cursor_blink, false, false);
        text_ui(cr, px + 20.0, py + 532.0, "Copy on select", 12.5, 400, Rgb::hex(0xE1E7F0), 1.0, "left");
        draw_toggle(cr, px + 302.0, py + 528.0, app.config.copy_on_select, false, false);
        cfg_rgb(cr, px + 20.0, py + 566.0, 320.0, 1.0, Rgb::hex(0xFFFFFF), 0.12);
        text_ui(cr, px + 20.0, py + 580.0, "Changes apply live to every open tab and split pane.", 11.0, 400, Rgb::hex(0xC1CEE0), 1.0, "left");
    } else {
        text_ui(cr, px + 20.0, py + 232.0, "EFFECTS", 10.5, 600, section, 1.0, "left");
        let effects: [(&str, bool); 6] = [
            ("Regen", app.config.hacker_rain),
            ("Scanlines", app.config.hacker_scanlines),
            ("Vignette", app.config.hacker_vignette),
            ("Wanderband", app.config.hacker_wanderband),
            ("Glitch", app.config.hacker_glitch),
            ("Cursor glow", app.config.hacker_cursor_glow),
        ];
        for (i, (label, on)) in effects.iter().enumerate() {
            let y = py + 256.0 + i as f64 * 30.0;
            text_ui(cr, px + 20.0, y, label, 12.5, 400, if *on { ink } else { Rgb::hex(0x7FA98D) }, 1.0, "left");
            draw_toggle(cr, px + 302.0, y, *on, true, false);
        }
        text_ui(cr, px + 20.0, py + 446.0, "FETCH RAIN", 10.5, 600, section, 1.0, "left");
        fill_round(cr, px + 20.0, py + 464.0, 320.0, 32.0, 10.0, Rgb::hex(0x0C2416), 1.0);
        stroke_round(cr, px + 20.5, py + 464.5, 319.0, 31.0, 10.0, Rgb::hex(0x1E5E3A), 1.0, 1.0);
        for (i, label) in ["Off", "Subtle", "Strong"].iter().enumerate() {
            let sx = px + 23.0 + i as f64 * 104.0;
            let sel = app.config.fetch_rain == i as i32;
            if sel {
                fill_round(cr, sx, py + 467.0, 102.0, 26.0, 8.0, Rgb::hex(0x39FF88), 0.15);
                stroke_round(cr, sx + 0.5, py + 467.5, 101.0, 25.0, 8.0, Rgb::hex(0x39FF88), 1.0, 1.0);
            }
            text_ui(cr, sx + 51.0, py + 473.0, label, 12.0, 500, if sel { Rgb::hex(0xD9FFE6) } else { Rgb::hex(0x7FA98D) }, 1.0, "center");
        }
        text_ui(cr, px + 20.0, py + 514.0, "Only in the Hacker scheme. The fetch banner follows live.", 11.0, 400, Rgb::hex(0x6FD99A), 1.0, "left");
        cfg_rgb(cr, px + 20.0, py + 560.0, 320.0, 1.0, Rgb::hex(0x39FF88), 0.15);
        text_ui(cr, px + 20.0, py + 576.0, "Changes apply live to every open tab and split pane.", 11.0, 400, Rgb::hex(0x6FD99A), 1.0, "left");
    }
    let _ = (ch, height);
}

struct SearchRects {
    bar: (f64, f64, f64, f64),
    input: (f64, f64, f64, f64),
    case: (f64, f64, f64, f64),
    prev: (f64, f64, f64, f64),
    next: (f64, f64, f64, f64),
    close: (f64, f64, f64, f64),
    count_x: f64,
}

fn search_rects(width: f64) -> SearchRects {
    let bx = width - 446.0;
    let by = 58.0;
    let bar = (bx, by, 428.0, 42.0);
    let input = (bx + 6.0, by + 6.0, 244.0, 30.0);
    let count_x = bx + 6.0 + 244.0 + 3.0 + 22.0;
    let cx0 = bx + 6.0 + 244.0 + 3.0 + 44.0 + 3.0;
    let case = (cx0, by + 7.0, 28.0, 28.0);
    let prev = (cx0 + 31.0, by + 7.0, 28.0, 28.0);
    let next = (cx0 + 62.0, by + 7.0, 28.0, 28.0);
    let close = (cx0 + 98.0, by + 7.0, 28.0, 28.0);
    SearchRects { bar, input, case, prev, next, close, count_x }
}

fn draw_search(cr: &cairo::Context, app: &AppState, width: f64, query: &str, case_sensitive: bool) {
    let sch = app.current_scheme();
    let ch = &sch.chrome;
    let r = search_rects(width);
    fill_round(cr, r.bar.0, r.bar.1 + 2.0, r.bar.2, r.bar.3, 14.0, Rgb::hex(0x000000), 0.25);
    if ch.light {
        fill_round(cr, r.bar.0, r.bar.1, r.bar.2, r.bar.3, 14.0, Rgb::hex(0xFFFFFF), 0.90);
        stroke_round(cr, r.bar.0 + 0.5, r.bar.1 + 0.5, r.bar.2 - 1.0, r.bar.3 - 1.0, 14.0, Rgb::hex(0xFFFFFF), 0.78, 1.0);
    } else {
        fill_round(cr, r.bar.0, r.bar.1, r.bar.2, r.bar.3, 14.0, sch.panel, 0.95);
        stroke_round(cr, r.bar.0 + 0.5, r.bar.1 + 0.5, r.bar.2 - 1.0, r.bar.3 - 1.0, 14.0, Rgb::hex(0xFFFFFF), 0.2, 1.0);
    }
    let input_bg = if ch.light { Rgb::hex(0xFFFFFF) } else { sch.bg };
    fill_round(cr, r.input.0, r.input.1, r.input.2, r.input.3, 9.0, input_bg, 1.0);
    stroke_round(cr, r.input.0 + 0.5, r.input.1 + 0.5, r.input.2 - 1.0, r.input.3 - 1.0, 9.0, Rgb::hex(0x007BFF), 0.95, 1.5);
    let ink = if ch.light { Rgb::hex(0x0F141A) } else { sch.ink };
    let dim = if ch.light { Rgb::hex(0x525866) } else { sch.dim };
    draw_icon(cr, "search", r.input.0 + 9.0, r.input.1 + 8.0, 14.0, dim, 0.9);
    let shown = if query.is_empty() { "Search scrollback…".to_owned() } else { query.to_owned() };
    let tcolor = if query.is_empty() { Rgb::hex(0x868E9B) } else { ink };
    text_mono(cr, &app.font_family, r.input.0 + 30.0, r.input.1 + 7.0, &shown, 12.5, 400, tcolor, 1.0, "left");
    if !query.is_empty() {
        let tw = mono_width(cr, &app.font_family, query, 12.5, 400);
        cfg_rgb(cr, r.input.0 + 30.0 + tw + 1.0, r.input.1 + 8.0, 1.5, 16.0, Rgb::hex(0x007BFF), 0.95);
    }
    let (count, idx) = app.active_pane().map(|p| { let p = p.borrow(); (p.search.matches.len(), p.search.idx) }).unwrap_or((0, None));
    let label = if count == 0 { "0 of 0".to_owned() } else { format!("{} of {}", idx.map(|i| i + 1).unwrap_or(1), count) };
    text_mono(cr, &app.font_family, r.count_x, r.bar.1 + 13.0, &label, 11.5, 400, dim, 1.0, "center");
    if case_sensitive {
        fill_round(cr, r.case.0, r.case.1, r.case.2, r.case.3, 7.0, Rgb::hex(0xDCEBFF), 0.95);
        text_ui(cr, r.case.0 + 14.0, r.case.1 + 6.0, "Aa", 12.0, 600, Rgb::hex(0x007BFF), 1.0, "center");
    } else {
        text_ui(cr, r.case.0 + 14.0, r.case.1 + 6.0, "Aa", 12.0, 600, dim, 1.0, "center");
    }
    draw_icon(cr, "chevron-up", r.prev.0 + 7.0, r.prev.1 + 7.0, 14.0, dim, 0.85);
    draw_icon(cr, "chevron-down", r.next.0 + 7.0, r.next.1 + 7.0, 14.0, dim, 0.85);
    draw_icon(cr, "x", r.close.0 + 8.0, r.close.1 + 8.0, 12.0, dim, 0.85);
}

fn menu_height(entries: &[MenuEntry]) -> f64 {
    let mut h = 12.0;
    for e in entries { h += if e.separator { 9.0 } else { 32.0 }; }
    h
}

fn draw_menu(cr: &cairo::Context, app: &AppState, x: f64, y: f64, w: f64, entries: &[MenuEntry]) {
    let _ = app;
    let h = menu_height(entries);
    fill_round(cr, x + 3.0, y + 5.0, w, h, 14.0, Rgb::hex(0x000000), 0.32);
    fill_round(cr, x, y, w, h, 14.0, Rgb::hex(0xF7F9FC), 0.985);
    stroke_round(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, 14.0, Rgb::hex(0x0F141A), 0.12, 1.0);
    let mut cy = y + 6.0;
    for (i, e) in entries.iter().enumerate() {
        if e.separator {
            cfg_rgb(cr, x + 10.0, cy + 4.0, w - 20.0, 1.0, Rgb::hex(0x0F141A), 0.09);
            cy += 9.0;
            continue;
        }
        let hovered = app.menu_hover == Some(i);
        if hovered && e.enabled {
            fill_round(cr, x + 6.0, cy, w - 12.0, 32.0, 8.0, Rgb::hex(0x0072E5), 1.0);
        }
        let fg = if hovered && e.enabled { Rgb::hex(0xFFFFFF) } else { Rgb::hex(0x0F141A) };
        let fg_a = if e.enabled { 1.0 } else { 0.38 };
        let mut lx = x + 12.0;
        if !e.icon.is_empty() {
            draw_icon(cr, &e.icon, x + 10.0, cy + 8.0, 16.0, fg, fg_a * 0.9);
            lx = x + 34.0;
        }
        text_ui(cr, lx, cy + 7.0, &e.label, 13.0, 500, fg, fg_a, "left");
        if !e.shortcut.is_empty() {
            let sc_col = if hovered && e.enabled { Rgb::hex(0xFFFFFF) } else { Rgb::hex(0x6B7480) };
            text_mono(cr, &app.font_family, x + w - 12.0, cy + 9.0, &e.shortcut, 10.5, 400, sc_col, if hovered && e.enabled { 0.85 } else { fg_a }, "right");
        }
        cy += 32.0;
    }
}

fn draw_alert(cr: &cairo::Context, app: &AppState, width: f64, height: f64, title: &str, body: &str, confirm: &str, danger: bool, icon: &str, icon_color: Rgb, icon_bg: Rgb) {
    cfg_rgb(cr, 0.0, 48.0, width, height - 48.0, Rgb::hex(0x050A12), 0.74);
    let pw = 420.0;
    let ph = 212.0;
    let x = (width - pw) * 0.5;
    let y = (height - ph) * 0.5;
    let sch = app.current_scheme();
    let ch = &sch.chrome;
    fill_round(cr, x + 3.0, y + 5.0, pw, ph, 20.0, Rgb::hex(0x000000), 0.35);
    fill_round(cr, x, y, pw, ph, 20.0, Rgb::hex(PANEL_DARK), 0.985);
    stroke_round(cr, x + 0.5, y + 0.5, pw - 1.0, ph - 1.0, 20.0, Rgb::hex(0xFFFFFF), 0.22, 1.0);
    let iw = 36.0;
    let ix = x + (pw - iw) * 0.5;
    let iy = y + 24.0;
    let (r, g, b) = icon_bg.f();
    cr.set_source_rgba(r, g, b, 0.16);
    cr.arc(ix + 18.0, iy + 18.0, 18.0, 0.0, std::f64::consts::TAU);
    let _ = cr.fill(); cr.new_path();
    let (r, g, b) = icon_color.f();
    cr.set_source_rgba(r, g, b, 0.55);
    cr.set_line_width(1.0);
    cr.arc(ix + 18.0, iy + 18.0, 18.0, 0.0, std::f64::consts::TAU);
    let _ = cr.stroke(); cr.new_path();
    draw_icon(cr, icon, ix + 8.0, iy + 8.0, 20.0, icon_color, 0.95);
    text_ui(cr, x + pw * 0.5, y + 72.0, title, 18.0, 600, Rgb::hex(0xF2F4F8), 1.0, "center");
    let lines = wrap_lines(cr, body, 12.5, 400, 340.0);
    for (i, line) in lines.iter().enumerate() {
        text_ui(cr, x + pw * 0.5, y + 102.0 + i as f64 * 18.0, line, 12.5, 400, Rgb::hex(0xB8C4D8), 1.0, "center");
    }
    let bw1 = 110.0; let bw2 = 150.0; let gap = 10.0;
    let bx = x + (pw - bw1 - bw2 - gap) * 0.5;
    let by = y + 160.0;
    fill_round(cr, bx, by, bw1, 34.0, 10.0, Rgb::hex(0xFFFFFF), 0.07);
    stroke_round(cr, bx + 0.5, by + 0.5, bw1 - 1.0, 33.0, 10.0, Rgb::hex(0xFFFFFF), 0.14, 1.0);
    text_ui(cr, bx + bw1 * 0.5, by + 9.0, "Cancel", 13.0, 500, Rgb::hex(0xF2F4F8), 1.0, "center");
    let cfill = if danger { Rgb::hex(0xB8524C) } else { Rgb::hex(0x007BFF) };
    fill_round(cr, bx + bw1 + gap, by, bw2, 34.0, 10.0, cfill, 1.0);
    text_ui(cr, bx + bw1 + gap + bw2 * 0.5, by + 9.0, confirm, 13.0, 600, Rgb::hex(0xFFFFFF), 1.0, "center");
    let _ = ch;
}

fn alert_buttons(width: f64, height: f64) -> ((f64, f64, f64, f64), (f64, f64, f64, f64)) {
    let pw = 420.0; let ph = 212.0;
    let x = (width - pw) * 0.5; let y = (height - ph) * 0.5;
    let bw1 = 110.0; let bw2 = 150.0; let gap = 10.0;
    let bx = x + (pw - bw1 - bw2 - gap) * 0.5; let by = y + 160.0;
    ((bx, by, bw1, 34.0), (bx + bw1 + gap, by, bw2, 34.0))
}

fn draw_extended(cr: &cairo::Context, app: &AppState, width: f64, height: f64) {
    let sch = app.current_scheme();
    let (r, g, b) = sch.bg.f();
    cr.set_source_rgba(r, g, b, 0.965);
    cr.rectangle(0.0, 48.0, width, height - 48.0);
    let _ = cr.fill(); cr.new_path();
    let key_count = std::fs::read_to_string(config::agents_env_path())
        .map(|t| t.lines().filter(|l| !l.trim().is_empty() && l.contains('=')).count())
        .unwrap_or(0);
    render::draw_fetch_extended(cr, 30.0, 98.0, width - 80.0, &sch, &app.fetch_info, &app.font_family, app.tabs.len(), key_count);
}

fn draw_toasts(cr: &cairo::Context, app: &AppState, width: f64) {
    let mut y = 64.0;
    for toast in &app.toasts {
        let x = width - 424.0;
        let w = 400.0;
        let h = 64.0;
        fill_round(cr, x + 3.0, y + 4.0, w, h, 16.0, Rgb::hex(0x000000), 0.30);
        fill_round(cr, x, y, w, h, 16.0, Rgb::hex(PANEL_DARK), 0.97);
        stroke_round(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, 16.0, Rgb::hex(0xFFFFFF), 0.18, 1.0);
        let (icon, color, well) = match toast.kind.as_str() {
            "broadcast" => ("columns-2", Rgb::hex(0x7FA8D4), Rgb::hex(0x4DA3FF)),
            "theme" => ("palette", Rgb::hex(0xA39BC6), Rgb::hex(0xA39BC6)),
            "fetch" => ("refresh-cw", Rgb::hex(0x7FA8D4), Rgb::hex(0x4DA3FF)),
            "error" => ("triangle-alert", Rgb::hex(0xDD8C8C), Rgb::hex(0xB8524C)),
            _ => ("check", Rgb::hex(0x72BDA0), Rgb::hex(0x34D399)),
        };
        fill_round(cr, x + 14.0, y + 16.0, 32.0, 32.0, 10.0, well, 0.14);
        stroke_round(cr, x + 14.5, y + 16.5, 31.0, 31.0, 10.0, well, 0.25, 1.0);
        draw_icon(cr, icon, x + 22.0, y + 24.0, 16.0, color, 0.95);
        text_ui(cr, x + 56.0, y + 13.0, &toast.title, 12.5, 600, Rgb::hex(0xF2F4F8), 1.0, "left");
        text_mono(cr, &app.font_family, x + 56.0, y + 34.0, &toast.detail, 11.5, 400, Rgb::hex(0xB6C4D9), 1.0, "left");
        text_mono(cr, &app.font_family, x + w - 14.0, y + 25.0, "now", 10.5, 400, Rgb::hex(0x9AA7B8), 1.0, "right");
        y += 76.0;
    }
}

fn draw_overlay_canvas(cr: &cairo::Context, app: &AppState, width: f64, height: f64) {
    match &app.overlay {
        OverlayState::None => {}
        OverlayState::Appearance => draw_appearance(cr, app, width, height),
        OverlayState::Search { query, case_sensitive } => draw_search(cr, app, width, query.as_str(), *case_sensitive),
        OverlayState::Menu { x, y, w, entries, .. } => draw_menu(cr, app, *x, *y, *w, entries),
        OverlayState::FetchExtended => draw_extended(cr, app, width, height),
        OverlayState::Alert { title, body, confirm, danger, .. } => {
            draw_alert(cr, app, width, height, title, body, confirm, *danger, "triangle-alert", Rgb::hex(0xD6B274), Rgb::hex(0xFBBF24));
        }
        OverlayState::PasteGuard { lines } => {
            draw_alert(cr, app, width, height, "Paste multiple lines?", &format!("{lines} lines will be pasted into the terminal. Confirm before anything reaches the shell."), "Paste", false, "file-text", Rgb::hex(0x7FA8D4), Rgb::hex(0x4DA3FF));
        }
        OverlayState::ApiKeyPrompt { .. } => {}
    }
    draw_toasts(cr, app, width);
}

fn update_search(app: &Rc<RefCell<AppState>>) {
    let (query, case_sensitive) = match &app.borrow().overlay {
        OverlayState::Search { query, case_sensitive } => (query.clone(), *case_sensitive),
        _ => return,
    };
    if let Some(pane) = app.borrow().active_pane() {
        terminal::set_search_query(&pane, &query, case_sensitive);
    }
    app.borrow().overlay_canvas.queue_draw();
}

fn open_search(app: &Rc<RefCell<AppState>>) {
    let case = app.borrow().config.search_case_sensitive;
    app.borrow_mut().overlay = OverlayState::Search { query: String::new(), case_sensitive: case };
    sync_overlay(app);
    update_search(app);
}

fn close_search(app: &Rc<RefCell<AppState>>) {
    if let Some(pane) = app.borrow().active_pane() { terminal::end_search(&pane); }
    close_overlay(app);
}

fn open_settings(app: &Rc<RefCell<AppState>>) {
    crate::settings::open_settings(app);
}

fn show_menu(app: &Rc<RefCell<AppState>>, x: f64, y: f64, w: f64, entries: Vec<MenuEntry>, title: &str) {
    let width = f64::from(app.borrow().window.allocated_width()).max(1120.0);
    let height = f64::from(app.borrow().window.allocated_height()).max(720.0);
    let mh = menu_height(&entries);
    let mx = x.min(width - w - 12.0).max(8.0);
    let my = y.min(height - mh - 12.0).max(8.0);
    app.borrow_mut().menu_hover = None;
    app.borrow_mut().overlay = OverlayState::Menu { x: mx, y: my, w, entries, title: title.into() };
    sync_overlay(app);
}

pub(crate) fn cycle_tab_icon(app: &Rc<RefCell<AppState>>, id: Option<u64>) {
    const ICONS: [&str; 8] = ["🚀", "🐍", "📊", "🌐", "⚙️", "📁", "✦", "🛠"];
    let id = id.unwrap_or_else(|| app.borrow().active_id);
    let cur = app.borrow().tab_icon(id);
    let idx = ICONS.iter().position(|i| *i == cur).unwrap_or(0);
    let next = ICONS[(idx + 1) % ICONS.len()];
    app.borrow_mut().tab_icons.insert(id, next.to_owned());
    refresh_tabs(app);
    redraw_settings(app);
}

fn show_main_menu(app: &Rc<RefCell<AppState>>, x: f64, y: f64) {
    let a = app.clone();
    let mut items = vec![
        MenuEntry::action("New Tab", "Ctrl+Shift+T", "plus", true, move || add_tab(&a)),
    ];
    { let a = app.clone(); items.push(MenuEntry::action("Open Split Screen", "Ctrl+Shift+D", "columns-2", true, move || toggle_split(&a))); }
    { let a = app.clone(); items.push(MenuEntry::action("Broadcast Input", "Ctrl+Shift+B", "activity", app.borrow().is_split(), move || toggle_broadcast(&a))); }
    items.push(MenuEntry::sep());
    { let a = app.clone(); items.push(MenuEntry::action("Search", "Ctrl+Shift+F", "search", true, move || open_search(&a))); }
    { let a = app.clone(); items.push(MenuEntry::action("Appearance", "Ctrl+Shift+A", "palette", true, move || { a.borrow_mut().overlay = OverlayState::Appearance; sync_overlay(&a); })); }
    { let a = app.clone(); items.push(MenuEntry::action("Hacker scheme", "Ctrl+Shift+H", "activity", true, move || toggle_hacker_scheme(&a))); }
    { let a = app.clone(); items.push(MenuEntry::action("Settings", "Ctrl+,", "sliders-horizontal", true, move || open_settings(&a))); }
    items.push(MenuEntry::sep());
    { let a = app.clone(); items.push(MenuEntry::action("Refresh fetch", "F5", "refresh-cw", true, move || refresh_fetch(&a))); }
    { let a = app.clone(); items.push(MenuEntry::action("Fetch Extended", "", "file-text", true, move || open_fetch_extended(&a))); }
    { let a = app.clone(); items.push(MenuEntry::action("Clear Terminal", "Ctrl+Shift+K", "x", true, move || { let p = a.borrow().active_pane(); if let Some(p) = p { terminal::clear_screen(&a, &p); } })); }
    show_menu(app, x, y, 280.0, items, "menu");
}

fn show_overflow_menu(app: &Rc<RefCell<AppState>>, right_x: f64, y: f64) {
    let a = app.clone();
    let has_sel = !app.borrow().active_pane().map(|p| p.borrow().selection.is_empty()).unwrap_or(true);
    let mut items = vec![
        MenuEntry::action("Copy All Output", "", "copy", true, move || { let p = a.borrow().active_pane(); if let Some(p) = p { terminal::copy_all(&p); notify(&a, "Copied all output", "clipboard", "Scrollback and screen copied"); } }),
    ];
    { let p = app.clone(); items.push(MenuEntry::action("Select All", "", "file-text", true, move || { if let Some(pane) = p.borrow().active_pane() { terminal::select_all(&pane); } })); }
    { let a = app.clone(); items.push(MenuEntry::action("Paste", "Ctrl+Shift+V", "copy", true, move || { let id = a.borrow().active_id; terminal::paste_clipboard(&a, id, false); })); }
    items.push(MenuEntry::sep());
    { let a = app.clone(); items.push(MenuEntry::action("Search", "Ctrl+Shift+F", "search", true, move || open_search(&a))); }
    { let a = app.clone(); items.push(MenuEntry::action("Refresh fetch", "F5", "refresh-cw", true, move || refresh_fetch(&a))); }
    { let a = app.clone(); items.push(MenuEntry::action("Fetch Extended", "", "file-text", true, move || open_fetch_extended(&a))); }
    items.push(MenuEntry::sep());
    { let a = app.clone(); items.push(MenuEntry::action("Appearance", "Ctrl+Shift+A", "palette", true, move || { a.borrow_mut().overlay = OverlayState::Appearance; sync_overlay(&a); })); }
    { let a = app.clone(); items.push(MenuEntry::action("Settings", "Ctrl+,", "sliders-horizontal", true, move || open_settings(&a))); }
    items.push(MenuEntry::sep());
    { let a = app.clone(); items.push(MenuEntry::action("New Tab", "Ctrl+Shift+T", "plus", true, move || add_tab(&a))); }
    { let a = app.clone(); items.push(MenuEntry::action("Open Split Screen", "Ctrl+Shift+D", "columns-2", true, move || toggle_split(&a))); }
    { let a = app.clone(); items.push(MenuEntry::action("Clear Terminal", "Ctrl+Shift+K", "x", true, move || { let p = a.borrow().active_pane(); if let Some(p) = p { terminal::clear_screen(&a, &p); } })); }
    let _ = has_sel;
    show_menu(app, right_x - 292.0, y, 292.0, items, "overflow");
}

fn show_tab_menu(app: &Rc<RefCell<AppState>>, id: u64, x: f64, y: f64) {
    let count = app.borrow().tabs.len();
    let mut items = Vec::new();
    {
        let a = app.clone();
        items.push(MenuEntry::action("Rename", "F2", "file-text", true, move || {
            select_tab(&a, id);
            let title = a.borrow().tab_by_id(id).map(|p| p.borrow().title.clone()).unwrap_or_default();
            { let mut s = a.borrow_mut(); s.editing_tab = Some(id); s.edit_text = title; }
            close_overlay(&a);
            { let w = { let s = a.borrow(); if s.config.tab_position == "vertical" { s.rail.clone() } else { s.header.clone() } }; w.grab_focus(); }
        }));
    }
    {
        let a = app.clone();
        items.push(MenuEntry::action("Choose icon…", "Ctrl+Shift+E", "palette", true, move || cycle_tab_icon(&a, Some(id))));
    }
    items.push(MenuEntry::sep());
    {
        let a = app.clone();
        items.push(MenuEntry::action("Open Split Screen", "Ctrl+Shift+D", "columns-2", true, move || { select_tab(&a, id); toggle_split(&a); }));
    }
    items.push(MenuEntry::sep());
    {
        let a = app.clone();
        items.push(MenuEntry::action("Close Tab", "Ctrl+Shift+W", "x", count > 1, move || request_close_tab(&a, id)));
    }
    {
        let a = app.clone();
        items.push(MenuEntry::action("Close Other Tabs", "", "x", count > 1, move || close_other_tabs(&a, id)));
    }
    show_menu(app, x, y, 258.0, items, "tab");
}

pub fn show_terminal_menu(app: &Rc<RefCell<AppState>>, pane_id: u64, anchor: &impl IsA<gtk::Widget>, x: f64, y: f64) {
    let Some(pane) = app.borrow().tab_by_id(pane_id) else { return };
    let url = terminal::url_at_point(&pane, x, y);
    let has_sel = !pane.borrow().selection.is_empty();
    let (wx, wy) = {
        let win = app.borrow().window.clone();
        anchor.translate_coordinates(&win, x as i32, y as i32).unwrap_or((100, 100))
    };
    let mut items = Vec::new();
    {
        let a = app.clone(); let p = pane.clone();
        items.push(MenuEntry::action("Copy", "Ctrl+Shift+C", "copy", has_sel, move || {
            if terminal::copy_selection_or_screen(&p) { notify(&a, "Copied to clipboard", "clipboard", "Selection copied"); }
        }));
    }
    {
        let a = app.clone();
        items.push(MenuEntry::action("Paste", "Ctrl+Shift+V", "copy", true, move || terminal::paste_clipboard(&a, pane_id, false)));
    }
    {
        let p = pane.clone();
        items.push(MenuEntry::action("Select All", "", "file-text", true, move || terminal::select_all(&p)));
    }
    {
        let a = app.clone(); let p = pane.clone();
        items.push(MenuEntry::action("Copy All Output", "", "copy", true, move || {
            terminal::copy_all(&p); notify(&a, "Copied all output", "clipboard", "Scrollback and screen copied");
        }));
    }
    items.push(MenuEntry::sep());
    { let a = app.clone(); items.push(MenuEntry::action("Search", "Ctrl+Shift+F", "search", true, move || open_search(&a))); }
    { let a = app.clone(); items.push(MenuEntry::action("Refresh fetch", "F5", "refresh-cw", true, move || refresh_fetch(&a))); }
    { let a = app.clone(); items.push(MenuEntry::action("Fetch Extended", "", "file-text", true, move || open_fetch_extended(&a))); }
    items.push(MenuEntry::sep());
    { let a = app.clone(); items.push(MenuEntry::action("Appearance", "Ctrl+Shift+A", "palette", true, move || { a.borrow_mut().overlay = OverlayState::Appearance; sync_overlay(&a); })); }
    { let a = app.clone(); items.push(MenuEntry::action("Settings", "Ctrl+,", "sliders-horizontal", true, move || open_settings(&a))); }
    items.push(MenuEntry::sep());
    {
        let url_c = url.clone();
        items.push(MenuEntry::action("Open URL", "", "arrow-right", !url.is_empty(), move || terminal::open_url(&url_c)));
    }
    items.push(MenuEntry::sep());
    { let a = app.clone(); items.push(MenuEntry::action("New Tab", "Ctrl+Shift+T", "plus", true, move || add_tab(&a))); }
    { let a = app.clone(); items.push(MenuEntry::action("Open Split Screen", "Ctrl+Shift+D", "columns-2", true, move || toggle_split(&a))); }
    items.push(MenuEntry::sep());
    { let a = app.clone(); let p = pane.clone(); items.push(MenuEntry::action("Clear Terminal", "Ctrl+Shift+K", "x", true, move || terminal::clear_screen(&a, &p))); }
    show_menu(app, wx as f64, wy as f64, 292.0, items, "context");
}

fn toggle_hacker_scheme(app: &Rc<RefCell<AppState>>) {
    let idx = app.borrow().schemes.iter().position(|s| s.is_hacker()).unwrap_or(6) as i32;
    let cur = app.borrow().config.color_scheme;
    set_scheme(app, if cur == idx { 0 } else { idx });
}

fn setup_overlay(app: &Rc<RefCell<AppState>>) {
    {
        let a = app.clone();
        app.borrow().overlay_canvas.connect_draw(move |w, cr| {
            let (ww, hh) = (f64::from(w.allocated_width()), f64::from(w.allocated_height()));
            let s = a.borrow();
            draw_overlay_canvas(cr, &s, ww, hh);
            glib::Propagation::Proceed
        });
    }
    let dragging = Rc::new(Cell::new(false));
    {
        let a = app.clone();
        let drag = dragging.clone();
        app.borrow().overlay_canvas.connect_button_press_event(move |w, ev| {
            let width = f64::from(w.allocated_width());
            let height = f64::from(w.allocated_height());
            let (x, y) = ev.position();
            let button = ev.button();
            let state = { let s = a.borrow(); std::mem::discriminant(&s.overlay) };
            let _ = state;
            let kind = {
                let s = a.borrow();
                match &s.overlay {
                    OverlayState::None => 0, OverlayState::Appearance => 1, OverlayState::Search { .. } => 2,
                    OverlayState::Menu { .. } => 3, OverlayState::FetchExtended => 4,
                    OverlayState::Alert { .. } => 5, OverlayState::PasteGuard { .. } => 6,
                    OverlayState::ApiKeyPrompt { .. } => 7,
                }
            };
            match kind {
                1 => {
                    let sch = a.borrow().current_scheme();
                    let hacker = sch.is_hacker();
                    let px = width - 376.0;
                    let py = if hacker { 52.0 } else { 56.0 };
                    let pw = 360.0; let ph = if hacker { 626.0 } else { 622.0 };
                    if hit((px + 308.0, py + 8.0, 40.0, 36.0), x, y) { close_overlay(&a); return glib::Propagation::Stop; }
                    if !hit((px, py, pw, ph), x, y) { close_overlay(&a); return glib::Propagation::Stop; }
                    let scheme_y = if hacker { 88.0 } else { 92.0 };
                    let step = if hacker { 34.0 } else { 36.0 };
                    let n_schemes = a.borrow().schemes.len().min(8);
                    for i in 0..n_schemes {
                        let cx = px + if i % 2 == 0 { 16.0 } else { 184.0 };
                        let cy = py + scheme_y + (i / 2) as f64 * step;
                        if hit((cx, cy, 160.0, 30.0), x, y) { set_scheme(&a, i as i32); return glib::Propagation::Stop; }
                    }
                    if !hacker {
                        if hit((px + 16.0, py + 266.0, 328.0, 38.0), x, y) {
                            let fonts = config::monospace_fonts();
                            let cur_f = a.borrow().font_family.clone();
                            let pos = fonts.iter().position(|f| f == &cur_f).unwrap_or(0);
                            let next = fonts[(pos + 1) % fonts.len()].clone();
                            set_font_family(&a, &next);
                            return glib::Propagation::Stop;
                        }
                        if hit((px + 244.0, py + 312.0, 100.0, 30.0), x, y) {
                            zoom_font(&a, if x < px + 244.0 + 50.0 { -1 } else { 1 });
                            return glib::Propagation::Stop;
                        }
                        if hit((px + 302.0, py + 376.0, 38.0, 22.0), x, y) {
                            { let mut s = a.borrow_mut(); s.config.blur_background = !s.config.blur_background; s.config.save(); }
                            a.borrow().queue_draw_all(); return glib::Propagation::Stop;
                        }
                        if hit((px + 20.0, py + 436.0, 320.0, 24.0), x, y) {
                            drag.set(true);
                            let frac = ((x - (px + 20.0)) / 320.0).clamp(0.0, 1.0);
                            { let mut s = a.borrow_mut(); s.config.transparency = (frac * 100.0).round(); s.config.save(); }
                            a.borrow().queue_draw_all(); a.borrow().overlay_canvas.queue_draw();
                            return glib::Propagation::Stop;
                        }
                        if hit((px + 302.0, py + 494.0, 38.0, 22.0), x, y) {
                            { let mut s = a.borrow_mut(); s.config.cursor_blink = !s.config.cursor_blink; s.config.save(); }
                            a.borrow().queue_draw_all(); return glib::Propagation::Stop;
                        }
                        if hit((px + 302.0, py + 528.0, 38.0, 22.0), x, y) {
                            { let mut s = a.borrow_mut(); s.config.copy_on_select = !s.config.copy_on_select; s.config.save(); }
                            a.borrow().overlay_canvas.queue_draw(); return glib::Propagation::Stop;
                        }
                    } else {
                        for i in 0..6 {
                            let ty = py + 256.0 + i as f64 * 30.0;
                            if hit((px + 302.0, ty, 38.0, 22.0), x, y) {
                                let mut s = a.borrow_mut();
                                match i {
                                    0 => s.config.hacker_rain = !s.config.hacker_rain,
                                    1 => s.config.hacker_scanlines = !s.config.hacker_scanlines,
                                    2 => s.config.hacker_vignette = !s.config.hacker_vignette,
                                    3 => s.config.hacker_wanderband = !s.config.hacker_wanderband,
                                    4 => s.config.hacker_glitch = !s.config.hacker_glitch,
                                    _ => s.config.hacker_cursor_glow = !s.config.hacker_cursor_glow,
                                }
                                s.config.save();
                                drop(s);
                                a.borrow().queue_draw_all();
                                a.borrow().overlay_canvas.queue_draw();
                                redraw_settings(&a);
                                return glib::Propagation::Stop;
                            }
                        }
                        for i in 0..3 {
                            if hit((px + 20.0 + i as f64 * 104.0, py + 464.0, 104.0, 32.0), x, y) {
                                { let mut s = a.borrow_mut(); s.config.fetch_rain = i as i32; s.config.save(); }
                                a.borrow().overlay_canvas.queue_draw();
                                return glib::Propagation::Stop;
                            }
                        }
                    }
                    glib::Propagation::Stop
                }
                2 => {
                    let r = search_rects(width);
                    if button == 1 {
                        if hit(r.close, x, y) { close_search(&a); return glib::Propagation::Stop; }
                        if hit(r.case, x, y) {
                            if let OverlayState::Search { case_sensitive, .. } = &mut a.borrow_mut().overlay { *case_sensitive = !*case_sensitive; }
                            update_search(&a); return glib::Propagation::Stop;
                        }
                        if hit(r.prev, x, y) {
                            if let Some(p) = a.borrow().active_pane() { terminal::search_step(&p, true); }
                            a.borrow().overlay_canvas.queue_draw(); return glib::Propagation::Stop;
                        }
                        if hit(r.next, x, y) {
                            if let Some(p) = a.borrow().active_pane() { terminal::search_step(&p, false); }
                            a.borrow().overlay_canvas.queue_draw(); return glib::Propagation::Stop;
                        }
                        if !hit(r.bar, x, y) { close_search(&a); return glib::Propagation::Stop; }
                    }
                    glib::Propagation::Stop
                }
                3 => {
                    let menu = { let s = a.borrow(); if let OverlayState::Menu { x, y, w, entries, .. } = &s.overlay { Some((*x, *y, *w, entries.to_vec())) } else { None } };
                    let Some((mx, my, mw, entries)) = menu else { return glib::Propagation::Stop; };
                    let mh = menu_height(&entries);
                    if !hit((mx, my, mw, mh), x, y) { close_overlay(&a); return glib::Propagation::Stop; }
                    let mut cy = my + 6.0;
                    for e in entries {
                        if e.separator { cy += 9.0; continue; }
                        if y >= cy && y < cy + 32.0 {
                            if e.enabled {
                                let action = e.action.clone();
                                close_overlay(&a);
                                if let Some(f) = action { f(); }
                            }
                            return glib::Propagation::Stop;
                        }
                        cy += 32.0;
                    }
                    glib::Propagation::Stop
                }
                4 => { close_overlay(&a); glib::Propagation::Stop }
                5 => {
                    if button == 1 {
                        let (cancel, confirm) = alert_buttons(width, height);
                        if hit(cancel, x, y) { close_overlay(&a); return glib::Propagation::Stop; }
                        if hit(confirm, x, y) {
                            let cb = { let s = a.borrow(); match &s.overlay { OverlayState::Alert { on_confirm, .. } => on_confirm.clone(), _ => return glib::Propagation::Stop } };
                            close_overlay(&a);
                            cb();
                            return glib::Propagation::Stop;
                        }
                        if !hit(((width - 420.0) * 0.5, (height - 212.0) * 0.5, 420.0, 212.0), x, y) { close_overlay(&a); }
                    }
                    glib::Propagation::Stop
                }
                6 => {
                    if button == 1 {
                        let (cancel, confirm) = alert_buttons(width, height);
                        if hit(cancel, x, y) { close_overlay(&a); terminal::cancel_paste(&a); return glib::Propagation::Stop; }
                        if hit(confirm, x, y) { close_overlay(&a); terminal::confirm_paste(&a); return glib::Propagation::Stop; }
                    }
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
    }
    {
        let a = app.clone();
        let drag = dragging.clone();
        app.borrow().overlay_canvas.connect_motion_notify_event(move |w, ev| {
            let (x, y) = ev.position();
            if drag.get() {
                let width = f64::from(w.allocated_width());
                let px = width - 376.0;
                let frac = ((x - (px + 20.0)) / 320.0).clamp(0.0, 1.0);
                { let mut s = a.borrow_mut(); s.config.transparency = (frac * 100.0).round(); s.config.save(); }
                a.borrow().queue_draw_all();
                a.borrow().overlay_canvas.queue_draw();
                return glib::Propagation::Stop;
            }
            let menu = { let s = a.borrow(); if let OverlayState::Menu { x: mx, y: my, w: mw, entries, .. } = &s.overlay { Some((*mx, *my, *mw, entries.to_vec())) } else { None } };
            if let Some((mx, my, mw, entries)) = menu {
                let mut cy = my + 6.0;
                let mut hover = None;
                for (i, e) in entries.iter().enumerate() {
                    if e.separator { cy += 9.0; continue; }
                    if hit((mx, cy, mw, 32.0), x, y) { hover = Some(i); }
                    cy += 32.0;
                }
                let changed = { let mut s = a.borrow_mut(); let c = s.menu_hover != hover; s.menu_hover = hover; c };
                if changed { a.borrow().overlay_canvas.queue_draw(); }
            }
            glib::Propagation::Proceed
        });
    }
    {
        let drag = dragging.clone();
        app.borrow().overlay_canvas.connect_button_release_event(move |_, _| { drag.set(false); glib::Propagation::Proceed });
    }
    {
        let a = app.clone();
        app.borrow().overlay_canvas.connect_key_press_event(move |_, ev| {
            use gdk::keys::constants as k;
            let key = ev.keyval();
            let kind = { let s = a.borrow(); match &s.overlay { OverlayState::None => 0, OverlayState::Search { .. } => 2, OverlayState::Alert { .. } => 5, OverlayState::PasteGuard { .. } => 6, _ => 1 } };
            match kind {
                2 => {
                    if key == k::Escape { close_search(&a); return glib::Propagation::Stop; }
                    if key == k::Return || key == k::KP_Enter {
                        let back = ev.state().contains(gdk::ModifierType::SHIFT_MASK);
                        if let Some(p) = a.borrow().active_pane() { terminal::search_step(&p, back); }
                        a.borrow().overlay_canvas.queue_draw();
                        return glib::Propagation::Stop;
                    }
                    if key == k::BackSpace {
                        if let OverlayState::Search { query, .. } = &mut a.borrow_mut().overlay { query.pop(); }
                        update_search(&a); return glib::Propagation::Stop;
                    }
                    if let Some(ch) = key.to_unicode() {
                        if !ch.is_control() {
                            if let OverlayState::Search { query, .. } = &mut a.borrow_mut().overlay { query.push(ch); }
                            update_search(&a); return glib::Propagation::Stop;
                        }
                    }
                    glib::Propagation::Stop
                }
                5 | 6 => {
                    if key == k::Escape {
                        let kind = { let s = a.borrow(); match &s.overlay { OverlayState::PasteGuard { .. } => 6, _ => 5 } };
                        close_overlay(&a);
                        if kind == 6 { terminal::cancel_paste(&a); }
                    }
                    glib::Propagation::Stop
                }
                1 => {
                    if key == k::Escape { close_overlay(&a); return glib::Propagation::Stop; }
                    if key == k::F5 && matches!(a.borrow().overlay, OverlayState::FetchExtended) {
                        refresh_fetch(&a); a.borrow().overlay_canvas.queue_draw(); return glib::Propagation::Stop;
                    }
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
    }
}

pub(crate) fn open_appearance(app: &Rc<RefCell<AppState>>) {
    app.borrow_mut().overlay = OverlayState::Appearance;
    sync_overlay(app);
}

pub fn handle_key_shortcut(app: &Rc<RefCell<AppState>>, ev: &gdk::EventKey) -> bool {
    use gdk::keys::constants as k;
    let state = ev.state();
    let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
    let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
    let key = ev.keyval();
    let lower = key.to_unicode().map(|c| c.to_ascii_lowercase());
    if ctrl && shift {
        match lower {
            Some('t') => { add_tab(app); return true; }
            Some('w') => { let id = app.borrow().active_id; request_close_tab(app, id); return true; }
            Some('e') => { cycle_tab_icon(app, None); return true; }
            Some('d') | Some('l') => { toggle_split(app); return true; }
            Some('b') => { toggle_broadcast(app); return true; }
            Some('f') => { open_search(app); return true; }
            Some('a') | Some('p') => { app.borrow_mut().overlay = OverlayState::Appearance; sync_overlay(app); return true; }
            Some('h') => { toggle_hacker_scheme(app); return true; }
            Some('c') => {
                let pane = app.borrow().active_pane();
                if let Some(p) = pane { if terminal::copy_selection_or_screen(&p) { notify(app, "Copied to clipboard", "clipboard", "Selection copied"); } }
                return true;
            }
            Some('v') => { let id = app.borrow().active_id; terminal::paste_clipboard(app, id, false); return true; }
            Some('k') => { let p = app.borrow().active_pane(); if let Some(p) = p { terminal::clear_screen(app, &p); } return true; }
            Some('r') => { refresh_fetch(app); return true; }
            Some('s') => { open_settings(app); return true; }
            _ => {}
        }
        match key {
            k::Tab | k::ISO_Left_Tab => { switch_tab(app, -1); return true; }
            k::plus | k::equal | k::KP_Add => { zoom_font(app, 1); return true; }
            k::minus | k::KP_Subtract => { zoom_font(app, -1); return true; }
            _ => {}
        }
    }
    if ctrl && !shift {
        match key {
            k::Page_Up => { switch_tab(app, -1); return true; }
            k::Page_Down => { switch_tab(app, 1); return true; }
            k::Tab => { switch_tab(app, 1); return true; }
            k::plus | k::equal | k::KP_Add => { zoom_font(app, 1); return true; }
            k::minus | k::KP_Subtract => { zoom_font(app, -1); return true; }
            k::_0 | k::KP_0 => { reset_zoom(app); return true; }
            k::comma => { open_settings(app); return true; }
            _ => {}
        }
    }
    match key {
        k::F2 => {
            let id = app.borrow().active_id;
            let title = app.borrow().tab_by_id(id).map(|p| p.borrow().title.clone()).unwrap_or_default();
            { let mut s = app.borrow_mut(); s.editing_tab = Some(id); s.edit_text = title; }
            { let w = { let s = app.borrow(); if s.config.tab_position == "vertical" { s.rail.clone() } else { s.header.clone() } }; w.grab_focus(); }
            return true;
        }
        k::F5 => { refresh_fetch(app); return true; }
        _ => {}
    }
    false
}

fn connect_window_events(app: &Rc<RefCell<AppState>>) {
    let win = app.borrow().window.clone();
    {
        let a = app.clone();
        win.connect_delete_event(move |_, _| {
            if a.borrow().allow_close { return glib::Propagation::Proceed; }
            let (confirm, tabs, split, has_overlay) = {
                let s = a.borrow();
                (s.config.close_confirm, s.tabs.len(), s.is_split(), !matches!(s.overlay, OverlayState::None))
            };
            if has_overlay { close_overlay(&a); return glib::Propagation::Stop; }
            if confirm && (tabs > 1 || split) { show_close_window_alert(&a, tabs, split); glib::Propagation::Stop }
            else { glib::Propagation::Proceed }
        });
    }
    {
        let a = app.clone();
        win.connect_key_press_event(move |_, ev| {
            use gdk::keys::constants as k;
            if ev.keyval() == k::Escape && !matches!(a.borrow().overlay, OverlayState::None) {
                let kind = { let s = a.borrow(); match &s.overlay { OverlayState::PasteGuard { .. } => 6, OverlayState::Search { .. } => 2, _ => 1 } };
                if kind == 2 { close_search(&a); }
                else { close_overlay(&a); if kind == 6 { terminal::cancel_paste(&a); } }
                return glib::Propagation::Stop;
            }
            if matches!(a.borrow().overlay, OverlayState::None) && a.borrow().editing_tab.is_none() {
                if handle_key_shortcut(&a, ev) { return glib::Propagation::Stop; }
            }
            glib::Propagation::Proceed
        });
    }
}

pub fn open_url(url: &str) { terminal::open_url(url); }
pub fn refresh_tabs_public(app: &Rc<RefCell<AppState>>) { refresh_tabs(app); }
