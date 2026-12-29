"""Regression suite for malformed input, resource limits and downstream closure.

Linux, Python 3.10+. Keep fixture sizes and the output grid small.
"""

import os
from pathlib import Path
import random
import resource
import struct
import subprocess
import sys
import tempfile

import numpy as np

from oracle import BIN, ENV, adam7, chunk, image_bytes, partial_gif


def limits():
    resource.setrlimit(resource.RLIMIT_AS, (512 << 20, 512 << 20))
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))


def render(data, must_fail=False):
    result = subprocess.run([BIN, "--still", "-w12", "-H8", "-mquad", "-"],
                            input=data, capture_output=True, env=ENV, timeout=4,
                            preexec_fn=limits)
    if (result.returncode not in (0, 1) or (must_fail and result.returncode != 1)
            or (result.returncode and result.stdout) or len(result.stdout) > 4096
            or (result.returncode == 0 and result.stderr)
            or any(s in result.stderr for s in [b"panic", b"\x1b", b"stack overflow"])):
        raise AssertionError((result.returncode, len(data), result.stderr[:256]))
    return result.returncode


def invalid():
    yield b""
    yield b"not an image"
    yield b"GIF89a\xff\xff\xff\xff" + partial_gif()[10:]
    for w, h in [(0, 8), (32769, 1), (1, 32769), (8192, 8192), (2**31-1, 8)]:
        yield (b"\x89PNG\r\n\x1a\n"
               + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
               + chunk(b"IDAT", b"") + chunk(b"IEND", b""))


def test_pipe():
    path = Path(__file__).resolve().parents[1] / "bench/images/coffee.png"
    for mode in ["half", "kitty"]:
        with subprocess.Popen([BIN, "-w", "256", "-m", mode, path],
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=ENV) as process:
            try:
                process.stdout.close()
                assert process.wait(timeout=6) == 0
                assert not process.stderr.read()
            finally:
                if process.poll() is None:
                    process.kill()


def main():
    if not sys.platform.startswith("linux"):
        raise SystemExit("run this resource-limited check on Linux")
    for data in invalid():
        render(data, must_fail=True)
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "oversize"
        with path.open("wb") as f:
            f.truncate((128 << 20) + 1)
        res = subprocess.run([BIN, path], capture_output=True, timeout=4)
        assert res.returncode == 1 and not res.stdout and b"128 MiB" in res.stderr

    test_pipe()
    rgb = np.random.default_rng(840).integers(0, 256, (19, 27, 3), dtype=np.uint8)
    samples = [("gif", partial_gif()), ("adam7", adam7(rgb))]
    for fmt in ("PNG", "JPEG", "WEBP", "BMP"):
        samples.append((fmt, image_bytes(rgb, fmt)))
    mutations = int(os.environ.get("SILKCELL_CASES", "64"))
    rng = random.Random(561)
    for fmt, original in samples:
        assert render(original) == 0
        rejected = 0
        for i in range(mutations):
            data = bytearray(original)
            if i % 3 == 0:
                data = data[:rng.randrange(1, len(data))]
            elif i % 3 == 1:
                at = rng.randrange(2, len(data))
                del data[at:at+rng.randrange(1, 8)]
            else:
                for _ in range(1 + i % 4):
                    data[rng.randrange(len(data))] ^= 1 << rng.randrange(8)
            try:
                rejected += render(data)
            except Exception as error:
                raise AssertionError(f"{fmt} case {i}") from error
        print(f"{fmt} checked {mutations} streams, {rejected} rejected")


if __name__ == "__main__":
    main()
