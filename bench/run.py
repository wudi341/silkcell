"""Collect end-to-end, warm-cache CLI results on Linux. Run from the project root."""

import argparse
import csv
import hashlib
import os
from pathlib import Path
import random
import shutil
from statistics import median
import struct
import subprocess
import sys
import tempfile
import time
import zlib

import numpy as np

from quality import metrics, reference

IMAGES = Path(__file__).resolve().parent / "images"
COLS, ROWS = 96, 32


def chart(path):
    """Deterministic slopes, quantization boundaries, fine detail and hard edges."""
    x = np.arange(1920, dtype=np.uint32)[None, :]
    y = np.arange(1280, dtype=np.uint32)[:, None]
    r = x * 255 // 1919 + 0 * y
    g = y * 255 // 1279 + 0 * x
    b = np.where(y < 640, (x + y) * 255 // 2558, 255 * ((x // 7 + y // 13) % 2))
    rgb = np.stack((r, g, b), axis=2).astype(np.uint8)
    rgb[:160, :, :] = r[:160, :, None]
    rgb[1040:, :, :] = (((x * 13) ^ (y[1040:] * 31)) & 255)[:, :, None]

    def chunk(tag, block):
        return (struct.pack(">I", len(block)) + tag + block
                + struct.pack(">I", zlib.crc32(tag + block)))

    scanlines = b"".join(b"\0" + row.tobytes() for row in rgb)
    path.write_bytes(b"\x89PNG\r\n\x1a\n"
                     + chunk(b"IHDR", struct.pack(">IIBBBBB", 1920, 1280, 8, 2, 0, 0, 0))
                     + chunk(b"IDAT", zlib.compress(scanlines, 4)) + chunk(b"IEND", b""))


def sources(directory):
    paths = []
    for line in (IMAGES / "SHA256SUMS").read_text().splitlines():
        digest, name = line.split()
        path = IMAGES / name
        if hashlib.sha256(path.read_bytes()).hexdigest() != digest:
            raise RuntimeError(f"fixture mismatch: {name}")
        paths.append(path)
    chart_path = directory / "chart.png"
    chart(chart_path)
    return paths + [chart_path]


def invocation(tool, mode, depth, path, exe):
    env = dict(PATH=os.environ["PATH"], LANG="C.UTF-8", TERM="xterm-256color",
               COLUMNS="96", LINES="40")
    if depth == "rgb":
        env["COLORTERM"] = "truecolor"
    if tool == "silkcell":
        args = [exe, "-w96", "-H32", "--cell-ratio", "1/2", "--still", "-m", mode]
        if mode != "kitty":
            args += ["-c", "truecolor" if depth == "rgb" else "256"]
    elif tool == "chafa":
        args = ["chafa", "--probe", "off", "--animate", "off", "--font-ratio", "1/2",
                "-s", "96x32", "--stretch", "-f", "kitty" if mode == "kitty" else "symbols"]
        if mode in ("half", "quad"):
            args += ["--symbols", "vhalf" if mode == "half" else "quad"]
        if mode != "kitty":
            args += ["-c", "full" if depth == "rgb" else "240"]
    elif tool == "viu":
        args = ["viu", "-s", "--protocol", "kitty" if mode == "kitty" else "blocks",
                "-w", "96", "-h", "32"]
    else:
        raise ValueError(tool)
    return [*args, str(path)], env


def variants():
    for tool in ("silkcell", "chafa", "viu"):
        for depth in ("rgb", "256"):
            yield tool, "half", depth
            if tool != "viu":
                yield tool, "quad", depth
                yield tool, "braille" if tool == "silkcell" else "default", depth
        yield tool, "kitty", "rgb"


def execute(cmd, env, capture=False):
    res = subprocess.run(cmd, env=env, stdin=subprocess.DEVNULL,
                         stdout=subprocess.PIPE if capture else subprocess.DEVNULL,
                         stderr=subprocess.PIPE, check=True, timeout=12)
    if res.stderr:
        raise RuntimeError(res.stderr[:400])
    return res.stdout


def memory(timer, cmd, env):
    # The native time executable avoids attributing the Python parent's RSS to a tool.
    res = subprocess.run([timer, "-f", "%M", *cmd], env=env, stdin=subprocess.DEVNULL,
                         stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, check=True, timeout=12)
    return int(res.stderr)


def bench(options, directory, output):
    timer = shutil.which("time")
    if not timer or not sys.platform.startswith("linux"):
        raise RuntimeError("requires GNU time on Linux for peak RSS")
    writer = csv.writer(output, lineterminator="\n")
    writer.writerow(("image", "tool", "mode", "depth", "runs", "median_ms", "p90_ms",
                     "peak_kib", "bytes", "psnr_db", "ssim_y"))
    rng = random.Random(714)
    for path in sources(directory):
        ref = reference(path, COLS, ROWS)
        jobs = {}
        records = {}
        for tool, mode, depth in variants():
            key = tool, mode, depth
            if options.tool and tool not in options.tool:
                continue
            cmd, env = invocation(*key, path, options.bin)
            data = execute(cmd, env, capture=True)
            if not data:
                raise RuntimeError(f"empty output from {tool}")
            quality = ("", "")
            if mode in {"half", "quad"}:
                try:
                    quality = metrics(ref, data, COLS, ROWS, depth)
                except ValueError as exc:
                    raise RuntimeError(f"{key} on {path.name}") from exc
            elif mode == "kitty" and b"\x1b_G" not in data:
                raise RuntimeError(f"missing graphics in {tool}")
            execute(cmd, env)
            rss = median(memory(timer, cmd, env) for _ in range(5))
            jobs[key] = (cmd, env)
            records[key] = ([], rss, len(data), *quality)
        order = list(jobs)
        for _ in range(options.runs):
            rng.shuffle(order)
            for key in order:
                cmd, env = jobs[key]
                start = time.perf_counter_ns()
                execute(cmd, env)
                records[key][0].append((time.perf_counter_ns() - start) / 1e6)
        for key, (samples, rss, size, psnr, ssim) in records.items():
            writer.writerow((path.name, *key, len(samples), round(median(samples), 3),
                             round(float(np.percentile(samples, 90)), 3), rss, size, psnr, ssim))
        output.flush()
        print(f"completed {path.name}", file=sys.stderr)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", default="target/release/silkcell")
    parser.add_argument("--runs", type=int, default=21)
    parser.add_argument("--tool", choices=["silkcell", "viu", "chafa"], action="append")
    args = parser.parse_args()
    if args.runs < 1:
        parser.error("--runs must be positive")
    with tempfile.TemporaryDirectory() as tmp:
        bench(args, Path(tmp), sys.stdout)


if __name__ == "__main__":
    main()
