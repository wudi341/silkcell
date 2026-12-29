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

## PNG scanlines

The old path allocated a complete decoded image before scaling it. The new path reads ordinary non-interlaced PNGs in source order and reuses two filtered rows. It still holds the scaled output, compressed stdin when used, and the decoder's own buffers. Interlaced, animated, 16-bit and EXIF-bearing PNGs take the buffered path, as do Kitty transfers.

| Image | Buffered median ms | Streaming median ms | Buffered peak KiB | Streaming peak KiB |
|---|---:|---:|---:|---:|
| Chelsea | 7.996 | 9.260 | 2,928 | 2,312 |
| Coffee | 7.994 | 7.284 | 3,116 | 2,220 |
| 1920×1280 chart | 19.537 | 14.948 | 9,516 | 2,300 |
| 4096×4096 RGBA stripes | 87.763 | 58.171 | 67,968 | 2,440 |

These are interleaved runs against `9a9f0c4` on the [benchmark host](README.md). Use `python3 bench/compare_png.py OLD NEW` with two release executables. The test checks identical output in five mode/width combinations per input, then reports median wall time from 15 launches per version and median peak RSS from five separate launches each at 96 columns. The large synthetic case shows the memory effect clearly. Small images do not always run faster.

## Symbol search

Each two-color tile fixes one sample to eliminate complementary partitions. The first implementation recomputed subset sizes and variance factors while traversing Gray codes. The new implementation calculates the moves and denominators at compile time. For each pixel it prepares both signs of a centered RGB difference. The search still visits all 7 or 127 nontrivial partitions.

The unit test `partitions_match_direct_search` recomputes group scores with floating-point arithmetic for 1,000 deterministic tiles plus edge cases. Checked all three photos and the chart in quad and Braille modes at 96 and 240 columns in both color depths against `65936eb`. All 32 outputs were byte-identical.

Median wall time in ms for 31 paired process launches on Chelsea with truecolor to the null device, randomizing order within each pair.

| Mode | Width | Before | After |
|---|---:|---:|---:|
| Quad | 96 | 9.500 | 8.428 |
| Quad | 240 | 11.739 | 11.160 |
| Quad | 390 | 18.387 | 17.048 |
| Braille | 96 | 12.310 | 8.490 |
| Braille | 240 | 42.406 | 26.172 |
| Braille | 390 | 93.032 | 54.084 |

A separate prototype using 120,000 deterministic tiles per pass compared generic x86-64 and local CPU tuning over 15 passes. With the new search the medians were 546 and 541 ns per tile respectively. This did not support requiring a particular CPU model. No custom SIMD, thread pool or target-native flags ship in the renderer. Dependencies and the compiler can still use optimized instructions.

## Optional indexed dithering

Run `python3 bench/dither.py` on the release build. The averages below use the same three photos and ideal masks as the main test. Pooled PSNR compares non-overlapping 8×8 mean RGB patches in the reference and reconstructed images. This approximates the local color seen from farther away.

| Mode | Diffusion | PSNR dB | Pooled PSNR dB | Bytes |
|---|---|---:|---:|---:|
| Half | off | 21.66 | 24.63 | 23,110 |
| Half | on | 19.48 | 30.48 | 45,238 |
| Quad | off | 21.91 | 24.71 | 24,520 |
| Quad | on | 19.68 | 29.89 | 44,818 |

Serpentine Floyd–Steinberg diffusion makes area averages much more faithful but increases grain, local pixel error and output traffic. It is opt-in. On an animation the moving grain can be distracting.
