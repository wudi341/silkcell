# Reproducing the comparison

Use Linux, GNU time, Python 3.10+ with NumPy and Pillow, a release build, and separate Chafa and Viu executables on PATH. The benchmark never downloads or installs a renderer. Run from the repository root.

```sh
cargo build --release --locked
(cd bench/images && sha256sum -c SHA256SUMS)
python3 bench/test_quality.py
OPENBLAS_NUM_THREADS=1 python3 bench/run.py --runs 21 > /tmp/silkcell.csv
```

Use `--tool silkcell` to omit the external programs. The [three photos](images/README.md) and a deterministic 1920×1280 RGB chart are tested at 96 columns and 32 rows. The chart mixes gray and color slopes, edges, a checkerboard and fine-grained texture. It measures a different workload from the photos.

## What is measured

- Each row represents one executable, input, mode and color depth. See [invocation](run.py) for the full argument lists. The photo aspect ratios round to the same grid at a 1/2 cell ratio. Chafa uses explicit dimensions with stretch. Viu needs both dimensions, as width alone can truncate the height. Protocol and color choices are forced to avoid probing in this test.
- Two warm-ups precede measurement. Each round visits the variants in a seeded shuffled order. Elapsed time includes process launch, decoding, resizing and encoding to the null device. The CSV gives median and 90th percentile wall times. Peak RSS is the median of five separate GNU time measurements, in KiB. Output bytes are counted in a separate capture. Terminal parsing and display time are excluded.
- The [external decoder](quality.py) recognizes SGR, inverse video, half blocks and quadrants. It validates each row and the requested color format. Indexed results use xterm defaults for indices 0–15, the standard cube and gray ramp, and black as the default background. Chafa uses its 240 setting. For the odd-height rocket photo Viu emits a final line of upper halves with terminal background below them. This is scored as emitted.
- Each cell becomes an ideal 4×8 square-pixel rectangle. The reference is computed by integrating the decoded source in linear sRGB using NumPy float64 cumulative sums. RGB PSNR uses 8-bit display values. SSIM-Y is the average structural similarity of non-overlapping 8×8 blocks of gamma-encoded Rec. 709 luma with population variance, K1=0.01, K2=0.03. Higher values mean closer agreement with this reference. The reference favors area-preserving scaling and ignores physical font seams. Scores depend on the reference and do not capture every visual preference.
- The same ideal masks cannot represent arbitrary Chafa symbols, font-dependent Braille dots or terminal-side Kitty scaling. Those quality fields are intentionally empty. Kitty payload resolutions and encodings may differ for the same display rectangle. Compare transport costs accordingly.

## Initial baseline

[before.csv](results/before.csv) captures the first working pipeline at `57ebc00` with 11 trials per row, before tuning. The environment used Debian 13 x86-64, an AMD EPYC 9V74 VM with five visible CPUs and a four-CPU cgroup quota, Rust 1.101.0, Python 3.12.14, NumPy 2.3.5 and Pillow 13.0.0.

| Executable | Provenance | SHA-256 of downloaded input |
|---|---|---|
| Chafa 1.18.3 | [Release tarball](https://github.com/hpjansson/chafa/releases/tag/1.18.3), GCC, `./configure --disable-shared`, PNG, JPEG and GIF enabled, automatic SIMD and threads | `fb995ef21dce6c73dd0dd454ba3e0f7fac08e053ea16060a2e5ce69a3746ee27` |
| Viu 1.8.0 | [Upstream x86_64 Linux musl executable](https://github.com/atanunq/viu/releases/tag/v1.8.0) | `82082009a6d19553d7a329411296ab14c9090c2a04745c8da7e6f99ec7f459c1` |

These binaries have different build settings and startup costs. The results characterize these complete programs on this host. Repeat under controlled conditions before drawing conclusions about a different machine.
