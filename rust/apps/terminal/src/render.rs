//! Cairo terminal renderer for the v6 design language.
//!
//! Handles run-based text painting, custom block/braille/quadrant geometry,
//! selection, search highlights, blinking cursor, scrollbar, solid/blurred
//! backgrounds, matrix side-rain and hacker overlays (scanlines/vignette/glow).

use finn_ui::glass::rounded_rect_path;
use gtk::cairo;

use crate::{
    config::Config,
    theme::{Rgb, Scheme},
    vt::{Color, TerminalGrid},
};

#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    pub cw: f64,
    pub ch: f64,
    pub ascent: f64,
}

#[derive(Clone, Debug)]
pub struct SearchMatch {
    pub vrow: usize,
    pub col: usize,
    pub len: usize,
}

pub fn measure(cr: &cairo::Context, font_family: &str, font_pt: f64) -> Metrics {
    cr.select_font_face(font_family, cairo::FontSlant::Normal, cairo::FontWeight::Normal);
    cr.set_font_size(font_pt * 1.333);
    let (height, ascent) = match cr.font_extents() {
        Ok(fe) => (fe.height(), fe.ascent()),
        Err(_) => (font_pt * 1.4, font_pt),
    };
    let cw = match cr.text_extents("M") {
        Ok(te) => te.x_advance().max(6.0),
        Err(_) => (font_pt * 0.78).max(6.0),
    };
    let ch = height.ceil().max(12.0);
    Metrics { cw, ch, ascent }
}

pub struct RenderState<'a> {
    pub grid: &'a TerminalGrid,
    pub scheme: &'a Scheme,
    pub config: &'a Config,
    pub font_family: &'a str,
    pub font_pt: f64,
    pub metrics: Metrics,
    pub focused: bool,
    pub cursor_on: bool,
    pub selection: Option<(usize, usize, usize, usize)>,
    pub matches: &'a [SearchMatch],
    pub current_match: Option<usize>,
    pub rain_active: bool,
    pub rain_tick: u64,
    pub pad_x: f64,
    pub pad_y: f64,
}

fn set_rgb(cr: &cairo::Context, c: Rgb, alpha: f64) {
    cr.set_source_rgba(f64::from(c.r) / 255.0, f64::from(c.g) / 255.0, f64::from(c.b) / 255.0, alpha);
}

