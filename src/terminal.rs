//! Inspect stdout only. Reading terminal responses would consume piped input
//! and could capture unrelated keystrokes.
use crate::Result;
use crate::color::Depth;
use crate::geometry::{Grid, MAX_SIDE};
use crate::options::{Mode, Options};
use std::env;
use std::io::{self, IsTerminal};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Window {
    cols: u32,
    rows: u32,
    px: u32,
    py: u32,
}

#[cfg(unix)]
fn measured() -> Option<Window> {
    let size = rustix::termios::tcgetwinsize(io::stdout()).ok()?;
    Some(Window {
        cols: size.ws_col.into(),
        rows: size.ws_row.into(),
        px: size.ws_xpixel.into(),
        py: size.ws_ypixel.into(),
    })
}

#[cfg(windows)]
fn measured() -> Option<Window> {
    let (w, h) = terminal_size::terminal_size_of(io::stdout())?;
    Some(Window {
        cols: w.0.into(),
        rows: h.0.into(),
        ..Default::default()
    })
}

#[cfg(not(any(unix, windows)))]
fn measured() -> Option<Window> {
    None
}

fn env_size(key: &str) -> u32 {
    env::var(key)
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|n| *n <= MAX_SIDE)
        .unwrap_or(0)
}

impl Window {
    pub fn read(tty: bool) -> Self {
        let mut w = if tty {
            measured().unwrap_or_default()
        } else {
            Self::default()
        };
        if w.cols == 0 {
            w.cols = env_size("COLUMNS");
        }
        if w.rows == 0 {
            w.rows = env_size("LINES");
        }
        w
    }

    pub fn cell(&self) -> Option<(f64, f64)> {
        if self.cols == 0 || self.rows == 0 || self.px < self.cols || self.py < self.rows {
            return None;
        }
        let w = self.px as f64 / self.cols as f64;
        let h = self.py as f64 / self.rows as f64;
        (0.05..=10.0).contains(&(w / h)).then_some((w, h))
    }

    pub fn layout(self, opts: &Options, tty: bool, size: (u32, u32)) -> Result<Grid> {
        let mut cols = opts.width.unwrap_or_else(|| {
            if self.cols != 0 {
                self.cols
            } else if opts.height.is_some() {
                MAX_SIDE
            } else {
                80
            }
        });
        let mut rows = opts.height.unwrap_or_else(|| {
            if self.rows != 0 {
                self.rows.saturating_sub(1).max(1)
            } else {
                MAX_SIDE
            }
        });
        if tty {
            if self.cols > 0 {
                cols = cols.min(self.cols);
            }
            if self.rows > 0 {
                rows = rows.min(self.rows.saturating_sub(1).max(1));
            }
        }
        let aspect = opts
            .ratio
            .or_else(|| self.cell().map(|(x, y)| x / y))
            .unwrap_or(0.5);
        Grid {
            cols: cols.min(MAX_SIDE),
            rows: rows.min(MAX_SIDE),
        }
        .fit(size, aspect)
    }
}

pub struct Terminal {
    pub tty: bool,
    pub depth: Depth,
    pub mode: Mode,
    pub newline: &'static [u8],
}

fn auto_depth(tty: bool, term: &str, color: &str, no_color: bool) -> Depth {
    if term == "dumb" || no_color {
        Depth::Mono
    } else if !tty
        || matches!(color, "truecolor" | "24bit")
        || term.ends_with("-direct")
        || matches!(term, "xterm-kitty" | "xterm-ghostty")
    {
        Depth::Truecolor
    } else {
        Depth::Indexed
    }
}

/// XTerm added direct-color support in patch 331. A plain TERM=xterm is
/// too ambiguous on its own. Only trust a matching XTerm version hint.
fn recent_xterm(term: &str, version: &str) -> bool {
    term.starts_with("xterm")
        && version
            .strip_prefix("xterm(")
            .and_then(|v| v.strip_suffix(')'))
            .and_then(|s| s.parse::<u32>().ok())
            .is_some_and(|patch| patch >= 331)
}

fn line_ending(tty: bool) -> &'static [u8] {
    #[cfg(unix)]
    if tty {
        use rustix::termios::{OutputModes, tcgetattr};
        if let Ok(attr) = tcgetattr(io::stdout())
            && !attr
                .output_modes
                .contains(OutputModes::OPOST | OutputModes::ONLCR)
        {
            return b"\r\n";
        }
    }
    #[cfg(not(unix))]
    if tty {
        return b"\r\n";
    }
    b"\n"
}

impl Terminal {
    pub fn detect(opts: &Options) -> Self {
        let tty = io::stdout().is_terminal();
        let env_lower = |key| env::var(key).unwrap_or_default().to_ascii_lowercase();
        let no_color = env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
        let term = env_lower("TERM");
        let program = env_lower("TERM_PROGRAM");
        let xterm = recent_xterm(&term, &env_lower("XTERM_VERSION"));
        let multiplexed = env::var_os("TMUX").is_some()
            || env::var_os("STY").is_some()
            || term.starts_with("screen")
            || term.starts_with("tmux");
        let direct = !multiplexed
            && (xterm
                || matches!(program.as_str(), "wezterm" | "iterm.app" | "ghostty")
                || env::var_os("WT_SESSION").is_some());
        let depth = opts.depth.unwrap_or_else(|| {
            let color = env_lower("COLORTERM");
            auto_depth(
                tty,
                &term,
                if direct { "truecolor" } else { &color },
                no_color,
            )
        });
        let native = matches!(term.as_str(), "xterm-kitty" | "xterm-ghostty")
            || (!xterm
                && (program == "ghostty"
                    || env_lower("KITTY_WINDOW_ID")
                        .parse::<u32>()
                        .is_ok_and(|n| n > 0)));
        let mode = opts.mode.unwrap_or_else(|| {
            if tty && opts.depth.is_none() && depth != Depth::Mono && native && !multiplexed {
                Mode::Kitty
            } else {
                Mode::Symbols(Default::default())
            }
        });
        Self {
            tty,
            depth,
            mode,
            newline: line_ending(tty),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tty_caps_and_cell_metrics() {
        let w = Window {
            cols: 40,
            rows: 16,
            px: 400,
            py: 240,
        };
        let mut opts = Options {
            width: Some(100),
            ..Default::default()
        };
        assert_eq!(
            w.layout(&opts, true, (100, 100)).unwrap(),
            Grid { cols: 23, rows: 15 }
        );
        opts.ratio = Some(0.25);
        assert_eq!(
            w.layout(&opts, true, (100, 100)).unwrap(),
            Grid { cols: 40, rows: 10 }
        );
        let tiny = Window {
            cols: 1,
            rows: 1,
            px: 0,
            py: 0,
        };
        assert_eq!(
            tiny.layout(&opts, true, (1, 1)).unwrap(),
            Grid { cols: 1, rows: 1 }
        );
    }

    #[test]
    fn capabilities() {
        assert_eq!(
            auto_depth(true, "xterm-256color", "", false),
            Depth::Indexed
        );
        assert_eq!(auto_depth(true, "dumb", "truecolor", false), Depth::Mono);
        assert_eq!(auto_depth(true, "xterm", "24bit", false), Depth::Truecolor);
        assert_eq!(auto_depth(false, "", "", true), Depth::Mono);
    }
}
