//! Terminal pane: PTY I/O, input encoding, mouse selection, smooth scrolling,
//! scrollback search, URL detection, paste guard and broadcast support.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Instant,
};

use gtk::{
    cairo, gdk, glib, prelude::*, Clipboard, DrawingArea,
};

use crate::{
    config::Config,
    fetch,
    pty::PtySession,
    render::{self, Metrics, SearchMatch},
    theme::Scheme,
    vt::TerminalGrid,
    AppState,
};

#[derive(Default)]
pub struct Selection {
    pub active: bool,
    pub dragging: bool,
    pub start_row: usize,
    pub start_col: usize,
    pub end_row: usize,
    pub end_col: usize,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        !self.active || (self.start_row == self.end_row && self.start_col == self.end_col)
    }

    fn normalized(&self) -> (usize, usize, usize, usize) {
        if self.start_row < self.end_row
            || (self.start_row == self.end_row && self.start_col <= self.end_col)
        {
            (self.start_row, self.start_col, self.end_row, self.end_col)
        } else {
            (self.end_row, self.end_col, self.start_row, self.start_col)
        }
    }
}

pub struct SearchState {
    pub active: bool,
    pub query: String,
    pub case_sensitive: bool,
    pub matches: Vec<SearchMatch>,
    pub idx: Option<usize>,
}

impl Default for SearchState {
    fn default() -> Self {
        Self {
            active: false,
            query: String::new(),
            case_sensitive: false,
            matches: Vec::new(),
            idx: None,
        }
    }
}

pub struct Pane {
    pub id: u64,
    pub grid: RefCell<TerminalGrid>,
    pub pty: Option<Rc<PtySession>>,
    pub dead: Rc<Cell<bool>>,
    pub exit_code: RefCell<Option<i32>>,
    pub fd_source: RefCell<Option<glib::SourceId>>,
    pub area: DrawingArea,
    pub title: String,
    pub renamed: bool,
    pub selection: Selection,
    pub search: SearchState,
    pub scroll_offset: usize,
    pub scroll_target: usize,
    pub scroll_from: usize,
    pub scroll_start: Instant,
    pub scroll_anim: bool,
    pub wheel_frac: f64,
    pub cursor_on: bool,
    pub rain_tick: u64,
    pub metrics: Metrics,
    pub pad_x: f64,
    pub has_focus: bool,
}

impl Pane {
    pub fn uniform_title(&self) -> String {
        self.title.clone()
    }
}

fn default_metrics() -> Metrics {
    Metrics { cw: 8.0, ch: 18.0, ascent: 14.0 }
}

pub fn new_pane(app: &Rc<RefCell<AppState>>, id: u64, cols: usize, rows: usize) -> Rc<RefCell<Pane>> {
    let (scheme, config, font_family, font_pt) = {
        let s = app.borrow();
        (
            s.current_scheme(),
            s.config.clone(),
            s.font_family.clone(),
            s.font_size,
        )
    };
    let mut grid = TerminalGrid::new(cols, rows);
    grid.set_scrollback_limit(config.scrollback_limit as usize);
    if config.fetch_banner {
        let banner = fetch::render(&scheme, cols, config.fetch_extended);
        grid.feed_bytes(banner.as_bytes());
    }

    let workdir = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let pty = match PtySession::spawn_in(cols as u16, rows as u16, workdir, &scheme.name) {
        Ok(p) => Some(Rc::new(p)),
        Err(e) => {
            grid.feed_bytes(
                format!(
                    "\r\n\x1b[1;31mfinn-terminal: failed to start shell PTY: {e}\x1b[0m\r\n"
                )
                .as_bytes(),
            );
            None
        }
    };
    let dead = Rc::new(Cell::new(pty.is_none()));

    let area = DrawingArea::new();
    area.set_can_focus(true);
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_size_request(120, 80);
    area.add_events(
        gdk::EventMask::KEY_PRESS_MASK
            | gdk::EventMask::SCROLL_MASK
            | gdk::EventMask::SMOOTH_SCROLL_MASK
            | gdk::EventMask::BUTTON_PRESS_MASK
            | gdk::EventMask::BUTTON_RELEASE_MASK
            | gdk::EventMask::POINTER_MOTION_MASK
            | gdk::EventMask::FOCUS_CHANGE_MASK,
    );
    finn_ui::style(&area, "term-canvas");

    let pane = Rc::new(RefCell::new(Pane {
        id,
        grid: RefCell::new(grid),
        pty,
        dead: dead.clone(),
        exit_code: RefCell::new(None),
        fd_source: RefCell::new(None),
        area: area.clone(),
        title: std::env::var("SHELL")
            .ok()
            .and_then(|s| s.rsplit('/').next().map(str::to_owned))
            .unwrap_or_else(|| "Terminal".into()),
        renamed: false,
        selection: Selection::default(),
        search: SearchState::default(),
        scroll_offset: 0,
        scroll_target: 0,
        scroll_from: 0,
        scroll_start: Instant::now(),
        scroll_anim: false,
        wheel_frac: 0.0,
        cursor_on: true,
        rain_tick: 0,
        metrics: default_metrics(),
        pad_x: 12.0,
        has_focus: false,
    }));

    let _ = (font_family, font_pt);
    setup_pane(app, pane.clone());
    pane
}

