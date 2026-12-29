"""Black-box differential tests. Only the compiled CLI and the wire format are used."""

import base64
from io import BytesIO
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile
import unittest
import zlib

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "bench"))
from quality import cells  # noqa: E402


BIN = Path(sys.argv.pop(1) if len(sys.argv) > 1 else ROOT / "target/release/silkcell").resolve()
ENV = {k: v for k, v in os.environ.items()
       if k not in ("TERM", "NO_COLOR", "COLORTERM", "COLUMNS", "LINES", "KITTY_WINDOW_ID")}
ENV.update(TERM="xterm-256color", COLORTERM="truecolor")


def cli(data, *args):
    proc = subprocess.run([BIN, *map(str, args), "-"], input=data, env=ENV,
                          capture_output=True, timeout=6, check=False)
    if proc.returncode or proc.stderr:
        raise AssertionError(f"exit {proc.returncode} {proc.stderr[:160]!r} for {args}")
    return proc.stdout


def image_bytes(array, fmt="PNG", **settings):
    """Encode mathematical test vectors in memory."""
    stream = BytesIO()
    Image.fromarray(array).save(stream, format=fmt, **settings)
    return stream.getvalue()


def chunk(tag, data):
    return (struct.pack(">I", len(data)) + tag + data
            + struct.pack(">I", zlib.crc32(tag + data)))


def adam7(rgb):
    h, w, _ = rgb.shape
    data = bytearray()
    for x, y, dx, dy in ((0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4),
                         (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)):
        for row in rgb[y::dy, x::dx]:
            if row.size:
                data.extend(b"\0" + row.tobytes())
    return (b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 1))
            + chunk(b"IDAT", zlib.compress(data)) + chunk(b"IEND", b""))


