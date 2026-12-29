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

## 04 · Kitty graphics and fallback

- Implemented direct RGB/RGBA transfer with 4,096-byte Base64 chunks, quiet replies, cell placement and explicit cursor positioning. Native pixels are borrowed when suitable. Large images shrink to the window and a 4 Mi-pixel transport cap. No filesystem handoff.
- Automatic graphics selection requires a recognized interactive terminal. Redirection, explicit color options, NO_COLOR and multiplexer markers force character output unless the user explicitly selects a mode.
- Twenty unit tests passed on stable and 1.88. The four PTY cases independently decoded the wire and checked fallback. Captured live 80×30 Xvfb windows at the bottom of a scrolling screen on Debian. Kitty 0.41.1 showed Chelsea as graphics and XTerm 398 as indexed half blocks, with the following text visible below both. The 256-color capture shows banding worth measuring.
- Next handle timed animation, resizes and scoped cleanup, then test signal and failure paths.

## 05 · Animated presentation

- Added a single GIF pass on interactive stdout with explicit still and animation overrides. Each next frame is prepared during the preceding delay. Deadlines are monotonic, tiny delays clamp to 20 ms and a changed window triggers refitting before presentation.
- Added signal flags, cursor restoration on success and early return, scoped cleanup for the animation image identifier and graceful handling of a broken pipe. Normal completion leaves the last frame visible.
- Rust 1.88 and stable passed 22 tests. Cross-target checks passed for x86_64 Windows GNU and Apple Silicon macOS. All eight PTY groups passed in debug and after rebuilding release. The suite checks frame timing and pixels, resize, truncated second frame, and SIGINT, SIGTERM and SIGHUP during a 650-second delay. A premature run against the previous release binary failed, so the release check now explicitly follows a completed build.
- Next measure the independent baselines, including output semantics, before any performance and color refinements.

## 06 · Independent baseline

- Added three attributed CC0 photos with SHA-256 checks, a synthetic calibration chart, a standalone Python ANSI decoder and a Linux CLI benchmark. See [method and limitations](bench/README.md).
- The first scorer rejected CRLF, inverse video and a final row using default background. Examined the actual streams and added explicit handling for these cases, XTerm palette defaults and negative tests. Four independent scorer checks passed.
- Completed 68 configurations at 11 repetitions each. Across the three photos the mean of RGB half-block median times was 8.12 ms for silkcell, 27.99 ms for Chafa and 10.17 ms for Viu on this VM. Ideal block SSIM-Y averaged 0.784, 0.784 and 0.763. The indexed modes and Braille CPU cost leave room for improvement.
- Next evaluate perceptual palette choices, quality versus output costs and optimization candidates against this baseline. Preserve byte equivalence for optimizations that should not affect quality.

## 07 · Palette refinement

- Tried several channel and brightness weightings, including perceptual projections, then selected a three-candidate quadratic search and a mask reassignment step for indexed quadrants. Recorded the reason and tradeoffs in [tuning notes](bench/tuning.md).
- The brute-force oracle exposed a fractional threshold error on (165,49,124). Fixed the comparison, added the reproducer and verified every one of 16,777,216 RGB points against all 240 fixed palette entries in release mode. All ordinary tests and the PTY suite also passed.
- Next reduce the dominant decoded-image allocation for large PNG-to-text renders and measure it against the current binary. Keep a buffered path for cases requiring random access.

## 08 · Streaming ordinary PNGs

- The resampler now consumes scanlines, so the common PNG-to-character path no longer allocates the entire source raster. Buffered decoding remains available for interlacing, 16-bit conversion, EXIF, APNG and native graphics.
- Compared against the previous revision with [a reproducible A/B check](bench/compare_png.py). Twenty render pairs were byte-identical. Peak RSS fell from 67,968 KiB to 2,440 KiB for the 4096² RGBA stripe pattern. Small-image latency varied in both directions, as shown in [the measurements](bench/tuning.md).
- Stable and MSRV passed 25 standard tests. Five source color layouts, six destination shapes, a truncated PNG and fallback rewind are covered. PTY tests, Clippy and Windows/macOS checks passed.
- Next examine Braille work per cell, assess visible 256-color banding and run a separate black-box correctness and resource review.

## 09 · Symbol search performance

- Moved tile-independent Gray steps and variance factors to compile time. The per-pixel centered differences and integer bounds are documented in the implementation. Kept portable code after checking native CPU tuning.
- A direct reference loss agreed on 1,002 test cases. All 32 end-to-end comparisons were byte-identical. In 31 interleaved launches, 240-column Braille median wall time on Chelsea fell from 42.4 to 26.2 ms. [Full results](bench/tuning.md) include quad and other widths.
- All 26 standard Rust tests and Clippy passed. Next test indexed banding on real output, validate the wider compatibility matrix and review the CLI from outside the implementation.

## 10 · Indexed gradients

- Added optional serpentine error diffusion for 256-color text. It resets at each frame and does not carry error through transparent samples.
- [The experiment](bench/tuning.md) improved half-block pooled PSNR from 24.63 to 30.48 dB on the photos, while raw PSNR decreased and output nearly doubled. Left diffusion off by default. The command line rejects conflicting depth and Kitty options.
- The flat-tone, transparency, option and PTY assertions passed. Next use independent fixtures and terminal captures to check results beyond the internal test suite.

## 11 · Independent black-box review