fn current_theme(app: &Rc<RefCell<AppState>>) -> (Scheme, Config) {
    let s = app.borrow();
    (s.current_scheme(), s.config.clone())
}

fn setup_pane(app: &Rc<RefCell<AppState>>, pane: Rc<RefCell<Pane>>) {
    // Draw: snapshot shared theming/config so we never hold the AppState lock
    // during Cairo painting.
    {
        let app_d = app.clone();
        let pane_d = pane.clone();
        pane.borrow().area.connect_draw(move |a, cr| {
            let (scheme, config, family, pt) = {
                let s = app_d.borrow();
                (s.current_scheme(), s.config.clone(), s.font_family.clone(), s.font_size)
            };
            let rain = config.hacker_rain && scheme.is_hacker();
            let mut p = pane_d.borrow_mut();
            let width = f64::from(a.allocated_width());
            let height = f64::from(a.allocated_height());
            let metrics = render::measure(cr, &family, pt);
            p.metrics = metrics;
            let pad_x = if rain { 12.0 + 2.0 * metrics.cw } else { 12.0 };
            p.pad_x = pad_x;
            let pad_y = 10.0;
            let grid = p.grid.borrow();
            let sel = if p.selection.is_empty() {
                None
            } else {
                Some(p.selection.normalized())
            };
            let st = render::RenderState {
                grid: &grid,
                scheme: &scheme,
                config: &config,
                font_family: &family,
                font_pt: pt,
                metrics,
                focused: p.has_focus,
                cursor_on: p.cursor_on,
                selection: sel,
                matches: &p.search.matches,
                current_match: p.search.idx,
                rain_active: rain,
                rain_tick: p.rain_tick,
                pad_x,
                pad_y,
            };
            render::draw(cr, width, height, &st);
            glib::Propagation::Proceed
        });
    }

    // Resize grid + PTY when allocated.
    {
        let app_s = app.clone();
        let pane_s = pane.clone();
        pane.borrow().area.connect_size_allocate(move |_, alloc| {
            if alloc.width() < 20 || alloc.height() < 20 {
                return;
            }
            let (family, pt, rain) = {
                let s = app_s.borrow();
                (s.font_family.clone(), s.font_size, s.rain_active())
            };
            let metrics = match cairo::ImageSurface::create(cairo::Format::ARgb32, 16, 16) {
                Ok(surf) => match cairo::Context::new(&surf) {
                    Ok(cr) => render::measure(&cr, &family, pt),
                    Err(_) => default_metrics(),
                },
                Err(_) => default_metrics(),
            };
            let pad_x = if rain { 12.0 + 2.0 * metrics.cw } else { 12.0 };
            let cols = (((f64::from(alloc.width()) - 2.0 * pad_x) / metrics.cw).floor().max(10.0)) as usize;
            let rows = (((f64::from(alloc.height()) - 20.0) / metrics.ch).floor().max(4.0)) as usize;
            let mut p = pane_s.borrow_mut();
            p.metrics = metrics;
            p.pad_x = pad_x;
            p.grid.borrow_mut().resize(cols, rows);
            if let Some(ref pty) = p.pty {
                pty.resize(cols as u16, rows as u16);
            }
            let has_search = p.search.active && !p.search.query.is_empty();
            drop(p);
            if has_search {
                rebuild_search(&pane_s);
            }
        });
    }

    // Keyboard.
    {
        let app_k = app.clone();
        let pane_k = pane.clone();
        pane.borrow().area.connect_key_press_event(move |a, ev| {
            a.grab_focus();
            if crate::handle_key_shortcut(&app_k, ev) {
                return glib::Propagation::Stop;
            }
            let mods = ev.state();
            let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
            let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
            let key = ev.keyval();
            use gdk::keys::constants as k;

            // Smart Ctrl+C / Ctrl+V (Windows Terminal convention).
            if ctrl && !shift {
                if key == k::c {
                    let has_sel = !pane_k.borrow().selection.is_empty();
                    if has_sel {
                        copy_selection(&pane_k);
                    } else {
                        write_input(&app_k, &pane_k, b"\x03");
                    }
                    return glib::Propagation::Stop;
                }
                if key == k::v {
                    let pid = pane_k.borrow().id;
                    paste_clipboard(&app_k, pid, false);
                    return glib::Propagation::Stop;
                }
            }

            let (app_cursor, alt_screen, page_lines) = {
                let p = pane_k.borrow();
                let g = p.grid.borrow();
                (g.app_cursor_keys, g.alt_screen_active(), g.rows.saturating_sub(1).max(1) as isize)
            };
            if matches!(key, k::Page_Up | k::Page_Down) && !alt_screen {
                if key == k::Page_Up {
                    bump_scroll(&pane_k, page_lines);
                } else {
                    bump_scroll(&pane_k, -page_lines);
                }
                app_k.borrow().queue_draw_all();
                return glib::Propagation::Stop;
            }

            // Typing always returns to the live bottom.
            scroll_to_bottom(&app_k, &pane_k);

            if let Some(bytes) = encode_key(ev, app_cursor) {
                write_input(&app_k, &pane_k, &bytes);
                pane_k.borrow().area.queue_draw();
            }
            glib::Propagation::Stop
        });
    }

    // Focus in/out changes cursor look.
    {
        let pane_f = pane.clone();
        pane.borrow().area.connect_focus_in_event(move |_, _| {
            let mut p = pane_f.borrow_mut();
            p.has_focus = true;
            p.cursor_on = true;
            p.area.queue_draw();
            glib::Propagation::Proceed
        });
    }
    {
        let pane_f = pane.clone();
        pane.borrow().area.connect_focus_out_event(move |_, _| {
            let mut p = pane_f.borrow_mut();
            p.has_focus = false;
            p.area.queue_draw();
            glib::Propagation::Proceed
        });
    }

    // Mouse: selection, double-click word, Ctrl+click URL, middle paste, context menu.
    {
        let app_m = app.clone();
        let pane_m = pane.clone();
        pane.borrow().area.connect_button_press_event(move |area, ev| {
            area.grab_focus();
            let button = ev.button();
            let (x, y) = ev.position();
            match button {
                2 => {
                    let pid = pane_m.borrow().id;
                    paste_clipboard(&app_m, pid, true);
                    return glib::Propagation::Stop;
                }
                3 => {
                    let pid = pane_m.borrow().id;
                    crate::show_terminal_menu(&app_m, pid, area, x, y);
                    return glib::Propagation::Stop;
                }
                1 => {
                    if ev.state().contains(gdk::ModifierType::CONTROL_MASK) {
                        let url = url_at_point(&pane_m, x, y);
                        if !url.is_empty() {
                            crate::open_url(&url);
                            return glib::Propagation::Stop;
                        }
                    }
                    if ev.event_type() == gdk::EventType::DoubleButtonPress {
                        select_word_at(&pane_m, x, y);
                        return glib::Propagation::Stop;
                    }
                    if let Some((vr, vc)) = cell_at_point(&pane_m, x, y) {
                        let mut p = pane_m.borrow_mut();
                        p.selection.start_row = vr;
                        p.selection.start_col = vc;
                        p.selection.end_row = vr;
                        p.selection.end_col = vc;
                        p.selection.active = true;
                        p.selection.dragging = true;
                        p.area.queue_draw();
                    }
                    return glib::Propagation::Stop;
                }
                _ => {}
            }
            glib::Propagation::Proceed
        });
    }
    {
        let pane_m = pane.clone();
        pane.borrow().area.connect_motion_notify_event(move |_, ev| {
            let dragging = pane_m.borrow().selection.dragging;
            if !dragging || !ev.state().contains(gdk::ModifierType::BUTTON1_MASK) {
                return glib::Propagation::Proceed;
            }
            let (x, y) = ev.position();
            if let Some((vr, vc)) = cell_at_point(&pane_m, x, y) {
                let mut p = pane_m.borrow_mut();
                if p.selection.end_row != vr || p.selection.end_col != vc {
                    p.selection.end_row = vr;
                    p.selection.end_col = vc;
                    p.area.queue_draw();
                }
            }
            glib::Propagation::Stop
        });
    }
    {
        let app_m = app.clone();
        let pane_m = pane.clone();
        pane.borrow().area.connect_button_release_event(move |_, ev| {
            if ev.button() != 1 {
                return glib::Propagation::Proceed;
            }
            let mut p = pane_m.borrow_mut();
            if !p.selection.dragging {
                return glib::Propagation::Proceed;
            }
            p.selection.dragging = false;
            if p.selection.start_row == p.selection.end_row
                && p.selection.start_col == p.selection.end_col
            {
                p.selection.active = false;
            } else {
                let text = selection_text(&pane_m);
                drop(p);
                if !text.is_empty() {
                    set_primary_text(&text);
                    let copy_on_select = app_m.borrow().config.copy_on_select;
                    if copy_on_select {
                        set_clipboard_text(&text);
                    }
                }
                pane_m.borrow().area.queue_draw();
                return glib::Propagation::Stop;
            }
            p.area.queue_draw();
            glib::Propagation::Stop
        });
    }

    // Mouse wheel: Ctrl+wheel zoom, otherwise smooth scrollback.
    {
        let app_w = app.clone();
        let pane_w = pane.clone();
        pane.borrow().area.connect_scroll_event(move |a, ev| {
            if ev.state().contains(gdk::ModifierType::CONTROL_MASK) {
                let zoom = match ev.direction() {
                    gdk::ScrollDirection::Up => 1,
                    gdk::ScrollDirection::Down => -1,
                    gdk::ScrollDirection::Smooth => {
                        let (_, dy) = ev.delta();
                        if dy < 0.0 { 1 } else if dy > 0.0 { -1 } else { 0 }
                    }
                    _ => 0,
                };
                if zoom != 0 {
                    crate::zoom_font(&app_w, zoom);
                }
                return glib::Propagation::Stop;
            }
            if pane_w.borrow().grid.borrow().alt_screen_active() {
                return glib::Propagation::Stop;
            }
            let ch = pane_w.borrow().metrics.ch.max(1.0);
            let lines = match ev.direction() {
                gdk::ScrollDirection::Up => 3.0,
                gdk::ScrollDirection::Down => -3.0,
                gdk::ScrollDirection::Smooth => {
                    let (_, dy) = ev.delta();
                    let mut p = pane_w.borrow_mut();
                    p.wheel_frac -= dy;
                    let n = (p.wheel_frac / ch).trunc();
                    if n.abs() >= 1.0 {
                        p.wheel_frac -= n * ch;
                        n * 2.0
                    } else {
                        0.0
                    }
                }
                _ => 0.0,
            };
            if lines != 0.0 {
                bump_scroll(&pane_w, lines.round() as isize);
                a.queue_draw();
            }
            glib::Propagation::Stop
        });
    }

    // PTY readability: idle terminal consumes 0% CPU.
    let pty = pane.borrow().pty.clone();
    if let Some(pty) = pty {
        let app_io = app.clone();
        let pane_io = pane.clone();
        let p_io = pty.clone();
        let src_id = glib::source::unix_fd_add_local(
            p_io.master_fd,
            glib::IOCondition::IN | glib::IOCondition::HUP | glib::IOCondition::ERR,
            move |_, cond| {
                let mut buf = [0u8; 8192];
                let mut responses: Vec<Vec<u8>> = Vec::new();
                let mut clipboard: Option<String> = None;
                let mut title_changed = false;
                let mut eof = false;
                let mut any_data = false;
                {
                    let mut p = pane_io.borrow_mut();
                    loop {
                        match p_io.read_available(&mut buf) {
                            Ok(Some(0)) => {
                                eof = true;
                                break;
                            }
                            Ok(Some(n)) => {
                                any_data = true;
                                let (scheme, _) = current_theme(&app_io);
                                {
                                    let mut new_title: Option<String> = None;
                                    {
                                        let mut g = p.grid.borrow_mut();
                                        let prev_title = g.title.clone();
                                        g.feed_bytes(&buf[..n]);
                                        while let Some(q) = g.take_color_query() {
                                            let color = if q == 10 { scheme.ink } else { scheme.bg };
                                            let hex = format!(
                                                "rgb:{:04x}/{:04x}/{:04x}",
                                                u16::from(color.r) * 257,
                                                u16::from(color.g) * 257,
                                                u16::from(color.b) * 257
                                            );
                                            responses.push(format!("\x1b]{q};{hex}\x1b\\").into_bytes());
                                        }
                                        if let Some(text) = g.take_clipboard_write() {
                                            clipboard = Some(text);
                                        }
                                        if g.title != prev_title && !g.title.is_empty() {
                                            new_title = Some(g.title.clone());
                                        }
                                    }
                                    if let Some(t) = new_title {
                                        if !p.renamed {
                                            p.title = t;
                                            title_changed = true;
                                        }
                                    }
                                }
                            }
                            Ok(None) => break,
                            Err(_) => {
                                eof = true;
                                break;
                            }
                        }
                    }
                    if any_data {
                        p.cursor_on = true;
                        let new_offset = p.grid.borrow().scroll_offset;
                        if new_offset != p.scroll_offset {
                            p.scroll_offset = new_offset;
                            p.scroll_target = new_offset;
                            p.scroll_anim = false;
                            p.grid.borrow_mut().set_scroll_offset(new_offset);
                        }
                        let has_search = p.search.active && !p.search.query.is_empty();
                        if has_search {
                            rebuild_search_locked(&mut p);
                        }
                    }
                }
                for r in responses {
                    p_io.write_all(&r);
                }
                if let Some(text) = clipboard {
                    set_clipboard_text(&text);
                }
                if title_changed {
                    crate::refresh_tabs(&app_io);
                }
                let reaped = p_io.try_reap();
                if eof || cond.contains(glib::IOCondition::HUP) || reaped.is_some() {
                    let code = reaped.unwrap_or(0);
                    let p = pane_io.borrow_mut();
                    if !p.dead.get() {
                        p.grid.borrow_mut().feed_bytes(b"\r\n[Process exited]\r\n");
                        p.dead.set(true);
                        *p.exit_code.borrow_mut() = Some(code);
                        p.area.queue_draw();
                    }
                    pane_io.borrow().area.queue_draw();
                    return glib::ControlFlow::Break;
                }
                if any_data {
                    pane_io.borrow().area.queue_draw();
                }
                glib::ControlFlow::Continue
            },
        );
        *pane.borrow().fd_source.borrow_mut() = Some(src_id);
    }
}

