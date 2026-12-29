# Distribution and notices

## Original work and test data

[MIT](../LICENSE) covers the original application, tests, scripts, generated calibration data and documentation. Retain the copyright and permission notice when distributing copies or substantial portions. The photos of Chelsea, Coffee and Falcon 9 are [CC0 with credits and source links](../bench/images/README.md). The two demonstration captures contain renderings of Chelsea and Coffee. No font files are included.

Chafa and Viu are external programs used only for comparison. No implementation, glyph tables, linked objects or executables from either are included. See [the research and LGPL analysis](research.md).

## Crate inventory

[THIRD-PARTY-NOTICES.txt](../THIRD-PARTY-NOTICES.txt) includes terms and acknowledgments for all 46 registry entries in Cargo.lock. The x86-64 Linux normal/build graph includes 31 of those entries. The inventory deliberately includes optional and platform-only packages so that reviewing the lockfile does not depend on a single target.

- Selected the [MIT](https://spdx.org/licenses/MIT.html) alternative where offered, [BSD-3-Clause](https://spdx.org/licenses/BSD-3-Clause.html) for moxcms and pxfm, and [Zlib](https://spdx.org/licenses/Zlib.html) for the optional zlib-rs entry. Other alternatives offered by their authors remain available.
- Included additional copyright lines, the cfg_aliases notices, and the license notes from rustix and linux-raw-sys. The image crate's JPEG encoder has an [IJG](https://spdx.org/licenses/IJG.html) notice. This software is based in part on the work of the Independent JPEG Group.
- Four indirect objc2-family lock entries point to a monorepo license document. Their crates.io archives lack standalone license text. The inventory links to the respective commit and includes the MIT terms referenced there. These are inactive on the Linux build. The project does not redistribute Apple SDKs or crate sources.
- The Rust toolchain is separate. The Linux archive includes the compiler's standard-library copyright inventory and accompanying license texts. See [Rust's copyright policy](https://github.com/rust-lang/rust/blob/main/COPYRIGHT). System libc, libm, the dynamic loader and libgcc_s are dynamically resolved on the test host, not shipped in the archive.

## Rechecking

Use Python 3.11+ and cargo-deny. From the repository root run the following commands.

```sh
cargo fetch --locked
python3 tools/notices.py --check
cargo deny --locked check advisories licenses sources
cargo tree --locked --edges normal,build
```

The [generator](../tools/notices.py) reads Cargo metadata and local registry files offline. It checks for missing packages and unknown license combinations. Regenerate with `python3 tools/notices.py` after reviewing changes to dependencies, notices, bundled materials and target-specific packages. A successful registry-license check alone cannot detect every file-level notice.

For a binary distribution keep LICENSE, THIRD-PARTY-NOTICES.txt and the matching toolchain notices together with the executable. If adding vendored sources, review their separate source redistribution conditions first.