- Added a Python oracle using dense overlap matrices, independent encoders and literal wire decoding. All six groups passed. The separate Linux robustness run tried 3,072 altered streams plus resource-limit and pipe-closure cases. No abnormal exits or timeouts.
- Found two issues with additional manual checks. SIGINT could remain blocked when a forced animation filled a pipe with no active reader. Raw PTYs received LF without the CR needed to align the next row. See [review record](docs/review.md).
- Publication remains gated. Next reproduce both in permanent PTY tests, fix the output path, rerun the complete suite and check the behavior on real emulators.

## 12 · Cancellation and raw terminal fixes

- Added failing regression tests before changing the terminal path. Added Unix write readiness checks for animation, short chunks and signal-aware exit status, plus line-ending selection from actual terminal attributes. No file status flags or terminal modes are modified.
- Debug and release passed ten PTY groups, including both stalled consumers. The release oracle and all 3,072 bounded input cases passed with unchanged rejection counts. Stable Clippy, Rust 1.88 and Windows/macOS target checks passed.
- Remaining work includes real emulator comparisons and demos, license notices, CI, release packaging and final gated publication.

## 13 · Real terminal sessions and demos

- Ran the three renderers through automatic selection in fresh Kitty, XTerm and tmux-inside-Kitty sessions. The first XTerm run revealed a missed truecolor hint. Added version-aware selection, regression checks for old XTerm and multiplexer fallback, then reran the nine-session matrix.
- All three silkcell sessions showed the photograph with following text below it. [Platform notes](docs/platforms.md) distinguish protocols from actual display and separate cross-checks from native tests.
- Added a private-display capture harness and inspected [native versus quad](docs/images/native.png) and [symbol modes](docs/images/symbols.png). Included only stripped demo captures and aggregate session records, with photo credit links.
- Next verify sustained GIF memory and timing, complete dependency and release-material auditing, add CI and rerun final measurements on the release candidate.

## 14 · Final benchmark and GIF retention

- Ran [the full 68-row matrix](bench/results/final.csv) with 31 shuffled timing rounds and five RSS measurements per case. The summary checks completeness, percentiles and quality fields. Kept the synthetic chart separate from the three photos.
- Added an original variable-delay test GIF and a timing/retention harness. All 40 frames arrived on seven runs of each backend. Schedules occasionally slipped under VM load, so the report includes the slowest span and worst p95 error. All 1,000 frames of a 500 MiB decoded sequence completed under a 96 MiB address-space ceiling with 3,184 KiB peak RSS.
- Next verify notices for the locked crates and Rust runtime, finalize bilingual documentation, CI and local acceptance. No external release has been created.

## 15 · Dependency review

- Generated third-party notices from all 46 locked registry entries, including package-specific extra notices, source-level copyrights, the JPEG attribution and fixed-revision license references for optional packages without standalone texts. Documented source and binary obligations in [distribution notes](docs/distribution.md).
- Verified the generator output and ran cargo-deny 0.22.3 for advisories, licenses and sources. These checks passed against RustSec revision 5cc074cad4ab8adfbef8aa64eab99e3a7acfb923. Linux links system libraries dynamically. A 32-bit Linux cross-target check also passed.
- Next add read-only CI, bilingual usage and build documentation, and verify source and Linux packages from the committed tree. The local deliverables must include the standard library notices for the exact compiler used.

## 16 · Usage and continuous integration

- Added [Chinese](README.md) and [English](README.en.md) guides, documented limits, examples, terminal behavior, measured tradeoffs and licensing. Checked local Markdown targets. Marked test media binary for cross-platform checkouts.
- Added a read-only GitHub Actions workflow with pinned action commits and hashes for the test wheels and cargo-deny. The jobs cover stable Rust on three operating systems, MSRV, PTYs, full palette verification, external oracles, fixture checksums and dependency review. actionlint 1.7.12 passed.
- The Linux workflow commands passed locally with a fresh CPython 3.12 environment from the pinned requirements. The hosted workflow has not run. The release builder will verify what actually lands in each archive.

## 17 · Offline release preparation

- Added versioned release notes and [a local package builder](tools/package.py) for the source snapshot, Linux GNU binary with notices, full Git bundle and SHA-256 manifest. The builder uses the committed tree and contains no remote publishing step.
- GitHub preflight reported contents and workflow write access without repository Administration write access. The [personal repository creation endpoint](https://docs.github.com/en/rest/repos/repos#create-a-repository-for-the-authenticated-user) requires Administration write for a GitHub App user token. Stopped remote publication before any mutation. No remote, public tag, issue or pull request was created.
- Local verification continues. Next rebuild from the archive, rerun the CLI tests on its unpacked executable, verify a fresh bundle clone and inspect the delivered file lists and checksums.

## 18 · Local acceptance and delivery

- Rebuilt the first distribution from an isolated Git archive. The unpacked executable passed the PTY and pixel oracles and bounded malformed input checks. Cloning the bundle recovered the expected revision. The source tree inventory, archive checksums, binary permissions, license texts and standard library notices were verified. The binary has no embedded workspace build paths.
- Ran the packaged CLI in fresh Kitty and XTerm windows, both to completion and with SIGINT. Confirmed motion, correct final images and cancellation behavior. Expanded [the review](docs/review.md) and the [research example](docs/research.md), including regressions for character-mode resize and the red/blue example. Eleven PTY groups and seven independent oracle groups pass.
- Local scope is complete. Run the offline builder on the desired commit to regenerate its versioned archives and SHA256SUMS. The remote publish gate remains closed because the authenticated GitHub App lacks Administration write. No existing repository was modified. No hosted CI, public repository or Release URL is claimed.
