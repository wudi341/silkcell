# Release review

## Independent checks of the executable

Review target `c8c1891`. The Python tests use complete process invocations and external formats. They neither import Rust implementation code nor call the comparison renderers. This is an automated second implementation of the checks, not a certification by a third party.

| Check | Evidence | Result at review |
|---|---|---|
| Sampling | [Matrix reference](../tests/oracle.py) constructs dense overlap and interpolation matrices, composites before filtering, then parses UTF-8 and SGR | Within one encoded channel step |
| Decoder and orientation | Lossless PNG, Adam7, RGB and RGBA, BMP and WebP. Eight JPEG and PNG EXIF orientations. Independent Kitty packet reassembly | Passed with a five-step allowance for JPEG |
| Animation | Four hand-built GIF patches using transparency and both restore operations. Real PTY timing, resize and interruption | Composited RGBA frames and exit behavior matched |
| Untrusted data | [Bounded process tests](../tests/robustness.py) with invalid dimensions, oversize file, binary edits and truncations | No panic, unexpected status, timeout or control bytes in diagnostics in 3,072 altered streams |
| Downstream closure | Close a character or Kitty pipe at launch | Clean exit |
| Output backpressure | Stop consuming an animated 512-column pipe while keeping it open. Send SIGINT after the first bytes | Process waited until the reader closed |
| Raw terminal | Turn off line discipline processing on the slave PTY, then inspect output | Row separators lacked carriage returns |

The malformed-input run used 512 cases each for GIF, Adam7 PNG, ordinary PNG, JPEG, WebP and BMP. Counts rejected respectively were 180, 510, 512, 223, 188 and 348. A changed stream can still be a valid image. The criterion was orderly completion or rejection within the bounds, with no partial first frame on failure. Each child ran under a 512 MiB virtual address-space ceiling. This is a regression check, not a guarantee for arbitrary untrusted files.

## Review actions

Backpressure and raw terminals need regression tests and changes to the presentation layer before release. When a consumer no longer accepts bytes, an application cannot guarantee terminal restoration through that stream. The measurable goal is bounded cancellation and best-effort cleanup, without changing the caller's file status flags.

## Fix verification

Both issues were reproduced on the release executable before the fix. The new [Unix tests](../tests/terminal.py) first failed with a 1.5 s timeout and zero of five expected CRLF pairs.

- The Unix animation writer polls for writable output, writes bounded chunks and respects a pending stop signal when no further progress is possible. Tests leave both a pipe and a PTY open without consuming their output. Both now exit with 130 on SIGINT. Writable streams still receive the normal reset and scoped Kitty deletion.
- Character mode checks stdout's line discipline without changing it. It sends CRLF for raw terminals and LF for normal Unix terminal translation or redirected files. All five raw lines now start in the intended column.
- The post-fix release executable passed all ten PTY groups, the six pixel/format groups and the same 3,072-case Linux run. No rejection counts changed.
