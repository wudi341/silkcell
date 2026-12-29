//! Each sample corresponds to a half, quadrant or Braille dot.
use std::io::{self, Write};

use crate::color::{Depth, Ink, Rgb, luma};
use crate::geometry::Grid;
use crate::scale::Pixel;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Symbols {
    #[default]
    Half,
    Quad,
    Braille,
}

impl Symbols {
    pub fn samples(self) -> (u32, u32) {
        match self {
            Self::Half => (1, 2),
            Self::Quad => (2, 2),
            Self::Braille => (2, 4),
        }
    }

    fn glyph(self, mask: u8) -> char {
        match self {
            Self::Half => [' ', '▀', '▄', '█'][mask as usize],
            Self::Quad => [
                ' ', '▘', '▝', '▀', '▖', '▌', '▞', '▛', '▗', '▚', '▐', '▜', '▄', '▙', '▟', '█',
            ][mask as usize],
            Self::Braille if mask == 0 => ' ',
            Self::Braille => {
                // Row-major bits to dot numbers 1,4 / 2,5 / 3,6 / 7,8.
                let mut dots = 0;
                for (i, shift) in [0, 3, 1, 4, 2, 5, 6, 7].into_iter().enumerate() {
                    dots |= u32::from((mask >> i) & 1) << shift;
                }
                char::from_u32(0x2800 + dots).unwrap()
            }
        }
    }
}

#[derive(Debug)]
struct Cell {
    mask: u8,
    fg: Ink,
    bg: Ink,
}

fn mean(sum: [i32; 3], count: i32) -> Rgb {
    sum.map(|v| ((v + count / 2) / count) as u8)
}

/// Find the least squared-error two-cluster split before palette mapping.
/// A partition and its inverse describe the same pair. Pin the last point
/// and visit the remaining masks in Gray code order, changing one point at a time.
fn split<const N: usize>(pixels: &[Pixel; N], total: [i32; 3]) -> (u8, Rgb, Rgb) {
    let n = N as i32;
    let mut mask = 0u8;
    let mut sum = [0i32; 3];
    let mut count = 0i32;
    let mut best = (0i64, 1i64);
    let mut chosen = (0, [0; 3], 0);
    for step in 1u16..(1 << (N - 1)) {
        let bit = step.trailing_zeros() as usize;
        mask ^= 1 << bit;
        let sign = if mask & (1 << bit) != 0 { 1 } else { -1 };
        count += sign;
        for (c, v) in sum.iter_mut().zip(pixels[bit]) {
            *c += sign * i32::from(v);
        }
        // Total variance is fixed. Maximize between-group variance.
        let delta = |i: usize| i64::from(n * sum[i] - count * total[i]).pow(2);
        let gain = 30 * delta(0) + 59 * delta(1) + 11 * delta(2);
        let denom = i64::from(count * (n - count));
        if gain * best.1 > best.0 * denom {
            best = (gain, denom);
            chosen = (mask, sum, count);
        }
    }
    let (mask, sum, count) = chosen;
    if count == 0 {
        return (0, [0; 3], mean(total, n));
    }
    let rest = std::array::from_fn(|i| total[i] - sum[i]);
    (mask, mean(sum, count), mean(rest, n - count))
}

