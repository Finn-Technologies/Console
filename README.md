# Console

Console is the standalone FinnOS translucent-glass terminal emulator; its
binary and package remain `finn-terminal`. It is built on `finn-ui`
(`GlassWindow`, `WindowControlsPill`, `GlassSwitch`), a pure-Rust
`libc::openpty` PTY layer, and **libghostty-vt** — the terminal emulation core
extracted from Ghostty — behind a single safe Rust module boundary
(`rust/apps/terminal/src/vt.rs`).

This tree is based on the Console rewrite (pinned to FinnOS-SDK
`2a9e4ff`) and has been migrated to the **v6 "Clarity layers"** design
language while carrying over the full smart-terminal feature set from the
FinnOS Qt terminal.

## Design language (v6)

- **Window**: `1120x720` frosted glass shell (`r=18`), right-side monochrome
  window controls (`− ⤢ ×`), glass tab bar and glass status bar.
- **Terminal canvas**: solid Onyx `#070B10` by default, optional **Blurred**
  background with transparency control; light schemes paint their own bright
  canvas.
- **Muted palettes**: FinnOS (v6 muted), Dracula (muted), Solarized Light
  (darkened for contrast), Hacker, plus Nord, Gruvbox Dark and Tokyo Night.
  User themes from `~/.config/finn/terminal-themes/*.conf` override or extend
  the list.
- **Fetch**: redesigned glass card rendered on the terminal canvas with a
  theme-derived 2×2 brand mark, live palette swatches, session/scheme badges
  and two-column key/values; compact variant fits both split panes. All seven
  schemes update card colors, logo, palette and typography automatically.
  **F5** opens **Fetch Extended**, a two-column monospace report with real
  storage/network/swap data and text bars; inside the report F5 refreshes and
  Esc closes. **Ctrl+Shift+R** redraws the banner manually. The terminal draws the banner itself and keeps the external
  auto-fetch quiet (`banner=0` in `fetch.conf`) so it never appears twice.
- **Chrome overlays**: theme-adaptive glass appearance panel (soft shadows,
  animated toggles, no subtitle), hacker-effects panel, Settings window with
  animated toggles and centered rows, search bar, redesigned context/tab/
  overflow menus, compact animated notifications and redesigned alerts.

## Features

### Terminal core (libghostty-vt)
- Real PTY shell via `libc::openpty` + `fork`/`execvp`, `TIOCSWINSZ` resize,
  `TERM=xterm-256color`, `COLORTERM=truecolor`, `FINN_TERM_THEME`, working
  directory support and clean child reaping.
- VT emulation, scrollback, reflow, selection and search come from
  **libghostty-vt** 1.0.1 through the pinned `ghostty-vt` 0.9.0 Rust bindings:
  16/256/24-bit SGR, bold/dim/italic/underline/inverse/strike, deferred wrap,
  stateful UTF-8, cursor movement, erase/insert/delete, scroll regions,
  save/restore, alternate screen (`?1049`/`?47`/`?1047`), bracketed paste
  (`?2004`), application cursor keys (`?1`), cursor visibility (`?25`).
- Text reflow on resize, correct emoji and combining-character grapheme
  widths, and wrap-aware selection/search formatting.
- Kitty keyboard protocol, Kitty graphics protocol and Sixel inline images;
  OSC 8 hyperlinks; OSC 9/777 desktop notifications; OSC 9;4 progress in tabs;
  OSC 133 shell integration with prompt navigation; synchronized output
  (mode 2026) to stop flicker; full mouse tracking (X10, normal, button, any +
  SGR) and focus reporting; OSC 10/11 colour queries and OSC 52 clipboard
  writes.
- Scrollback with configurable limit (500–50 000 lines), smooth wheel/trackpad
  scrolling and scrollbar indicator.
- Custom block, half-block, shade, quadrant and braille geometry (no font
  seams in fetch/block art) and 256-colour / truecolour rendering.

### Smart terminal features
- **Completion menu** (`Tab`): command + PATH + history completion, `cd`
  directory completion using the shell's real cwd (via `/proc/<pid>/cwd`),
  path completion, bottom-anchored scrollable popup (`↑/↓` or `Tab` cycles,
  `Enter` applies, `Esc` closes).
- **Scrollback search** (`Ctrl+Shift+F`): match highlights, current-match
  purple highlight, `n/m` counter, Enter/Shift+Enter navigation, case toggle.
