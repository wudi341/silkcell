"""Variable-delay GIF timing and bounded-memory playback on Linux."""

import argparse
from io import BytesIO
import os
from pathlib import Path
import resource
import shutil
import statistics
import subprocess
import tempfile
import time

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "target/release/silkcell"
WAVES = ROOT / "bench/images/waves.gif"
DELAYS = [40, 40, 50, 60, 70, 80, 70, 60, 50, 40] * 4


def indexed_frame(indices, palette, delay):
    """Encode a full rectangle with an explicit palette and no loop extension."""
    image = Image.fromarray(indices.astype(np.uint8))
    image.putpalette(palette)
    stream = BytesIO()
    image.save(stream, format="GIF", optimize=False, duration=delay, disposal=1)
    encoded = stream.getvalue()
    assert encoded[:6] == b"GIF89a" and encoded[-1] == 0x3b
    end = 13 + 3 * (2 << (encoded[10] & 7))
    assert encoded[end:end+2] == b"\x21\xf9"
    return encoded[:end], encoded[end:-1]


def generate(path):
    """Original smooth wave test pattern. Use --generate to refresh the fixture."""
    colors = np.array([[11, 18, 35], [23, 49, 81], [22, 154, 178], [106, 244, 213],
                       [252, 226, 142], [251, 116, 74], [119, 52, 120], [27, 24, 64]])
    levels = np.linspace(0, len(colors)-1, 256)
    palette = np.stack([np.interp(levels, np.arange(len(colors)), channel)
                        for channel in colors.T], axis=1).astype(np.uint8).tobytes()
    y, x = np.mgrid[0:72, 0:144]
    x, y = x/144, y/72
    phase = 0
    prefix = None
    with path.open("wb") as out:
        for delay in DELAYS:
            angle = phase * 2*np.pi / sum(DELAYS)
            center = .52 + .14*np.sin(2*np.pi*x+angle) + .09*np.sin(5*np.pi*x-angle)
            samples = ((y-center)*1.6 + .38 + .06*np.cos(6*np.pi*y-angle)).clip(0, 1)
            header, frame = indexed_frame(np.round(samples*255), palette, delay)
            if prefix is None:
                prefix = header
                out.write(prefix)
            assert header == prefix
            out.write(frame)
            phase += delay
        out.write(b";")


def timing(mode):
    args = [BIN, "--animate", "-w72", "--cell-ratio", "1/2", "-m", mode]
    if mode == "half":
        args += ["-c", "truecolor"]
    args.append(WAVES)
    arrivals = []
    pending = bytearray()
    rows = 0
    marker = b"q=2,m=0;" if mode == "kitty" else b"\x1b[0m"
    with subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                          env={**os.environ, "LINES": "36"}) as process:
        while part := os.read(process.stdout.fileno(), 65536):
            at = time.monotonic()
            pending.extend(part)
            blocks = pending.split(marker)
            pending = blocks.pop()[-(len(marker)-1):]
            for _ in blocks:
                rows += 1
                if mode == "kitty" or rows % 18 == 0:
                    arrivals.append(at)
        if process.wait(timeout=5):
            raise RuntimeError(process.stderr.read()[:300])
    assert len(arrivals) == len(DELAYS), len(arrivals)
    intervals = np.diff(arrivals)*1000
    errors = np.abs(intervals - np.array(DELAYS[:-1]))
    print(mode, len(arrivals), "frames, planned span ms", sum(DELAYS[:-1]),
          "measured", round(intervals.sum(), 2), "median interval error",
          round(statistics.median(errors), 2), "p95", round(np.percentile(errors, 95), 2))


def stress(directory):
    # At four decoded bytes per pixel, retaining 1,000 frames would require 500 MiB.
    pattern = np.zeros((256, 512), dtype=np.uint8)
    pattern[12:244, 29:310] = 1
    palette = bytes([23, 34, 50, 88, 222, 181]) + bytes(762)
    header, a = indexed_frame(pattern, palette, 20)
    other, b = indexed_frame(1 - pattern, palette, 20)
    assert header == other
    path = directory / "long.gif"
    path.write_bytes(header + (a+b)*500 + b";")

    def bounded():
        limit = 96 << 20
        resource.setrlimit(resource.RLIMIT_AS, (limit, limit))

    proc = subprocess.run([shutil.which("time"), "-f", "%M", BIN, "-w16", "-mhalf",
                           "--cell-ratio", "1/2", "-ctruecolor", "--animate", path],
                          env={**os.environ, "LINES": "12"}, capture_output=True,
                          timeout=80, preexec_fn=bounded, check=True)
    frames, extra = divmod(proc.stdout.count(b"\x1b[0m"), 4)
    assert frames == 1000 and extra == 0
    print("long GIF", frames, "frames, peak KiB", int(proc.stderr))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--generate", action="store_true")
    parser.add_argument("--stress", action="store_true")
    args = parser.parse_args()
    if args.generate:
        generate(WAVES)
    with Image.open(WAVES) as gif:
        assert gif.n_frames == len(DELAYS)
        for i, delay in enumerate(DELAYS):
            gif.seek(i)
            assert gif.info["duration"] == delay
    timing("half")
    timing("kitty")
    if args.stress:
        with tempfile.TemporaryDirectory() as tmp:
            stress(Path(tmp))
