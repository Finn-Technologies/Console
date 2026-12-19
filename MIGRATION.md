# Terminal Rewrite — migration plan & result

Basis: `Finn-Technologies/Finn-Terminal` (`92cdb19`, pinned to FinnOS-SDK
`2a9e4ff`) plus the smart-terminal work from the FinnOS Qt terminal
(`apps/terminal`, `src/common/terminal_vt.hpp`, `tools/finn-fetch.cpp`) and the
v6 "Clarity layers" design (`new-terminal/BUILD-NOTES-v6.md`).

## 1. What differed

| Area | Qt terminal (old) | GitHub rewrite (`92cdb19`) | This migration |
| --- | --- | --- | --- |
| Stack | Qt 6 / QML / QPainter | Rust / GTK / Cairo | Rust / GTK / Cairo |
| Window chrome | QML glass, old frost | `GlassWindow` + `WindowControlsPill` | v6 glass shell `1120x720`, `r=18`, controls right |
| Schemes | 7 themes + `terminal-themes/*.conf` | hard-coded dark/light 16-colour | 7 v6/curated schemes + custom themes |
| Fetch | external `finn-fetch` Ultra + images | none | built-in flat v6 banner + Fetch Extended |
| Scrollback | full VT, search, smooth scroll, limit | basic 2000-line scrollback | full port + 500–50 000 limit, smooth scroll, search |
| Tabs | rename, reorder, menus, middle-click, split | basic tabs | full port + vertical rail |
| Input | smart Ctrl+C/V, paste guard, modified keys | partial keys | full xterm encoding + paste guard + broadcast |
| Look | Qt panels/menus | plain GTK widgets | v6 overlays, panels, menus, toasts, alerts |

## 2. Plan (all executed)

1. **VT engine** — ported complete parser (deferred wrap, stateful UTF-8,
   scroll regions, alt screen, bracketed paste, OSC 10/11/52, scrollback limit,
   public row/virtual-row access for search/selection).
2. **Theme layer** — v6 muted palettes (FinnOS, Dracula, Solarized Light,
   Hacker) + Nord/Gruvbox/Tokyo Night, custom `.conf` themes, config
   persistence in `~/.config/finn/finn-terminal.conf`, runtime theme publish.
3. **Renderer** — run-based Cairo text, custom block/braille/quadrant geometry,
   selection, search highlights, blinking/hollow cursor, scrollbar, solid vs
   blurred canvas, matrix side rain, scanlines/vignette/glow.
4. **Terminal panes** — PTY spawn/resize/reap, full key encoding, smart
   Ctrl+C/V, multi-line paste guard with bracketed paste, drag/double-click
   selection, copy-on-select, primary selection, middle-click paste, URL
   detection + open, smooth scroll, scrollback search, split + broadcast.
5. **v6 UI shell** — header/tab bar, vertical rail, toolbar, right-side window
   controls, status bar telemetry, context/tab/overflow/main menus,
   notifications, close-last-tab / close-window alerts.
6. **Appearance, settings, hacker panel** — live swatches, fonts, size,
   Black/Blurred background + transparency, blink, copy-on-select, hacker
   effects, standalone Settings window (Appearance, Tabs, Status bar, API
   Keys + provider modal, Fetch, Behaviour, Configuration), custom-theme reload.
7. **Fetch** — flat fastfetch-style banner drawn on the canvas (width-safe
   CPU shortening for split panes), F5 Fetch Extended two-column report,
   fetch settings, external auto-fetch silenced (`banner=0` in `fetch.conf`).
8. **Verification** — unit tests, release build, live checks in the dev VM
   (`finnos-vm`) across default, split, search, settings, appearance, Hacker
   theme + vertical rail + blurred background.

## 3. Verification

- `cargo test -p finn-terminal` → **19 passed**.
- `cargo build --release -p finn-terminal` → ok (`~1.2M` release binary).
- VM checks (Wayland, 1920×1080, FINN runtime): default banner/prompt/status,
  scrollback search for `bash` (`1/1` match highlighted), split screen with
  two PTYs and broadcast hint, Settings modal, Appearance panel (swatches,
  fonts, size, Black/Blurred, transparency, toggles), Hacker theme with
  vertical rail, side rain, scanlines/vignette/glow and blurred canvas.

## 4. Deliberate gaps / notes

- **Kitty graphics** from the Qt view are not rendered; the v6 design replaces
  the image-logo fetch with flat ANSI output, so the only consumer in the old
  app is gone.
- **Fetch rain** (0/1/2) is persisted to `fetch.conf` for the external
  `finn-fetch`; the built-in flat banner is static by design.