pub fn draw(cr: &cairo::Context, width: f64, height: f64, st: &RenderState) {
    let scheme = st.scheme;
    let grid = st.grid;
    let m = st.metrics;

    // Canvas: solid Onyx by default, or translucent over the desktop blur when
    // Terminal background = Blurred.
    let blurred = st.config.background == "blurred";
    let alpha = if blurred {
        st.config.transparency.clamp(0.55, 1.0)
    } else if scheme.light {
        1.0
    } else {
        1.0
    };
    set_rgb(cr, scheme.bg, alpha);
    cr.rectangle(0.0, 0.0, width, height);
    let _ = cr.fill();

    if st.rain_active {
        draw_side_rain(cr, width, height, st);
    }

    let sb_len = grid.scrollback_len();
    let show_sel = st.selection;
    let mut buf = [0u8; 4];

    for vy in 0..grid.rows {
        let abs = sb_len.saturating_sub(grid.scroll_offset) + vy;
        if abs < sb_len.saturating_sub(grid.scroll_offset) {
            continue;
        }
        let row = grid.visible_row(vy);
        if row.is_empty() {
            continue;
        }
        let row_top = st.pad_y + vy as f64 * m.ch;

        if let Some((r0, c0, r1, c1)) = show_sel {
            if abs >= r0 && abs <= r1 {
                let w = row.len();
                let sc0 = if abs == r0 { c0.min(w.saturating_sub(1)) } else { 0 };
                let sc1 = if abs == r1 { c1.min(w.saturating_sub(1)) } else { w.saturating_sub(1) };
                if sc1 >= sc0 {
                    set_rgb(cr, scheme.accent, 0.34);
                    cr.rectangle(
                        st.pad_x + sc0 as f64 * m.cw,
                        row_top,
                        (sc1 - sc0 + 1) as f64 * m.cw,
                        m.ch,
                    );
                    let _ = cr.fill();
                }
            }
        }

        if !st.matches.is_empty() {
            for (idx, mt) in st.matches.iter().enumerate() {
                if mt.vrow != abs {
                    continue;
                }
                let is_current = st.current_match == Some(idx);
                if is_current {
                    set_rgb(cr, Rgb::new(0x7A, 0x5C, 0xFF), 0.52);
                } else {
                    set_rgb(cr, Rgb::new(0xFA, 0xCC, 0x15), 0.30);
                }
                cr.rectangle(
                    st.pad_x + mt.col as f64 * m.cw,
                    row_top,
                    (mt.len.max(1)) as f64 * m.cw,
                    m.ch,
                );
                let _ = cr.fill();
            }
        }

        let cols = grid.cols.min(row.len());
        let mut c = 0;
        while c < cols {
            let cell = &row[c];
            let mut end = c + 1;
            while end < cols {
                let n = &row[end];
                if n.style.fg != cell.style.fg
                    || n.style.bg != cell.style.bg
                    || n.style.bold != cell.style.bold
                    || n.style.dim != cell.style.dim
                    || n.style.italic != cell.style.italic
                    || n.style.underline != cell.style.underline
                    || n.style.inverse != cell.style.inverse
                    || n.style.strike != cell.style.strike
                {
                    break;
                }
                end += 1;
            }

            let mut fg = scheme.resolve(cell.style.fg, true);
            let mut bg = scheme.resolve(cell.style.bg, false);
            let reverse = cell.style.inverse;
            if reverse {
                std::mem::swap(&mut fg, &mut bg);
            }
            let fg_alpha = if cell.style.dim { 0.62 } else { 1.0 };
            let has_bg = cell.style.bg != Color::DefaultBg || reverse;
            if has_bg {
                set_rgb(cr, bg, 0.94);
                cr.rectangle(
                    st.pad_x + c as f64 * m.cw,
                    row_top,
                    (end - c) as f64 * m.cw + 0.4,
                    m.ch + 0.4,
                );
                let _ = cr.fill();
            }

            // Split the run around custom-painted block / braille cells.
            let mut seg_start = c;
            for i in c..=end {
                let custom = i < end && is_custom_cell(row[i].ch);
                if custom || i == end {
                    if i > seg_start {
                        draw_text_span(cr, st, row, seg_start, i, row_top, fg, fg_alpha, cell);
                    }
                    if custom {
                        draw_custom_cell(cr, st, row[i].ch, i, row_top, fg, fg_alpha);
                    }
                    seg_start = i + 1;
                }
            }
            let _ = &mut buf;
            c = end;
        }
    }

    // Cursor on the live bottom, honouring program visibility and blink phase.
    if grid.scroll_offset == 0 && grid.cursor_visible {
        let cx = st.pad_x + grid.cursor_x as f64 * m.cw;
        let cy = st.pad_y + grid.cursor_y as f64 * m.ch;
        if st.focused {
            let a = if st.cursor_on || !st.config.cursor_blink { 0.78 } else { 0.28 };
            set_rgb(cr, scheme.accent, a);
            rounded_rect_path(cr, cx, cy + 1.0, m.cw.max(2.0), (m.ch - 2.0).max(4.0), 2.0);
            let _ = cr.fill();
        } else {
            set_rgb(cr, scheme.accent, 0.58);
            cr.set_line_width(1.0);
            rounded_rect_path(cr, cx + 0.5, cy + 1.0, (m.cw - 1.0).max(2.0), (m.ch - 2.0).max(4.0), 2.0);
            let _ = cr.stroke();
        }
    }

    // Scrollback position indicator.
    if sb_len > 0 && !grid.alt_screen_active() {
        let track_h = height - 2.0 * st.pad_y;
        let total = (sb_len + grid.rows) as f64;
        let thumb_h = (track_h * grid.rows as f64 / total).max(24.0);
        let max_scroll = sb_len as f64;
        let frac = if max_scroll > 0.0 {
            (max_scroll - grid.scroll_offset as f64) / max_scroll
        } else {
            1.0
        };
        let y = st.pad_y + frac * (track_h - thumb_h);
        set_rgb(cr, scheme.ink, if grid.scroll_offset > 0 { 0.38 } else { 0.16 });
        rounded_rect_path(cr, width - 5.0, y, 3.0, thumb_h, 1.5);
        let _ = cr.fill();
    }

    if scheme.is_hacker() && st.config.hacker_scanlines {
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.10);
        let mut y = 0.0;
        while y < height {
            cr.rectangle(0.0, y, width, 1.0);
            y += 3.0;
        }
        let _ = cr.fill();
    }
    if scheme.is_hacker() && st.config.hacker_vignette {
        let grad = cairo::RadialGradient::new(width * 0.5, height * 0.5, height * 0.28, width * 0.5, height * 0.5, width.max(height) * 0.75);
        grad.add_color_stop_rgba(0.0, 0.0, 0.0, 0.0, 0.0);
        grad.add_color_stop_rgba(1.0, 0.0, 0.0, 0.0, 0.42);
        let _ = cr.set_source(&grad);
        cr.rectangle(0.0, 0.0, width, height);
        let _ = cr.fill();
    }
}