fn encode_key(ev: &gdk::EventKey, app_cursor: bool) -> Option<Vec<u8>> {
    use gdk::keys::constants as k;
    let state = ev.state();
    let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
    let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
    let alt = state.contains(gdk::ModifierType::MOD1_MASK);
    let key = ev.keyval();
    let mods = modifier_code(state);

    let plain_or_modified = |plain: &[u8], final_ch: char| -> Vec<u8> {
        if mods == 1 {
            plain.to_vec()
        } else {
            modified_csi(final_ch, mods)
        }
    };

    let mut out: Vec<u8> = match key {
        k::Return | k::KP_Enter => b"\r".to_vec(),
        k::BackSpace => {
            if alt || ctrl {
                b"\x17".to_vec()
            } else {
                vec![0x7f]
            }
        }
        k::Tab => {
            if shift {
                b"\x1b[Z".to_vec()
            } else {
                b"\t".to_vec()
            }
        }
        k::ISO_Left_Tab => b"\x1b[Z".to_vec(),
        k::Escape => vec![0x1b],
        k::Up => {
            if mods == 1 && app_cursor {
                b"\x1bOA".to_vec()
            } else {
                plain_or_modified(b"\x1b[A", 'A')
            }
        }
        k::Down => {
            if mods == 1 && app_cursor {
                b"\x1bOB".to_vec()
            } else {
                plain_or_modified(b"\x1b[B", 'B')
            }
        }
        k::Right => {
            if mods == 1 && app_cursor {
                b"\x1bOC".to_vec()
            } else {
                plain_or_modified(b"\x1b[C", 'C')
            }
        }
        k::Left => {
            if mods == 1 && app_cursor {
                b"\x1bOD".to_vec()
            } else {
                plain_or_modified(b"\x1b[D", 'D')
            }
        }
        k::Home => {
            if mods == 1 && !ctrl && !shift && app_cursor {
                b"\x1bOH".to_vec()
            } else if mods == 1 {
                b"\x1b[H".to_vec()
            } else {
                modified_csi('H', mods)
            }
        }
        k::End => {
            if mods == 1 && !ctrl && !shift && app_cursor {
                b"\x1bOF".to_vec()
            } else if mods == 1 {
                b"\x1b[F".to_vec()
            } else {
                modified_csi('F', mods)
            }
        }
        k::Insert => tilde_key(2, mods),
        k::Delete => tilde_key(3, mods),
        k::Page_Up => tilde_key(5, mods),
        k::Page_Down => tilde_key(6, mods),
        k::F1 => tilde_or_ss3(1, 'P', mods),
        k::F2 => tilde_or_ss3(2, 'Q', mods),
        k::F3 => tilde_or_ss3(3, 'R', mods),
        k::F4 => tilde_or_ss3(4, 'S', mods),
        k::F5 => tilde_key(15, mods),
        k::F6 => tilde_key(17, mods),
        k::F7 => tilde_key(18, mods),
        k::F8 => tilde_key(19, mods),
        k::F9 => tilde_key(20, mods),
        k::F10 => tilde_key(21, mods),
        k::F11 => tilde_key(23, mods),
        k::F12 => tilde_key(24, mods),
        _ => {
            if ctrl {
                let ch = key.to_unicode()?;
                let lower = ch.to_ascii_lowercase();
                let b = lower as u32;
                if (b'a' as u32..=b'z' as u32).contains(&b) {
                    vec![(b - 'a' as u32 + 1) as u8]
                } else {
                    match lower {
                        '[' => vec![0x1b],
                        '\\' => vec![0x1c],
                        ']' => vec![0x1d],
                        '^' => vec![0x1e],
                        '_' => vec![0x1f],
                        ' ' | '@' => vec![0x00],
                        _ => return None,
                    }
                }
            } else if let Some(ch) = key.to_unicode() {
                let mut buf = [0u8; 4];
                ch.encode_utf8(&mut buf).as_bytes().to_vec()
            } else {
                return None;
            }
        }
    };
    if alt && !matches!(
        key,
        k::Return | k::Escape | k::Up | k::Down | k::Left | k::Right | k::Home | k::End | k::BackSpace
    ) {
        out.insert(0, 0x1b);
    }
    Some(out)
}

