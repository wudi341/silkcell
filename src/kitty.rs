//! Direct Kitty graphics. Filesystem paths never enter a control string.
use std::borrow::Cow;
use std::io::{self, Write};
use std::num::NonZeroU32;

use base64::prelude::*;

use crate::Result;
use crate::color::Rgb;
use crate::geometry::Grid;
use crate::media::View;
use crate::scale::{self, Background};
use crate::terminal::Window;

const CHUNK: usize = 3072;
const MAX_PIXELS: u32 = 4 * 1024 * 1024;

pub struct Image<'a> {
    size: (u32, u32),
    grid: Grid,
    format: u8,
    bytes: Cow<'a, [u8]>,
}

fn transmission_size((w, h): (u32, u32), grid: Grid, cell: (f64, f64)) -> (u32, u32) {
    // Let the terminal enlarge. Avoid sending more pixels than it can show.
    let factor = 1.0_f64
        .min(grid.cols as f64 * cell.0 / w as f64)
        .min(grid.rows as f64 * cell.1 / h as f64)
        .min((MAX_PIXELS as f64 / (w as f64 * h as f64)).sqrt());
    let scaled = |side| ((side as f64 * factor).floor() as u32).max(1);
    (scaled(w), scaled(h))
}

impl<'a> Image<'a> {
    pub fn new(view: View<'a>, grid: Grid, window: Window, matte: Option<Rgb>) -> Result<Self> {
        let cell = window.cell().unwrap_or((8.0, 16.0));
        let size = transmission_size(view.size, grid, cell);
        let (bytes, format) = if size == view.size
            && (view.channels == 3 || (view.channels == 4 && matte.is_none()))
        {
            (Cow::Borrowed(view.bytes), (view.channels * 8) as u8)
        } else {
            let rgba = scale::resize(view, size, Background::new(matte, true))?;
            (Cow::Owned(rgba.into_flattened()), 32)
        };
        Ok(Self {
            size,
            grid,
            format,
            bytes,
        })
    }

    /// C=1 leaves the cursor at the origin. q=2 suppresses replies.
    pub fn transmit(&self, out: &mut impl Write, id: Option<NonZeroU32>) -> io::Result<()> {
        let (w, h) = self.size;
        let Grid { cols, rows } = self.grid;
        write!(
            out,
            "\x1b_Ga=T,t=d,f={},s={w},v={h},c={cols},r={rows},C=1,",
            self.format
        )?;
        if let Some(id) = id {
            write!(out, "i={id},p=1,")?;
        }
        let mut buf = [0u8; 4096];
        let mut chunks = self.bytes.chunks(CHUNK);
        while let Some(chunk) = chunks.next() {
            let len = BASE64_STANDARD
                .encode_slice(chunk, &mut buf)
                .map_err(|_| io::Error::other("Kitty encoding overflow"))?;
            let more = chunks.len() != 0;
            out.write_all(if more { b"q=2,m=1;" } else { b"q=2,m=0;" })?;
            out.write_all(&buf[..len])?;
            out.write_all(b"\x1b\\")?;
            if more {
                out.write_all(b"\x1b_G")?;
            }
        }
        Ok(())
    }
}

/// Make room at the bottom of a scrolling terminal before placing the image.
pub fn reserve(out: &mut impl Write, rows: u32) -> io::Result<()> {
    if rows > 1 {
        for _ in 1..rows {
            out.write_all(b"\n")?;
        }
        write!(out, "\x1b[{}A", rows - 1)?;
    }
    out.write_all(b"\r")
}

pub fn below(out: &mut impl Write, rows: u32) -> io::Result<()> {
    if rows > 1 {
        write!(out, "\x1b[{}B", rows - 1)?;
    }
    out.write_all(b"\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transmission_bounds_and_sampling() {
        let grid = Grid { cols: 80, rows: 20 };
        assert_eq!(transmission_size((1, 1), grid, (8.0, 16.0)), (1, 1));
        assert_eq!(
            transmission_size((1600, 900), grid, (8.0, 16.0)),
            (568, 320)
        );
        assert_eq!(
            transmission_size((5000, 5000), grid, (256.0, 512.0)),
            (2048, 2048)
        );
    }

    #[test]
    fn exact_packet_boundaries() {
        for n in [3, 3072, 3075, 6144, 8001] {
            let raw: Vec<u8> = (0..n).map(|i| i as u8).collect();
            let image = Image {
                size: (n / 3, 1),
                grid: Grid { cols: 3, rows: 1 },
                format: 24,
                bytes: Cow::Borrowed(&raw),
            };
            let mut wire = Vec::new();
            image.transmit(&mut wire, NonZeroU32::new(17)).unwrap();
            let wire = String::from_utf8(wire).unwrap();
            let parts: Vec<_> = wire.split_terminator("\x1b\\").collect();
            assert_eq!(parts.len(), raw.len().div_ceil(CHUNK));
            let mut decoded = Vec::new();
            for (i, part) in parts.iter().enumerate() {
                let (header, text) = part
                    .strip_prefix("\x1b_G")
                    .unwrap()
                    .split_once(';')
                    .unwrap();
                if i == 0 {
                    assert!(header.contains("C=1,i=17,p=1,"));
                } else {
                    assert!(header.starts_with("q=2,m="));
                }
                if i + 1 < parts.len() {
                    assert_eq!(text.len(), 4096);
                    assert!(header.ends_with("m=1"));
                } else {
                    assert!(header.ends_with("m=0"));
                    assert!(text.len() <= 4096);
                }
                decoded.extend(BASE64_STANDARD.decode(text).unwrap());
            }
            assert_eq!(decoded, raw);
        }
    }
}
