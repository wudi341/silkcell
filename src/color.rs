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

fn error(a: Rgb, b: Rgb) -> i32 {
    let delta = |i: usize| (i32::from(a[i]) - i32::from(b[i])).pow(2);
    30 * delta(0) + 59 * delta(1) + 11 * delta(2)
}

const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];

fn component(v: u8) -> u8 {
    match v {
        0..=47 => 0,
        48..=114 => 1,
        115..=154 => 2,
        155..=194 => 3,
        195..=234 => 4,
        _ => 5,
    }
}

fn nearest(rgb: Rgb) -> u8 {
    // The cube is a Cartesian product. Minimize each axis separately.
    let components = rgb.map(component);
    let candidate = components.map(|i| CUBE[i as usize]);
    // Along the gray line the least-squares minimum is the weighted mean.
    let gray = ((luma(rgb) - 300) / 1000).clamp(0, 23) as u8;
    if error(rgb, [gray * 10 + 8; 3]) < error(rgb, candidate) {
        232 + gray
    } else {
        16 + components[0] * 36 + components[1] * 6 + components[2]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette(index: u8) -> Rgb {
        if index >= 232 {
            [8 + (index - 232) * 10; 3]
        } else {
            let n = (index - 16) as usize;
            [CUBE[n / 36], CUBE[(n / 6) % 6], CUBE[n % 6]]
        }
    }

    #[test]
    fn round_trip_fixed_entries() {
        for i in 16..=255 {
            assert_eq!(nearest(palette(i)), i);
        }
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
}