fn modifier_code(state: gdk::ModifierType) -> u8 {
    let mut m = 1u8;
    if state.contains(gdk::ModifierType::SHIFT_MASK) {
        m += 1;
    }
    if state.contains(gdk::ModifierType::MOD1_MASK) {
        m += 2;
    }
    if state.contains(gdk::ModifierType::CONTROL_MASK) {
        m += 4;
    }
    m
}

fn modified_csi(final_ch: char, mods: u8) -> Vec<u8> {
    format!("\x1b[1;{mods}{final_ch}").into_bytes()
}

fn tilde_key(code: u8, mods: u8) -> Vec<u8> {
    if mods == 1 {
        format!("\x1b[{code}~").into_bytes()
    } else {
        format!("\x1b[{code};{mods}~").into_bytes()
    }
}

fn tilde_or_ss3(_code: u8, ss3: char, mods: u8) -> Vec<u8> {
    if mods == 1 {
        format!("\x1bO{ss3}").into_bytes()
    } else {
        format!("\x1b[1;{mods}{ss3}").into_bytes()
    }
}

pub fn write_input(app: &Rc<RefCell<AppState>>, pane: &Rc<RefCell<Pane>>, bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    let id = pane.borrow().id;
    let partner = app.borrow().split_partner_of(id);
    if let Some(ref pty) = pane.borrow().pty {
        pty.write_all(bytes);
    }
    if let Some(pid) = partner {
        let other = app.borrow().tab_by_id(pid);
        if let Some(other) = other {
            let other = other.borrow();
            if let Some(ref pty) = other.pty {
                pty.write_all(bytes);
            }
        }
    }
}

