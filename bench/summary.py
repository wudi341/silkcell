"""Check a complete run and print photo means in a Markdown table."""

import csv
import math
from pathlib import Path
from statistics import mean
import sys

from run import variants


def summarize(path):
    with path.open(newline="") as f:
        rows = list(csv.DictReader(f))
    keys = list(variants())
    photos = ("chelsea.png", "coffee.png", "rocket.jpg")
    expected = {(image, *key) for image in (*photos, "chart.png") for key in keys}
    data = {(r["image"], r["tool"], r["mode"], r["depth"]): r for r in rows}
    if set(data) != expected or len(rows) != len(expected):
        raise ValueError("incomplete matrix or duplicate entries")
    if len({int(r["runs"]) for r in rows}) != 1:
        raise ValueError("inconsistent run count")
    for r in rows:
        for field in ("median_ms", "p90_ms", "peak_kib", "bytes", "runs"):
            x = float(r[field])
            if not math.isfinite(x) or x <= 0:
                raise ValueError(f"invalid {field}")
        if float(r["p90_ms"]) < float(r["median_ms"]):
            raise ValueError("invalid percentiles")
        if r["mode"] in ("half", "quad"):
            if not 0 < float(r["psnr_db"]) < 100 or not -1 <= float(r["ssim_y"]) <= 1:
                raise ValueError("invalid quality score")
    print("| Tool | Mode | Depth | ms | KiB | Bytes | PSNR dB | SSIM-Y |")
    print("|---|---|---|---:|---:|---:|---:|---:|")
    for key in keys:
        sample = [data[(p, *key)] for p in photos]

        def metric(field, digits):
            if not sample[0][field]:
                return "—"
            return f"{mean(float(s[field]) for s in sample):,.{digits}f}"

        numbers = [metric("median_ms", 2), metric("peak_kib", 0), metric("bytes", 0),
                   metric("psnr_db", 2), metric("ssim_y", 3)]
        print("| " + " | ".join([*key, *numbers]) + " |")


if __name__ == "__main__":
    summarize(Path(sys.argv[1]) if len(sys.argv) > 1 else
              Path(__file__).parent / "results/final.csv")
