# Console (`finn-terminal`)

Console is the standalone FinnOS translucent-glass terminal emulator built on
`finn-ui` (`GlassWindow`, `WindowControlsPill`), pure-Rust `libc::openpty`, and
**libghostty-vt** behind a single safe module boundary (`src/vt.rs`).

## Features
- Frosted glass window with tabs, split view, broadcast, settings, themes,
  Fetch banner and status bar.
- Real PTY shell via `libc::openpty` with `TIOCSWINSZ` resize,
  `TERM=xterm-256color` and clean child reaping.
- libghostty-vt terminal core: full VT/ANSI parser, 16/256/24-bit SGR,
  alternate screen, bracketed paste, scrollback, text reflow on resize,
  Unicode/emoji grapheme widths, and wrap-aware selection/search.
- Kitty keyboard protocol, Kitty graphics and Sixel inline images, OSC 8
  hyperlinks, OSC 9/777 notifications, OSC 9;4 progress, OSC 133 shell
  integration, synchronized output, full mouse tracking and focus reporting.

## Build & Test
```sh
cargo test -p finn-terminal
cargo build --release -p finn-terminal
```

## Licenses
Console is MIT-licensed (see the repository `LICENSE`). Third-party notices
for Ghostty/libghostty-vt, the `ghostty-vt` bindings and bundled fonts are in
`licenses/` and `assets/fonts/`.
