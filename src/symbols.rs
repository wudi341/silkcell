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

#[derive(Clone, Copy)]
struct Step {
    slot: u8,
    mask: u8,
    weight: u16,
}

/// Pin the last point, because a partition and its complement share a cost.
/// Consecutive Gray codes add or remove one point. Store the two signs in
/// separate slots so a tile can reuse the same centered differences.
const fn walk<const LEN: usize>(n: u16) -> [Step; LEN] {
    let mut moves = [Step {
        slot: 0,
        mask: 0,
        weight: 0,
    }; LEN];
    let mut i = 1;
    while i <= LEN {
        let mask = (i ^ (i >> 1)) as u8;
        let bit = i.trailing_zeros() as u8;
        let k = mask.count_ones() as u16;
        moves[i - 1] = Step {
            slot: bit + if mask & (1 << bit) == 0 { 8 } else { 0 },
            mask,
            // 1680 is a common multiple of k*(n-k) for both tile shapes.
            weight: 1680 / (k * (n - k)),
        };
        i += 1;
    }
    moves
}

const QUADS: [Step; 7] = walk(4);
const DOTS: [Step; 127] = walk(8);

/// Maximizing between-group variance minimizes the within-group error.
/// The centered sum for a subset is n*subset_sum - k*total.
fn split<const N: usize>(pixels: &[Pixel; N], total: [i32; 3]) -> (u8, Rgb, Rgb) {
    let n = N as i32;
    if pixels[1..].iter().all(|p| p == &pixels[0]) {
        return (0, [0; 3], mean(total, n));
    }
    let steps: &[Step] = if N == 4 { &QUADS } else { &DOTS };
    let mut changes = [[0; 3]; 16];
    for (i, p) in pixels[..N - 1].iter().enumerate() {
        for j in 0..3 {
            let delta = n * i32::from(p[j]) - total[j];
            changes[i][j] = delta;
            changes[i + 8][j] = -delta;
        }
    }
    let (mut best, mut mask) = (0i64, 0u8);
    let [mut r, mut g, mut b] = [0i32; 3];
    for step in steps {
        let diff = changes[step.slot as usize];
        r += diff[0];
        g += diff[1];
        b += diff[2];
        // Each magnitude is <= 255*k*(n-k) <= 4080. Widen before weighting.
        let gain = i64::from(30 * r * r + 59 * g * g + 11 * b * b) * i64::from(step.weight);
        if gain > best {
            best = gain;
            mask = step.mask;
        }
    }
    let mut sum = [0; 3];
    for (i, p) in pixels.iter().enumerate() {
        if mask & (1 << i) != 0 {
            for j in 0..3 {
                sum[j] += i32::from(p[j]);
            }
        }
    }
    let count = mask.count_ones() as i32;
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
    newline: &[u8],
) -> io::Result<()> {
    let (sx, sy) = mode.samples();
    let stride = (sx * grid.cols) as usize;
    let mut row = Vec::with_capacity(grid.cols as usize * 38);
    for (y, band) in pixels.chunks_exact(stride * sy as usize).enumerate() {
        row.clear();
        if y > 0 {
            row.extend_from_slice(newline);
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
    fn partitions_match_direct_search() {
        // Independent objective, recomputing per-cluster means for every mask.
        fn verify<const N: usize>(pixels: [Pixel; N]) {
            let total = std::array::from_fn(|c| pixels.iter().map(|p| i32::from(p[c])).sum());
            let (winner, _, _) = split(&pixels, total);
            let loss = |mask: u8| {
                let mut score = 0.0;
                for (c, w) in [30.0, 59.0, 11.0].into_iter().enumerate() {
                    let mut groups = [(0.0, 0.0); 2];
                    for (i, p) in pixels.iter().enumerate() {
                        let group = &mut groups[usize::from((mask >> i) & 1)];
                        group.0 += f64::from(p[c]);
                        group.1 += 1.0;
                    }
                    for (sum, size) in groups {
                        if size > 0.0 {
                            score -= w * sum * sum / size;
                        }
                    }
                }
                score
            };
            let actual = loss(winner);
            for mask in 0..(1 << (N - 1)) {
                assert!(actual <= loss(mask) + 0.000001);
            }
        }
        let mut state = 17_u32;
        for _ in 0..500 {
            let mut pixel = |_| {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                let [r, g, b, _] = state.to_le_bytes();
                [r, g, b, 255]
            };
            verify::<4>(std::array::from_fn(&mut pixel));
            verify::<8>(std::array::from_fn(&mut pixel));
        }
        verify([RED; 8]);
        verify([
            [255; 4], [255; 4], [255; 4], [255; 4], [0; 4], [0; 4], [0; 4], [0; 4],
        ]);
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
            b"\n",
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
            b"\n",
        )
        .unwrap();
        assert_eq!(bytes, "▚".as_bytes());
    }
}
