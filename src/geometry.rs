//! Width and height have different units on the two sides of layout.
use crate::Result;

pub const MAX_SIDE: u32 = 4096;
const MAX_CELLS: u64 = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grid {
    pub cols: u32,
    pub rows: u32,
}

impl Grid {
    /// `aspect` is the physical width of a cell divided by its height.
    pub fn fit(self, (w, h): (u32, u32), aspect: f64) -> Result<Self> {
        if w == 0 || h == 0 || !aspect.is_finite() || aspect <= 0.0 {
            return Err("invalid image or cell dimensions".into());
        }
        if !(1..=MAX_SIDE).contains(&self.cols) || !(1..=MAX_SIDE).contains(&self.rows) {
            return Err(format!("grid dimensions must be in 1..={MAX_SIDE}").into());
        }
        let slope = h as f64 * aspect / w as f64;
        let rows = self.cols as f64 * slope;
        let grid = if rows > self.rows as f64 {
            Grid {
                cols: ((self.rows as f64 / slope).round() as u32).clamp(1, self.cols),
                rows: self.rows,
            }
        } else {
            Grid {
                cols: self.cols,
                rows: (rows.round() as u32).max(1),
            }
        };
        if u64::from(grid.cols) * u64::from(grid.rows) > MAX_CELLS {
            return Err(
                format!("output exceeds {MAX_CELLS} cells, reduce the width or height").into(),
            );
        }
        Ok(grid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_aspect_and_height_limit() {
        let bounds = Grid { cols: 80, rows: 24 };
        assert_eq!(
            bounds.fit((100, 100), 0.5).unwrap(),
            Grid { cols: 48, rows: 24 }
        );
        assert_eq!(
            bounds.fit((400, 100), 0.5).unwrap(),
            Grid { cols: 80, rows: 10 }
        );
        assert_eq!(
            bounds.fit((1, 5000), 0.75).unwrap(),
            Grid { cols: 1, rows: 24 }
        );
        assert_eq!(
            bounds.fit((5000, 1), 0.5).unwrap(),
            Grid { cols: 80, rows: 1 }
        );
        assert_eq!(
            bounds.fit((10, 10), 1.0).unwrap(),
            Grid { cols: 24, rows: 24 }
        );
    }

    #[test]
    fn guards() {
        let big = Grid {
            cols: MAX_SIDE,
            rows: MAX_SIDE,
        };
        assert!(big.fit((1, 1), 1.0).is_err());
        assert!(big.fit((0, 1), 1.0).is_err());
        assert!(big.fit((1, 1), f64::NAN).is_err());
        assert!(Grid { cols: 0, rows: 7 }.fit((1, 1), 1.0).is_err());
    }
}
