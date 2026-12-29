use lexopt::prelude::*;
use std::ffi::OsString;

use crate::Result;
use crate::color::{Depth, Rgb};
use crate::geometry::MAX_SIDE;
use crate::symbols::Symbols;

pub const HELP: &str = "silkcell — render one image in your terminal

Usage: silkcell [OPTIONS] <IMAGE | ->

  -m, --mode MODE       auto, half, quad, braille, kitty
  -c, --color DEPTH     auto, truecolor, 256, none
      --dither          diffuse color error (implies --color 256)
  -w, --width COLS      maximum columns (default: window width or 80)
  -H, --height ROWS     maximum rows (default: window minus one line)
      --cell-ratio W/H  character width divided by height (default: measured or 1/2)
      --background RGB  composite transparency over a six-digit hex color
      --still           first frame only (default when redirected or TERM=dumb)
      --animate         show one GIF pass with cursor control (default on a TTY)
  -h, --help            show this help
  -V, --version         show version

Reads PNG, JPEG, GIF, WebP or BMP. Use - for stdin and -- before a dash-prefixed path.
Examples:
  silkcell --mode quad -w 72 landscape.jpg
  silkcell --color 256 --background 182432 logo.png";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Symbols(Symbols),
    Kitty,
}

#[derive(Debug, Default)]
pub struct Options {
    pub path: OsString,
    pub mode: Option<Mode>,
    pub depth: Option<Depth>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub ratio: Option<f64>,
    pub matte: Option<Rgb>,
    pub animate: Option<bool>,
    pub dither: bool,
}

#[derive(Debug)]
pub enum Command {
    Help,
    Version,
    Render(Options),
}

fn dimension(s: &str) -> Result<u32> {
    let n = s.parse::<u32>()?;
    if !(1..=MAX_SIDE).contains(&n) {
        return Err(format!("width and height must be in 1..={MAX_SIDE}").into());
    }
    Ok(n)
}

fn ratio(s: &str) -> Result<f64> {
    let value = if let Some((w, h)) = s.split_once('/') {
        w.parse::<f64>()? / h.parse::<f64>()?
    } else {
        s.parse::<f64>()?
    };
    if !(0.05..=10.0).contains(&value) {
        return Err("cell ratio must be between 0.05 and 10".into());
    }
    Ok(value)
}

fn hex(s: &str) -> Result<Rgb> {
    let digits = s.strip_prefix('#').unwrap_or(s);
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("background must be six hex digits, e.g. 172436".into());
    }
    let [_, r, g, b] = u32::from_str_radix(digits, 16)?.to_be_bytes();
    Ok([r, g, b])
}

pub fn parse(mut parser: lexopt::Parser) -> Result<Command> {
    let mut opts = Options::default();
    while let Some(arg) = parser.next()? {
        match arg {
            Long("dither") => opts.dither = true,
            Long(flag @ ("still" | "animate")) => {
                let animate = flag == "animate";
                if opts.animate.is_some_and(|old| old != animate) {
                    return Err("--still conflicts with --animate".into());
                }
                opts.animate = Some(animate);
            }
            Short('h') | Long("help") => return Ok(Command::Help),
            Short('V') | Long("version") => return Ok(Command::Version),
            Short('w') | Long("width") => opts.width = Some(dimension(&parser.value()?.string()?)?),
            Short('H') | Long("height") => {
                opts.height = Some(dimension(&parser.value()?.string()?)?)
            }
            Long("cell-ratio") => opts.ratio = Some(ratio(&parser.value()?.string()?)?),
            Long("background") => opts.matte = Some(hex(&parser.value()?.string()?)?),
            Short('m') | Long("mode") => {
                opts.mode = match parser.value()?.string()?.as_str() {
                    "auto" => None,
                    "kitty" => Some(Mode::Kitty),
                    "half" => Some(Mode::Symbols(Symbols::Half)),
                    "quad" => Some(Mode::Symbols(Symbols::Quad)),
                    "braille" => Some(Mode::Symbols(Symbols::Braille)),
                    _ => return Err("mode must be auto, half, quad, braille or kitty".into()),
                }
            }
            Short('c') | Long("color") => {
                opts.depth = match parser.value()?.string()?.as_str() {
                    "auto" => None,
                    "truecolor" => Some(Depth::Truecolor),
                    "256" => Some(Depth::Indexed),
                    "none" => Some(Depth::Mono),
                    _ => return Err("color must be auto, truecolor, 256 or none".into()),
                }
            }
            Value(path) if opts.path.is_empty() && !path.is_empty() => opts.path = path,
            Value(_) => return Err("expected one image path".into()),
            other => return Err(other.unexpected().into()),
        }
    }
    if opts.path.is_empty() {
        return Err("expected an image path or - for stdin. Try --help".into());
    }
    if opts.dither {
        if opts.depth.is_some_and(|d| d != Depth::Indexed) {
            return Err("--dither requires --color 256 or auto".into());
        }
        opts.depth = Some(Depth::Indexed);
    }
    if opts.mode == Some(Mode::Kitty) && opts.depth.is_some() {
        return Err(
            "--color selects character output and cannot be combined with --mode kitty".into(),
        );
    }
    Ok(Command::Render(opts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_values() {
        let Command::Render(o) = parse(lexopt::Parser::from_args([
            "-w72",
            "--height=23",
            "--cell-ratio",
            "7/14",
            "--background",
            "#F8c420",
            "--",
            "-image",
        ]))
        .unwrap() else {
            panic!()
        };
        assert_eq!(o.width, Some(72));
        assert_eq!(o.height, Some(23));
        assert_eq!(o.ratio, Some(0.5));
        assert_eq!(o.matte, Some([248, 196, 32]));
        assert_eq!(o.path, "-image");
    }

    #[test]
    fn dither_selects_indexed_text() {
        let Command::Render(o) = parse(lexopt::Parser::from_args(["--dither", "img"])).unwrap()
        else {
            panic!()
        };
        assert_eq!(o.depth, Some(Depth::Indexed));
        for args in [["-c", "truecolor"], ["-c", "none"], ["-m", "kitty"]] {
            assert!(
                parse(lexopt::Parser::from_args([
                    args[0], args[1], "--dither", "image"
                ]))
                .is_err()
            );
        }
    }

    #[test]
    fn reject_invalid_values() {
        for args in [
            ["-w", "0"],
            ["-H", "5000"],
            ["--cell-ratio", "NaN"],
            ["--cell-ratio", "2/0"],
            ["--background", "123"],
            ["-m", "video"],
            ["-c", "16"],
            ["a", "b"],
        ] {
            assert!(parse(lexopt::Parser::from_args([args[0], args[1], "img"])).is_err());
        }
    }
}
