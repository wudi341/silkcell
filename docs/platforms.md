# Terminal support

## What was actually run

The [session records](../bench/results/terminals.json) come from new 100×38 X11 windows on Debian 13 x86-64, with a private Xvfb display, DejaVu Sans Mono and the [CC0 Chelsea photograph](../bench/images/README.md). Each tool chose its own protocol. A nested util-linux `script` PTY captured the emitted bytes, and ImageMagick captured the X11 window. The terminal or multiplexer may transform what was emitted.

| Host | silkcell | Chafa 1.18.3 | Viu 1.8.0 |
|---|---|---|---|
| Kitty 0.41.1 | Kitty graphics | Kitty graphics | Kitty graphics |
| XTerm 398 | RGB blocks | RGB symbols | Indexed blocks |
| tmux 3.5a inside Kitty | RGB blocks | Kitty graphics | Sixel, text placeholder in the captured window |

All nine commands exited successfully. The last cell illustrates why an exit code cannot verify visible output. It describes this particular tmux build and configuration. Chafa's tmux placement was sometimes absent from an early capture and visible after allowing the compositor to paint. The recorded run waited for the window to paint. Color counts and the percentage of pixels differing from the most frequent color are diagnostic metadata used to detect incomplete captures.

The first XTerm run used indexed output in silkcell because the session did not advertise COLORTERM. The current detector also looks at XTERM_VERSION when TERM starts with xterm. [XTerm's change log](https://invisible-island.net/xterm/xterm.log.html#xterm_331) records the direct-color option, and the [manual](https://invisible-island.net/xterm/manpage/xterm.html) documents the version variable and the configurable directColor resource. The improved path was rerun and inspected in XTerm 398. A customized palette or terminal can still require an override.

To repeat this check on Linux, put the tools listed in [the benchmark notes](../bench/README.md) and Kitty, XTerm, tmux, Xvfb, xauth, xwininfo, util-linux script and ImageMagick import on PATH. Install DejaVu Sans Mono and Pillow. The commands below open isolated test windows and save their captures locally.

```sh
cargo build --release --locked
python3 bench/emulators.py target/terminal-checks
python3 bench/demo.py target/demo
```

The [side-by-side demo](images/native.png) and [symbol examples](images/symbols.png) are real Kitty window captures. The demo script arranges the executable's symbol rows and Kitty packets at fixed positions, adding command labels for comparison. The pictures of Chelsea and Coffee are credited in the [fixture notes](../bench/images/README.md).

## Selection and fallbacks

- Automatic mode selects graphics only for interactive stdout with Kitty or Ghostty hints, no detected tmux or screen layer and no explicit color-depth request. Explicit `--mode kitty` also works for capturing a protocol stream. It assumes consumer support.
- The fallback is UTF-8 half blocks. Choose `--mode quad` for finer horizontal detail or `--mode braille` for a dotted appearance. Glyph widths, cell spacing and font coverage matter. Use a monospace font with the required blocks. The program assumes a single column per glyph.
- Plain xterm-256color without a truecolor hint uses the fixed xterm cube and gray ramp. COLORTERM=truecolor or 24bit, direct-color TERM names, recent XTerm, Windows Terminal and some TERM_PROGRAM values select RGB. Non-empty NO_COLOR or TERM=dumb selects monochrome on the automatic character path. Explicit color settings take precedence.
- Piped output defaults to a single truecolor frame, subject to the monochrome hints above. Use `--color none --still` for text without escapes or `--animate` to explicitly capture a cursor-controlled stream.
- Detection is passive. No keys or terminal replies are read. In SSH, terminal wrappers, IDE consoles and multiplexers, fall back explicitly with `--mode half -c 256` if environment hints are stale or incomplete. Input `-` is always image bytes.
- The grid uses stdout's terminal dimensions. Pixel metrics, if available, determine the physical cell shape. COLUMNS and LINES are secondary hints. The fallback is 80 columns and 1/2 width-to-height. An explicit height alone may use a wider grid when redirected. One row is normally reserved for the prompt. GIFs are refitted at frame boundaries. Existing scrollback reflow on a resize is controlled by the emulator.

## Platform boundaries

| Platform | Validation and assumptions |
|---|---|
| Linux x86-64 | Native builds, PTYs, XTerm, Kitty, tmux, timing, malformed input and pipe tests |
| Linux i686 | 32-bit cross-target cargo check only. |
| macOS arm64 | Cross-target cargo check. Uses Unix terminal dimensions and signals. The actual macOS terminal session was not exercised locally. |
| Windows x86-64 GNU | Cross-target cargo check. Requires a UTF-8, VT-capable terminal for color. Window cells use the ratio override or default. Ctrl+C uses the Windows handler. No local Windows runtime test. |
| Other terminals | No native Sixel, iTerm2 protocol, tmux passthrough or interactive capability query. Unicode is the interoperable path. |

Ghostty and other environment hints have selection tests or documented assumptions only. The GitHub workflow defines additional platform coverage. Check its actual result for the revision in question.
