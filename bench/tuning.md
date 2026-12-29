# Tuning notes

## Indexed palette

Measured the three attributed photographs with the [external scoring procedure](README.md). Each number below is the mean across the photos at 96×32. Compare against the [original baseline](results/before.csv).

| Mode | Search | RGB PSNR ↑ | SSIM-Y ↑ | Output bytes ↓ |
|---|---|---:|---:|---:|
| Half | Channel weights 30, 59, 11 | 21.585 | 0.6861 | 22,449 |
| Half | Coupled red and green | 21.657 | 0.6924 | 23,110 |
| Quad | Original split and palette | 21.816 | 0.7201 | 23,768 |
| Quad | Coupled search and mask reassignment | 21.909 | 0.7274 | 24,520 |

The second search trades about 3% more bytes for better average luminance structure. Individual outcomes vary. Rocket half-block SSIM-Y dropped from 0.8162 to 0.8148. On a separate chart, quad SSIM-Y rose from 0.6555 to 0.6619.

For channel differences `r,g,b` in encoded sRGB, the chosen cost is `8r² + 10g² + 6b² + (r+2g)²`. This heuristic adds a brightness penalty while leaving the blue coordinate separable. It is inexpensive to minimize on the gray ramp and on the color cube. After quantizing the colors of a quadrant tile, each sample takes the less expensive of those two colors.

- The unoptimized search tests six green levels, the best red for each, and the nearest blue. The shipped version can eliminate all but the two greens bracketing the target. See [the bound](../src/color.rs).
- A differential test found that rounding a real-valued target before comparing cube midpoints picked a suboptimal entry for RGB (165,49,124). Direct rational comparisons fix this.
- Run `cargo test --release --locked full_rgb_cube -- --ignored` to check every RGB triplet against a brute-force search of all 240 fixed entries. Equal-cost ties are valid.
- The adjustment is a quality decision. A 31-trial interleaved check of Chelsea at both 96 and 240 columns showed mixed wall-time changes. No speedup is claimed.
