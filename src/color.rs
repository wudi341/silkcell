//! xterm-256 approximation with a constant number of candidates.

pub type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    Truecolor,
    Indexed,
    Mono,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Ink {
    #[default]
    Default,
    Direct(Rgb),
    Index(u8),
}

impl Depth {
    pub fn ink(self, rgb: Rgb) -> Ink {
        match self {
            Self::Truecolor => Ink::Direct(rgb),
            Self::Indexed => Ink::Index(nearest(rgb)),
            Self::Mono => Ink::Default,
        }
    }
}

pub fn luma([r, g, b]: Rgb) -> i32 {
    30 * i32::from(r) + 59 * i32::from(g) + 11 * i32::from(b)
}

/// In addition to channel error, penalize a shift in perceived brightness.
/// R + 2G is an economical approximation that leaves blue separable.
fn error(a: Rgb, b: Rgb) -> i32 {
    let [r, g, b] = std::array::from_fn(|i| i32::from(a[i]) - i32::from(b[i]));
    8 * r * r + 10 * g * g + 6 * b * b + (r + 2 * g).pow(2)
}

const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];

fn component(numerator: i32, divisor: i32) -> u8 {
    // Compare to the exact midpoints. Rounding the target to a byte first
    // would shift the decision for values immediately below 115, 155, etc.
    if 2 * numerator < 95 * divisor {
        0
    } else if numerator < 115 * divisor {
        1
    } else if numerator < 155 * divisor {
        2
    } else if numerator < 195 * divisor {
        3
    } else if numerator < 235 * divisor {
        4
    } else {
        5
    }
}

fn nearest(rgb: Rgb) -> u8 {
    let [r, g, b] = rgb.map(i32::from);
    // Minimize the quadratic on the neutral axis before rounding to the ramp.
    let gray = ((11 * r + 16 * g + 6 * b - 3 * 33) / (10 * 33)).clamp(0, 23) as u8;
    let mut best = (error(rgb, [gray * 10 + 8; 3]), 232 + gray);
    let blue = component(b, 1);
    // Only the two green levels bracketing G can win. At the best red for
    // any green, |dr| <= 47.5 + 2*255/9 < 105. A farther green on the same
    // side costs at least (14*40 - 4*105) per step even with that red fixed.
    let lower = match rgb[1] {
        0..=94 => 0,
        95..=134 => 1,
        135..=174 => 2,
        175..=214 => 3,
        _ => 4,
    };
    for gi in [lower, lower + 1] {
        let green = CUBE[gi];
        // With G fixed, the real-valued optimum for red is R + 2*(G-Gq)/9.
        let red = component(r * 9 + 2 * (g - i32::from(green)), 9);
        let candidate = [CUBE[red as usize], green, CUBE[blue as usize]];
        let cost = error(rgb, candidate);
        if cost < best.0 {
            best = (cost, 16 + red * 36 + gi as u8 * 6 + blue);
        }
    }
    best.1
}

fn palette(index: u8) -> Rgb {
    if index >= 232 {
        [8 + (index - 232) * 10; 3]
    } else {
        let n = (index - 16) as usize;
        [CUBE[n / 36], CUBE[(n / 6) % 6], CUBE[n % 6]]
    }
}

/// Refine the symbol mask after palette mapping moved the two representatives.
pub fn closer_to_foreground(p: Rgb, fg: u8, bg: u8) -> bool {
    error(p, palette(fg)) < error(p, palette(bg))
}

/// Serpentine Floyd–Steinberg diffusion on the sample grid. Reset errors
/// per frame and discard them at transparent samples. The padded columns
/// catch residuals that leave the image without special cases on each edge.
pub fn diffuse(pixels: &mut [[u8; 4]], width: usize) {
    let mut current = vec![[0i16; 3]; width + 2];
    let mut next = current.clone();
    for (y, row) in pixels.chunks_exact_mut(width).enumerate() {
        let reverse = y % 2 == 1;
        for pos in 0..width {
            let i = if reverse { width - pos } else { pos + 1 };
            let pixel = &mut row[i - 1];
            if pixel[3] == 0 {
                continue;
            }
            let input = std::array::from_fn(|c| {
                let correction = (current[i][c] + 8).div_euclid(16);
                (i16::from(pixel[c]) + correction).clamp(0, 255) as u8
            });
            let chosen = palette(nearest(input));
            pixel[..3].copy_from_slice(&chosen);
            let (back, forward) = if reverse {
                (i + 1, i - 1)
            } else {
                (i - 1, i + 1)
            };
            for c in 0..3 {
                let e = i16::from(input[c]) - i16::from(chosen[c]);
                current[forward][c] += 7 * e;
                next[back][c] += 3 * e;
                next[i][c] += 5 * e;
                next[forward][c] += e;
            }
        }
        std::mem::swap(&mut current, &mut next);
        next.fill([0; 3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_fixed_entries() {
        for i in 16..=255 {
            assert_eq!(nearest(palette(i)), i);
        }
    }

    #[test]
    fn fractional_midpoint_regression() {
        let point = [165, 49, 124];
        assert_eq!(error(point, palette(nearest(point))), 32930);
    }

    #[test]
    fn compare_full_search() {
        for k in 0..4096_u32 {
            let [r, g, b, _] = k.wrapping_mul(2_654_435_761).to_le_bytes();
            let point = [r, g, b];
            let best = (16..=255).map(|i| error(point, palette(i))).min().unwrap();
            assert_eq!(error(point, palette(nearest(point))), best, "{point:?}");
        }
    }

    #[test]
    #[ignore = "all 16,777,216 inputs, use cargo test --release -- --ignored"]
    fn full_rgb_cube() {
        let colors: [Rgb; 240] = std::array::from_fn(|n| palette((n + 16) as u8));
        for packed in 0_u32..=0x00ff_ffff {
            let [_, r, g, b] = packed.to_be_bytes();
            let point = [r, g, b];
            let chosen = error(point, palette(nearest(point)));
            let best = colors.iter().map(|&p| error(point, p)).min().unwrap();
            assert_eq!(chosen, best, "{point:?}");
        }
    }
    #[test]
    fn diffusion_conserves_flat_tone() {
        let mut pixels = vec![[70, 70, 70, 255]; 64 * 64];
        diffuse(&mut pixels, 64);
        let average = pixels.iter().map(|p| f64::from(p[0])).sum::<f64>() / pixels.len() as f64;
        assert!((average - 70.0).abs() < 0.5);
        assert!(pixels.iter().any(|p| p[0] == 68));
        assert!(pixels.iter().any(|p| p[0] == 78));
        let mut line = [[100, 50, 91, 255], [0, 0, 0, 0], [100, 50, 91, 255]];
        diffuse(&mut line, 1);
        assert_eq!(line[0], line[2]);
        assert_eq!(line[1], [0; 4]);
    }
}