fn is_custom_cell(ch: char) -> bool {
    let cp = ch as u32;
    (0x2580..=0x259F).contains(&cp) || (0x2800..=0x28FF).contains(&cp)
}

#[allow(clippy::too_many_arguments)]
fn draw_text_span(
    cr: &cairo::Context,
    st: &RenderState,
    row: &[crate::vt::Cell],
    i0: usize,
    i1: usize,
    row_top: f64,
    fg: Rgb,
    fg_alpha: f64,
    style_cell: &crate::vt::Cell,
) {
    let m = st.metrics;
    let mut run = String::with_capacity(i1 - i0);
    for cell in &row[i0..i1] {
        let cp = cell.ch as u32;
        if cp >= 0x2800 && cp <= 0x28FF {
            run.push(' ');
        } else if cell.ch == '\0' {
            run.push(' ');
        } else {
            run.push(cell.ch);
        }
    }
    if run.trim().is_empty() && !(style_cell.style.underline || style_cell.style.strike) {
        return;
    }
    let weight = if style_cell.style.bold {
        cairo::FontWeight::Bold
    } else {
        cairo::FontWeight::Normal
    };
    let slant = if style_cell.style.italic {
        cairo::FontSlant::Italic
    } else {
        cairo::FontSlant::Normal
    };
    cr.select_font_face(st.font_family, slant, weight);
    cr.set_font_size(st.font_pt * 1.333);
    let x = st.pad_x + i0 as f64 * m.cw;
    let baseline = row_top + m.ascent;

    if st.scheme.is_hacker() && st.config.hacker_glow {
        set_rgb(cr, fg, fg_alpha * 0.20);
        cr.move_to(x - 0.8, baseline);
        let _ = cr.show_text(&run);
        cr.move_to(x + 0.8, baseline);
        let _ = cr.show_text(&run);
    }
    set_rgb(cr, fg, fg_alpha);
    cr.move_to(x, baseline);
    let _ = cr.show_text(&run);
    if style_cell.style.underline {
        set_rgb(cr, fg, fg_alpha);
        cr.rectangle(x, row_top + m.ch - 2.0, (i1 - i0) as f64 * m.cw, 1.0);
        let _ = cr.fill();
    }
    if style_cell.style.strike {
        set_rgb(cr, fg, fg_alpha);
        cr.rectangle(x, row_top + m.ch * 0.52, (i1 - i0) as f64 * m.cw, 1.0);
        let _ = cr.fill();
    }
}