- **Appearance panel** (`Ctrl+Shift+A` / `Ctrl+Shift+P`): 7+ colour schemes with live swatches,
  font family list, size stepper, terminal background Black/Blurred,
  transparency slider, cursor blink, copy-on-select.
- **Hacker effects** (`Ctrl+Shift+H`): matrix side rain, scanlines, vignette
  and phosphor glow, active with the Hacker scheme.
- **Background**: one slider from 0% (solid, dark) to 100% (wallpaper only),
  default 25%. Blur/transparency advanced keys remain editable in the config.
- **Custom themes**: inline `customTheme=true` colours in the config override
  bg/panel/line/ink/dim/accent, 16 ANSI colours, palette and swatch; custom
  theme files in `~/.config/finn/terminal-themes/` accept the same colour keys,
  and Appearance pages through unlimited themes. `contrastGuard` keeps ANSI
  bright-black, dim text and palette colours readable on every scheme.
- **Config file**: `~/.config/finn/finn-terminal.conf` is a commented 80+ key
  template: appearance, background/transparency, typography and line height,
  cursor style/colour, selection, scrollbar, scroll speed, split ratio, tabs,
  status bar, Fetch, Hacker effects with numeric controls, rain (font, size,
  speed, density, opacity, glyphs, colours, all themes), custom colours/themes
  and ANSI palettes. Drop `.ttf/.otf` files into `~/.config/finn/fonts/` to use
  completely custom fonts. Comments and unknown keys are preserved on save;
  the terminal hot-reloads live, and `finn-mcp` on FinnOS main exposes
  `terminal_config_read` / `terminal_config_update` for agents.
- **Settings** (`Ctrl+,`): 800×500 system-style window matching the FinnOS
  Settings app — 250px sidebar with search pill and circular icon badges,
  grouped rows, adaptive light/dark palette and a window controls pill.
  Appearance, Tabs, Status bar, API keys, Fetch, Behaviour and Configuration
  pages; animated toggles, font picker, and "Open file" launches
  `finn-terminal.conf` in nano in a new tab.
- **Fonts**: bundled licensed monospace fonts — JetBrains Mono (OFL 1.1),
  Share Tech Mono (OFL 1.1), Hack (MIT) — plus installed DejaVu/Adwaita/Noto
  mono families. Font names render in their own typeface; Hacker switches to
  Share Tech Mono automatically. Font size is changed only in Settings →
  Appearance (no header/overflow controls).
- **FinnOS theme**: dark chrome by default; Solarized Light remains selectable.
- **Fetch scaling / rain**: the Fetch card scales with the font size, and
  "Fetch rain" animates inside the card in Hacker mode (Off/Subtle/Strong).
- **API Keys**: provider cards (Anthropic, OpenAI, add more through the
  searchable models.dev provider modal), masked values with eye reveal,
  saved to `~/.config/finn/agents.env` with mode `0600`.
- **Fetch Extended** (`F5`) and Settings → Fetch (banner-on-open, extended,
  rain level), with a compact animated toast system and subtle default glass
  background (`background=blurred`, `transparency=18` by default).
- **Tabs**: `+` / `Ctrl+Shift+T`, close `×` / middle-click / `Ctrl+Shift+W`,
  `Ctrl+PageUp/Down` / `Ctrl+Tab`, double-click to rename inline, right-click
  tab menu (rename, choose icon, split, close others), **long-press drag to
  reorder** in both horizontal and vertical tab lists, OSC title updates.
- **Tab icons**: 16 cohesive built-in vector icons (no emoji-font dependency)
  via a frosted 8×2 icon picker with live selection and No icon / Close
  (`Ctrl+Shift+E`, tab context menu or Settings → Tabs).
- **Vertical tab rail**: all controls live in the rail — thick labelled New
  tab button, font stepper and icon-only buttons for split, refresh, clear,
  more actions and settings with hover tooltips; content extends to the top
  edge and only the pill-shaped window controls float top-right.
- **Split screen & broadcast** (`Ctrl+Shift+D` / `Ctrl+Shift+L`, `Ctrl+Shift+B`):
  two live tabs side by side with identical opaque backgrounds, compact
  themed Fetch cards in both panes, clean divider, active-pane accent,
  persistent broadcast pill and draggable split. Input stays per-pane unless
  broadcast is explicitly enabled; Fetch Extended opens cleanly across the
  whole split view (F5) and keeps the header/status bar intact.
