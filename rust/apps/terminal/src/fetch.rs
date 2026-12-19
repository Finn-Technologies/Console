//! Flat fastfetch-style banner rendered as ANSI output on the terminal canvas.
//!
//! v6 design: brand mark 2x2, header + rule + session, aligned key/values,
//! palette dashes — no card, no glass, no UI border. Fetch Extended is a flat
//! two-column monospace report with text bars.

use crate::{system, theme::{Rgb, Scheme}};

fn fg(c: Rgb) -> String {
    format!("\x1b[38;2;{};{};{}m", c.r, c.g, c.b)
}

fn bright_fg(c: Rgb) -> String {
    format!("\x1b[1;38;2;{};{};{}m", c.r, c.g, c.b)
}

const RESET: &str = "\x1b[0m";
const DIM: &str = "\x1b[2m";

fn visible_len(s: &str) -> usize {
    let mut n = 0;
    let mut in_esc = false;
    for ch in s.chars() {
        if in_esc {
            if ch.is_ascii_alphabetic() {
                in_esc = false;
            }
        } else if ch == '\x1b' {
            in_esc = true;
        } else {
            n += 1;
        }
    }
    n
}

fn pad_to(s: &str, width: usize) -> String {
    let n = visible_len(s);
    if n >= width {
        s.to_owned()
    } else {
        format!("{s}{}", " ".repeat(width - n))
    }
}

fn bar(pct: f64, width: usize) -> String {
    let filled = ((pct.clamp(0.0, 100.0) / 100.0) * width as f64).round() as usize;
    let filled = filled.min(width);
    format!("{}{}{}", "█".repeat(filled), "░".repeat(width - filled), "")
}

fn join_rows(left: &[String], right: &[String], gap: usize) -> String {
    let rows = left.len().max(right.len());
    let lw = left.iter().map(|s| visible_len(s)).max().unwrap_or(0);
    let mut out = String::new();
    for i in 0..rows {
        let l = left.get(i).map(String::as_str).unwrap_or("");
        let r = right.get(i).map(String::as_str).unwrap_or("");
        let lpad = format!("{}{}", l, " ".repeat(lw.saturating_sub(visible_len(l))));
        if r.is_empty() {
            out.push_str(&format!("{lpad}\r\n"));
        } else {
            out.push_str(&format!("{lpad}{}{r}\r\n", " ".repeat(gap)));
        }
    }
    out
}

fn shorten(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_owned();
    }
    let keep = max_chars.saturating_sub(1);
    let mut out: String = s.chars().take(keep).collect();
    out.push('…');
    out
}

fn kv(key: &str, val: &str, scheme: &Scheme, key_w: usize) -> String {
    format!(
        "{}{}{}{}{}",
        fg(scheme.accent),
        pad_to(key, key_w),
        RESET,
        fg(scheme.ink),
        val
    )
}

pub fn render(scheme: &Scheme, cols: usize, extended: bool) -> String {
    let (mem_used, mem_total, mem_pct) = system::mem_info();
    let (disk_used, disk_total, disk_pct) = system::disk_info();
    let (l1, l2, l3) = system::load_avg();
    let user = std::env::var("USER").unwrap_or_else(|_| "finn".into());
    let host = system::hostname();
    let session = system::session_type();
    let theme_name = scheme.name.clone();
    let host_line = format!(
        "{}{}{}{}",
        bright_fg(scheme.accent),
        format!("{user}@{host}"),
        RESET,
        fg(scheme.dim)
    );
    let rule = format!("{}────────────────────────────{}", fg(scheme.line), RESET);

    // 2x2 brand mark: squircle, circle, four-point star, diamond.
    let logo = vec![
        format!("{}{}{}", fg(scheme.accent), " ◼ ●", RESET),
        format!("{}{}{}", fg(scheme.green_or(2)), " ✦ ◆", RESET),
        String::new(),
        String::new(),
    ];

    let key_w = 10;
    let info = vec![
        host_line,
        rule.clone(),
        kv("OS", &system::os_pretty_name(), scheme, key_w),
        kv("Host", &format!("{user}@{host}"), scheme, key_w),
        kv("Kernel", &system::kernel(), scheme, key_w),
        kv("Uptime", &system::uptime(), scheme, key_w),
        kv("Shell", &system::shell_name(), scheme, key_w),
        kv("Terminal", "finn-terminal 0.0.4", scheme, key_w),
        kv("Theme", &theme_name, scheme, key_w),
        kv("Session", &session, scheme, key_w),
        kv(
            "Memory",
            &format!("{:.1} / {:.1} GiB ({:.0}%)", mem_used, mem_total, mem_pct),
            scheme,
            key_w,
        ),
        kv(
            "Disk",
            &format!("{:.0} / {:.0} GB ({:.0}%)", disk_used, disk_total, disk_pct),
            scheme,
            key_w,
        ),
        kv("Load", &format!("{:.2}  {:.2}  {:.2}", l1, l2, l3), scheme, key_w),
        kv("CPU", &shorten(&system::cpu_model(), 29), scheme, key_w),
        kv("GPU", &system::gpu_name(), scheme, key_w),
    ];

    let mut out = String::new();
    out.push_str(&join_rows(&logo, &info, 2));

    // Palette dashes: normal + bright rows.
    let mut palette = String::new();
    for i in 0..8u8 {
        palette.push_str(&format!("{}───{}", fg(scheme.ansi(i)), RESET));
        if i < 7 {
            palette.push(' ');
        }
    }
    out.push_str(&format!("\r\n {palette}\r\n"));
    let mut palette_b = String::new();
    for i in 8..16u8 {
        palette_b.push_str(&format!("{}───{}", fg(scheme.ansi(i)), RESET));
        if i < 15 {
            palette_b.push(' ');
        }
    }
    out.push_str(&format!(" {palette_b}\r\n"));

    if extended {
        out.push_str(&render_extended(scheme, cols, mem_used, mem_total, mem_pct, disk_pct, l1, l2, l3));
    }
    out.push_str(RESET);
    out
}

