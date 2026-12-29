//! Separable filtering of premultiplied linear color.
//! Only two horizontal scanlines and one accumulator are kept, even for a large source.
use std::sync::LazyLock;

use crate::Result;
use crate::media::Scanlines;

pub type Pixel = [u8; 4];
type Linear = [f32; 4];

#[derive(Clone, Copy)]
pub enum Background {
    /// Preserve cells with zero coverage. Blend partial coverage over black.
    Terminal,
    /// Blend over an opaque sRGB color.
    Solid([u8; 3]),
    /// Keep straight alpha for graphics protocols.
    Transparent,
}

impl Background {
    pub fn new(matte: Option<[u8; 3]>, graphics: bool) -> Self {
        match matte {
            Some(rgb) => Self::Solid(rgb),
            None if graphics => Self::Transparent,
            None => Self::Terminal,
        }
    }
}

fn linear(x: f32) -> f32 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

static DECODE: LazyLock<[f32; 256]> =
    LazyLock::new(|| std::array::from_fn(|v| linear(v as f32 / 255.0)));

// Midpoints in the encoded space give round-to-nearest without a power per sample.
const LEVELS: usize = 8192;
static ENCODE: LazyLock<[u8; LEVELS + 1]> = LazyLock::new(|| {
    let mut codes = [255; LEVELS + 1];
    let mut start = 0;
    for code in 0..255 {
        let cutoff = (linear((code as f32 + 0.5) / 255.0) * LEVELS as f32).ceil() as usize;
        codes[start..cutoff].fill(code);
        start = cutoff;
    }
    codes
});

fn srgb(x: f32) -> u8 {
    ENCODE[((x * LEVELS as f32 + 0.5) as usize).min(LEVELS)]
}

fn finish([r, g, b, a]: Linear, background: Background) -> Pixel {
    match background {
        Background::Solid(color) => {
            let [mr, mg, mb] = color.map(|c| DECODE[c as usize] * (1.0 - a));
            [srgb(r + mr), srgb(g + mg), srgb(b + mb), 255]
        }
        _ if a < (0.5 / 255.0) => [0; 4],
        Background::Terminal => [srgb(r), srgb(g), srgb(b), 255],
        Background::Transparent => [
            srgb(r / a),
            srgb(g / a),
            srgb(b / a),
            (a * 255.0 + 0.5) as u8,
        ],
    }
}

struct Span {
    first: usize,
    start: usize,
    end: usize,
}

struct Axis {
    spans: Vec<Span>,
    weights: Vec<f32>,
}

impl Axis {
    fn new(src: u32, dst: u32) -> Self {
        let mut spans = Vec::with_capacity(dst as usize);
        let mut weights = Vec::with_capacity((src + dst * 2) as usize);
        for i in 0..dst {
            let start = weights.len();
            let first;
            if src >= dst {
                // In units of 1/dst source pixels, all endpoints are integers.
                let lo = u64::from(i) * u64::from(src);
                let hi = lo + u64::from(src);
                let unit = u64::from(dst);
                first = (lo / unit) as usize;
                for j in lo / unit..hi.div_ceil(unit) {
                    let overlap = hi.min((j + 1) * unit) - lo.max(j * unit);
                    weights.push(overlap as f32 / src as f32);
                }
            } else {
                let center =
                    ((i as f64 + 0.5) * src as f64 / dst as f64 - 0.5).clamp(0.0, (src - 1) as f64);
                first = center as usize;
                let f = center.fract() as f32;
                weights.push(1.0 - f);
                if f > 0.0 {
                    weights.push(f);
                }
            }
            spans.push(Span {
                first,
                start,
                end: weights.len(),
            });
        }
        Self { spans, weights }
    }

    fn entries(&self) -> impl Iterator<Item = (usize, &[f32])> {
        self.spans
            .iter()
            .map(|s| (s.first, &self.weights[s.start..s.end]))
    }
}