def unpack_kitty(wire):
    frames = []
    fields = None
    payload = bytearray()
    for header, encoded in re.findall(rb"\x1b_G([^;]*);([A-Za-z0-9+/=]+)\x1b\\", wire):
        packet = dict(item.split("=") for item in header.decode().split(","))
        if packet.get("q") != "2" or len(encoded) > 4096:
            raise AssertionError("expected quiet direct transfer, chunks <=4096")
        if fields is None:
            fields = packet
            if fields.get("a") != "T" or fields.get("t") != "d":
                raise AssertionError("not transmit and display")
        elif set(packet) != {"q", "m"}:
            raise AssertionError("unexpected continuation keys")
        payload.extend(base64.b64decode(encoded, validate=True))
        if packet["m"] == "0":
            h, w, depth = (int(fields[key]) for key in ("v", "s", "f"))
            if depth not in (24, 32):
                raise AssertionError("unexpected sample layout")
            frames.append(np.frombuffer(bytes(payload), np.uint8).reshape(h, w, depth // 8))
            fields = None
            payload.clear()
        elif packet["m"] != "1" or len(encoded) % 4:
            raise AssertionError("invalid continuation")
    if fields is not None or not frames:
        raise AssertionError("incomplete transfer")
    return frames


def coefficients(n, m):
    """Dense matrix oracle, using interval intersection or triangular basis."""
    j = np.arange(n)[None, :]
    t = np.arange(m)[:, None]
    if n < m:
        location = np.clip((t + .5) * n / m - .5, 0, n - 1)
        return np.maximum(0, 1 - np.abs(j - location))
    return np.maximum(0, np.minimum((t + 1)*n/m, j+1) - np.maximum(t*n/m, j)) * m / n


def linear(values):
    x = np.asarray(values) / 255.
    return np.where(x <= .04045, x / 12.92, ((x + .055) / 1.055) ** 2.4)


def encode(values):
    return np.rint(255 * np.where(values <= .0031308, 12.92 * values,
                                  1.055 * np.maximum(values, 0)**(1/2.4) - .055))


def scale(rgb, cols, rows, matte):
    h, w, _ = rgb.shape
    alpha = rgb[..., 3:] / 255.
    src = linear(rgb[..., :3]) * alpha + linear(matte) * (1 - alpha)
    a = coefficients(h, rows*2)
    b = coefficients(w, cols)
    return encode(np.einsum("yxk,vy,ux->vuk", src, a, b, optimize=True))


def partial_gif():
    """Four independent 1×1 patches on a transparent 3×2 logical screen."""
    data = bytearray(b"GIF89a\x03\0\x02\0\x81\0\0" + bytes.fromhex("000000 ff0000 00ff00 0000ff"))
    for x, y, index, disposal in [(1, 1, 1, 1), (1, 1, 2, 3), (2, 0, 3, 2), (0, 0, 0, 1)]:
        data += b"\x21\xf9\x04" + bytes([disposal * 4 + 1, 2, 0, 0, 0])
        data += b"\x2c" + struct.pack("<HHHHB", x, y, 1, 1, 0)
        data += b"\x02\x02" + struct.pack("<H", 4 | (index << 3) | (5 << 6)) + b"\0"
    return bytes(data + b"\x3b")


class Oracle(unittest.TestCase):
    def test_lossless_and_multichunk(self):
        rng = np.random.default_rng(7419)
        for dim in [(9, 8), (32, 32), (101, 73)]:
            rgb = rng.integers(0, 256, (*dim, 3), dtype=np.uint8)
            for data in [image_bytes(rgb), adam7(rgb), image_bytes(rgb, "BMP"),
                         image_bytes(rgb, "WEBP", lossless=True)]:
                frame, = unpack_kitty(cli(data, "-mkitty", "-w160"))
                np.testing.assert_array_equal(frame[..., :3], rgb)
            rgba = rng.integers(0, 256, (*dim, 4), dtype=np.uint8)
            frame, = unpack_kitty(cli(image_bytes(rgba), "-mkitty", "-w160"))
            np.testing.assert_array_equal(frame, rgba)

    def test_exif_mirrors_and_rotations(self):
        h, w = 15, 22
        y, x = np.mgrid[:h, :w]
        rgb = np.stack([x * 9, y * 13, 32 + y + x], axis=-1).astype("uint8")
        for code, expected in enumerate([
            rgb, rgb[:, ::-1], rgb[::-1, ::-1], rgb[::-1], rgb.transpose(1, 0, 2),
            np.rot90(rgb, -1), rgb.transpose(1, 0, 2)[::-1, ::-1], np.rot90(rgb),
        ], start=1):
            exif = Image.Exif()
            exif[274] = code
            for fmt, limit in (("PNG", 0), ("JPEG", 5)):
                data = image_bytes(rgb, fmt, exif=exif, quality=100, subsampling=0)
                actual, = unpack_kitty(cli(data, "-mkitty"))
                np.testing.assert_allclose(actual[..., :3], expected, atol=limit)
                h2, w2 = expected.shape[:2]
                if h2 % 2 == 0:
                    wire = cli(data, "-mhalf", "-w", w2, "-ctruecolor")
                    raster = cells(wire, w2, h2//2, "rgb")[:, ::2]
                    np.testing.assert_allclose(raster, expected, atol=limit)

    def test_dense_matrix_against_half_blocks(self):
        rng = np.random.default_rng(941)
        cases = [(1, 1, 9, 12), (31, 13, 2, 1), (7, 16, 17, 3), (13, 7, 4, 9),
                 (1, 52, 2, 15), (65, 7, 21, 2)]
        for _ in range(36):
            w, h, c = map(int, rng.integers(1, 53, 3))
            cases.append((w, h, c, max(1, round(c*h/w*.5))))
        for w, h, cols, rows in cases:
            ratio = rows*w/(cols*h)
            if not .05 <= ratio <= 10:
                continue
            pixels = rng.integers(0, 256, (h, w, 4), dtype=np.uint8)
            matte = [25, 84, 161]
            data = image_bytes(pixels)
            actual = cli(data, "-mhalf", "-ctruecolor", "-w", cols, "-H", rows,
                         "--cell-ratio", ratio, "--background", "1954a1")
            raster = cells(actual, cols, rows, "rgb")[:, ::2]
            np.testing.assert_allclose(raster, scale(pixels, cols, rows, matte), atol=1.0,
                                       err_msg=str((w, h, cols, rows)))

    def test_red_blue_checker_example(self):
        red, blue = [255, 0, 0], [0, 0, 255]
        pixels = np.array([[red, blue], [blue, red]], dtype="uint8")
        data = image_bytes(pixels)
        for mode, expected in (("half", np.full((2, 2, 3), [188, 0, 188])), ("quad", pixels)):
            wire = cli(data, "-w1", "-H1", "--cell-ratio", "1", "-m", mode, "-ctruecolor")
            np.testing.assert_equal(cells(wire, 1, 1, "rgb"), expected)

    def test_partial_gif(self):
        actual = unpack_kitty(cli(partial_gif(), "--animate", "-mkitty"))
        self.assertEqual(len(actual), 4)
        expected = np.zeros((2, 3, 4), dtype=np.uint8)
        expected[1, 1] = [255, 0, 0, 255]
        np.testing.assert_equal(actual[0], expected)
        np.testing.assert_equal(actual[3], expected)
        expected[0, 2] = [0, 0, 255, 255]
        np.testing.assert_equal(actual[2], expected)
        expected[0, 2] = [0, 0, 0, 0]
        expected[1, 1] = [0, 255, 0, 255]
        np.testing.assert_equal(actual[1], expected)

    def test_transparent_halves_and_matte(self):
        data = image_bytes(np.array([[[50, 90, 30, 0], [2, 4, 6, 255]],
                                     [[30, 40, 45, 255], [255, 255, 255, 0]]], dtype="uint8"))
        actual = cli(data, "-mhalf", "-w2", "-ctruecolor")
        self.assertEqual(actual.decode(), "\x1b[38;2;30;40;45m▄\x1b[38;2;2;4;6m▀\x1b[0m\n")
        matte, = unpack_kitty(cli(data, "-mkitty", "--background", "04a328"))
        np.testing.assert_equal(matte[0, 0], [4, 163, 40, 255])

    def test_diagnostics_and_paths(self):
        for args in [[], ["--bad\x1b[2J"], ["--width", "0", "-"], ["--height", "4294967296", "-"],
                     ["--cell-ratio", "inf", "-"], ["--background", "💡00", "-"],
                     ["--animate", "--still", "-"], ["--mode", "kitty", "--color", "256", "-"]]:
            res = subprocess.run([BIN, *args], input=b"", capture_output=True, timeout=4)
            self.assertEqual(res.returncode, 1, args)
            self.assertEqual(res.stdout, b"")
            self.assertNotIn(b"\x1b", res.stderr)
        with tempfile.TemporaryDirectory() as directory:
            image = Path(directory) / "-not an option"
            data = image_bytes(np.zeros((2, 3, 3), dtype=np.uint8))
            image.write_bytes(data)
            wire = subprocess.check_output([BIN, "--", image.name], env=ENV, cwd=directory)
            self.assertEqual(wire, cli(data))


if __name__ == "__main__":
    unittest.main()