fn set_clipboard_text(text: &str) {
    Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_text(text);
}

fn set_primary_text(text: &str) {
    Clipboard::get(&gdk::SELECTION_PRIMARY).set_text(text);
}

pub fn paste_clipboard(app: &Rc<RefCell<AppState>>, pane_id: u64, primary: bool) {
    let clip = if primary {
        Clipboard::get(&gdk::SELECTION_PRIMARY).wait_for_text()
    } else {
        Clipboard::get(&gdk::SELECTION_CLIPBOARD).wait_for_text()
    };
    if let Some(text) = clip {
        if !text.is_empty() {
            request_paste(app, pane_id, text.to_string());
        }
    }
}

pub fn request_paste(app: &Rc<RefCell<AppState>>, pane_id: u64, text: String) {
    let guard = app.borrow().config.paste_guard;
    if guard && text.contains('\n') {
        let lines = text.lines().filter(|l| !l.trim().is_empty()).count().max(1);
        app.borrow_mut().pending_paste = Some((pane_id, text, lines));
        crate::show_paste_dialog(app, lines);
    } else {
        insert_paste(app, pane_id, &text);
    }
}

pub fn insert_paste(app: &Rc<RefCell<AppState>>, pane_id: u64, text: &str) {
    let Some(pane) = app.borrow().tab_by_id(pane_id) else { return };
    scroll_to_bottom(app, &pane);
    let bracketed = pane.borrow().grid.borrow().bracketed_paste;
    let payload = if bracketed {
        format!("\x1b[200~{text}\x1b[201~").into_bytes()
    } else {
        text.as_bytes().to_vec()
    };
    write_input(app, &pane, &payload);
    pane.borrow().area.queue_draw();
}

