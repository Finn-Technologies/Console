//! GTK UI shell, panels, menus and wiring for the v6 terminal design.

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
};

use finn_ui::glass::{rounded_rect_path, GlassSwitch, GlassWindow, WindowControlsPill};
use gtk::{
    cairo, gdk, glib, prelude::*, Align, Box, Button, DrawingArea, Entry, EventBox, Label,
    Orientation, Separator, Stack, ToggleButton,
};

use crate::{config, system, terminal, theme, AppState};

pub struct MenuItem {
    pub label: String,
    pub shortcut: String,
    pub enabled: bool,
    pub action: Option<Rc<dyn Fn()>>,
}

impl MenuItem {
    pub fn action(label: &str, shortcut: &str, enabled: bool, f: impl Fn() + 'static) -> Self {
        Self {
            label: label.into(),
            shortcut: shortcut.into(),
            enabled,
            action: Some(Rc::new(f)),
        }
    }

    pub fn sep() -> Self {
        Self { label: String::new(), shortcut: String::new(), enabled: true, action: None }
    }
}

fn label_class(text: &str, class: &str) -> Label {
    let l = Label::new(Some(text));
    l.style_context().add_class(class);
    l
}

fn tool_button(text: &str, tooltip: &str) -> Button {
    let b = Button::with_label(text);
    b.set_tooltip_text(Some(tooltip));
    b.style_context().add_class("term-tool");
    b
}

fn text_button(text: &str, class: &str) -> Button {
    let b = Button::with_label(text);
    b.style_context().add_class(class);
    b
}

fn clear_children(container: &gtk::Box) {
    let kids: Vec<gtk::Widget> = container.children();
    for k in kids {
        container.remove(&k);
    }
}

pub fn build_app(glass: &GlassWindow, start_dir: PathBuf) -> Rc<RefCell<AppState>> {
    let root_overlay = gtk::Overlay::new();
    let root_box = Box::new(Orientation::Vertical, 0);
    root_box.style_context().add_class("term-root");

    let header = Box::new(Orientation::Horizontal, 6);
    header.style_context().add_class("term-topbar");
    header.set_margin_start(8);
    header.set_margin_end(8);
    header.set_margin_top(6);
    header.set_margin_bottom(6);

    let tabs_bar = Box::new(Orientation::Horizontal, 4);
    let header_tabs_holder = Box::new(Orientation::Horizontal, 4);
    header_tabs_holder.set_hexpand(true);
    header_tabs_holder.set_halign(Align::Start);
    let topbar_title = label_class("Terminal", "term-heading");
    header_tabs_holder.pack_start(&tabs_bar, false, false, 0);
    header_tabs_holder.pack_start(&topbar_title, false, false, 0);

    let rail_box = Box::new(Orientation::Vertical, 6);
    rail_box.style_context().add_class("term-rail");
    rail_box.set_size_request(252, -1);
    rail_box.set_halign(Align::Start);
    rail_box.set_valign(Align::Fill);
    rail_box.set_margin_start(8);
    rail_box.set_margin_top(6);
    rail_box.set_margin_bottom(6);
    let rail_list = Box::new(Orientation::Vertical, 4);
    rail_box.pack_start(&rail_list, true, true, 0);

    let content_holder = Box::new(Orientation::Horizontal, 0);
    content_holder.set_hexpand(true);
    content_holder.set_vexpand(true);

    let main_row = gtk::Overlay::new();
    main_row.set_hexpand(true);
    main_row.set_vexpand(true);
    main_row.add(&content_holder);
    main_row.add_overlay(&rail_box);
    rail_box.set_no_show_all(true);

    let status_bar = Box::new(Orientation::Horizontal, 8);
    status_bar.style_context().add_class("term-status");
    status_bar.set_margin_start(12);
    status_bar.set_margin_end(12);
    let status_left = label_class("CPU —  RAM —  DISK —  GPU —", "term-status-text");
    status_left.set_halign(Align::Start);
    status_left.set_hexpand(true);
    let status_right = label_class("load —  ·  —", "term-status-text");
    status_right.set_halign(Align::End);
    status_bar.pack_start(&status_left, true, true, 0);
    status_bar.pack_end(&status_right, false, false, 0);

    root_box.pack_start(&header, false, false, 0);
    root_box.pack_start(&main_row, true, true, 0);
    root_box.pack_start(&status_bar, false, false, 0);
    root_overlay.add(&root_box);

    let cfg = config::Config::load();
    let schemes = theme::load_schemes();
    let fonts = config::monospace_fonts();
    let family = if !cfg.font_family.is_empty() && fonts.iter().any(|f| f == &cfg.font_family) {
        cfg.font_family.clone()
    } else {
        fonts
            .iter()
            .find(|f| f.eq_ignore_ascii_case("JetBrains Mono"))
            .or_else(|| fonts.iter().find(|f| f.eq_ignore_ascii_case("DejaVu Sans Mono")))
            .cloned()
            .unwrap_or_else(|| fonts.first().cloned().unwrap_or_else(|| "monospace".into()))
    };
    let font_size = cfg.font_size as f64;
    let mut cfg = cfg;
    cfg.font_family = family.clone();

    let css = gtk::CssProvider::new();
    if let Some(screen) = gdk::Screen::default() {
        gtk::StyleContext::add_provider_for_screen(
            &screen,
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_USER,
        );
    }

    let window = glass.window().clone();
    let state = AppState {
        config: cfg,
        start_dir,
        schemes,
        font_family: family,
        font_size,
        tabs: Vec::new(),
        active_id: 0,
        next_id: 1,
        split_left: None,
        split_right: None,
        broadcast: false,
        css,
        window,
        root_overlay,
        main_row,
        content_holder,
        tabs_bar,
        rail_box,
        rail_list,
        header,
        status_bar,
        status_left,
        status_right,
        cpu: system::CpuSampler::new(),
        search_ui: None,
        modal_widgets: Vec::new(),
        editing_tab: None,
        pending_paste: None,
        allow_close: false,
        toast: None,
        toast_seq: 0,
        header_tabs_holder,
        topbar_title,
    };
    let app = Rc::new(RefCell::new(state));

    populate_header(&app);
    build_search_ui(&app);
    connect_window_events(&app);
    apply_css(&app);
    layout_apply(&app);
    app
}

fn populate_header(app: &Rc<RefCell<AppState>>) {
    let header = app.borrow().header.clone();
    let holder = app.borrow().header_tabs_holder.clone();

    let menu_btn = tool_button("☰", "Menu");
    {
        let a = app.clone();
        menu_btn.connect_clicked(move |b| show_main_menu(&a, b));
    }
    header.pack_start(&menu_btn, false, false, 0);
    header.pack_start(&holder, true, true, 0);

    let split_btn = tool_button("◫", "Split screen (Ctrl+Shift+L)");
    {
        let a = app.clone();
        split_btn.connect_clicked(move |_| toggle_split(&a));
    }
    let zoom_out = tool_button("A−", "Decrease font size (Ctrl+-)");
    {
        let a = app.clone();
        zoom_out.connect_clicked(move |_| zoom_font(&a, -1));
    }
    let zoom_in = tool_button("A+", "Increase font size (Ctrl++)");
    {
        let a = app.clone();
        zoom_in.connect_clicked(move |_| zoom_font(&a, 1));
    }
    let overflow = tool_button("⋯", "Terminal actions");
    {
        let a = app.clone();
        overflow.connect_clicked(move |b| show_overflow_menu(&a, b));
    }
    let right_tools = Box::new(Orientation::Horizontal, 2);
    right_tools.pack_start(&split_btn, false, false, 0);
    right_tools.pack_start(&zoom_out, false, false, 0);
    right_tools.pack_start(&zoom_in, false, false, 0);
    right_tools.pack_start(&overflow, false, false, 0);

    let win = app.borrow().window.clone();
    let controls = WindowControlsPill::new(&win);
    header.pack_end(controls.widget(), false, false, 0);
    header.pack_end(&right_tools, false, false, 0);
    GlassWindow::attach_drag_handle(&win, &header);
}

