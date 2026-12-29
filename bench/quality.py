"""Independent ANSI-to-raster decoder and numeric reference, with no renderer imports."""

import re

import numpy as np
from PIL import Image


# Geometry defined explicitly, independent of silkcell's bit ordering.
BLOCKS = {
    " ": "0000", "█": "1111", "▀": "1100", "▄": "0011", "▌": "1010", "▐": "0101",
    "▗": "0001", "▖": "0010", "▝": "0100", "▘": "1000", "▟": "0111", "▙": "1011",
    "▜": "1101", "▛": "1110", "▚": "1001", "▞": "0110",
}
CSI = re.compile(r"\x1b\[([?;0-9]*)([A-Za-z])")
LEVELS = (0, 95, 135, 175, 215, 255)


def palette(code):
    if 232 <= code <= 255:
        return (8 + 10 * (code - 232),) * 3
    if 16 <= code <= 231:
        q, b = divmod(code - 16, 6)
        r, g = divmod(q, 6)
        return LEVELS[r], LEVELS[g], LEVELS[b]
    if 0 <= code < 16:
        # XTerm 398 default X resources for any theme-dependent indices.
        return [
            (0, 0, 0), (205, 0, 0), (0, 205, 0), (205, 205, 0),
            (0, 0, 238), (205, 0, 205), (0, 205, 205), (229, 229, 229),
            (127, 127, 127), (255, 0, 0), (0, 255, 0), (255, 255, 0),
            (92, 92, 255), (255, 0, 255), (0, 255, 255), (255, 255, 255),
        ][code]
    raise ValueError(f"invalid palette index {code}")


def cells(data, cols, rows, depth):
    """Reject unexpected escapes, missing foregrounds, colors or implicit padding."""
    text = data.decode("utf8").replace("\r\n", "\n")
    fg, bg, reverse = None, (0, 0, 0), False
    y = x = i = 0
    raster = np.zeros((rows * 2, cols * 2, 3), dtype=np.uint8)
    while i < len(text):
        ch = text[i]
        if ch == "\x1b":
            match = CSI.match(text, i)
            if not match:
                raise ValueError(f"unknown escape at byte {i}")
            seq, cmd = match.groups()
            i = match.end()
            if seq == "?25" and cmd in "hl":
                continue
            if cmd != "m":
                raise ValueError(f"unexpected control {seq}{cmd}")
            values = iter(int(n or "0") for n in seq.split(";"))
            for k in values:
                if k == 0:
                    fg, bg, reverse = None, (0, 0, 0), False
                    continue
                if k in (7, 27):
                    reverse = k == 7
                    continue
                if k == 49:
                    bg = (0, 0, 0)
                    continue
                if k == 39:
                    fg = None
                    continue
                if k not in (38, 48):
                    raise ValueError(f"unsupported SGR {k}")
                fmt = next(values)
                if fmt == 2 and depth == "rgb":
                    color = (next(values), next(values), next(values))
                elif fmt == 5 and depth == "256":
                    color = palette(next(values))
                else:
                    raise ValueError(f"expected {depth}, received SGR format {fmt}")
                if k == 38:
                    fg = color
                else:
                    bg = color
            continue
        i += 1
        if ch == "\n":
            if x != cols:
                raise ValueError(f"line {y} has {x} cells, expected {cols}")
            x = 0
            y += 1
            continue
        if ch not in BLOCKS or x >= cols or y >= rows:
            raise ValueError(f"unexpected {ch!r} at ({x},{y})")
        for j, paint in enumerate(BLOCKS[ch]):
            color = fg if (paint == "1") != reverse else bg
            if color is None:
                raise ValueError(f"unpainted sample at ({x},{y})")
            raster[y * 2 + j // 2, x * 2 + j % 2] = color
        x += 1
    if (y, x) not in ((rows, 0), (rows - 1, cols)):
        raise ValueError(f"short output, ended at ({x},{y})")
    return raster


def linear(rgb):
    c = np.asarray(rgb, dtype=np.float64) / 255
    return np.where(c <= .04045, c / 12.92, ((c + .055) / 1.055) ** 2.4)


def area(values, length):
    """Evaluate the integral of piecewise-constant pixels at each boundary."""
    n = len(values)
    ends = np.linspace(0, n, length + 1)
    whole = np.minimum(ends.astype(int), n - 1)
    integral = np.empty((n + 1, *values.shape[1:]), np.float64)
    integral[0] = 0
    np.cumsum(values, axis=0, out=integral[1:])
    at = integral[whole] + (ends - whole)[:, None, None] * values[whole]
    return np.diff(at, axis=0) * (length / n)


def reference(path, cols, rows):
    with Image.open(path) as image:
        src = linear(image.convert("RGB"))
    # Four by eight square reference pixels per character.
    smaller = area(area(src, rows * 8).swapaxes(0, 1), cols * 4).swapaxes(0, 1)
    return 255 * np.where(smaller <= .0031308, 12.92 * smaller,
                          1.055 * np.maximum(0, smaller) ** (1 / 2.4) - .055)


def luma_blocks(image):
    y = image @ [.2126, .7152, .0722]
    h, w = y.shape
    return y.reshape(h // 8, 8, w // 8, 8).transpose(0, 2, 1, 3).reshape(-1, 64)


def metrics(ref, data, cols, rows, depth):
    raster = cells(data, cols, rows, depth)
    rendered = raster.repeat(4, axis=0).repeat(2, axis=1).astype(np.float64)
    mse = np.mean((rendered - ref) ** 2)
    psnr = 10 * np.log10(255**2 / max(mse, 1e-14))
    a, b = luma_blocks(ref), luma_blocks(rendered)
    x, y = a.mean(1), b.mean(1)
    c1, c2 = (.01 * 255)**2, (.03 * 255)**2
    cov = (a * b).mean(1) - x * y
    ssim = ((2 * x * y + c1) * (2 * cov + c2)
            / ((x*x + y*y + c1) * (a.var(1) + b.var(1) + c2)))
    return round(float(psnr), 3), round(float(ssim.mean()), 5)