fn horizontal<const C: usize>(src: &[u8], axis: &Axis, row: &mut [Linear]) {
    let lut = &*DECODE;
    for (out, (first, weights)) in row.iter_mut().zip(axis.entries()) {
        let mut sum = [0.0; 4];
        let pixels = src[first * C..(first + weights.len()) * C]
            .as_chunks::<C>()
            .0
            .iter();
        for (p, &weight) in pixels.zip(weights) {
            let alpha = if C == 2 || C == 4 {
                weight * (p[C - 1] as f32 / 255.0)
            } else {
                weight
            };
            let r = lut[p[0] as usize];
            let (g, b) = if C >= 3 {
                (lut[p[1] as usize], lut[p[2] as usize])
            } else {
                (r, r)
            };
            sum[0] += r * alpha;
            sum[1] += g * alpha;
            sum[2] += b * alpha;
            sum[3] += alpha;
        }
        *out = sum;
    }
}

pub fn resize(
    mut source: impl Scanlines,
    (w, h): (u32, u32),
    background: Background,
) -> Result<Vec<Pixel>> {
    let ((sw, sh), channels) = source.layout();
    let x = Axis::new(sw, w);
    let y = Axis::new(sh, h);
    let mut output = Vec::with_capacity(w as usize * h as usize);
    let mut cache = [usize::MAX; 2];
    let mut lines = [vec![[0.0; 4]; w as usize], vec![[0.0; 4]; w as usize]];
    let mut accum = vec![[0.0; 4]; w as usize];
    for (first, weights) in y.entries() {
        accum.fill([0.0; 4]);
        for (sy, &weight) in (first..).zip(weights) {
            let slot = sy % 2;
            let row = &mut lines[slot];
            if cache[slot] != sy {
                let src = source.row(sy)?;
                match channels {
                    1 => horizontal::<1>(src, &x, row),
                    2 => horizontal::<2>(src, &x, row),
                    3 => horizontal::<3>(src, &x, row),
                    4 => horizontal::<4>(src, &x, row),
                    _ => unreachable!("internal pixel format"),
                }
                cache[slot] = sy;
            }
            for (out, p) in accum.iter_mut().zip(row) {
                for k in 0..4 {
                    out[k] += p[k] * weight;
                }
            }
        }
        output.extend(accum.iter().map(|&p| finish(p, background)));
    }
    source.finish()?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::View;
    use Background::*;

    #[test]
    fn encoded_round_trip() {
        for c in 0..=255 {
            assert_eq!(srgb(DECODE[c as usize]), c);
        }
    }

    #[test]
    fn area_preserves_energy() {
        let view = View {
            size: (2, 1),
            channels: 1,
            bytes: &[0, 255],
        };
        assert_eq!(
            resize(view, (1, 1), Terminal).unwrap(),
            [[188, 188, 188, 255]]
        );
        assert_eq!(
            resize(view, (3, 1), Terminal).unwrap()[1],
            [188, 188, 188, 255]
        );
        let view = View {
            size: (3, 1),
            channels: 1,
            bytes: &[0, 255, 0],
        };
        assert_eq!(
            resize(view, (2, 1), Terminal).unwrap(),
            [[156, 156, 156, 255]; 2]
        );
    }

    #[test]
    fn transparent_color_cannot_bleed() {
        let view = View {
            size: (1, 2),
            channels: 4,
            bytes: &[255, 0, 0, 0, 0, 0, 255, 255],
        };
        assert_eq!(
            resize(view, (1, 1), Transparent).unwrap(),
            [[0, 0, 255, 128]]
        );
        assert_eq!(
            resize(view, (1, 1), Solid([0, 255, 0])).unwrap(),
            [[0, 188, 188, 255]]
        );
        assert_eq!(resize(view, (2, 4), Terminal).unwrap()[0], [0; 4]);
        let gray = View {
            size: (1, 1),
            channels: 2,
            bytes: &[255, 128],
        };
        assert_eq!(
            resize(gray, (1, 1), Terminal).unwrap()[0],
            [188, 188, 188, 255]
        );
    }

    #[test]
    fn weights_sum_to_one() {
        for src in 1..=32 {
            for dst in 1..=32 {
                for (first, weights) in Axis::new(src, dst).entries() {
                    assert!(first + weights.len() <= src as usize);
                    assert!((weights.iter().sum::<f32>() - 1.0).abs() < 0.000002);
                }
            }
        }
    }
}