fn cell<const N: usize>(pixels: [Pixel; N], depth: Depth, x: usize, y: usize) -> Cell {
    if depth == Depth::Mono {
        const BAYER: [[i32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
        let mut mask = 0;
        let width = if N == 2 { 1 } else { 2 };
        for (i, [r, g, b, a]) in pixels.into_iter().enumerate() {
            let threshold = BAYER[(y + i / width) % 4][(x + i % width) % 4];
            if a != 0 && luma([r, g, b]) * 32 > (threshold * 2 + 1) * 25500 {
                mask |= 1 << i;
            }
        }
        return Cell {
            mask,
            fg: Ink::Default,
            bg: Ink::Default,
        };
    }

    let mut covered = 0u8;
    let mut total = [0i32; 3];
    for (i, p) in pixels.iter().enumerate() {
        if p[3] != 0 {
            covered |= 1 << i;
            for (c, &v) in total.iter_mut().zip(p) {
                *c += i32::from(v);
            }
        }
    }
    let count = covered.count_ones() as i32;
    if count < N as i32 {
        let fg = if count == 0 {
            Ink::Default
        } else {
            depth.ink(mean(total, count))
        };
        return Cell {
            mask: covered,
            fg,
            bg: Ink::Default,
        };
    }
    let (mut mask, mut a, mut b) = if N == 2 {
        let rgb = |p: Pixel| [p[0], p[1], p[2]];
        (1, rgb(pixels[0]), rgb(pixels[1]))
    } else {
        split(&pixels, total)
    };
    if N == 8 && (mask.count_ones() > 4 || (mask.count_ones() == 4 && luma(a) < luma(b))) {
        // The more frequent color should cover the wide gaps between dots.
        mask = !mask;
        std::mem::swap(&mut a, &mut b);
    }
    let fg = depth.ink(a);
    let bg = depth.ink(b);
    if N == 4
        && let (Ink::Index(f), Ink::Index(b)) = (fg, bg)
        && f != b
        && mask != 0
    {
        mask = 0;
        for (i, [r, g, bp, _]) in pixels.into_iter().enumerate() {
            if crate::color::closer_to_foreground([r, g, bp], f, b) {
                mask |= 1 << i;
            }
        }
    }
    Cell {
        mask: if fg == bg { 0 } else { mask },
        fg,
        bg,
    }
}

#[derive(Default)]
struct Paint {
    fg: Ink,
    bg: Ink,
}

fn number(buf: &mut Vec<u8>, n: u8) {
    if n >= 100 {
        buf.push(b'0' + n / 100);
    }
    if n >= 10 {
        buf.push(b'0' + n / 10 % 10);
    }
    buf.push(b'0' + n % 10);
}

fn change(buf: &mut Vec<u8>, channel: u8, ink: Ink) {
    buf.push(channel);
    match ink {
        Ink::Default => buf.push(b'9'),
        Ink::Index(i) => {
            buf.extend_from_slice(b"8;5;");
            number(buf, i);
        }
        Ink::Direct([r, g, b]) => {
            buf.extend_from_slice(b"8;2;");
            number(buf, r);
            buf.push(b';');
            number(buf, g);
            buf.push(b';');
            number(buf, b);
        }
    }
}

impl Paint {
    fn push(&mut self, buf: &mut Vec<u8>, mode: Symbols, mut cell: Cell) {
        if cell.mask != 0
            && mode != Symbols::Braille
            && cell.bg != Ink::Default
            && (cell.bg == self.fg || cell.fg == self.bg)
        {
            cell.mask ^= if mode == Symbols::Half { 3 } else { 15 };
            std::mem::swap(&mut cell.fg, &mut cell.bg);
        }
        let fg = cell.mask != 0 && self.fg != cell.fg;
        let bg = self.bg != cell.bg;
        if fg || bg {
            buf.extend_from_slice(b"\x1b[");
            if fg {
                change(buf, b'3', cell.fg);
                self.fg = cell.fg;
            }
            if fg && bg {
                buf.push(b';');
            }
            if bg {
                change(buf, b'4', cell.bg);
                self.bg = cell.bg;
            }
            buf.push(b'm');
        }
        buf.extend_from_slice(mode.glyph(cell.mask).encode_utf8(&mut [0; 4]).as_bytes());
    }
}

/// Output complete rows, resetting attributes at each boundary.
/// The caller controls the newline after the last row.
pub fn write(
    out: &mut impl Write,
    pixels: &[Pixel],
    grid: Grid,
    mode: Symbols,
    depth: Depth,
) -> io::Result<()> {
    let (sx, sy) = mode.samples();
    let stride = (sx * grid.cols) as usize;
    let mut row = Vec::with_capacity(grid.cols as usize * 38);
    for (y, band) in pixels.chunks_exact(stride * sy as usize).enumerate() {
        row.clear();
        if y > 0 {
            row.push(b'\n');
        }
        let mut paint = Paint::default();
        for x in 0..grid.cols as usize {
            let start = x * sx as usize;
            let pos = y * sy as usize;
            let point = |i: usize| band[start + i % 2 + stride * (i / 2)];
            let pair = match mode {
                Symbols::Half => cell([band[x], band[x + stride]], depth, start, pos),
                Symbols::Quad => cell::<4>(std::array::from_fn(point), depth, start, pos),
                Symbols::Braille => cell::<8>(std::array::from_fn(point), depth, start, pos),
            };
            paint.push(&mut row, mode, pair);
        }
        if depth != Depth::Mono {
            row.extend_from_slice(b"\x1b[0m");
        }
        out.write_all(&row)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use Symbols::*;
    const RED: Pixel = [255, 0, 0, 255];
    const BLUE: Pixel = [0, 0, 255, 255];

    #[test]
    fn masks_and_position() {
        assert_eq!(Quad.glyph(6), '▞');
        assert_eq!(Quad.glyph(7), '▛');
        for (i, c) in "⠁⠈⠂⠐⠄⠠⡀⢀".chars().enumerate() {
            assert_eq!(Braille.glyph(1 << i), c);
        }
    }

    #[test]
    fn every_two_color_partition() {
        for mask in 1u8..=254 {
            let pixels =
                std::array::from_fn::<_, 8, _>(|i| if mask & (1 << i) != 0 { RED } else { BLUE });
            let c = cell(pixels, Depth::Truecolor, 0, 0);
            for (i, p) in pixels.iter().enumerate() {
                let ink = if c.mask & (1 << i) != 0 { c.fg } else { c.bg };
                assert_eq!(ink, Ink::Direct([p[0], p[1], p[2]]));
            }
        }
    }

    #[test]
    fn state_reuse_and_transparency() {
        let mut bytes = Vec::new();
        write(
            &mut bytes,
            &[RED, BLUE, [0; 4], BLUE, RED, RED],
            Grid { cols: 3, rows: 1 },
            Half,
            Depth::Indexed,
        )
        .unwrap();
        assert_eq!(
            String::from_utf8(bytes).unwrap(),
            "\x1b[38;5;196;48;5;21m▀▄\x1b[49m▄\x1b[0m"
        );
    }

    #[test]
    fn monochrome_is_plain_unicode() {
        let mut bytes = Vec::new();
        write(
            &mut bytes,
            &[[255; 4], [0; 4], [0; 4], [255; 4]],
            Grid { cols: 1, rows: 1 },
            Quad,
            Depth::Mono,
        )
        .unwrap();
        assert_eq!(bytes, "▚".as_bytes());
    }
}
