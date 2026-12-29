# Release review

## Independent checks of the executable

Review target `c8c1891`. The Python tests use complete process invocations and external formats. They neither import Rust implementation code nor call the comparison renderers. The review used an independent automated oracle. No outside human certification is claimed.

| Check | Evidence | Result at review |
|---|---|---|
| Sampling | [Matrix reference](../tests/oracle.py) constructs dense overlap and interpolation matrices, composites before filtering, then parses UTF-8 and SGR | Within one encoded channel step |
| Decoder and orientation | Lossless PNG, Adam7, RGB and RGBA, BMP and WebP. Eight JPEG and PNG EXIF orientations. Independent Kitty packet reassembly | Passed with a five-step allowance for JPEG |
| Animation | Four hand-built GIF patches using transparency and both restore operations. Real PTY timing, resize and interruption | Composited RGBA frames and exit behavior matched |
| Untrusted data | [Bounded process tests](../tests/robustness.py) with invalid dimensions, oversize file, binary edits and truncations | No panic, unexpected status, timeout or control bytes in diagnostics in 3,072 altered streams |
| Downstream closure | Close a character or Kitty pipe at launch | Clean exit |
| Output backpressure | Stop consuming an animated 512-column pipe while keeping it open. Send SIGINT after the first bytes | Process waited until the reader closed |
| Raw terminal | Turn off line discipline processing on the slave PTY, then inspect output | Row separators lacked carriage returns |

The malformed-input run used 512 cases each for GIF, Adam7 PNG, ordinary PNG, JPEG, WebP and BMP. Counts rejected respectively were 180, 510, 512, 223, 188 and 348. A changed stream can still be a valid image. The criterion was orderly completion or rejection within the bounds, with no partial first frame on failure. Each child ran under a 512 MiB virtual address-space ceiling. These regressions cover the selected cases. Decoder limits and allocator overhead still vary by file.

## Review actions

Backpressure and raw terminals need regression tests and changes to the presentation layer before release. When a consumer no longer accepts bytes, an application cannot guarantee terminal restoration through that stream. The measurable goal is bounded cancellation and best-effort cleanup, without changing the caller's file status flags.

## Fix verification

Both issues were reproduced on the release executable before the fix. The new [Unix tests](../tests/terminal.py) first failed with a 1.5 s timeout and zero of five expected CRLF pairs.

- The Unix animation writer polls for writable output, writes bounded chunks and respects a pending stop signal when no further progress is possible. Tests leave both a pipe and a PTY open without consuming their output. Both now exit with 130 on SIGINT. Writable streams still receive the normal reset and scoped Kitty deletion.
- Character mode checks stdout's line discipline without changing it. It sends CRLF for raw terminals and LF for normal Unix terminal translation or redirected files. All five raw lines now start in the intended column.
- The post-fix release executable passed all ten PTY groups, the six pixel/format groups and the same 3,072-case Linux run. No rejection counts changed.

## Packaged executable

The GNU/Linux archive was unpacked and its executable was used without the build directory on PATH. An additional checkerboard oracle reproduces the [red and blue example](research.md). A second resize test shrinks a character animation from a 16×8 grid to 8×4 and checks the erase extent and final cursor reset. The revised totals are seven independent pixel and CLI tests and eleven PTY tests.

The extracted binary also ran [waves.gif](../bench/images/waves.gif) in four fresh, 100×32 Xvfb-hosted windows. Two captures during each run were compared at the same screen coordinates. More than 70% of the central sample changed by over ten levels in at least one RGB channel. The following results were checked on the screen after the process exited.

| Terminal | Normal completion | SIGINT during playback |
|---|---|---|
| Kitty 0.41.1 | Last picture and subsequent text visible, exit 0 | Animation placement removed, subsequent text visible, exit 130 |
| XTerm 398 | Last block frame and subsequent text visible, exit 0 | Last painted cells retained, subsequent text visible, exit 130 |

The distribution test compares the source tar inventory to the Git tree, builds offline from extracted sources, verifies packaged license files, clones the local bundle and runs the CLI tests on the unpacked executable. A Git history scan uses redacted output. Hosted CI and remote publication are separate operations.