- **API Keys page** manages the key list only (`agents.env`, mode 0600); it
  never validates a key online, and there is no AI assistant command in the
  terminal.
- The OS-level **Global Menu** belongs to the compositor/shell; terminal-level
  menus live in `☰`, `⋯`, tab context and terminal context popovers.


## 5. Refinement pass (v6 polish)

- Fixed tab context-menu icon picker (deferred menu action avoids GTK event
  replay; picker opens on the main window, Settings returns after selection).
- Added 20 built-in vector tab icons and removed emoji-font dependency.
- Split screen: identical backgrounds on both panes, clean 2px divider,
  active-pane accent, persistent broadcast pill, F5 Fetch Extended with real
  storage/network/swap data and visible header/status bar.
- Vertical rail now hosts every control (font stepper, new tab, split,
  refresh, clear, more, settings) with only the window-controls pill floating
  top-right; content extends to the top edge.
- Long-press tab drag reordering in horizontal header and vertical rail.
- Compact animated notifications (slide/fade, 328×52, max 2) with rounded
  window clipping; fixed light-theme top-right corner artifacts.
- Settings window clipped to the same 18px window radius; text vertically
  centered in buttons, chips, segmented controls, nav and keycaps.
- Default subtle glass background (`background=blurred`, `transparency=18`,
  config migration v2) and snapshot default `hackerScanlines=true`.
- Stability/perf: debounced Ctrl+Shift+H key-repeat, area-damaged cursor blink,
  on-demand animation timer (no permanent 16ms wakeups), 125ms hacker frame
  pacing, no redundant status/header redraws.
- Added config defaults/legacy icon normalization tests (17 tests total).


## 6. Follow-up refinement (split, completion, settings, fetch, window)

- Split: fixed duplicate input caused by `split_partner_of` ignoring broadcast
  state; panes now use solid identical backgrounds; compact Fetch cards show
  in both panes; active pane follows click/focus.
- Completion: Tab opens bottom-anchored scrollable suggestions for commands,
  PATH/history, paths, and `cd` directories resolved from the child shell cwd;
  arrow/Tab navigation, Enter apply (Ctrl+U + line), Esc close.
- Tabs: long-press reorder now uses smooth slide animation with subtle lift
  instead of harsh outline/shadow; vertical rail removes OPEN TABS and uses
  icon-only controls (except thick New tab) with hover tooltips.
- Icon picker: redesigned to the 09 preview — frosted dark popover, 8×2 white
  squircle tiles, blue selected ring, No icon/Close buttons and selected
  status; supports icon-less tabs.
- Settings: all rows use shared vertical-centering helper (fixes Show status
  bar and segment rows); toggles animate knob/track; corners clipped uniformly.
- Window: top-right corner clipped in vertical mode; unified 18px radius and
  theme-aware soft shadows; alerts and menus redesigned with layered shadows,
  left-aligned modal layout, right-aligned actions and adaptive colors.
- Appearance: removed subtitle, theme-adaptive glass panel, soft shadow,
  animated toggles, cleaner palette/trash icons.
- Fetch: theme-derived brand mark per scheme, redesigned glass card with
  badges/palette/footer; compact split layout; real storage/network/swap/A/Y.
- Both dev VMs (`finnos-vm`, `finnos-vm2`) updated from latest FinnOS
  `origin/main` (7741a511) and final standalone terminal installed.


## 7. Compact settings, menu crash fix, copy pass

- Fixed vertical-rail More actions crash: inline `AppState.borrow()` temporary
  was still alive when `show_overflow_menu` mutated the overlay. Width is now
  read in its own scope; horizontal and vertical overflow menus verified live.
- Settings rebuilt at 920×560 with a 208px sidebar, 664px content column and
  44-56px rows. Removed all row descriptions, page subtitles, session info
  banner, footnotes and the non-functional Update button.
- Rewrote settings copy in plain language (sentence case, no marketing words,
  no em-dash prose) and kept only controls that work.
- Anti-slop pass across terminal strings: plain menu labels, shorter toast
  details, removed alert filler line, sentence-case section labels, and
  "n/a"/"Not available"/"None" instead of em-dash placeholders.
- Provider modal compacted to 500×350 and centered in the new window.


## 8. System-style settings, font picker, fetch scaling

- Settings rebuilt to match the FinnOS system Settings app: 800×500 window,
  250px GlassSidebar-style sidebar with search pill and circled icon badges,
  526px content column with 6px row groups, adaptive light/dark palette via
  `finn_ui::preferences`, 30×18 switches and window controls pill.