pub fn confirm_paste(app: &Rc<RefCell<AppState>>) {
    let pending = app.borrow_mut().pending_paste.take();
    if let Some((pid, text, _)) = pending {
        insert_paste(app, pid, &text);
    }
    crate::focus_active(app);
}

pub fn cancel_paste(app: &Rc<RefCell<AppState>>) {
    app.borrow_mut().pending_paste = None;
    crate::focus_active(app);
}

pub fn copy_selection(pane: &Rc<RefCell<Pane>>) {
    let text = selection_text(pane);
    if !text.is_empty() {
        set_clipboard_text(&text);
    }
}

pub fn copy_selection_or_screen(pane: &Rc<RefCell<Pane>>) -> bool {
    let p = pane.borrow();
    let text = if p.selection.is_empty() {
        p.grid.borrow().screen_text()
    } else {
        selection_text_inner(&p)
    };
    if text.is_empty() {
        return false;
    }
    set_clipboard_text(&text);
    true
}

pub fn copy_all(pane: &Rc<RefCell<Pane>>) {
    let text = pane.borrow().grid.borrow().all_text();
    if !text.is_empty() {
        set_clipboard_text(&text);
    }
}

pub fn select_all(pane: &Rc<RefCell<Pane>>) {
    let mut p = pane.borrow_mut();
    let grid = p.grid.borrow();
    let total = grid.total_lines();
    let cols = grid.cols;
    drop(grid);
    p.selection.start_row = 0;
    p.selection.start_col = 0;
    p.selection.end_row = total.saturating_sub(1);
    p.selection.end_col = cols.saturating_sub(1);
    p.selection.active = true;
    p.selection.dragging = false;
    p.area.queue_draw();
}

pub fn clear_screen(pane: &Rc<RefCell<Pane>>) {
    {
        let mut p = pane.borrow_mut();
        let mut grid = p.grid.borrow_mut();
        grid.clear_screen();
        grid.clear_scrollback();
        drop(grid);
        p.scroll_offset = 0;
        p.scroll_target = 0;
        p.scroll_anim = false;
        p.selection.active = false;
        if p.search.active {
            rebuild_search_locked(&mut p);
        }
        p.area.queue_draw();
    }
}

fn selection_text(pane: &Rc<RefCell<Pane>>) -> String {
    let p = pane.borrow();
    selection_text_inner(&p)
}

fn selection_text_inner(p: &Pane) -> String {
    if p.selection.is_empty() {
        return String::new();
    }
    let grid = p.grid.borrow();
    let (r0, c0, r1, c1) = p.selection.normalized();
    let mut out = Vec::new();
    for r in r0..=r1 {
        let Some(row) = grid.virtual_row(r) else { continue };
        let width = row.len();
        let sc0 = if r == r0 { c0.min(width.saturating_sub(1)) } else { 0 };
        let sc1 = if r == r1 { c1.min(width.saturating_sub(1)) } else { width.saturating_sub(1) };
        let mut line = String::new();
        for c in sc0..=sc1 {
            let ch = row.get(c).map(|x| x.ch).unwrap_or(' ');
            line.push(if ch == '\0' { ' ' } else { ch });
        }
        while line.ends_with(' ') {
            line.pop();
        }
        out.push(line);
    }
    out.join("\n")
}