fn draw_custom_cell(
    cr: &cairo::Context,
    st: &RenderState,
    ch: char,
    col: usize,
    row_top: f64,
    fg: Rgb,
    fg_alpha: f64,
) {
    let m = st.metrics;
    let left = st.pad_x + col as f64 * m.cw;
    let cp = ch as u32;
    if (0x2800..=0x28FF).contains(&cp) {
        let bits = cp - 0x2800;
        if bits == 0 {
            return;
        }
        set_rgb(cr, fg, fg_alpha);
        const DOT: [u8; 8] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80];
        for (d, bit) in DOT.iter().enumerate() {
            if bits & u32::from(*bit) == 0 {
                continue;
            }
            let (cc, rr) = match d {
                0 => (0.0, 0.0),
                1 => (0.0, 1.0),
                2 => (0.0, 2.0),
                3 => (1.0, 0.0),
                4 => (1.0, 1.0),
                5 => (1.0, 2.0),
                6 => (0.0, 3.0),
                _ => (1.0, 3.0),
            };
            cr.rectangle(
                left + cc * m.cw * 0.5,
                row_top + rr * m.ch * 0.25,
                m.cw * 0.5,
                m.ch * 0.25,
            );
        }
        let _ = cr.fill();
        return;
    }

    let fill_part = |x0: f64, y0: f64, w: f64, h: f64, a: f64| {
        set_rgb(cr, fg, fg_alpha * a);
        cr.rectangle(left + x0 * m.cw, row_top + y0 * m.ch, w * m.cw, h * m.ch);
        let _ = cr.fill();
    };
    match cp {
        0x2580 => fill_part(0.0, 0.0, 1.0, 0.5, 1.0),
        0x2581..=0x2587 => {
            let frac = (cp - 0x2580) as f64 / 8.0;
            fill_part(0.0, 1.0 - frac, 1.0, frac, 1.0);
        }
        0x2588 => fill_part(0.0, 0.0, 1.0, 1.0, 1.0),
        0x258C => fill_part(0.0, 0.0, 0.5, 1.0, 1.0),
        0x2590 => fill_part(0.5, 0.0, 0.5, 1.0, 1.0),
        0x2591 => fill_part(0.0, 0.0, 1.0, 1.0, 0.25),
        0x2592 => fill_part(0.0, 0.0, 1.0, 1.0, 0.5),
        0x2593 => fill_part(0.0, 0.0, 1.0, 1.0, 0.75),
        0x2594 => fill_part(0.0, 0.0, 1.0, 0.125, 1.0),
        0x2595 => fill_part(0.875, 0.0, 0.125, 1.0, 1.0),
        0x2596 => fill_part(0.0, 0.5, 0.5, 0.5, 1.0),
        0x2597 => fill_part(0.5, 0.5, 0.5, 0.5, 1.0),
        0x2598 => fill_part(0.0, 0.0, 0.5, 0.5, 1.0),
        0x2599 => {
            fill_part(0.0, 0.0, 0.5, 0.5, 1.0);
            fill_part(0.0, 0.5, 0.5, 0.5, 1.0);
            fill_part(0.5, 0.5, 0.5, 0.5, 1.0);
        }
        0x259A => {
            fill_part(0.0, 0.0, 0.5, 0.5, 1.0);
            fill_part(0.5, 0.5, 0.5, 0.5, 1.0);
        }
        0x259B => {
            fill_part(0.0, 0.0, 0.5, 0.5, 1.0);
            fill_part(0.0, 0.5, 0.5, 0.5, 1.0);
            fill_part(0.5, 0.5, 0.5, 0.5, 1.0);
            fill_part(0.0, 0.0, 1.0, 0.0, 0.0);
            fill_part(0.5, 0.0, 0.5, 0.5, 1.0);
        }
        0x259C => {
            fill_part(0.0, 0.0, 0.5, 0.5, 1.0);
            fill_part(0.5, 0.0, 0.5, 0.5, 1.0);
            fill_part(0.0, 0.5, 0.5, 0.5, 1.0);
            fill_part(0.5, 0.5, 0.5, 0.5, 1.0);
            fill_part(0.0, 0.5, 0.5, 0.5, 0.0);
        }
        0x259D => fill_part(0.5, 0.0, 0.5, 0.5, 1.0),
        0x259E => {
            fill_part(0.5, 0.0, 0.5, 0.5, 1.0);
            fill_part(0.0, 0.5, 0.5, 0.5, 1.0);
        }
        0x259F => {
            fill_part(0.5, 0.0, 0.5, 0.5, 1.0);
            fill_part(0.0, 0.5, 0.5, 0.5, 1.0);
            fill_part(0.5, 0.5, 0.5, 0.5, 1.0);
        }
        _ => {}
    }
}

