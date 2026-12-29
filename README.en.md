# silkcell

Render one image in a terminal from a local file or standard input. This Rust CLI reads PNG, JPEG, GIF, WebP and BMP. It can send native pixels to a compatible terminal or draw Unicode cells in truecolor, indexed color or monochrome.

[中文](README.md) · [Benchmarks](bench/README.md) · [Platforms](docs/platforms.md) · [Licensing](docs/distribution.md)

![Chelsea as truecolor quadrants and Kitty graphics in a live terminal](docs/images/native.png)

## Quick start

From this source tree with Rust 1.88 or newer, run the following commands.

```sh
cargo install --locked --path .
silkcell bench/images/chelsea.png
silkcell -m quad -w 96 bench/images/coffee.png
silkcell -m half -c 256 --dither bench/images/rocket.jpg
silkcell bench/images/waves.gif
```

For a local build without installing, use `cargo run --release --locked -- --help`.

| Need | Example |
|---|---|
| Fit a rectangle | `silkcell -w 80 -H 24 photo.jpg` |
| Use the upper and lower half of each cell | `silkcell -m half -c truecolor photo.jpg` |
| Preserve more horizontal detail | `silkcell -m quad photo.jpg` |
| Draw colored dots | `silkcell -m braille photo.jpg` |
| Capture plain text | `silkcell -m braille -c none --still image.png` |
| Force direct graphics | `silkcell -m kitty image.png` |
| Match a light matte | `silkcell --background ffffff logo.webp` |
| Read stdin | `silkcell - < image.png` |
| Handle a leading dash | `silkcell -- -image.png` |

![Coffee in RGB half blocks, RGB Braille, indexed half blocks and dithered half blocks](docs/images/symbols.png)

Both [real Kitty captures](bench/demo.py) use [CC0 photos](bench/images/README.md).

## Defaults and limits

- Interactive output fits the terminal and normally leaves a prompt row. Width and height are bounds. Physical cell dimensions come from stdout when available. Override the usual 1/2 fallback with e.g. `--cell-ratio 9/19`. Unknown widths default to 80 columns.
- Auto mode uses Kitty or Ghostty hints. Multiplexers, redirection and unknown terminals get half blocks. Detection is passive. Use a mode override for stale hints. Explicit `--color truecolor|256|none` selects character output. Non-empty NO_COLOR and TERM=dumb imply monochrome unless overridden. `--dither` implies indexed text and trades more bytes and visible grain for better local color averages.
- The scaler uses area reduction and bilinear enlargement in premultiplied linear light. Inputs are interpreted as sRGB without general ICC conversion. Text keeps the terminal background where coverage is zero and composites partial coverage over black. Use `--background RRGGBB` to flatten the image explicitly. Native graphics preserve alpha by default.
- GIF playback on a TTY uses one pass and leaves the last frame visible. Ctrl+C cancels. Delays shorter than 20 ms are clamped. Redirected output and TERM=dumb default to the first frame. Use `--still` or `--animate` to override. Animated output contains cursor controls. PNG and WebP are read as still images.
- Encoded input is limited to 128 MiB, dimensions to 32,768 pixels per side and the source grid to 33,554,432 pixels. The output is bounded by 4,096 cells on either axis and 524,288 cells total. Kitty transfer is capped at 4,194,304 pixels. Stdin is buffered. Ordinary non-interlaced PNG-to-text runs stream scanlines. Actual memory use also depends on the decoder and output size.

## Results and verification

In a 31-trial Linux comparison at 96×32 cells, average per-photo medians in truecolor half-block mode were 7.21 ms for silkcell, 24.42 ms for Chafa and 9.80 ms for Viu. Their ideal half-block SSIM-Y scores were 0.784, 0.784 and 0.763. Chafa had slightly higher half-block PSNR. The timings include startup and exclude the terminal's display cost. See [method, limitations and data](bench/README.md), [tuning notes](bench/tuning.md) and [review](docs/review.md).

```sh
cargo build --release --locked
cargo test --locked
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
```

The [CI workflow](.github/workflows/ci.yml) defines Linux, macOS and Windows jobs. Local runtime checks used Linux. [Platform notes](docs/platforms.md) detail the actual emulator sessions.

## License

Original work is [MIT](LICENSE). No affiliation with Chafa or Viu. They are separate benchmarks and are neither linked nor bundled. See [research and LGPL analysis in Chinese](docs/research.md), [third-party notices](THIRD-PARTY-NOTICES.txt) and [distribution instructions](docs/distribution.md).