fn cell_at_point(pane: &Rc<RefCell<Pane>>, x: f64, y: f64) -> Option<(usize, usize)> {
    let p = pane.borrow();
    let m = p.metrics;
    if m.cw <= 0.0 || m.ch <= 0.0 {
        return None;
    }
    let grid = p.grid.borrow();
    let row = ((y - 10.0) / m.ch).floor() as i64;
    let col = ((x - p.pad_x) / m.cw).floor() as i64;
    let row = row.clamp(0, grid.rows as i64 - 1) as usize;
    let col = col.clamp(0, grid.cols as i64 - 1) as usize;
    let sb = grid.scrollback_len();
    let vrow = (sb.saturating_sub(p.scroll_offset) + row).min(sb + grid.rows.saturating_sub(1));
    Some((vrow, col))
}

fn select_word_at(pane: &Rc<RefCell<Pane>>, x: f64, y: f64) {
    let Some((vr, vc)) = cell_at_point(pane, x, y) else { return };
    let mut p = pane.borrow_mut();
    let grid = p.grid.borrow();
    let Some(row) = grid.virtual_row(vr) else { return };
    let is_word = |ch: char| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '/' | ':' | '~');
    let mut c0 = vc;
    let mut c1 = vc;
    if row.get(vc).map(|c| is_word(c.ch)).unwrap_or(false) {
        while c0 > 0 && row.get(c0 - 1).map(|c| is_word(c.ch)).unwrap_or(false) {
            c0 -= 1;
        }
        while c1 + 1 < row.len() && row.get(c1 + 1).map(|c| is_word(c.ch)).unwrap_or(false) {
            c1 += 1;
        }
    }
    drop(grid);
    p.selection.start_row = vr;
    p.selection.start_col = c0;
    p.selection.end_row = vr;
    p.selection.end_col = c1;
    p.selection.active = true;
    p.selection.dragging = false;
    drop(p);
    let text = selection_text(pane);
    if !text.is_empty() {
        set_primary_text(&text);
    }
    pane.borrow().area.queue_draw();
}

pub fn scroll_to_bottom(app: &Rc<RefCell<AppState>>, pane: &Rc<RefCell<Pane>>) {
    let mut p = pane.borrow_mut();
    p.scroll_target = 0;
    p.scroll_anim = false;
    if p.scroll_offset != 0 {
        p.scroll_offset = 0;
        p.grid.borrow_mut().scroll_to_bottom();
        p.area.queue_draw();
    } else {
        p.grid.borrow_mut().scroll_to_bottom();
    }
    let _ = app;
}

pub fn bump_scroll(pane: &Rc<RefCell<Pane>>, lines: isize) {
    let mut p = pane.borrow_mut();
    if p.grid.borrow().alt_screen_active() {
        return;
    }
    let max = p.grid.borrow().scrollback_len() as isize;
    let next = (p.scroll_target as isize + lines).clamp(0, max) as usize;
    if next != p.scroll_target {
        if !p.scroll_anim {
            p.scroll_anim = true;
            p.scroll_from = p.scroll_offset;
            p.scroll_start = Instant::now();
        }
        p.scroll_target = next;
    }
}

pub fn tick_scroll(pane: &Rc<RefCell<Pane>>) -> bool {
    let mut p = pane.borrow_mut();
    if !p.scroll_anim {
        return false;
    }
    let elapsed_secs = p.scroll_start.elapsed().as_secs_f64();
    let t = (elapsed_secs / 0.09).clamp(0.0, 1.0);
    let eased = 1.0 - (1.0 - t) * (1.0 - t);
    let want = (p.scroll_from as f64
        + (p.scroll_target as f64 - p.scroll_from as f64) * eased)
        .round() as usize;
    let mut changed = false;
    if want != p.scroll_offset {
        p.scroll_offset = want;
        p.grid.borrow_mut().set_scroll_offset(want);
        changed = true;
    }
    if t >= 1.0 || p.scroll_offset == p.scroll_target {
        if p.scroll_offset != p.scroll_target {
            p.scroll_offset = p.scroll_target;
            p.grid.borrow_mut().set_scroll_offset(p.scroll_target);
        }
        p.scroll_anim = false;
        changed = true;
    }
    if changed {
        p.area.queue_draw();
    }
    changed
}

pub fn rebuild_search(pane: &Rc<RefCell<Pane>>) {
    let mut p = pane.borrow_mut();
    rebuild_search_locked(&mut p);
    p.area.queue_draw();
}