- Font selection is a real menu in the Appearance overlay and a picker modal
  in Settings (no cycling). Bundled OFL/MIT fonts are embedded and registered
  with fontconfig at startup; licenses live in `rust/apps/terminal/assets/fonts`.
- Hacker scheme auto-selects Share Tech Mono, and its Appearance panel now
  exposes Background (Black/Blurred), Blur, Transparency, Cursor blink,
  Copy on select, all effects and Fetch rain.
- Vertical rail no longer shows a font stepper; font size lives in the
  overflow menu (+/−/reset) and Appearance panel. Fetch banner scales with
  font size, and Fetch rain renders animated matrix glyphs inside the card.
- FinnOS scheme chrome switched to dark; Settings reloads adaptively.
- Settings "Open file" opens `finn-terminal.conf` in nano inside a new
  terminal tab; Config folder opens the folder. Overlays opened from Settings
  hide it and restore it on close.
- Menu widths widened and clamped above the status bar; stuck rail hover
  tooltip cleared on overlay open. `vt::resize` now resizes the alt screen
  and restores normalized grids (test added, 20 tests total).


## 9. Cleaner background UI, icon picker, config freedom, MCP config tools

- Background settings reduced to one Background slider (0% solid/dark to 100%
  wallpaper; default 25%); removed Background segmented control and Blur
  toggle from Settings and Appearance. Render uses transparency in split screen
  too (no more opaque split panes).
- Font size controls removed from the horizontal header, overflow menu and
  Appearance overlay; font size lives only in Settings -> Appearance.
- Font names render in their own font in Appearance dropdown, field and
  Settings picker. Close-confirmation alert redesigned; notifications fixed
  (author/detail/kind arguments corrected) and moved clear of the Appearance.
- Icon picker rebuilt: 760x520 adaptive modal, 24 vector icons in 6x4 grid,
  hover/selection, preview name, No icon/Cancel/Apply. Per-tab icon storage now
  keeps every tab independent; new tabs seed from `tabIcon`.
- Horizontal/vertical tab dragging activates on 6px movement as well as hold,
  and no longer steals focus mid-drag.
- Fetch shows CPU/Memory/Disk/GPU/Load/Clock rows when the status bar is hidden.
- Config file is now a fully commented 36-key template explaining themes,
  blur/transparency, fonts, tabs, status bar, fetch, Hacker effects and
  behaviour. Save updates in place preserving user comments and unknown keys;
  watcher reloads live after external edits.
- `finn-mcp` (FinnOS) gained `terminal_config_read` and `terminal_config_update`
  with validation, comment preservation and atomic writes; argument validation
  restored for all MCP tools. Commit d07ebc9f on
  `feat/finn-mcp-terminal-config` (fork).


## 10. Deep customisation, custom themes, rain everywhere, contrast guard

- Config expanded to 80+ real keys with commented template: paddingX,
  lineHeight, dimOpacity, cursorStyle/Color/Opacity, selectionColor/Opacity,
  showScrollbar, scrollSpeed, splitRatio, fetchSysinfoAlways, contrastGuard,
  rainAllThemes, rainFont/Size/Speed/Density/Opacity/Glyphs/Color/HeadColor,
  effectsAllThemes, scanlineSpacing/Opacity, vignetteStrength,
  wanderbandSpeed/Opacity, glitchInterval, cursorGlowRadius/Opacity,
  customTheme + customBg/Panel/Line/Ink/Dim/Accent, customNormal/Bright/
  Palette/Swatch for full custom themes in one file.
- Rain works in every theme (side rain and Fetch rain); configurable font,
  size, speed, column density, opacity, glyph set, trail/head colour. Effects
  can opt into all themes and have numeric tuning.
- Drop-in fonts: `~/.config/finn/fonts/*.ttf/.otf` are registered at startup
  and listed automatically; any font family accepted in `fontFamily`.
- Contrast guard lifts dark ANSI bright-black (e.g. shell prompt `\e[90m`),
  dim text and palette colours to readable contrast; default dim opacity
  raised to 0.78. Fixes dark prompt in normal/dark views.
- Custom theme files accept panel/line/dim/accent/palette/swatch overrides;
  Appearance scheme grid is pageable for unlimited custom themes.
- Fixed inline-comment parser eating `#rrggbb` colour values (terminal + MCP).
- 25 terminal tests, 5 Rust MCP tests, 6 Python MCP tests pass. FinnOS MCP
  commits d07ebc9f, f98e055d, 6479f44c pushed to original FinnOS main.
