# silkcell engineering log

Each section records a Git milestone. The commit containing an entry identifies its revision. Work happens in this independent repository. Builds and reference executables stay out of version control.

## 01 · Research and scope

- Recorded the public rendering model, license analysis and separation from reference implementations in [docs/research.md](docs/research.md). Chose the name silkcell and MIT for original code.
- Verified the upstream SHA-256 digests of the Chafa 1.18.3 release tarball and Viu 1.8.0 x86_64 Linux musl executable. Built Chafa separately with JPEG, PNG and GIF support and checked both version banners. Matched the Git blob IDs of three public test photos against scikit-image v0.25.2.
- Planned acceptance covers input bounds, color and alpha, terminal geometry, character and Kitty output, GIF disposal and timing, interruption and cleanup, independent output decoding, comparisons, dependency notices, CI and a clean release build. Defer explicit SIMD or concurrency until measurement justifies either.
- Publication stays gated on local acceptance, matching GitHub identity, a new public repository, push permissions and verification of each remote step. No upstream changes. Next implement decoding, sizing and resampling.

## 02 · Image pipeline

- Added bounded, signature-based still decoding with orientation handling and a streaming GIF compositor. Saved rectangles support restore-previous without retaining animation history. Input from stdin has a 128 MiB ceiling.
- Implemented geometry checks, separable area reduction and bilinear enlargement in premultiplied linear light. A first-frame RGB half-block path exercises the full pipeline.
- Eight unit tests passed on Rust 1.88.0 and 1.101.0. Clippy with warnings denied passed. Three reference photos each produced 27 rows at 80 columns. Checked saturated alpha edges, all 256 round trips, fractional filter weights, frame timing and both disposal operations.
- Next replace the fixed 80-column output with selectable cell renderers, palette quantization and terminal-aware sizing. Graphics and animation presentation are still pending.

## 03 · Unicode and terminal sizing

- Added half blocks, quadrant cells and Braille. A Gray-code walk compares every distinct two-color partition of a 2×2 or 2×4 tile. Palette mapping considers the nearest xterm cube and gray entries under the same weighted distance. SGR state is shared across a row.
- Added the CLI, plain Unicode output, matte color and window fitting based on stdout with optional cell-ratio correction. Input data and a redirected stdout are independent of terminal probing.
- All 18 unit tests passed on Rust 1.88 and stable, including 4,096 palette searches against all 240 fixed entries and every binary Braille partition. Clippy and formatting passed. Three Unix PTY cases passed in debug and release for real ioctl dimensions, tiny windows, color hints and redirection.
- Next implement the Kitty wire format and test the actual bytes independently. Animation will reuse the same terminal layout and backend selection.