fn connect_window_events(app: &Rc<RefCell<AppState>>) {
    let win = app.borrow().window.clone();
    {
        let a = app.clone();
        win.connect_delete_event(move |_, _| {
            if a.borrow().allow_close {
                return glib::Propagation::Proceed;
            }
            let (need_confirm, tabs, split) = {
                let s = a.borrow();
                let tabs = s.tabs.len();
                let split = s.split_left.is_some() && s.split_right.is_some();
                (s.config.close_confirm && (tabs > 1 || split), tabs, split)
            };
            if need_confirm {
                show_close_window_alert(&a, tabs, split);
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
    }
    {
        let a = app.clone();
        win.connect_key_press_event(move |_, ev| {
            use gdk::keys::constants as k;
            let has_modal = !a.borrow().modal_widgets.is_empty();
            if has_modal {
                if ev.keyval() == k::Escape {
                    close_modal(&a);
                    focus_active(&a);
                }
                return glib::Propagation::Stop;
            }
            if ev.keyval() == k::Escape {
                let search_open = a
                    .borrow()
                    .search_ui
                    .as_ref()
                    .map(|s| s.root.is_visible())
                    .unwrap_or(false);
                if search_open {
                    close_search(&a);
                    return glib::Propagation::Stop;
                }
            }
            if handle_key_shortcut(&a, ev) {
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
    }
    // Keep the terminal body focused when clicking empty chrome.
    let root = app.borrow().root_overlay.clone();
    let _ = root;
}

pub fn start(app: &Rc<RefCell<AppState>>) {
    {
        let s = app.borrow();
        s.config.save();
        s.config.save_runtime_theme();
    }
    // Re-apply chrome visibility after the window's show_all pass.
    layout_apply(app);
    add_tab(app);
    focus_active(app);
    update_status(app);

    // Smooth scrolling ticker (16 ms).
    {
        let a = app.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
            let panes: Vec<_> = a.borrow().tabs.clone();
            for pane in panes {
                terminal::tick_scroll(&pane);
            }
            glib::ControlFlow::Continue
        });
    }
    // Matrix side-rain ticker (120 ms).
    {
        let a = app.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(120), move || {
            if a.borrow().rain_active() {
                let panes: Vec<_> = a.borrow().tabs.clone();
                for pane in panes {
                    let mut p = pane.borrow_mut();
                    p.rain_tick = p.rain_tick.wrapping_add(1);
                    p.area.queue_draw();
                }
            }
            glib::ControlFlow::Continue
        });
    }
    // Cursor blink (530 ms).
    {
        let a = app.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(530), move || {
            let blink = a.borrow().config.cursor_blink;
            let panes: Vec<_> = a.borrow().tabs.clone();
            for pane in panes {
                let mut p = pane.borrow_mut();
                if blink {
                    if p.has_focus {
                        p.cursor_on = !p.cursor_on;
                        p.area.queue_draw();
                    }
                } else if !p.cursor_on {
                    p.cursor_on = true;
                    p.area.queue_draw();
                }
            }
            glib::ControlFlow::Continue
        });
    }


    // Status bar telemetry (1 s).
    {
        let a = app.clone();
        glib::timeout_add_seconds_local(1, move || {
            update_status(&a);
            glib::ControlFlow::Continue
        });
    }
}

pub fn update_status(app: &Rc<RefCell<AppState>>) {
    let cpu = app.borrow_mut().cpu.sample();
    let (_mu, _mt, mem_pct) = system::mem_info();
    let (_du, _dt, disk_pct) = system::disk_info();
    let (l1, l2, l3) = system::load_avg();
    let gpu = system::gpu_name();
    let time = system::local_time();
    let exit = app
        .borrow()
        .active_pane()
        .and_then(|p| *p.borrow().exit_code.borrow());
    let left = format!(
        "CPU {:.0}%   RAM {:.0}%   DISK {:.0}%   GPU {}",
        cpu, mem_pct, disk_pct, gpu
    );
    let right = match exit {
        Some(code) => format!("exit {}  ·  load {:.2} {:.2}  ·  {}", code, l1, l2, time),
        None => format!("load {:.2} {:.2} {:.2}  ·  {}", l1, l2, l3, time),
    };
    let (l, r, show) = {
        let s = app.borrow();
        (s.status_left.clone(), s.status_right.clone(), s.config.show_status_bar)
    };
    l.set_text(&left);
    r.set_text(&right);
    app.borrow().status_bar.set_visible(show);
}

fn set_scheme(app: &Rc<RefCell<AppState>>, idx: i32) {
    {
        let mut s = app.borrow_mut();
        if s.config.color_scheme == idx {
            return;
        }
        s.config.color_scheme = idx;
        s.config.save();
        s.config.save_runtime_theme();
    }
    apply_css(app);
    resize_all_panes(app);
    app.borrow().queue_draw_all();
    let name = app.borrow().current_scheme().name;
    notify(app, &format!("Theme: {name}"));
}

fn set_font_family(app: &Rc<RefCell<AppState>>, family: &str) {
    {
        let mut s = app.borrow_mut();
        if s.font_family == family {
            return;
        }
        s.font_family = family.to_owned();
        s.config.font_family = family.to_owned();
        s.config.save();
    }
    resize_all_panes(app);
    app.borrow().queue_draw_all();
}

pub fn zoom_font(app: &Rc<RefCell<AppState>>, delta: i32) {
    {
        let mut s = app.borrow_mut();
        let next = (s.config.font_size + delta).clamp(9, 28);
        if next == s.config.font_size {
            return;
        }
        s.config.font_size = next;
        s.font_size = next as f64;
        s.config.save();
    }
    resize_all_panes(app);
    app.borrow().queue_draw_all();
}

pub fn resize_all_panes(app: &Rc<RefCell<AppState>>) {
    let (family, pt, rain) = {
        let s = app.borrow();
        (s.font_family.clone(), s.font_size, s.rain_active())
    };
    let panes: Vec<_> = app.borrow().tabs.clone();
    for pane in panes {
        let p = pane.borrow();
        let area = p.area.clone();
        let w = area.allocated_width();
        let h = area.allocated_height();
        if w < 20 || h < 20 {
            continue;
        }
        let metrics = match cairo::ImageSurface::create(cairo::Format::ARgb32, 16, 16) {
            Ok(surf) => match cairo::Context::new(&surf) {
                Ok(cr) => crate::render::measure(&cr, &family, pt),
                Err(_) => continue,
            },
            Err(_) => continue,
        };
        let pad_x = if rain { 12.0 + 2.0 * metrics.cw } else { 12.0 };
        let cols = (((f64::from(w) - 2.0 * pad_x) / metrics.cw).floor().max(10.0)) as usize;
        let rows = (((f64::from(h) - 20.0) / metrics.ch).floor().max(4.0)) as usize;
        drop(p);
        let mut p = pane.borrow_mut();
        p.metrics = metrics;
        p.pad_x = pad_x;
        p.grid.borrow_mut().resize(cols, rows);
        if let Some(ref pty) = p.pty {
            pty.resize(cols as u16, rows as u16);
        }
    }
}

pub fn focus_active(app: &Rc<RefCell<AppState>>) {
    let pane = app.borrow().active_pane();
    if let Some(pane) = pane {
        let area = pane.borrow().area.clone();
        area.grab_focus();
    }
}

pub fn open_url(url: &str) {
    terminal::open_url(url);
}

fn apply_css(app: &Rc<RefCell<AppState>>) {
    let s = app.borrow();
    let sch = s.current_scheme();
    let ink = sch.ink.cssa(0.92);
    let dim = sch.dim.cssa(0.95);
    let hair = sch.ink.cssa(0.14);
    let panel_strong = sch.panel.cssa(0.985);
    let accent = sch.accent.css();
    let accent_fill = sch.accent.cssa(0.22);
    let css = format!(
        r#"
.term-root {{ background: transparent; }}
.term-topbar {{
  background: {topbar};
  border-bottom: 1px solid {hair};
  border-top-left-radius: 18px;
  border-top-right-radius: 18px;
  padding: 4px 6px;
}}
.term-topbar button {{ box-shadow: none; text-shadow: none; }}
.term-tab {{
  background: transparent;
  border: 1px solid transparent;
  border-radius: 8px;
  padding: 2px 4px;
  min-height: 28px;
}}
.term-tab:hover {{ background: {hover}; }}
.term-tab.active {{ background: {active}; border: 1px solid {hair}; }}
.term-tab label {{ color: {dim}; font-size: 12px; }}
.term-tab.active label {{ color: {ink}; font-weight: 600; }}
.term-tab-close {{ background: transparent; border: none; box-shadow: none; padding: 0 4px; min-height: 20px; min-width: 20px; }}
.term-tab-close label {{ color: {dim}; font-size: 13px; }}
.term-tab-close:hover {{ background: {hover}; border-radius: 5px; }}
.term-tool {{
  background: transparent;
  border: none;
  box-shadow: none;
  text-shadow: none;
  padding: 2px 7px;
  min-height: 26px;
  min-width: 26px;
  border-radius: 8px;
  color: {dim};
}}
.term-tool:hover {{ background: {hover}; }}
.term-tool label {{ color: {dim}; font-size: 12px; }}
.term-tool:hover label {{ color: {ink}; }}
.term-rail {{
  background: {railbg};
  border: 1px solid {hair};
  border-radius: 14px;
  padding: 8px;
}}
.term-rail-row {{
  background: transparent;
  border: 1px solid transparent;
  border-radius: 9px;
  padding: 5px 6px;
  min-height: 30px;
}}
.term-rail-row:hover {{ background: {hover}; }}
.term-rail-row.active {{ background: {active}; border: 1px solid {hair}; }}
.term-rail-row label {{ color: {dim}; font-size: 12px; }}
.term-rail-row.active label {{ color: {ink}; font-weight: 600; }}
.term-status {{
  background: {statusbg};
  border-top: 1px solid {hair};
  border-bottom-left-radius: 18px;
  border-bottom-right-radius: 18px;
  min-height: 24px;
  padding: 2px 4px;
}}
.term-status-text {{ color: {dim}; font-size: 11px; font-family: monospace; }}
.term-heading {{ color: {ink}; font-size: 15px; font-weight: 600; }}
.term-title {{ color: {ink}; font-size: 13px; font-weight: 600; }}
.term-panel {{
  background: {panel_strong};
  border: 1px solid {hair};
  border-radius: 16px;
  padding: 16px;
  color: {ink};
}}
.term-panel button {{ box-shadow: none; text-shadow: none; }}
.term-panel label {{ color: {ink}; }}
.term-muted {{ color: {dim}; font-size: 12px; }}
.term-entry {{
  background: {soft};
  border: 1px solid {hair};
  border-radius: 9px;
  color: {ink};
  min-height: 30px;
  padding: 0 8px;
  box-shadow: none;
}}
.term-entry:focus {{ border-color: {accent}; }}
button.term-btn, button.text-button.term-btn, .term-btn {{
  background-color: {soft};
  background-image: none;
  border: 1px solid {hair};
  border-radius: 9px;
  box-shadow: none;
  text-shadow: none;
  min-height: 28px;
  padding: 1px 10px;
}}
button.term-btn:hover, button.text-button.term-btn:hover, .term-btn:hover {{ background-color: {hover}; background-image: none; }}
button.term-btn.primary, button.text-button.term-btn.primary, .term-btn.primary {{ background-color: {accent}; background-image: none; border: 1px solid {accent}; }}
button.term-btn.primary label, button.text-button.term-btn.primary label, .term-btn.primary label {{ color: #ffffff; }}
button.term-btn label, button.text-button.term-btn label, .term-btn label {{ color: {ink}; font-size: 12px; }}
.term-nav-btn {{
  background: transparent;
  border: none;
  box-shadow: none;
  text-shadow: none;
  border-radius: 9px;
  padding: 6px 10px;
  min-height: 30px;
}}
.term-nav-btn:hover {{ background: {hover}; }}
.term-nav-btn.active {{ background: {accent_fill}; }}
.term-nav-btn label {{ color: {dim}; font-size: 12px; }}
.term-nav-btn.active label {{ color: {ink}; font-weight: 600; }}
.term-menu {{
  background: {panel_strong};
  border: 1px solid {hair};
  border-radius: 12px;
  padding: 6px;
}}
.term-menu-item {{
  background: transparent;
  border: none;
  box-shadow: none;
  text-shadow: none;
  padding: 5px 8px;
  border-radius: 7px;
  min-height: 24px;
}}
.term-menu-item:hover {{ background: {hover}; }}
.term-menu-item label {{ color: {ink}; font-size: 12px; }}
.term-menu-item .shortcut {{ color: {dim}; font-size: 11px; }}
popover.term-popover {{ background: transparent; border: none; box-shadow: none; padding: 0; }}
popover.term-popover > contents {{ background: transparent; border: none; box-shadow: none; padding: 0; }}
.term-scrim {{ background: rgba(0,0,0,0.34); }}
.term-canvas {{ background: transparent; }}
.term-searchbar {{ padding: 8px 10px; }}
.term-toast {{ background: {panel_strong}; border: 1px solid {hair}; border-radius: 12px; padding: 10px 14px; }}
.term-toast label {{ color: {ink}; font-size: 12px; }}
.term-row {{ padding: 4px 0; }}
.term-segment {{
  background: {soft};
  border: 1px solid {hair};
  border-radius: 9px;
  padding: 1px 10px;
  min-height: 28px;
  box-shadow: none;
  text-shadow: none;
}}
.term-segment:checked {{ background: {accent_fill}; border-color: {accent}; }}
.term-segment label {{ color: {dim}; font-size: 12px; }}
.term-segment:checked label {{ color: {ink}; }}
"#,
        topbar = sch.panel.cssa(0.80),
        railbg = sch.panel.cssa(0.66),
        statusbg = sch.panel.cssa(0.82),
        panel_strong = panel_strong,
        hair = hair,
        ink = ink,
        dim = dim,
        accent = accent,
        accent_fill = accent_fill,
        soft = sch.ink.cssa(0.07),
        hover = sch.ink.cssa(0.09),
        active = sch.ink.cssa(0.13),
    );
    if let Err(e) = s.css.load_from_data(css.as_bytes()) {
        eprintln!("finn-terminal: stylesheet error: {e}");
    }
}

pub fn layout_apply(app: &Rc<RefCell<AppState>>) {
    let (vertical, show_status) = {
        let s = app.borrow();
        (s.config.tab_position == "vertical", s.config.show_status_bar)
    };
    let (rail, tabs_bar, title, status_bar) = {
        let s = app.borrow();
        (
            s.rail_box.clone(),
            s.tabs_bar.clone(),
            s.topbar_title.clone(),
            s.status_bar.clone(),
        )
    };
    rail.set_visible(vertical);
    tabs_bar.set_visible(!vertical);
    title.set_visible(vertical);
    status_bar.set_visible(show_status);
    let content = app.borrow().content_holder.clone();
    content.set_margin_start(if vertical { 268 } else { 0 });
    rebuild_tabs(app);
    show_active(app);
}

pub fn add_tab(app: &Rc<RefCell<AppState>>) {
    let id = {
        let mut s = app.borrow_mut();
        let id = s.next_id;
        s.next_id += 1;
        id
    };
    let pane = terminal::new_pane(app, id, 100, 30);
    {
        let mut s = app.borrow_mut();
        s.tabs.push(pane);
        s.active_id = id;
    }
    rebuild_tabs(app);
    show_active(app);
    focus_active(app);
}

fn select_tab(app: &Rc<RefCell<AppState>>, id: u64) {
    let changed = {
        let mut s = app.borrow_mut();
        if s.active_id == id {
            false
        } else {
            s.active_id = id;
            true
        }
    };
    if changed {
        rebuild_tabs(app);
        show_active(app);
        focus_active(app);
        let search_open = app
            .borrow()
            .search_ui
            .as_ref()
            .map(|s| s.root.is_visible())
            .unwrap_or(false);
        if search_open {
            update_search_from_ui(app);
        }
    }
}

fn move_tab(app: &Rc<RefCell<AppState>>, id: u64, to_index: usize) {
    {
        let mut s = app.borrow_mut();
        let Some(pos) = s.tabs.iter().position(|t| t.borrow().id == id) else { return };
        if pos == to_index || to_index >= s.tabs.len() {
            return;
        }
        let tab = s.tabs.remove(pos);
        s.tabs.insert(to_index, tab);
    }
    rebuild_tabs(app);
}

fn request_close_tab(app: &Rc<RefCell<AppState>>, id: u64) {
    let (count, confirm) = {
        let s = app.borrow();
        (s.tabs.len(), s.config.close_confirm)
    };
    if count <= 1 {
        if confirm {
            show_close_last_tab_alert(app);
        } else {
            app.borrow_mut().allow_close = true;
            let win = app.borrow().window.clone();
            win.close();
        }
        return;
    }
    let (was_active, active_after, clear_split, fatal) = {
        let mut s = app.borrow_mut();
        let Some(pos) = s.tabs.iter().position(|t| t.borrow().id == id) else {
            return;
        };
        let removed = s.tabs.remove(pos);
        if let Some(src) = removed.borrow().fd_source.borrow_mut().take() {
            src.remove();
        }
        let was_active = s.active_id == id;
        if was_active {
            let next = s
                .tabs
                .get(pos.min(s.tabs.len().saturating_sub(1)))
                .map(|t| t.borrow().id)
                .unwrap_or(0);
            s.active_id = next;
        }
        let mut clear_split = false;
        if s.split_left == Some(id) || s.split_right == Some(id) {
            s.split_left = None;
            s.split_right = None;
            s.broadcast = false;
            clear_split = true;
        }
        (was_active, s.active_id, clear_split, false)
    };
    let _ = (was_active, active_after, clear_split, fatal);
    // If the sidebar is hidden, the search overlay may refer to the closed tab.
    let search_open = app
        .borrow()
        .search_ui
        .as_ref()
        .map(|s| s.root.is_visible())
        .unwrap_or(false);
    if search_open {
        update_search_from_ui(app);
    }
    rebuild_tabs(app);
    show_active(app);
    focus_active(app);
}

fn rebuild_tabs(app: &Rc<RefCell<AppState>>) {
    let (tabs, active_id, editing, tabs_bar, rail_list, topbar_title, vertical) = {
        let s = app.borrow();
        (
            s.tabs.clone(),
            s.active_id,
            s.editing_tab,
            s.tabs_bar.clone(),
            s.rail_list.clone(),
            s.topbar_title.clone(),
            s.config.tab_position == "vertical",
        )
    };
    clear_children(&tabs_bar);
    clear_children(&rail_list);

    let active_title = tabs
        .iter()
        .find(|t| t.borrow().id == active_id)
        .map(|t| t.borrow().title.clone())
        .unwrap_or_else(|| "Terminal".into());
    topbar_title.set_text(&active_title);

    for pane in &tabs {
        let (id, title) = {
            let p = pane.borrow();
            (p.id, p.title.clone())
        };
        let is_active = id == active_id;

        // Horizontal tab pill.
        let eb = EventBox::new();
        eb.set_visible_window(true);
        eb.style_context().add_class("term-tab");
        if is_active {
            eb.style_context().add_class("active");
        }
        eb.add_events(
            gdk::EventMask::BUTTON_PRESS_MASK
                | gdk::EventMask::POINTER_MOTION_MASK
                | gdk::EventMask::BUTTON1_MOTION_MASK,
        );
        let row = Box::new(Orientation::Horizontal, 6);
        row.set_margin_start(6);
        row.set_margin_end(4);
        row.set_valign(Align::Center);

        let dot = DrawingArea::new();
        dot.set_size_request(9, 9);
        dot.set_valign(Align::Center);
        {
            let a = app.clone();
            dot.connect_draw(move |w, cr| {
                let active = a.borrow().active_id == id;
                let sch = a.borrow().current_scheme();
                let (r, g, b) = if active {
                    sch.accent.f()
                } else {
                    sch.dim.f()
                };
                cr.set_source_rgba(r, g, b, if active { 1.0 } else { 0.5 });
                cr.arc(
                    f64::from(w.allocated_width()) * 0.5,
                    f64::from(w.allocated_height()) * 0.5,
                    3.0,
                    0.0,
                    std::f64::consts::TAU,
                );
                let _ = cr.fill();
                glib::Propagation::Proceed
            });
        }
        row.pack_start(&dot, false, false, 0);

        if editing == Some(id) {
            let entry = Entry::new();
            entry.set_text(&title);
            entry.style_context().add_class("term-entry");
            entry.set_width_chars(12);
            {
                let a = app.clone();
                entry.connect_activate(move |e| {
                    let text = e.text().to_string();
                    let a2 = a.clone();
                    glib::idle_add_local_once(move || commit_rename(&a2, id, &text));
                });
            }
            {
                let a = app.clone();
                entry.connect_key_press_event(move |_e, ev| {
                    if ev.keyval() == gdk::keys::constants::Escape {
                        let a2 = a.clone();
                        glib::idle_add_local_once(move || cancel_rename(&a2));
                        return glib::Propagation::Stop;
                    }
                    glib::Propagation::Proceed
                });
            }
            {
                let a = app.clone();
                entry.connect_focus_out_event(move |e, _| {
                    if a.borrow().editing_tab == Some(id) {
                        let text = e.text().to_string();
                        let a2 = a.clone();
                        glib::idle_add_local_once(move || commit_rename(&a2, id, &text));
                    }
                    glib::Propagation::Proceed
                });
            }
            row.pack_start(&entry, true, true, 0);
            let weak = entry.downgrade();
            glib::idle_add_local_once(move || {
                if let Some(e) = weak.upgrade() {
                    e.grab_focus();
                    e.select_region(0, -1);
                }
            });
        } else {
            let lbl = Label::new(Some(&title));
            lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
            lbl.set_max_width_chars(20);
            lbl.set_valign(Align::Center);
            row.pack_start(&lbl, true, true, 0);
        }

        let close = Button::with_label("×");
        close.set_relief(gtk::ReliefStyle::None);
        close.style_context().add_class("term-tab-close");
        close.set_valign(Align::Center);
        {
            let a = app.clone();
            close.connect_clicked(move |_| {
            let a2 = a.clone();
            glib::idle_add_local_once(move || request_close_tab(&a2, id));
        });
        }
        row.pack_end(&close, false, false, 0);
        eb.add(&row);

        {
            let a_press = app.clone();
            let a_motion = app.clone();
            let press_x = Rc::new(Cell::new(0.0_f64));
            let dragging = Rc::new(Cell::new(false));
            let press_x_m = press_x.clone();
            let dragging_m = dragging.clone();
            eb.connect_button_press_event(move |w, ev| {
                match ev.button() {
                    1 => {
                        if ev.event_type() == gdk::EventType::DoubleButtonPress {
                            let _ = w;
                            let a2 = a_press.clone();
                            glib::idle_add_local_once(move || {
                                a2.borrow_mut().editing_tab = Some(id);
                                rebuild_tabs(&a2);
                            });
                            return glib::Propagation::Stop;
                        }
                        let (x, _) = ev.position();
                        press_x.set(x);
                        dragging.set(false);
                        let a2 = a_press.clone();
                        glib::idle_add_local_once(move || select_tab(&a2, id));
                    }
                    2 => {
                        let a2 = a_press.clone();
                        glib::idle_add_local_once(move || request_close_tab(&a2, id));
                        return glib::Propagation::Stop;
                    }
                    3 => {
                        show_tab_menu(&a_press, id, w);
                        return glib::Propagation::Stop;
                    }
                    _ => {}
                }
                glib::Propagation::Stop
            });
            eb.connect_motion_notify_event(move |_, ev| {
                if !ev.state().contains(gdk::ModifierType::BUTTON1_MASK) {
                    return glib::Propagation::Proceed;
                }
                let (x, _) = ev.position();
                let dx = x - press_x_m.get();
                if dx.abs() > 60.0 {
                    let (pos, count) = {
                        let s = a_motion.borrow();
                        let Some(pos) = s.tabs.iter().position(|t| t.borrow().id == id) else {
                            return glib::Propagation::Stop;
                        };
                        (pos, s.tabs.len())
                    };
                    let target = if dx > 0.0 {
                        (pos + 1).min(count.saturating_sub(1))
                    } else {
                        pos.saturating_sub(1)
                    };
                    if target != pos {
                        dragging_m.set(true);
                        press_x_m.set(x);
                        let a2 = a_motion.clone();
                        glib::idle_add_local_once(move || move_tab(&a2, id, target));
                    }
                }
                glib::Propagation::Stop
            });
        }
        tabs_bar.pack_start(&eb, false, false, 0);

        // Vertical rail row.
        let reb = EventBox::new();
        reb.set_visible_window(true);
        reb.style_context().add_class("term-rail-row");
        if is_active {
            reb.style_context().add_class("active");
        }
        reb.add_events(gdk::EventMask::BUTTON_PRESS_MASK);
        let rrow = Box::new(Orientation::Horizontal, 6);
        rrow.set_margin_start(4);
        rrow.set_margin_end(4);
        let rdot = DrawingArea::new();
        rdot.set_size_request(9, 9);
        rdot.set_valign(Align::Center);
        {
            let a = app.clone();
            rdot.connect_draw(move |w, cr| {
                let active = a.borrow().active_id == id;
                let sch = a.borrow().current_scheme();
                let (r, g, b) = if active { sch.accent.f() } else { sch.dim.f() };
                cr.set_source_rgba(r, g, b, if active { 1.0 } else { 0.5 });
                cr.arc(
                    f64::from(w.allocated_width()) * 0.5,
                    f64::from(w.allocated_height()) * 0.5,
                    3.0,
                    0.0,
                    std::f64::consts::TAU,
                );
                let _ = cr.fill();
                glib::Propagation::Proceed
            });
        }
        rrow.pack_start(&rdot, false, false, 0);
        let rlbl = Label::new(Some(&title));
        rlbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
        rlbl.set_hexpand(true);
        rlbl.set_xalign(0.0);
        rrow.pack_start(&rlbl, true, true, 0);
        let rclose = Button::with_label("×");
        rclose.set_relief(gtk::ReliefStyle::None);
        rclose.style_context().add_class("term-tab-close");
        {
            let a = app.clone();
            rclose.connect_clicked(move |_| {
                let a2 = a.clone();
                glib::idle_add_local_once(move || request_close_tab(&a2, id));
            });
        }
        rrow.pack_end(&rclose, false, false, 0);
        reb.add(&rrow);
        {
            let a = app.clone();
            reb.connect_button_press_event(move |w, ev| match ev.button() {
                1 => {
                    let a2 = a.clone();
                    if ev.event_type() == gdk::EventType::DoubleButtonPress {
                        glib::idle_add_local_once(move || {
                            a2.borrow_mut().editing_tab = Some(id);
                            rebuild_tabs(&a2);
                        });
                    } else {
                        glib::idle_add_local_once(move || select_tab(&a2, id));
                    }
                    glib::Propagation::Stop
                }
                2 => {
                    let a2 = a.clone();
                    glib::idle_add_local_once(move || request_close_tab(&a2, id));
                    glib::Propagation::Stop
                }
                3 => {
                    show_tab_menu(&a, id, w);
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            });
        }
        rail_list.pack_start(&reb, false, false, 0);
    }

    // "+" buttons at the end of both tab presentations.
    let add = tool_button("+", "New Tab (Ctrl+Shift+T)");
    {
        let a = app.clone();
        add.connect_clicked(move |_| {
            let a2 = a.clone();
            glib::idle_add_local_once(move || add_tab(&a2));
        });
    }
    tabs_bar.pack_start(&add, false, false, 0);

    let rail_add = text_button("+  New Tab", "term-nav-btn");
    {
        let a = app.clone();
        rail_add.connect_clicked(move |_| {
            let a2 = a.clone();
            glib::idle_add_local_once(move || add_tab(&a2));
        });
    }
    rail_list.pack_start(&rail_add, false, false, 4);
    if vertical {
        rail_list.show_all();
    }
    tabs_bar.show_all();
    tabs_bar.set_visible(!vertical);
}

fn commit_rename(app: &Rc<RefCell<AppState>>, id: u64, text: &str) {
    if app.borrow().editing_tab != Some(id) {
        return;
    }
    let name = text.trim().to_owned();
    {
        let mut s = app.borrow_mut();
        s.editing_tab = None;
        if let Some(pane) = s.tab_by_id(id) {
            if !name.is_empty() {
                let mut p = pane.borrow_mut();
                p.title = name;
                p.renamed = true;
            }
        }
    }
    rebuild_tabs(app);
    show_active(app);
    focus_active(app);
}

fn cancel_rename(app: &Rc<RefCell<AppState>>) {
    app.borrow_mut().editing_tab = None;
    rebuild_tabs(app);
    show_active(app);
    focus_active(app);
}

pub fn refresh_tabs(app: &Rc<RefCell<AppState>>) {
    rebuild_tabs(app);
}

fn show_active(app: &Rc<RefCell<AppState>>) {
    let (content, tabs, split_left, split_right, active_id) = {
        let s = app.borrow();
        (
            s.content_holder.clone(),
            s.tabs.clone(),
            s.split_left,
            s.split_right,
            s.active_id,
        )
    };
    // Unparent every terminal area so it can be repacked into the new layout.
    for tab in &tabs {
        let area = tab.borrow().area.clone();
        if let Some(parent) = area.parent() {
            if let Some(container) = parent.downcast_ref::<gtk::Container>() {
                container.remove(&area);
            }
        }
    }
    clear_children(&content);
    let left = split_left.and_then(|id| tabs.iter().find(|t| t.borrow().id == id).cloned());
    let right = split_right.and_then(|id| tabs.iter().find(|t| t.borrow().id == id).cloned());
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
                if !inited.replace(true) {
                    p.set_position(alloc.width() / 2);
                }
            });
            paned.set_position(520);
            content.pack_start(&paned, true, true, 0);
            paned.show_all();
            la.show();
            ra.show();
            return;
        }
    }
    if let Some(tab) = tabs.iter().find(|t| t.borrow().id == active_id).cloned() {
        let area = tab.borrow().area.clone();
        content.pack_start(&area, true, true, 0);
        area.show();
    }
}

fn toggle_split(app: &Rc<RefCell<AppState>>) {
    let has_split = {
        let s = app.borrow();
        s.split_left.is_some() && s.split_right.is_some()
    };
    if has_split {
        let mut s = app.borrow_mut();
        s.split_left = None;
        s.split_right = None;
        s.broadcast = false;
        drop(s);
        show_active(app);
        focus_active(app);
        notify(app, "Split screen closed");
        return;
    }
    if app.borrow().tabs.len() < 2 {
        add_tab(app);
    }
    let (active_id, tabs_ids) = {
        let s = app.borrow();
        (s.active_id, s.tabs.iter().map(|t| t.borrow().id).collect::<Vec<_>>())
    };
    let left = active_id;
    let right = tabs_ids
        .iter()
        .copied()
        .find(|id| *id != left)
        .unwrap_or(left);
    {
        let mut s = app.borrow_mut();
        s.split_left = Some(left);
        s.split_right = Some(right);
    }
    show_active(app);
    focus_active(app);
    notify(app, "Split screen — Ctrl+Shift+B broadcasts input");
}

fn toggle_broadcast(app: &Rc<RefCell<AppState>>) {
    let (on, has_split) = {
        let mut s = app.borrow_mut();
        let has_split = s.split_left.is_some() && s.split_right.is_some();
        if has_split {
            s.broadcast = !s.broadcast;
        }
        (s.broadcast, has_split)
    };
    if has_split {
        notify(app, if on { "Broadcast input on" } else { "Broadcast input off" });
    } else {
        notify(app, "Open split screen to broadcast input");
    }
}

fn show_popover_menu(
    anchor: &impl IsA<gtk::Widget>,
    x: i32,
    y: i32,
    items: Vec<MenuItem>,
) {
    let pop = gtk::Popover::new(Some(anchor));
    pop.style_context().add_class("term-popover");
    pop.set_pointing_to(&gdk::Rectangle::new(x, y, 1, 1));
    pop.set_position(gtk::PositionType::Bottom);
    pop.set_modal(false);
    let bx = Box::new(Orientation::Vertical, 2);
    bx.style_context().add_class("term-menu");
    for item in items {
        if item.action.is_none() && item.label.is_empty() {
            let sep = Separator::new(Orientation::Horizontal);
            bx.pack_start(&sep, false, false, 2);
            continue;
        }
        let btn = Button::new();
        btn.set_relief(gtk::ReliefStyle::None);
        btn.style_context().add_class("term-menu-item");
        btn.set_sensitive(item.enabled);
        let row = Box::new(Orientation::Horizontal, 12);
        let lbl = Label::new(Some(&item.label));
        lbl.set_xalign(0.0);
        lbl.set_hexpand(true);
        row.pack_start(&lbl, true, true, 0);
        if !item.shortcut.is_empty() {
            let sc = Label::new(Some(&item.shortcut));
            sc.style_context().add_class("shortcut");
            row.pack_end(&sc, false, false, 0);
        }
        btn.add(&row);
        let pop_c = pop.downgrade();
        let act = item.action.clone();
        btn.connect_clicked(move |_| {
            if let Some(p) = pop_c.upgrade() {
                p.popdown();
            }
            if let Some(f) = act.as_ref() {
                f();
            }
        });
        bx.pack_start(&btn, false, false, 0);
    }
    pop.add(&bx);
    bx.show_all();
    let pop_closed = pop.downgrade();
    pop.connect_closed(move |_| {
        let w = pop_closed.clone();
        glib::idle_add_local_once(move || {
            if let Some(p) = w.upgrade() {
                // Closed popovers are no longer referenced by GTK; free them on idle.
                unsafe {
                    p.destroy();
                }
            }
        });
    });
    pop.popup();
}

fn show_main_menu(app: &Rc<RefCell<AppState>>, anchor: &impl IsA<gtk::Widget>) {
    let mut items = Vec::new();
    {
        let a = app.clone();
        items.push(MenuItem::action("New Tab", "Ctrl+Shift+T", true, move || add_tab(&a)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Split Screen", "Ctrl+Shift+L", true, move || toggle_split(&a)));
    }
    let has_split = {
        let s = app.borrow();
        s.split_left.is_some() && s.split_right.is_some()
    };
    {
        let a = app.clone();
        items.push(MenuItem::action("Broadcast Input", "Ctrl+Shift+B", has_split, move || toggle_broadcast(&a)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Search Scrollback", "Ctrl+Shift+F", true, move || open_search(&a)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Appearance", "Ctrl+Shift+P", true, move || show_appearance_panel(&a)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Hacker Effects", "Ctrl+Shift+H", true, move || show_hacker_panel(&a)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Settings", "Ctrl+,", true, move || show_settings(&a)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Fetch Extended", "F5", true, move || redraw_fetch_action(&a)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Clear Terminal", "Ctrl+Shift+K", true, move || {
            let pane = a.borrow().active_pane();
            if let Some(p) = pane {
                terminal::clear_screen(&p);
            }
        }));
    }
    items.push(MenuItem::sep());
    {
        let a = app.clone();
        items.push(MenuItem::action("Copy All Output", "", true, move || {
            let pane = a.borrow().active_pane();
            if let Some(p) = pane {
                terminal::copy_all(&p);
                notify(&a, "Copied all output");
            }
        }));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Select All", "", true, move || {
            let pane = a.borrow().active_pane();
            if let Some(p) = pane {
                terminal::select_all(&p);
            }
        }));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Paste", "Ctrl+Shift+V", true, move || {
            let id = a.borrow().active_id;
            terminal::paste_clipboard(&a, id, false);
        }));
    }
    items.push(MenuItem::sep());
    {
        let a = app.clone();
        items.push(MenuItem::action("Zoom In", "Ctrl++", true, move || zoom_font(&a, 1)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Zoom Out", "Ctrl+-", true, move || zoom_font(&a, -1)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Reset Zoom", "Ctrl+0", true, move || reset_zoom(&a)));
    }
    items.push(MenuItem::sep());
    {
        let a = app.clone();
        items.push(MenuItem::action("Close Tab", "Ctrl+Shift+W", true, move || {
            let id = a.borrow().active_id;
            request_close_tab(&a, id);
        }));
    }
    show_popover_menu(anchor, 0, 30, items);
}

