"""Compare two release executables, asserting identical text and measuring RSS."""

import argparse
from pathlib import Path
import random
import shutil
from statistics import median
import struct
import subprocess
import tempfile
import time
import zlib

from run import sources


def large(path):
    def chunk(tag, data):
        return (struct.pack(">I", len(data)) + tag + data
                + struct.pack(">I", zlib.crc32(tag + data)))
    row = b"\0" + bytes(range(256)) * 64
    compressor = zlib.compressobj(2)
    body = b"".join(compressor.compress(row) for _ in range(4096)) + compressor.flush()
    path.write_bytes(b"\x89PNG\r\n\x1a\n"
                     + chunk(b"IHDR", struct.pack(">IIBBBBB", 4096, 4096, 8, 6, 0, 0, 0))
                     + chunk(b"IDAT", body) + chunk(b"IEND", b""))


def timed(cmd):
    start = time.perf_counter_ns()
    subprocess.run(cmd, stdout=subprocess.DEVNULL, check=True)
    return (time.perf_counter_ns() - start) / 1e6


def peak(cmd):
    run = subprocess.run([shutil.which("time"), "-f", "%M", *cmd], check=True,
                         stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    return int(run.stderr)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executables", nargs=2)
    args = parser.parse_args()
    rng = random.Random(64)
    with tempfile.TemporaryDirectory() as tmp:
        paths = [p for p in sources(Path(tmp)) if p.suffix == ".png"]
        stripe = Path(tmp) / "large.png"
        large(stripe)
        for path in paths + [stripe]:
            for mode, width in [("half", 96), ("quad", 96), ("braille", 64),
                                ("half", 5), ("quad", 271)]:
                a, b = (subprocess.check_output(
                    [exe, "-m", mode, "-w", str(width), "-c", "truecolor", path])
                    for exe in args.executables)
                if a != b:
                    raise ValueError(f"output changed for {path.name} {mode} {width}")
            cmds = [[exe, "-w96", "-mhalf", "-ctruecolor", path] for exe in args.executables]
            for sample, repetitions, units in [(timed, 15, "ms"), (peak, 5, "KiB")]:
                results = [[], []]
                for _ in range(repetitions):
                    for i in rng.sample([0, 1], 2):
                        results[i].append(sample(cmds[i]))
                print(path.name, units, *(round(median(s), 3) for s in results))


if __name__ == "__main__":
    main()
