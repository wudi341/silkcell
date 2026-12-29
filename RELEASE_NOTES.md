# silkcell v0.1.0

A single-image Rust CLI with three Unicode renderers and direct Kitty graphics.

- Decode PNG, JPEG, GIF, WebP and BMP by content. Read a file or stdin.
- Fit a window using the physical cell aspect ratio. Filter premultiplied linear color and optionally select a matte.
- Choose half blocks, quadrants or Braille. Use truecolor, the fixed xterm palette, optional error diffusion or plain Unicode.
- Stream ordinary PNG scanlines and composite GIF patches without retaining the animation. Play one pass with Ctrl+C cancellation.
- Use a conservative protocol fallback for unknown terminals, multiplexers and redirected output.

## Installation

From the source archive, install with Rust 1.88+ and `cargo install --locked --path .`. For Linux x86-64 GNU, unpack the matching binary archive and run `./silkcell --help`. Verify archive digests with `sha256sum -c SHA256SUMS` from the download directory.

```sh
silkcell image.png
silkcell -m quad -w 96 photo.jpg
silkcell -c 256 --dither gradient.png
silkcell --still animation.gif
```

## Boundaries

Only GIF animation is played. The terminal must support UTF-8 and the selected glyphs. Capability hints can be wrong, and text rendering approximates partial transparency against a matte. The supplied Linux executable was tested on Debian 13. Use a source build on other systems.

Original code is MIT. Keep the license and accompanying third-party notices with redistributions. This is an independent project. Chafa and Viu are external benchmark programs only.