fn rebuild_search_locked(p: &mut Pane) {
    p.search.matches.clear();
    if p.search.query.is_empty() {
        p.search.idx = None;
        return;
    }
    let needle = if p.search.case_sensitive {
        p.search.query.clone()
    } else {
        p.search.query.to_lowercase()
    };
    let needle_chars = needle.chars().count().max(1);
    let grid = p.grid.borrow();
    let total = grid.total_lines();
    for vrow in 0..total {
        let line = grid.line_text(vrow);
        let hay = if p.search.case_sensitive {
            line
        } else {
            line.to_lowercase()
        };
        let mut from = 0usize;
        while let Some(pos) = hay[from..].find(&needle) {
            let byte_idx = from + pos;
            let col = hay[..byte_idx].chars().count();
            p.search.matches.push(SearchMatch { vrow, col, len: needle_chars });
            from = byte_idx + 1;
            if from >= hay.len() {
                break;
            }
        }
    }
    let count = p.search.matches.len();
    if count == 0 {
        p.search.idx = None;
    } else if let Some(i) = p.search.idx {
        p.search.idx = Some(i.min(count - 1));
    } else {
        p.search.idx = Some(0);
    }
}

pub fn set_search_query(pane: &Rc<RefCell<Pane>>, query: &str, case_sensitive: bool) -> (usize, Option<usize>) {
    let mut p = pane.borrow_mut();
    p.search.active = true;
    p.search.query = query.to_owned();
    p.search.case_sensitive = case_sensitive;
    rebuild_search_locked(&mut p);
    if let Some(idx) = p.search.idx {
        scroll_to_match_locked(&mut p, idx);
    }
    let res = (p.search.matches.len(), p.search.idx);
    p.area.queue_draw();
    res
}

pub fn search_step(pane: &Rc<RefCell<Pane>>, backward: bool) -> (usize, Option<usize>) {
    let mut p = pane.borrow_mut();
    let count = p.search.matches.len();
    if count == 0 {
        return (0, None);
    }
    let cur = p.search.idx.unwrap_or(0);
    let next = if backward {
        (cur + count - 1) % count
    } else {
        (cur + 1) % count
    };
    p.search.idx = Some(next);
    scroll_to_match_locked(&mut p, next);
    p.area.queue_draw();
    (count, Some(next))
}

fn scroll_to_match_locked(p: &mut Pane, idx: usize) {
    let Some(mt) = p.search.matches.get(idx) else { return };
    let grid = p.grid.borrow();
    let sb = grid.scrollback_len();
    let rows = grid.rows;
    let vrow = mt.vrow;
    drop(grid);
    let offset = (sb as isize - vrow as isize + (rows as isize) / 2).clamp(0, sb as isize) as usize;
    p.scroll_offset = offset;
    p.scroll_target = offset;
    p.scroll_anim = false;
    p.grid.borrow_mut().set_scroll_offset(offset);
}

pub fn end_search(pane: &Rc<RefCell<Pane>>) {
    let mut p = pane.borrow_mut();
    p.search.active = false;
    p.search.query.clear();
    p.search.matches.clear();
    p.search.idx = None;
    p.area.queue_draw();
}

pub fn url_at_point(pane: &Rc<RefCell<Pane>>, x: f64, y: f64) -> String {
    let Some((vr, vc)) = cell_at_point(pane, x, y) else {
        return String::new();
    };
    let p = pane.borrow();
    let grid = p.grid.borrow();
    let Some(row) = grid.virtual_row(vr) else { return String::new() };
    let is_url_char = |cp: char| -> bool {
        let c = cp as u32;
        if cp == '\0' || cp == ' ' || c > 0xFFFF {
            return false;
        }
        !matches!(cp, '"' | '\'' | '<' | '>' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';')
    };
    let mut c0 = vc.min(row.len().saturating_sub(1));
    let mut c1 = c0;
    while c0 > 0 && row.get(c0 - 1).map(|c| is_url_char(c.ch)).unwrap_or(false) {
        c0 -= 1;
    }
    while c1 + 1 < row.len() && row.get(c1 + 1).map(|c| is_url_char(c.ch)).unwrap_or(false) {
        c1 += 1;
    }
    let mut word = String::new();
    for c in c0..=c1 {
        if let Some(cell) = row.get(c) {
            if cell.ch != '\0' {
                word.push(cell.ch);
            }
        }
    }
    let word = word.trim().to_owned();
    if word.starts_with("http://") || word.starts_with("https://") {
        return word;
    }
    if word.starts_with("www.") && word.contains('.') {
        return format!("https://{word}");
    }
    String::new()
}

pub fn open_url(url: &str) {
    if url.is_empty() {
        return;
    }
    let launched = std::process::Command::new("finn-open").arg(url).spawn();
    if launched.is_err() {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

/// Refresh the banner in a pane (F5 / Fetch Extended).
pub fn redraw_fetch(app: &Rc<RefCell<AppState>>, pane: &Rc<RefCell<Pane>>, extended: bool) {
    let (scheme, cols) = {
        let s = app.borrow();
        let p = pane.borrow();
        let cols = p.grid.borrow().cols;
        (s.current_scheme(), cols)
    };
    let banner = fetch::render(&scheme, cols, extended || app.borrow().config.fetch_extended);
    {
        let mut p = pane.borrow_mut();
        let mut grid = p.grid.borrow_mut();
        grid.clear_screen();
        grid.clear_scrollback();
        grid.feed_bytes(banner.as_bytes());
        grid.scroll_to_bottom();
        drop(grid);
        p.scroll_offset = 0;
        p.scroll_target = 0;
        p.scroll_anim = false;
        p.area.queue_draw();
    }
}
