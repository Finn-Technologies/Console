# Terminal Refinement Plan (post-dcc8c3d)

Status: implemented, committed and installed in both dev VMs (verified on finnos-vm2). Scope: update both dev VMs first, then refine the standalone
Rust terminal on top of the existing v6 base.

## 0. VMs / release base
- [x] Deploy latest FinnOS `origin/main` source build to `finnos-vm` and `finnos-vm2`.
- [x] Build and install latest `Finn-Terminal` into both VMs (`/usr/local/bin/finn-terminal`).
- [x] Restore/default config to the new glass appearance after updating.

## 1. Split screen
- [x] Fix duplicate input in split (broadcast must only duplicate when explicitly enabled).
- [x] Solid, identical background on both panes (no grey/wallpaper skew).
- [x] Show compact Fetch banner in split panes instead of hiding it.
- [x] Improve split divider/handle, active-pane accent (subtle), broadcast only on demand.
- [x] Keep Fetch Extended working cleanly in split.

## 2. Completion / suggestions
- [x] Add real completion engine for commands/paths/history.
- [x] Tab opens/cycles completion list; Up/Down scroll through candidates; Enter accepts; Esc closes.
- [x] `cd` path completion uses real shell cwd (directories with trailing slash).
- [x] Show completion popup at the bottom near the prompt with selected item.

## 3. Tabs
- [x] Replace ugly drag highlight with a clean animated lift/reorder animation.
- [x] Keep long-press drag reorder in horizontal and vertical tab lists.
- [x] Vertical rail: remove "OPEN TABS"; icon-only Split/Refresh/Fetch/Clear/More/Settings;
      New tab stays a thick labelled button; reduce clutter.

## 4. Icon picker
- [x] Redesign closer to `09-icon-picker.png`: dark frosted popover, 8x2 white squircle
      icon tiles, selected blue ring, footer No icon / Close + selected status.
- [x] Use 16 cohesive line icons; remove emoji dependence.
- [x] Choose icon from tab menu / Ctrl+Shift+E / Settings works and returns cleanly.

## 5. Settings
- [x] Fix vertical alignment of labels/details/toggles/segmented controls/buttons,
      especially Status bar → Show status bar.
- [x] Add animated toggles (knob slide/color/progress), also in Appearance panel.
- [x] Polish all settings pages to look like a coherent FinnOS Settings window.

## 6. Window shape / shadows / popups
- [x] Uniform 18px rounded window corners on all sides in horizontal, vertical and split modes.
- [x] Fix top-right/top-left square clipping and shadow artifacts.
- [x] Redesign close-tab/close-window/paste alerts and menus/popovers end-to-end.
- [x] Soft shadows matching the rest of FinnOS (no harsh offset blobs).

## 7. Appearance panel / icons
- [x] Improve icon set (palette, settings, terminal, etc.) to clean Lucide-style line icons.
- [x] Appearance panel: remove "Color, font and window" subtitle, fix shadow/glass to
      match theme, adapt panel colors to scheme.
- [x] Animate appearance toggles.

## 8. Fetch / themes
- [x] Fetch colors, values, badges and logo follow every scheme (FinnOS, Dracula, Nord,
      Gruvbox Dark, Tokyo Night, Solarized Light, Hacker), including brand mark colors.
- [x] Redesign Fetch banner (and compact split variant) to look cooler and more polished.
- [x] Keep Fetch Extended consistent with theme colors.

## 9. Stability / performance
- [x] Hacker persistence + repeat guard.
- [x] On-demand animation timer; keep idle CPU low.
- [x] Extend tests and re-verify in VMs.


## 10. Follow-up after review
- [x] Fix More actions crash in vertical rail (RefCell borrow across menu open).
- [x] Compact Settings to 920×560, remove option descriptions/subtitles and
      non-functional controls.
- [x] Anti-slop copy pass over settings, menus, toasts, alerts and fetch.


## 11. Follow-up review 2
- [x] Remove font-size stepper from vertical sidebar; expose font size in
      overflow menu and Appearance panel.
- [x] Fix Settings close/focus freeze and stuck More actions tooltip.
- [x] Scale Fetch banner with font size; animate Fetch rain and apply it live.
- [x] Expand Hacker Appearance panel with window/background controls.
- [x] Replace font cycling with a licensed font menu/picker; add hacker font.
- [x] FinnOS theme dark by default; Settings adapts to system light/dark.
- [x] Rebuild Settings to match the system Settings app (800×500).
- [x] Fix Copy/Select clipping; open config file from Settings in nano.


## 12. Follow-up review 3
- [x] Font names rendered in their own font; single Background slider (0=dark).
- [x] Remove header/overflow/Appearance font-size controls; Settings only.
- [x] Redesign close terminal dialog; fix toast arguments/overlap.
- [x] Fix Settings reachability (show_all/present, close on Open file).
- [x] Robust horizontal tab drag; per-tab icon storage; rebuild icon picker.
- [x] Transparent split background; Fetch sysinfo when status bar hidden.
- [x] Fully commented config template, preserved comments, live reload.
- [x] finn-mcp terminal config tools (commit d07ebc9f).


## 13. Follow-up review 4
- [x] Expand config to 80+ options (layout, cursor, selection, rain/effects,
      custom colours/themes, scroll/split/Fetch).
- [x] Hacker rain font/speed/density/glyphs/colors and rain in other themes.
- [x] Own themes/fonts/colours (inline customTheme, theme files, drop-in fonts).
- [x] Contrast guard for bright-black/dim/ANSI + readable default.
- [x] MCP schema/validation expanded and pushed to original FinnOS main.
