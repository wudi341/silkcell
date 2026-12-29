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

## Release candidate measurements

The [31-run CSV](results/final.csv) was collected at `af36813` on the same host. Run `python3 bench/summary.py` to validate all 68 rows and print the table. Each entry is an arithmetic mean across Chelsea, Coffee and Rocket. For ms it is a mean of per-photo medians. For KiB it is a mean of per-photo median peak RSS. The synthetic chart is separate.

| Tool | Mode | Depth | ms | KiB | Bytes | PSNR dB | SSIM-Y |
|---|---|---|---:|---:|---:|---:|---:|
| silkcell | half | rgb | 7.21 | 2,500 | 102,029 | 27.24 | 0.784 |
| silkcell | quad | rgb | 7.79 | 2,519 | 102,307 | 28.23 | 0.826 |
| silkcell | braille | rgb | 9.47 | 2,644 | 105,194 | — | — |
| silkcell | half | 256 | 7.19 | 2,537 | 23,110 | 21.66 | 0.692 |
| silkcell | quad | 256 | 7.56 | 2,521 | 24,520 | 21.91 | 0.727 |
| silkcell | braille | 256 | 10.08 | 2,564 | 30,934 | — | — |
| silkcell | kitty | rgb | 7.18 | 2,884 | 867,608 | — | — |
| chafa | half | rgb | 24.42 | 5,325 | 104,014 | 27.40 | 0.784 |
| chafa | quad | rgb | 25.87 | 5,251 | 104,201 | 28.15 | 0.816 |
| chafa | default | rgb | 27.34 | 5,397 | 104,155 | — | — |
| chafa | half | 256 | 24.78 | 5,203 | 32,939 | 21.81 | 0.680 |
| chafa | quad | 256 | 25.19 | 5,248 | 27,516 | 21.99 | 0.707 |
| chafa | default | 256 | 26.86 | 5,308 | 29,219 | — | — |
| chafa | kitty | rgb | 38.07 | 10,589 | 3,320,235 | — | — |
| viu | half | rgb | 9.80 | 4,131 | 126,425 | 25.75 | 0.763 |
| viu | half | 256 | 9.85 | 4,120 | 87,587 | 20.90 | 0.667 |
| viu | kitty | rgb | 15.55 | 5,501 | 1,156,733 | — | — |

On this sample silkcell used less memory and ran faster in the matched RGB half-block case. Chafa had the highest half-block PSNR and nearly the same luma structure score as silkcell. Switching silkcell to quadrants improved ideal SSIM-Y from 0.784 to 0.826. These numbers do not predict which real font or emulator will look best. See [captured sessions](../docs/platforms.md) for protocol selection and [tuning notes](tuning.md) for separate tradeoffs.

On the 1920×1280 synthetic chart in RGB half blocks the median times were 13.81 ms for silkcell, 61.49 ms for Chafa and 46.06 ms for Viu. Median peak RSS was 2,156, 20,020 and 11,956 KiB respectively. Streaming ordinary PNGs accounts for the large difference in resident memory. The initial and final runs occurred at different times on a shared VM. Use the paired tuning experiments for changes attributed to individual optimizations.

## GIF timing

```sh
OPENBLAS_NUM_THREADS=1 python3 bench/gif_timing.py --stress
```

The script checks the delays embedded in the [original test GIF](images/waves.gif) and timestamps each frame at a pipe reader. Half blocks use the last SGR reset of a frame, and Kitty uses the last chunk header. Both paths transmitted 40 frames in each of [seven runs](results/gif.txt). Time from first to last frame was scheduled at 2,200 ms. The final frame stays visible, so its duration is outside that interval.

| Path | Median span ms | Longest span ms | Median of per-run p95 absolute interval error ms | Worst such p95 ms |
|---|---:|---:|---:|---:|
| Half | 2,200.83 | 2,204.00 | 3.44 | 44.33 |
| Kitty | 2,200.73 | 2,255.72 | 9.45 | 58.61 |

Scheduling jitter and pipe delivery can be substantial. These timestamps include neither GPU presentation nor display refresh. The stress case alternates 1,000 full 512×256 frames at 20 ms each with a 96 MiB virtual address-space limit. The reader counted every frame and GNU time measured 3,184 KiB peak RSS. Retaining a decoded copy of all 1,000 frames would take 500 MiB.