fn show_overflow_menu(app: &Rc<RefCell<AppState>>, anchor: &impl IsA<gtk::Widget>) {
    let mut items = Vec::new();
    {
        let a = app.clone();
        items.push(MenuItem::action("Copy All Output", "", true, move || {
            let pane = a.borrow().active_pane();
            if let Some(p) = pane {
                terminal::copy_all(&p);
                notify(&a, "Copied all output");
            }
        }));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Select All", "", true, move || {
            let pane = a.borrow().active_pane();
            if let Some(p) = pane {
                terminal::select_all(&p);
            }
        }));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Paste", "Ctrl+Shift+V", true, move || {
            let id = a.borrow().active_id;
            terminal::paste_clipboard(&a, id, false);
        }));
    }
    items.push(MenuItem::sep());
    {
        let a = app.clone();
        items.push(MenuItem::action("Search", "Ctrl+Shift+F", true, move || open_search(&a)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Appearance", "Ctrl+Shift+P", true, move || show_appearance_panel(&a)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Hacker Effects", "Ctrl+Shift+H", true, move || show_hacker_panel(&a)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Settings", "", true, move || show_settings(&a)));
    }
    items.push(MenuItem::sep());
    {
        let a = app.clone();
        items.push(MenuItem::action("New Tab", "Ctrl+Shift+T", true, move || add_tab(&a)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Split Screen", "Ctrl+Shift+L", true, move || toggle_split(&a)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Fetch Extended", "F5", true, move || redraw_fetch_action(&a)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Clear Terminal", "Ctrl+Shift+K", true, move || {
            let pane = a.borrow().active_pane();
            if let Some(p) = pane {
                terminal::clear_screen(&p);
            }
        }));
    }
    show_popover_menu(anchor, 0, 30, items);
}