fn hash3(a: i64, b: i64, c: i64) -> i64 {
    let mut h = (a as u32).wrapping_mul(374761393)
        .wrapping_add((b as u32).wrapping_mul(668265263))
        .wrapping_add((c as u32).wrapping_mul(2246822519));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h >> 8) & 0x7fff_ffff) as i64
}

fn lighten(c: Rgb, amount: f64) -> Rgb {
    c.mix(Rgb::new(255, 255, 255), amount)
}

fn draw_side_rain(cr: &cairo::Context, width: f64, height: f64, st: &RenderState) {
    let m = st.metrics;
    let scheme = st.scheme;
    let base = if scheme.normal[2].luminance() < 20.0 { scheme.accent } else { scheme.normal[2] };
    let head = lighten(base, 0.45);
    let gutter = 2.0 * m.cw;
    let rows = st.grid.rows;
    if rows == 0 || m.ch <= 0.0 {
        return;
    }
    let glyphs: Vec<char> = "01<>[]{}#$%&*+=/\\;:_.^~abcdefghijklmnopqrstuvwxyz".chars().collect();
    let gn = glyphs.len() as i64;
    cr.select_font_face(st.font_family, cairo::FontSlant::Normal, cairo::FontWeight::Normal);
    cr.set_font_size(st.font_pt * 1.333);
    let tick = st.rain_tick as i64;
    for side in 0..2 {
        for gc in 0..2 {
            let col = if side == 0 { gc } else { st.grid.cols as i64 + gc };
            let speed = 1 + (hash3(col, 7, 0) % 3);
            let span = rows as i64 + 10;
            let head_pos = ((hash3(col, 3, 0) + tick * speed) % span) - 4;
            let x = if side == 0 {
                1.0 + gc as f64 * m.cw
            } else {
                width - gutter + gc as f64 * m.cw - 1.0
            };
            for i in 0..10 {
                let row = head_pos - i;
                if row < 0 || row >= rows as i64 {
                    continue;
                }
                if hash3(col, row, 23) % 11 == 0 {
                    continue;
                }
                let gi = (hash3(col * 131 + row, tick / 3, 17) % gn) as usize;
                let rel = head_pos - row;
                let mut alpha = if rel == 0 { 0.84 } else { (0.58 - rel as f64 * 0.065).max(0.14) };
                if (tick + row * 3) % 9 == 0 {
                    alpha *= 0.66;
                }
                set_rgb(cr, if rel == 0 { head } else { base }, alpha);
                let y = st.pad_y + row as f64 * m.ch + m.ascent;
                cr.move_to(x, y);
                let mut b = [0u8; 4];
                let _ = cr.show_text(glyphs[gi].encode_utf8(&mut b));
            }
        }
    }
    let _ = height;
}