impl Scheme {
    fn green_or(&self, i: usize) -> Rgb {
        self.normal.get(i).copied().unwrap_or(self.accent)
    }
}

fn render_extended(
    scheme: &Scheme,
    _cols: usize,
    mem_used: f64,
    mem_total: f64,
    mem_pct: f64,
    disk_pct: f64,
    l1: f64,
    l2: f64,
    l3: f64,
) -> String {
    let cpu_pct = system::CpuSampler::new().percent;
    let key_w = 10;
    let head = |t: &str| format!("{}{}{}", bright_fg(scheme.accent), t, RESET);
    let dim = |t: &str| format!("{}{}{}", DIM, fg(scheme.dim), t);
    let reset = RESET;

    let left = vec![
        head("SYSTEM"),
        format!("{}{}", dim(&pad_to("OS", key_w)), system::os_pretty_name()),
        format!("{}{}", dim(&pad_to("Host", key_w)), system::hostname()),
        format!("{}{}", dim(&pad_to("Kernel", key_w)), system::kernel()),
        format!("{}{}", dim(&pad_to("Uptime", key_w)), system::uptime()),
        format!("{}{}", dim(&pad_to("Shell", key_w)), system::shell_name()),
        format!("{}{}", dim(&pad_to("Terminal", key_w)), "finn-terminal"),
        format!("{}{}", dim(&pad_to("Theme", key_w)), scheme.name),
        format!("{}{}", dim(&pad_to("Session", key_w)), system::session_type()),
    ];
    let bar_c = |pct: f64| {
        if pct > 85.0 {
            fg(scheme.normal[1])
        } else if pct > 60.0 {
            fg(scheme.normal[3])
        } else {
            fg(scheme.normal[2])
        }
    };
    let right = vec![
        head("RESOURCES"),
        format!(
            "{}{} {}{}{}",
            dim(&pad_to("CPU", 7)),
            pad_to(&format!("{:.0}%", cpu_pct), 5),
            bar_c(cpu_pct),
            bar(cpu_pct, 12),
            RESET
        ),
        format!(
            "{}{} {}{}{}",
            dim(&pad_to("RAM", 7)),
            pad_to(&format!("{:.1}/{:.1}G", mem_used, mem_total), 5),
            bar_c(mem_pct),
            bar(mem_pct, 12),
            RESET
        ),
        format!(
            "{}{} {}{}{}",
            dim(&pad_to("Disk", 7)),
            pad_to(&format!("{:.0}%", disk_pct), 5),
            bar_c(disk_pct),
            bar(disk_pct, 12),
            RESET
        ),
        format!("{}{}", dim(&pad_to("Load", 7)), format!("{l1:.2} {l2:.2} {l3:.2}")),
        format!("{}{}", dim(&pad_to("GPU", 7)), system::gpu_name()),
        format!("{}{}", dim(&pad_to("Time", 7)), system::local_time()),
        String::new(),
        String::new(),
    ];
    let mut out = String::new();
    out.push_str(&format!("{}\r\n", format!("{}{}{}", fg(scheme.line), "─".repeat(72), RESET)));
    out.push_str(&join_rows(&left, &right, 4));
    let _ = reset;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_banner_contains_system_fields() {
        let sch = &crate::theme::load_schemes()[0];
        let out = render(sch, 100, false);
        assert!(out.contains("Host"));
        assert!(out.contains("finn-terminal 0.0.4"));
        assert!(out.contains("OS"));
        assert!(out.contains("Theme"));
        assert!(out.contains("\x1b[38;2;"));
        assert!(out.ends_with("\x1b[0m"));
    }

    #[test]
    fn extended_banner_adds_two_column_report() {
        let sch = &crate::theme::load_schemes()[0];
        let out = render(sch, 100, true);
        assert!(out.contains("SYSTEM"));
        assert!(out.contains("RESOURCES"));
        assert!(out.contains('█') || out.contains('░'));
    }
}