fn show_tab_menu(app: &Rc<RefCell<AppState>>, id: u64, anchor: &impl IsA<gtk::Widget>) {
    let count = app.borrow().tabs.len();
    let mut items = Vec::new();
    {
        let a = app.clone();
        items.push(MenuItem::action("Rename", "", true, move || {
            select_tab(&a, id);
            a.borrow_mut().editing_tab = Some(id);
            rebuild_tabs(&a);
        }));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Split Screen", "", true, move || {
            select_tab(&a, id);
            toggle_split(&a);
        }));
    }
    items.push(MenuItem::sep());
    {
        let a = app.clone();
        items.push(MenuItem::action("Close Tab", "", count > 1, move || request_close_tab(&a, id)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Close Other Tabs", "", count > 1, move || {
            close_other_tabs(&a, id);
        }));
    }
    show_popover_menu(anchor, 0, 32, items);
}

fn close_other_tabs(app: &Rc<RefCell<AppState>>, keep_id: u64) {
    let (removed, active_id) = {
        let mut s = app.borrow_mut();
        let keep = s.tabs.iter().find(|t| t.borrow().id == keep_id).cloned();
        let Some(keep) = keep else { return };
        let mut removed = Vec::new();
        let mut kept = Vec::new();
        for t in s.tabs.drain(..) {
            if t.borrow().id == keep_id {
                kept.push(keep.clone());
            } else {
                removed.push(t);
            }
        }
        s.tabs = kept;
        s.active_id = keep_id;
        s.split_left = None;
        s.split_right = None;
        s.broadcast = false;
        (removed, s.active_id)
    };
    for tab in removed {
        if let Some(src) = tab.borrow().fd_source.borrow_mut().take() {
            src.remove();
        }
    }
    let _ = active_id;
    rebuild_tabs(app);
    show_active(app);
    focus_active(app);
}