- **Paste guard**: multi-line pastes ask for confirmation and use bracketed
  paste; middle-click pastes the primary selection.
- **Clipboard & selection**: drag select, double-click word select, primary
  selection, copy-on-select, `Ctrl+Shift+C` / `Ctrl+Shift+V`, smart `Ctrl+C`
  (copy with selection, interrupt otherwise), `Ctrl+Shift+K` clear.
- **URLs**: detection under the pointer; `Ctrl+click` or context-menu
  *Open URL* via `finn-open` (falls back to `xdg-open`).
- **Status bar**: CPU / RAM / DISK / GPU, load average, shell exit code and
  clock.
- **Shortcuts**: `Ctrl+±` and `Ctrl+wheel` font zoom, `Ctrl+0` reset,
  `Alt`-prefixed input, modified arrows/Home/End/Delete, F1–F12, `Shift+Tab`,
  `Alt/Ctrl+Backspace` word delete.

## Build & Test

```sh
cargo test -p finn-terminal
cargo build --release -p finn-terminal
```

The binary is `target/release/finn-terminal`.

## Install on FinnOS

```sh
cargo build --release -p finn-terminal
sudo install -m 0755 target/release/finn-terminal /usr/local/bin/finn-terminal
```

The launcher registry (`assets/apps.registry`) and Files' "Open in Terminal"
already call `/usr/local/bin/finn-terminal`, so replacing the binary switches
the system terminal without further wiring. Keep the previous build as a
backup if you want an easy rollback.

## CLI compatibility

The binary accepts the same launch flags as the Qt terminal, so the Files app
and the launcher keep working when it replaces `/usr/local/bin/finn-terminal`:

```sh
finn-terminal --working-directory /path/to/folder
finn-terminal --version
finn-terminal --help
```

## Configuration

Settings persist in `~/.config/finn/finn-terminal.conf`; Fetch rain and the
external fetch switch live in `~/.config/finn/fetch.conf`; custom schemes go
in `~/.config/finn/terminal-themes/*.conf`. The active theme name is published
to `$XDG_RUNTIME_DIR/finn/terminal-theme` for live-following tools.

## Migration from the Qt terminal

Ported from `apps/terminal` and `src/common/terminal_vt.hpp` into the Rust
rewrite and then moved onto libghostty-vt for the terminal core: scrollback,
reflow, selection/search, URL/hyperlink detection, smooth scrolling,
themes + custom theme loader, fonts/zoom, cursor blink, copy-on-select,
paste guard, OSC 10/11/52, tab rename/reorder/menus, split + broadcast,
context/overflow menus, close confirmation, bookmarks of settings and the
fetch banner. The old QML panels were rebuilt as GTK overlays using the
`finn-ui` glass components and the v6 design tokens.

## Licenses & Credits

Console itself is MIT-licensed (see [LICENSE](LICENSE)). The terminal core uses
third-party software whose licenses and notices are preserved in
[CREDITS](CREDITS), [NOTICE](NOTICE) and `rust/apps/terminal/licenses/`:

- **libghostty-vt / Ghostty** — MIT, Copyright (c) 2024 Mitchell Hashimoto and
  Ghostty contributors (`https://ghostty.org`, `https://github.com/ghostty-org/ghostty`).
  Full text: `rust/apps/terminal/licenses/LICENSE-ghostty-MIT.txt`.
- **ghostty-vt / ghostty-vt-sys 0.9.0+ghostty-vt.1.0.1** — Apache-2.0 Rust
  bindings for libghostty-vt 1.0.1, based on `libghostty-rs` by Uzaaft and
  pluiedev (`https://github.com/uzaaft/libghostty-rs`,
  `https://crates.io/crates/ghostty-vt`).
  Full text: `rust/apps/terminal/licenses/LICENSE-ghostty-vt-Apache-2.0.txt`.
- **finn-ui** / FinnOS-SDK — FinnOS contributors (see `LICENSE`).
- **GTK 3** — LGPL-2.1-or-later; **Cairo** — LGPL-2.1-or-later / MPL-1.1.
- **Bundled fonts** — JetBrains Mono (OFL-1.1), Share Tech Mono (OFL-1.1),
  Hack (MIT); license files live in `rust/apps/terminal/assets/fonts/`.

The Sixel decoder in `src/sixel.rs` is original code written for Console; the
Kitty graphics/keyboard and Sixel protocol handling in the terminal core is
provided by libghostty-vt under the licenses listed above.