pub fn show_terminal_menu(
    app: &Rc<RefCell<AppState>>,
    pane_id: u64,
    anchor: &impl IsA<gtk::Widget>,
    x: f64,
    y: f64,
) {
    let Some(pane) = app.borrow().tab_by_id(pane_id) else { return };
    let url = terminal::url_at_point(&pane, x, y);
    let has_sel = !pane.borrow().selection.is_empty();
    let has_split = {
        let s = app.borrow();
        s.split_left.is_some() && s.split_right.is_some()
    };
    let mut items = Vec::new();
    {
        let a = app.clone();
        let p = pane.clone();
        items.push(MenuItem::action("Copy", "Ctrl+Shift+C", has_sel, move || {
            if terminal::copy_selection_or_screen(&p) {
                notify(&a, "Copied to clipboard");
            }
        }));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Paste", "Ctrl+Shift+V", true, move || {
            terminal::paste_clipboard(&a, pane_id, false);
        }));
    }
    {
        let p = pane.clone();
        items.push(MenuItem::action("Select All", "", true, move || terminal::select_all(&p)));
    }
    {
        let a = app.clone();
        let p = pane.clone();
        items.push(MenuItem::action("Copy All Output", "", true, move || {
            terminal::copy_all(&p);
            notify(&a, "Copied all output");
        }));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Search", "Ctrl+Shift+F", true, move || open_search(&a)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Appearance", "", true, move || show_appearance_panel(&a)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Settings", "", true, move || show_settings(&a)));
    }
    items.push(MenuItem::sep());
    {
        let url_c = url.clone();
        items.push(MenuItem::action("Open URL", "", !url.is_empty(), move || {
            terminal::open_url(&url_c);
        }));
    }
    items.push(MenuItem::sep());
    {
        let a = app.clone();
        items.push(MenuItem::action("New Tab", "Ctrl+Shift+T", true, move || add_tab(&a)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Split Screen", "Ctrl+Shift+L", true, move || toggle_split(&a)));
    }
    {
        let a = app.clone();
        items.push(MenuItem::action("Broadcast Input", "Ctrl+Shift+B", has_split, move || toggle_broadcast(&a)));
    }
    items.push(MenuItem::sep());
    {
        let p = pane.clone();
        items.push(MenuItem::action("Clear Terminal", "Ctrl+Shift+K", true, move || terminal::clear_screen(&p)));
    }
    show_popover_menu(anchor, x as i32, y as i32, items);
}

fn add_modal(app: &Rc<RefCell<AppState>>, panel: &gtk::Box, scrim_closes: bool) {
    close_modal(app);
    let root = app.borrow().root_overlay.clone();
    let scrim = EventBox::new();
    scrim.style_context().add_class("term-scrim");
    scrim.set_hexpand(true);
    scrim.set_vexpand(true);
    scrim.set_halign(Align::Fill);
    scrim.set_valign(Align::Fill);
    scrim.add_events(gdk::EventMask::BUTTON_PRESS_MASK);
    if scrim_closes {
        let a = app.clone();
        scrim.connect_button_press_event(move |_, _| {
            close_modal(&a);
            focus_active(&a);
            glib::Propagation::Stop
        });
    }
    scrim.set_can_focus(true);
    scrim.show();
    root.add_overlay(&scrim);
    panel.show_all();
    root.add_overlay(panel);
    app.borrow_mut().modal_widgets.push(scrim.clone().upcast());
    app.borrow_mut().modal_widgets.push(panel.clone().upcast());
    scrim.grab_focus();
}

fn close_modal(app: &Rc<RefCell<AppState>>) {
    let root = app.borrow().root_overlay.clone();
    let widgets = std::mem::take(&mut app.borrow_mut().modal_widgets);
    for w in widgets {
        root.remove(&w);
    }
}

pub fn show_paste_dialog(app: &Rc<RefCell<AppState>>, lines: usize) {
    let panel = Box::new(Orientation::Vertical, 10);
    panel.style_context().add_class("term-panel");
    panel.set_size_request(420, -1);
    panel.set_halign(Align::Center);
    panel.set_valign(Align::Center);
    panel.pack_start(&label_class("Paste multiple lines?", "term-heading"), false, false, 0);
    panel.pack_start(
        &label_class(
            &format!("{lines} lines will be pasted into the terminal. Confirm before anything reaches the shell."),
            "term-muted",
        ),
        false,
        false,
        0,
    );
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_halign(Align::End);
    let cancel = text_button("Cancel", "term-btn");
    {
        let a = app.clone();
        cancel.connect_clicked(move |_| {
            close_modal(&a);
            terminal::cancel_paste(&a);
        });
    }
    let paste = text_button("Paste", "term-btn");
    paste.style_context().add_class("primary");
    {
        let a = app.clone();
        paste.connect_clicked(move |_| {
            close_modal(&a);
            terminal::confirm_paste(&a);
        });
    }
    row.pack_start(&cancel, false, false, 0);
    row.pack_start(&paste, false, false, 0);
    panel.pack_start(&row, false, false, 4);
    add_modal(app, &panel, true);
}

fn show_close_last_tab_alert(app: &Rc<RefCell<AppState>>) {
    let panel = Box::new(Orientation::Vertical, 10);
    panel.style_context().add_class("term-panel");
    panel.set_size_request(420, -1);
    panel.set_halign(Align::Center);
    panel.set_valign(Align::Center);
    panel.pack_start(&label_class("Close the last tab?", "term-heading"), false, false, 0);
    panel.pack_start(
        &label_class("The terminal window will close and the running shell will receive SIGHUP.", "term-muted"),
        false,
        false,
        0,
    );
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_halign(Align::End);
    let cancel = text_button("Cancel", "term-btn");
    {
        let a = app.clone();
        cancel.connect_clicked(move |_| {
            close_modal(&a);
            focus_active(&a);
        });
    }
    let close = text_button("Close Window", "term-btn");
    close.style_context().add_class("primary");
    {
        let a = app.clone();
        close.connect_clicked(move |_| {
            close_modal(&a);
            a.borrow_mut().allow_close = true;
            let win = a.borrow().window.clone();
            win.close();
        });
    }
    row.pack_start(&cancel, false, false, 0);
    row.pack_start(&close, false, false, 0);
    panel.pack_start(&row, false, false, 4);
    add_modal(app, &panel, true);
}

fn show_close_window_alert(app: &Rc<RefCell<AppState>>, tabs: usize, split: bool) {
    let panel = Box::new(Orientation::Vertical, 10);
    panel.style_context().add_class("term-panel");
    panel.set_size_request(440, -1);
    panel.set_halign(Align::Center);
    panel.set_valign(Align::Center);
    panel.pack_start(&label_class("Close Terminal?", "term-heading"), false, false, 0);
    let detail = if split {
        format!("{tabs} tabs and a split screen are open. Running shells will receive SIGHUP.")
    } else {
        format!("{tabs} tabs are open. Running shells will receive SIGHUP.")
    };
    panel.pack_start(&label_class(&detail, "term-muted"), false, false, 0);
    let row = Box::new(Orientation::Horizontal, 8);
    row.set_halign(Align::End);
    let cancel = text_button("Cancel", "term-btn");
    {
        let a = app.clone();
        cancel.connect_clicked(move |_| {
            close_modal(&a);
            focus_active(&a);
        });
    }
    let close = text_button("Close Window", "term-btn");
    close.style_context().add_class("primary");
    {
        let a = app.clone();
        close.connect_clicked(move |_| {
            close_modal(&a);
            a.borrow_mut().allow_close = true;
            let win = a.borrow().window.clone();
            win.close();
        });
    }
    row.pack_start(&cancel, false, false, 0);
    row.pack_start(&close, false, false, 0);
    panel.pack_start(&row, false, false, 4);
    add_modal(app, &panel, true);
}

pub fn notify(app: &Rc<RefCell<AppState>>, text: &str) {
    let root = app.borrow().root_overlay.clone();
    let seq = {
        let mut s = app.borrow_mut();
        s.toast_seq += 1;
        if let Some(old) = s.toast.take() {
            root.remove(&old);
        }
        s.toast_seq
    };
    let toast = Box::new(Orientation::Horizontal, 0);
    toast.style_context().add_class("term-toast");
    toast.set_halign(Align::End);
    toast.set_valign(Align::End);
    toast.set_margin_end(16);
    toast.set_margin_bottom(36);
    toast.pack_start(&Label::new(Some(text)), false, false, 0);
    toast.show_all();
    root.add_overlay(&toast);
    app.borrow_mut().toast = Some(toast.upcast());
    let a_weak = Rc::downgrade(app);
    glib::timeout_add_local(std::time::Duration::from_millis(2200), move || {
        if let Some(a) = a_weak.upgrade() {
            let mut s = a.borrow_mut();
            if s.toast_seq == seq {
                let root = s.root_overlay.clone();
                if let Some(t) = s.toast.take() {
                    drop(s);
                    root.remove(&t);
                }
            }
        }
        glib::ControlFlow::Break
    });
}

fn redraw_fetch_action(app: &Rc<RefCell<AppState>>) {
    let pane = app.borrow().active_pane();
    if let Some(p) = pane {
        terminal::redraw_fetch(app, &p, true);
        notify(app, "Fetch redrawn");
    }
}

fn build_search_ui(app: &Rc<RefCell<AppState>>) {
    let root = Box::new(Orientation::Horizontal, 6);
    root.style_context().add_class("term-panel");
    root.style_context().add_class("term-searchbar");
    root.set_halign(Align::Center);
    root.set_valign(Align::Start);
    root.set_margin_top(58);
    root.set_size_request(520, -1);

    let entry = Entry::new();
    entry.style_context().add_class("term-entry");
    entry.set_placeholder_text(Some("Search scrollback…"));
    entry.set_width_chars(26);
    entry.set_hexpand(true);
    let count = label_class("0/0", "term-muted");
    let case_btn = ToggleButton::with_label("Aa");
    case_btn.set_relief(gtk::ReliefStyle::None);
    case_btn.style_context().add_class("term-segment");
    case_btn.set_tooltip_text(Some("Match case"));
    case_btn.set_active(app.borrow().config.search_case_sensitive);

    let prev = tool_button("‹", "Previous match (Shift+Enter)");
    let next = tool_button("›", "Next match (Enter)");
    let close = tool_button("×", "Close search (Esc)");

    {
        let a = app.clone();
        entry.connect_changed(move |_| update_search_from_ui(&a));
    }
    {
        let a = app.clone();
        entry.connect_activate(move |_| search_step_ui(&a, false));
    }
    {
        let a = app.clone();
        entry.connect_key_press_event(move |_, ev| {
            use gdk::keys::constants as k;
            if ev.keyval() == k::Escape {
                close_search(&a);
                return glib::Propagation::Stop;
            }
            if ev.keyval() == k::Return && ev.state().contains(gdk::ModifierType::SHIFT_MASK) {
                search_step_ui(&a, true);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
    }
    {
        let a = app.clone();
        case_btn.connect_toggled(move |b| {
            {
                let mut s = a.borrow_mut();
                s.config.search_case_sensitive = b.is_active();
                s.config.save();
            }
            update_search_from_ui(&a);
        });
    }
    {
        let a = app.clone();
        prev.connect_clicked(move |_| search_step_ui(&a, true));
    }
    {
        let a = app.clone();
        next.connect_clicked(move |_| search_step_ui(&a, false));
    }
    {
        let a = app.clone();
        close.connect_clicked(move |_| close_search(&a));
    }

    root.pack_start(&entry, true, true, 0);
    root.pack_start(&count, false, false, 0);
    root.pack_start(&case_btn, false, false, 0);
    root.pack_start(&prev, false, false, 0);
    root.pack_start(&next, false, false, 0);
    root.pack_start(&close, false, false, 0);
    root.set_no_show_all(true);
    root.show_all();
    root.set_visible(false);
    let overlay = app.borrow().root_overlay.clone();
    overlay.add_overlay(&root);

    app.borrow_mut().search_ui = Some(crate::state::SearchUi {
        root,
        entry,
        count,
        case_btn,
    });
}

fn search_widgets(app: &Rc<RefCell<AppState>>) -> Option<(gtk::Box, gtk::Entry, gtk::Label, gtk::ToggleButton)> {
    let s = app.borrow();
    s.search_ui
        .as_ref()
        .map(|u| (u.root.clone(), u.entry.clone(), u.count.clone(), u.case_btn.clone()))
}

fn open_search(app: &Rc<RefCell<AppState>>) {
    let Some((root, entry, count, case_btn)) = search_widgets(app) else { return };
    root.set_no_show_all(false);
    root.show_all();
    root.set_visible(true);
    {
        let pane = app.borrow().active_pane();
        if let Some(pane) = pane {
            let q = pane.borrow().search.query.clone();
            entry.set_text(&q);
        }
    }
    let case = app.borrow().config.search_case_sensitive;
    case_btn.set_active(case);
    update_search_from_ui(app);
    entry.grab_focus();
    entry.select_region(0, -1);
    let _ = count;
}

fn close_search(app: &Rc<RefCell<AppState>>) {
    let pane = app.borrow().active_pane();
    if let Some(pane) = pane {
        terminal::end_search(&pane);
    }
    if let Some((root, _, _, _)) = search_widgets(app) {
        root.set_visible(false);
        root.set_no_show_all(true);
    }
    focus_active(app);
}

fn update_search_from_ui(app: &Rc<RefCell<AppState>>) {
    let Some((_root, entry, count, case_btn)) = search_widgets(app) else { return };
    let Some(pane) = app.borrow().active_pane() else { return };
    let query = entry.text().to_string();
    if query.is_empty() {
        terminal::set_search_query(&pane, "", case_btn.is_active());
        count.set_text("0/0");
        return;
    }
    terminal::set_search_query(&pane, &query, case_btn.is_active());
    update_search_count(&pane, &count);
}

fn update_search_count(pane: &Rc<RefCell<crate::terminal::Pane>>, count_label: &Label) {
    let p = pane.borrow();
    let total = p.search.matches.len();
    let text = if total == 0 {
        "0/0".to_owned()
    } else {
        format!("{}/{}", p.search.idx.unwrap_or(0) + 1, total)
    };
    count_label.set_text(&text);
}

fn search_step_ui(app: &Rc<RefCell<AppState>>, backward: bool) {
    let Some((_root, _entry, count, _case)) = search_widgets(app) else { return };
    let Some(pane) = app.borrow().active_pane() else { return };
    terminal::search_step(&pane, backward);
    update_search_count(&pane, &count);
}

fn switch_tab(app: &Rc<RefCell<AppState>>, delta: isize) {
    let (ids, active) = {
        let s = app.borrow();
        if s.tabs.len() <= 1 {
            return;
        }
        let ids: Vec<u64> = s.tabs.iter().map(|t| t.borrow().id).collect();
        (ids, s.active_id)
    };
    let Some(pos) = ids.iter().position(|id| *id == active) else { return };
    let len = ids.len() as isize;
    let next = ((pos as isize + delta).rem_euclid(len)) as usize;
    select_tab(app, ids[next]);
}

fn reset_zoom(app: &Rc<RefCell<AppState>>) {
    {
        let mut s = app.borrow_mut();
        s.config.font_size = 13;
        s.font_size = 13.0;
        s.config.save();
    }
    resize_all_panes(app);
    app.borrow().queue_draw_all();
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
            Some('c') => {
                let pane = app.borrow().active_pane();
                if let Some(p) = pane {
                    if terminal::copy_selection_or_screen(&p) {
                        notify(app, "Copied to clipboard");
                    }
                }
                return true;
            }
            Some('v') => {
                let id = app.borrow().active_id;
                terminal::paste_clipboard(app, id, false);
                return true;
            }
            Some('k') => {
                let pane = app.borrow().active_pane();
                if let Some(p) = pane {
                    terminal::clear_screen(&p);
                }
                return true;
            }
            Some('f') => {
                open_search(app);
                return true;
            }
            Some('p') => {
                show_appearance_panel(app);
                return true;
            }
            Some('t') => {
                add_tab(app);
                return true;
            }
            Some('w') => {
                let id = app.borrow().active_id;
                request_close_tab(app, id);
                return true;
            }
            Some('b') => {
                toggle_broadcast(app);
                return true;
            }
            Some('l') => {
                toggle_split(app);
                return true;
            }
            Some('s') => {
                show_settings(app);
                return true;
            }
            Some('h') => {
                show_hacker_panel(app);
                return true;
            }
            _ => {}
        }
        match key {
            k::Tab | k::ISO_Left_Tab => {
                switch_tab(app, -1);
                return true;
            }
            k::plus | k::equal | k::KP_Add => {
                zoom_font(app, 1);
                return true;
            }
            k::minus | k::KP_Subtract => {
                zoom_font(app, -1);
                return true;
            }
            _ => {}
        }
    }

    if ctrl && !shift {
        match key {
            k::Page_Up => {
                switch_tab(app, -1);
                return true;
            }
            k::Page_Down => {
                switch_tab(app, 1);
                return true;
            }
            k::Tab => {
                switch_tab(app, 1);
                return true;
            }
            k::plus | k::equal | k::KP_Add => {
                zoom_font(app, 1);
                return true;
            }
            k::minus | k::KP_Subtract => {
                zoom_font(app, -1);
                return true;
            }
            k::_0 | k::KP_0 => {
                reset_zoom(app);
                return true;
            }
            k::comma => {
                show_settings(app);
                return true;
            }
            _ => {}
        }
    }

    if key == k::F5 {
        redraw_fetch_action(app);
        return true;
    }
    false
}




fn switch_row(
    app: &Rc<RefCell<AppState>>,
    title: &str,
    desc: &str,
    active: bool,
    on_change: impl Fn(&Rc<RefCell<AppState>>, bool) + 'static,
) -> Box {
    let row = Box::new(Orientation::Horizontal, 10);
    row.style_context().add_class("term-row");
    let texts = Box::new(Orientation::Vertical, 1);
    texts.set_hexpand(true);
    texts.pack_start(&Label::new(Some(title)), false, false, 0);
    let d = Label::new(Some(desc));
    d.style_context().add_class("term-muted");
    d.set_xalign(0.0);
    d.set_line_wrap(true);
    texts.pack_start(&d, false, false, 0);
    row.pack_start(&texts, true, true, 0);
    let sw = GlassSwitch::new(active);
    let sw_widget = sw.widget().clone();
    sw_widget.set_valign(Align::Center);
    let a = app.clone();
    sw.on_changed(move |v| on_change(&a, v));
    row.pack_end(&sw_widget, false, false, 0);
    row
}

fn section_title(text: &str) -> Label {
    let l = Label::new(Some(text));
    l.set_xalign(0.0);
    l.style_context().add_class("term-title");
    l.set_margin_top(8);
    l
}

fn make_swatch(app: &Rc<RefCell<AppState>>, idx: usize, sch: theme::Scheme) -> DrawingArea {
    let area = DrawingArea::new();
    area.set_size_request(32, 32);
    area.set_can_focus(true);
    area.add_events(gdk::EventMask::BUTTON_PRESS_MASK);
    let a = app.clone();
    let sch_c = sch.clone();
    area.connect_draw(move |w, cr| {
        let selected = a.borrow().config.color_scheme as usize == idx;
        let width = f64::from(w.allocated_width());
        let height = f64::from(w.allocated_height());
        let x = (width - 24.0) * 0.5;
        let y = (height - 24.0) * 0.5;
        rounded_rect_path(cr, x, y, 24.0, 24.0, 7.0);
        let (r, g, b) = sch_c.bg.f();
        cr.set_source_rgba(r, g, b, 1.0);
        let _ = cr.fill();
        let (ir, ig, ib) = sch_c.ink.f();
        cr.set_source_rgba(ir, ig, ib, 0.22);
        cr.set_line_width(1.0);
        rounded_rect_path(cr, x + 0.5, y + 0.5, 23.0, 23.0, 6.5);
        let _ = cr.stroke();
        // Small palette dashes inside the swatch.
        for (i, col) in [sch_c.normal[1], sch_c.normal[2], sch_c.normal[4], sch_c.normal[3]]
            .iter()
            .enumerate()
        {
            let (cr_, cg, cb) = col.f();
            cr.set_source_rgba(cr_, cg, cb, 0.95);
            cr.rectangle(x + 5.0, y + 5.0 + i as f64 * 4.0, 14.0, 2.2);
            let _ = cr.fill();
        }
        if selected {
            let (ar, ag, ab) = sch_c.accent.f();
            cr.set_source_rgba(ar, ag, ab, 1.0);
            cr.set_line_width(2.0);
            rounded_rect_path(cr, x - 2.5, y - 2.5, 29.0, 29.0, 9.0);
            let _ = cr.stroke();
        }
        glib::Propagation::Proceed
    });
    area
}

fn add_scheme_switches(
    app: &Rc<RefCell<AppState>>,
    container: &Box,
    name_label: Option<Label>,
) {
    let schemes = app.borrow().schemes.clone();
    let swatches: Vec<DrawingArea> = schemes
        .iter()
        .enumerate()
        .map(|(i, s)| make_swatch(app, i, s.clone()))
        .collect();
    let list = Rc::new(swatches.clone());
    for (idx, sw) in swatches.iter().enumerate() {
        let a = app.clone();
        let list = list.clone();
        let lbl = name_label.clone();
        sw.connect_button_press_event(move |_, _| {
            set_scheme(&a, idx as i32);
            for s in list.iter() {
                s.queue_draw();
            }
            if let Some(lbl) = lbl.as_ref() {
                lbl.set_text(&a.borrow().current_scheme().name);
            }
            glib::Propagation::Stop
        });
    }
    let row = Box::new(Orientation::Horizontal, 4);
    for sw in &swatches {
        row.pack_start(sw, false, false, 0);
    }
    container.pack_start(&row, false, false, 2);
}

fn add_font_buttons(app: &Rc<RefCell<AppState>>, container: &Box) {
    let fonts = config::monospace_fonts();
    let current = app.borrow().font_family.clone();
    let cur_label = Label::new(Some(&format!("Active: {current}")));
    cur_label.style_context().add_class("term-muted");
    cur_label.set_xalign(0.0);
    container.pack_start(&cur_label, false, false, 0);
    let list_box = Box::new(Orientation::Vertical, 2);
    let font_buttons: Rc<RefCell<Vec<(Button, String)>>> = Rc::new(RefCell::new(Vec::new()));
    for fam in fonts.iter().take(4) {
        let is_cur = fam == &current;
        let b = text_button(fam, "term-btn");
        if is_cur {
            b.style_context().add_class("primary");
        }
        let a = app.clone();
        let fam_c = fam.clone();
        let label_c = cur_label.clone();
        let list = font_buttons.clone();
        b.connect_clicked(move |clicked| {
            set_font_family(&a, &fam_c);
            label_c.set_text(&format!("Active: {fam_c}"));
            for (other, other_fam) in list.borrow().iter() {
                if other_fam == &fam_c {
                    other.style_context().add_class("primary");
                } else {
                    other.style_context().remove_class("primary");
                }
            }
            let _ = clicked;
        });
        font_buttons.borrow_mut().push((b.clone(), fam.clone()));
        list_box.pack_start(&b, false, false, 0);
    }
    container.pack_start(&list_box, false, false, 0);
}

fn add_font_combo(app: &Rc<RefCell<AppState>>, container: &Box) {
    let fonts = config::monospace_fonts();
    let current = app.borrow().font_family.clone();
    let combo = gtk::ComboBoxText::new();
    let mut active_idx = 0usize;
    for (i, fam) in fonts.iter().enumerate() {
        combo.append(Some(fam), fam);
        if fam == &current {
            active_idx = i;
        }
    }
    combo.set_active(Some(active_idx as u32));
    let a = app.clone();
    let fonts_c = fonts.clone();
    combo.connect_changed(move |c| {
        if let Some(id) = c.active_id() {
            let fam = id.to_string();
            if fonts_c.iter().any(|f| f == &fam) {
                set_font_family(&a, &fam);
            }
        }
    });
    container.pack_start(&combo, false, false, 0);
}

fn add_size_row(app: &Rc<RefCell<AppState>>, container: &Box) {
    let row = Box::new(Orientation::Horizontal, 8);
    let minus = text_button("A−", "term-btn");
    let plus = text_button("A+", "term-btn");
    let size_lbl = Label::new(Some(&format!("{} px", app.borrow().config.font_size)));
    size_lbl.style_context().add_class("term-muted");
    {
        let a = app.clone();
        let l = size_lbl.clone();
        minus.connect_clicked(move |_| {
            zoom_font(&a, -1);
            l.set_text(&format!("{} px", a.borrow().config.font_size));
        });
    }
    {
        let a = app.clone();
        let l = size_lbl.clone();
        plus.connect_clicked(move |_| {
            zoom_font(&a, 1);
            l.set_text(&format!("{} px", a.borrow().config.font_size));
        });
    }
    row.pack_start(&minus, false, false, 0);
    row.pack_start(&size_lbl, false, false, 0);
    row.pack_start(&plus, false, false, 0);
    container.pack_start(&row, false, false, 0);
}

fn add_segmented(
    app: &Rc<RefCell<AppState>>,
    container: &Box,
    options: &[(&str, &str)],
    current: &str,
    on_pick: impl Fn(&Rc<RefCell<AppState>>, &str) + 'static,
) {
    let row = Box::new(Orientation::Horizontal, 6);
    let buttons: Vec<(gtk::Button, String)> = Vec::new();
    let buttons_rc = Rc::new(RefCell::new(buttons));
    let on_pick = Rc::new(on_pick);
    for (value, label) in options {
        let b = text_button(label, "term-btn");
        if *value == current {
            b.style_context().add_class("primary");
        }
        let a = app.clone();
        let val = value.to_string();
        let list = buttons_rc.clone();
        let cb2 = on_pick.clone();
        b.connect_clicked(move |btn| {
            let _ = btn;
            cb2(&a, &val);
            for (other, other_val) in list.borrow().iter() {
                if other_val == &val {
                    other.style_context().add_class("primary");
                } else {
                    other.style_context().remove_class("primary");
                }
            }
        });
        buttons_rc.borrow_mut().push((b.clone(), value.to_string()));
        row.pack_start(&b, false, false, 0);
    }
    container.pack_start(&row, false, false, 0);
}

fn appearance_body(app: &Rc<RefCell<AppState>>) -> Box {
    let body = Box::new(Orientation::Vertical, 6);
    body.pack_start(&section_title("Colour scheme"), false, false, 0);
    let scheme_lbl = Label::new(Some(&app.borrow().current_scheme().name));
    scheme_lbl.style_context().add_class("term-muted");
    scheme_lbl.set_xalign(0.0);
    body.pack_start(&scheme_lbl, false, false, 0);
    add_scheme_switches(app, &body, Some(scheme_lbl.clone()));

    body.pack_start(&section_title("Font"), false, false, 0);
    add_font_buttons(app, &body);

    body.pack_start(&section_title("Size"), false, false, 0);
    add_size_row(app, &body);

    body.pack_start(&section_title("Terminal background"), false, false, 0);
    let current_bg = app.borrow().config.background.clone();
    add_segmented(
        app,
        &body,
        &[("black", "Black"), ("blurred", "Blurred")],
        &current_bg,
        |a, value| {
            {
                let mut s = a.borrow_mut();
                s.config.background = value.to_owned();
                s.config.save();
            }
            a.borrow().queue_draw_all();
        },
    );
    let trans_lbl = Label::new(Some("Blurred transparency"));
    trans_lbl.style_context().add_class("term-muted");
    trans_lbl.set_xalign(0.0);
    body.pack_start(&trans_lbl, false, false, 0);
    let scale = gtk::Scale::with_range(Orientation::Horizontal, 0.55, 1.0, 0.01);
    scale.set_value(app.borrow().config.transparency);
    scale.set_draw_value(false);
    {
        let a = app.clone();
        scale.connect_value_changed(move |s| {
            {
                let mut st = a.borrow_mut();
                st.config.transparency = (s.value() * 100.0).round() / 100.0;
                st.config.save();
            }
            a.borrow().queue_draw_all();
        });
    }
    body.pack_start(&scale, false, false, 0);

    body.pack_start(&section_title("Behaviour"), false, false, 0);
    let cfg = app.borrow().config.clone();
    body.pack_start(
        &switch_row(app, "Cursor blinks", "Blink the cursor block while focused", cfg.cursor_blink, |a, v| {
            {
                let mut s = a.borrow_mut();
                s.config.cursor_blink = v;
                s.config.save();
            }
            if !v {
                for t in a.borrow().tabs.clone() {
                    t.borrow_mut().cursor_on = true;
                }
            }
            a.borrow().queue_draw_all();
        }),
        false,
        false,
        0,
    );
    body.pack_start(
        &switch_row(app, "Copy on select", "Copy a dragged selection straight to the clipboard", cfg.copy_on_select, |a, v| {
            {
                let mut s = a.borrow_mut();
                s.config.copy_on_select = v;
                s.config.save();
            }
        }),
        false,
        false,
        0,
    );

    let hack_btn = text_button("Hacker effects…", "term-btn");
    {
        let a = app.clone();
        hack_btn.connect_clicked(move |_| show_hacker_panel(&a));
    }
    body.pack_start(&hack_btn, false, false, 6);
    body
}

fn hacker_body(app: &Rc<RefCell<AppState>>) -> Box {
    let body = Box::new(Orientation::Vertical, 8);
    let note = label_class(
        "Hacker effects apply while the Hacker colour scheme is active.",
        "term-muted",
    );
    note.set_line_wrap(true);
    note.set_xalign(0.0);
    body.pack_start(&note, false, false, 2);
    let cfg = app.borrow().config.clone();
    body.pack_start(
        &switch_row(app, "Side rain", "Animated matrix glyphs in the terminal gutters", cfg.hacker_rain, |a, v| {
            {
                let mut s = a.borrow_mut();
                s.config.hacker_rain = v;
                s.config.save();
            }
            resize_all_panes(a);
            a.borrow().queue_draw_all();
        }),
        false,
        false,
        0,
    );
    body.pack_start(
        &switch_row(app, "Scanlines", "CRT-style horizontal scanlines", cfg.hacker_scanlines, |a, v| {
            {
                let mut s = a.borrow_mut();
                s.config.hacker_scanlines = v;
                s.config.save();
            }
            a.borrow().queue_draw_all();
        }),
        false,
        false,
        0,
    );
    body.pack_start(
        &switch_row(app, "Vignette", "Darkened edges for the hacker canvas", cfg.hacker_vignette, |a, v| {
            {
                let mut s = a.borrow_mut();
                s.config.hacker_vignette = v;
                s.config.save();
            }
            a.borrow().queue_draw_all();
        }),
        false,
        false,
        0,
    );
    body.pack_start(
        &switch_row(app, "Glow", "Soft phosphor halo around text", cfg.hacker_glow, |a, v| {
            {
                let mut s = a.borrow_mut();
                s.config.hacker_glow = v;
                s.config.save();
            }
            a.borrow().queue_draw_all();
        }),
        false,
        false,
        0,
    );
    body
}

fn show_hacker_panel(app: &Rc<RefCell<AppState>>) {
    let panel = Box::new(Orientation::Vertical, 10);
    panel.style_context().add_class("term-panel");
    panel.set_size_request(380, 340);
    panel.set_halign(Align::End);
    panel.set_valign(Align::Start);
    panel.set_margin_top(64);
    panel.set_margin_end(20);
    let head = Box::new(Orientation::Horizontal, 8);
    let title = label_class("Hacker Effects", "term-heading");
    title.set_hexpand(true);
    title.set_xalign(0.0);
    head.pack_start(&title, true, true, 0);
    let close = tool_button("×", "Close");
    {
        let a = app.clone();
        close.connect_clicked(move |_| {
            close_modal(&a);
            focus_active(&a);
        });
    }
    head.pack_end(&close, false, false, 0);
    panel.pack_start(&head, false, false, 0);
    panel.pack_start(&hacker_body(app), false, false, 0);
    add_modal(app, &panel, true);
}
fn show_appearance_panel(app: &Rc<RefCell<AppState>>) {
    let panel = Box::new(Orientation::Vertical, 10);
    panel.style_context().add_class("term-panel");
    panel.set_size_request(380, 640);
    panel.set_halign(Align::End);
    panel.set_valign(Align::Start);
    panel.set_margin_top(64);
    panel.set_margin_end(20);
    let head = Box::new(Orientation::Horizontal, 8);
    let title = label_class("Appearance", "term-heading");
    title.set_hexpand(true);
    title.set_xalign(0.0);
    head.pack_start(&title, true, true, 0);
    let close = tool_button("×", "Close");
    {
        let a = app.clone();
        close.connect_clicked(move |_| {
            close_modal(&a);
            focus_active(&a);
        });
    }
    head.pack_end(&close, false, false, 0);
    panel.pack_start(&head, false, false, 0);

    let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_vexpand(true);
    scroll.add(&appearance_body(app));
    panel.pack_start(&scroll, true, true, 0);
    add_modal(app, &panel, true);
}

fn wrap_scroll(content: &Box) -> gtk::ScrolledWindow {
    let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_hexpand(true);
    scroll.set_vexpand(true);
    scroll.add(content);
    scroll
}

fn page_box() -> Box {
    let b = Box::new(Orientation::Vertical, 8);
    b.set_margin_start(18);
    b.set_margin_end(18);
    b.set_margin_top(16);
    b.set_margin_bottom(16);
    b
}

fn settings_appearance(app: &Rc<RefCell<AppState>>) -> Box {
    let page = page_box();
    page.pack_start(&label_class("Appearance", "term-heading"), false, false, 0);
    page.pack_start(
        &label_class("Themes, typography and the terminal canvas", "term-muted"),
        false,
        false,
        0,
    );
    page.pack_start(&appearance_body(app), false, false, 0);
    page.pack_start(&section_title("More fonts"), false, false, 0);
    add_font_combo(app, &page);
    page
}

fn settings_tabs(app: &Rc<RefCell<AppState>>) -> Box {
    let page = page_box();
    page.pack_start(&label_class("Tabs", "term-heading"), false, false, 0);
    page.pack_start(
        &label_class("How tabs are arranged in the window", "term-muted"),
        false,
        false,
        0,
    );
    page.pack_start(&section_title("Tab position"), false, false, 0);
    let current = app.borrow().config.tab_position.clone();
    add_segmented(
        app,
        &page,
        &[("horizontal", "Horizontal"), ("vertical", "Vertical rail")],
        &current,
        |a, value| {
            {
                let mut s = a.borrow_mut();
                s.config.tab_position = value.to_owned();
                s.config.save();
            }
            layout_apply(a);
        },
    );
    page.pack_start(&section_title("Closing"), false, false, 0);
    let cfg = app.borrow().config.clone();
    page.pack_start(
        &switch_row(app, "Confirm close", "Ask before closing the last tab or a window with multiple tabs", cfg.close_confirm, |a, v| {
            {
                let mut s = a.borrow_mut();
                s.config.close_confirm = v;
                s.config.save();
            }
        }),
        false,
        false,
        0,
    );
    page
}

fn settings_status(app: &Rc<RefCell<AppState>>) -> Box {
    let page = page_box();
    page.pack_start(&label_class("Status bar", "term-heading"), false, false, 0);
    page.pack_start(
        &label_class("System telemetry along the bottom of the window", "term-muted"),
        false,
        false,
        0,
    );
    let cfg = app.borrow().config.clone();
    page.pack_start(
        &switch_row(app, "Show status bar", "CPU, RAM, DISK, GPU, exit code, load and time", cfg.show_status_bar, |a, v| {
            {
                let mut s = a.borrow_mut();
                s.config.show_status_bar = v;
                s.config.save();
            }
            let bar = a.borrow().status_bar.clone();
            bar.set_visible(v);
            update_status(a);
        }),
        false,
        false,
        0,
    );
    page
}

fn settings_fetch(app: &Rc<RefCell<AppState>>) -> Box {
    let page = page_box();
    page.pack_start(&label_class("Fetch", "term-heading"), false, false, 0);
    page.pack_start(
        &label_class("Flat fastfetch-style output on the terminal canvas", "term-muted"),
        false,
        false,
        0,
    );
    let cfg = app.borrow().config.clone();
    page.pack_start(
        &switch_row(app, "Show banner on open", "Print the system banner above the first prompt", cfg.fetch_banner, |a, v| {
            {
                let mut s = a.borrow_mut();
                s.config.fetch_banner = v;
                s.config.save();
            }
        }),
        false,
        false,
        0,
    );
    page.pack_start(
        &switch_row(app, "Fetch Extended", "Redraw with the two-column report and text bars", cfg.fetch_extended, |a, v| {
            {
                let mut s = a.borrow_mut();
                s.config.fetch_extended = v;
                s.config.save();
            }
        }),
        false,
        false,
        0,
    );
    page.pack_start(&section_title("Fetch rain"), false, false, 0);
    let rain = cfg.fetch_rain.to_string();
    add_segmented(
        app,
        &page,
        &[("0", "Off"), ("1", "Subtle"), ("2", "Strong")],
        &rain,
        |a, value| {
            {
                let mut s = a.borrow_mut();
                s.config.fetch_rain = value.parse().unwrap_or(0);
                s.config.save();
            }
        },
    );
    page
}

fn settings_behaviour(app: &Rc<RefCell<AppState>>) -> Box {
    let page = page_box();
    page.pack_start(&label_class("Behaviour", "term-heading"), false, false, 0);
    page.pack_start(
        &label_class("Scrollback, paste protection and searching", "term-muted"),
        false,
        false,
        0,
    );
    page.pack_start(&section_title("Scrollback limit"), false, false, 0);
    let steps = [1000i32, 5000, 10000, 50000];
    let current = app.borrow().config.scrollback_limit;
    let combo = gtk::ComboBoxText::new();
    let mut active_idx = 0usize;
    for (i, v) in steps.iter().enumerate() {
        combo.append(Some(&v.to_string()), &format!("{v} lines"));
        if *v == current {
            active_idx = i;
        }
    }
    if current > 0 {
        if let Some(idx) = steps.iter().position(|v| *v >= current) {
            active_idx = idx;
        }
    }
    combo.set_active(Some(active_idx as u32));
    {
        let a = app.clone();
        combo.connect_changed(move |c| {
            let Some(id) = c.active_id() else { return };
            let limit: i32 = id.to_string().parse().unwrap_or(5000);
            {
                let mut s = a.borrow_mut();
                s.config.scrollback_limit = limit;
                s.config.save();
            }
            for t in a.borrow().tabs.clone() {
                t.borrow().grid.borrow_mut().set_scrollback_limit(limit as usize);
            }
        });
    }
    page.pack_start(&combo, false, false, 0);

    let cfg = app.borrow().config.clone();
    page.pack_start(
        &switch_row(app, "Paste guard", "Ask before pasting multi-line clipboard text into the shell", cfg.paste_guard, |a, v| {
            {
                let mut s = a.borrow_mut();
                s.config.paste_guard = v;
                s.config.save();
            }
            if !v {
                a.borrow_mut().pending_paste = None;
            }
        }),
        false,
        false,
        0,
    );
    page.pack_start(
        &switch_row(app, "Search matches case", "Case-sensitive scrollback search", cfg.search_case_sensitive, |a, v| {
            {
                let mut s = a.borrow_mut();
                s.config.search_case_sensitive = v;
                s.config.save();
            }
            if let Some((_root, _entry, _count, case_btn)) = search_widgets(a) {
                case_btn.set_active(v);
            }
        }),
        false,
        false,
        0,
    );
    page
}

fn settings_configuration(app: &Rc<RefCell<AppState>>) -> Box {
    let page = page_box();
    page.pack_start(&label_class("Configuration", "term-heading"), false, false, 0);
    page.pack_start(
        &label_class("Files shared with the FinnOS terminal and finn-fetch", "term-muted"),
        false,
        false,
        0,
    );
    let conf_path = config::terminal_conf_path().to_string_lossy().to_string();
    let fetch_path = config::fetch_conf_path().to_string_lossy().to_string();
    let themes_dir = config::config_home()
        .join("finn/terminal-themes")
        .to_string_lossy()
        .to_string();
    for (k, v) in [
        ("Terminal config", conf_path),
        ("Fetch config", fetch_path),
        ("Custom themes", themes_dir),
    ] {
        let row = Box::new(Orientation::Vertical, 1);
        row.style_context().add_class("term-row");
        row.pack_start(&Label::new(Some(k)), false, false, 0);
        let val = Label::new(Some(&v));
        val.style_context().add_class("term-muted");
        val.set_xalign(0.0);
        val.set_line_wrap(true);
        val.set_selectable(true);
        row.pack_start(&val, false, false, 0);
        page.pack_start(&row, false, false, 0);
    }
    let count_lbl = Label::new(Some(&format!(
        "{} colour schemes available",
        app.borrow().schemes.len()
    )));
    count_lbl.style_context().add_class("term-muted");
    count_lbl.set_xalign(0.0);
    page.pack_start(&count_lbl, false, false, 0);
    let reload = text_button("Reload themes", "term-btn");
    {
        let a = app.clone();
        let lbl = count_lbl.clone();
        reload.connect_clicked(move |_| {
            reload_themes(&a);
            lbl.set_text(&format!("{} colour schemes available", a.borrow().schemes.len()));
        });
    }
    page.pack_start(&reload, false, false, 0);
    page
}

fn reload_themes(app: &Rc<RefCell<AppState>>) {
    let schemes = theme::load_schemes();
    {
        let mut s = app.borrow_mut();
        s.schemes = schemes;
        let max = s.schemes.len().saturating_sub(1) as i32;
        if s.config.color_scheme > max {
            s.config.color_scheme = max.max(0);
        }
        s.config.save();
        s.config.save_runtime_theme();
    }
    apply_css(app);
    resize_all_panes(app);
    app.borrow().queue_draw_all();
    notify(app, "Themes reloaded");
}

fn show_settings(app: &Rc<RefCell<AppState>>) {
    let panel = Box::new(Orientation::Horizontal, 0);
    panel.style_context().add_class("term-panel");
    panel.set_size_request(920, 620);
    panel.set_halign(Align::Center);
    panel.set_valign(Align::Start);
    panel.set_margin_top(64);

    let sidebar = Box::new(Orientation::Vertical, 4);
    sidebar.set_size_request(210, -1);
    sidebar.set_margin_start(4);
    sidebar.set_margin_top(4);
    sidebar.set_margin_bottom(4);
    let heading = label_class("Settings", "term-heading");
    heading.set_margin_bottom(8);
    heading.set_margin_start(8);
    sidebar.pack_start(&heading, false, false, 0);

    let stack = Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    stack.set_margin_start(8);

    let pages: Vec<(&str, &str, Box)> = vec![
        ("appearance", "Appearance", settings_appearance(app)),
        ("tabs", "Tabs", settings_tabs(app)),
        ("status", "Status bar", settings_status(app)),
        ("fetch", "Fetch", settings_fetch(app)),
        ("behaviour", "Behaviour", settings_behaviour(app)),
        ("configuration", "Configuration", settings_configuration(app)),
    ];
    let nav_buttons: Rc<RefCell<Vec<(String, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    for (idx, (name, label, page)) in pages.into_iter().enumerate() {
        let scroll = wrap_scroll(&page);
        stack.add_named(&scroll, name);
        let btn = text_button(label, "term-nav-btn");
        btn.set_halign(Align::Fill);
        if let Some(lbl) = btn.child().and_then(|c| c.downcast::<Label>().ok()) {
            lbl.set_xalign(0.0);
        }
        {
            let stack_c = stack.clone();
            let list = nav_buttons.clone();
            let name_c = name.to_owned();
            btn.connect_clicked(move |_| {
                stack_c.set_visible_child_name(&name_c);
                for (n, b) in list.borrow().iter() {
                    if n == &name_c {
                        b.style_context().add_class("active");
                    } else {
                        b.style_context().remove_class("active");
                    }
                }
            });
        }
        if idx == 0 {
            btn.style_context().add_class("active");
        }
        nav_buttons.borrow_mut().push((name.to_owned(), btn.clone()));
        sidebar.pack_start(&btn, false, false, 0);
    }
    let spacer = Box::new(Orientation::Vertical, 0);
    spacer.set_vexpand(true);
    sidebar.pack_start(&spacer, true, true, 0);
    let close = text_button("Close", "term-nav-btn");
    {
        let a = app.clone();
        close.connect_clicked(move |_| {
            close_modal(&a);
            focus_active(&a);
        });
    }
    sidebar.pack_end(&close, false, false, 0);

    panel.pack_start(&sidebar, false, false, 0);
    panel.pack_start(&stack, true, true, 0);
    stack.set_visible_child_name("appearance");
    add_modal(app, &panel, true);
}
