"""Lay out unmodified CLI payloads in a real Kitty window and capture that window."""

from pathlib import Path
import re
import subprocess
import sys
import tempfile

from emulators import capture, wait_until, ROOT

THIS = Path(__file__).resolve()
BIN = ROOT / "target/release/silkcell"
IMAGES = ROOT / "bench/images"
COLS = 150
W = 70
HEIGHT = 23


def move(y, x):
    return f"\x1b[{y};{x}H".encode()


def panel(top, left, photo, mode, depth=None, dither=False):
    options = ["-m", mode, "-w", str(W)]
    if depth:
        options += ["-c", depth]
    if dither:
        options.append("--dither")
    data = subprocess.check_output([BIN, *options, photo], cwd=IMAGES)
    out = bytearray(move(top, left))
    out += b"\x1b[1;38;2;99;223;198m$ \x1b[38;2;247;250;252msilkcell\x1b[0m "
    out += b"\x1b[38;2;186;207;227m" + " ".join(options).encode() + b"\x1b[0m "
    out += b"\x1b[38;2;255;194;124m" + photo.encode() + b"\x1b[0m"
    if mode == "kitty":
        packets = re.findall(rb"\x1b_G.*?\x1b\\", data)
        assert packets and b",r=23," in packets[0]
        out += move(top + 2, left) + b"".join(packets)
    else:
        rows = data.splitlines()
        assert len(rows) == HEIGHT
        for j, line in enumerate(rows):
            out += move(top + 2 + j, left) + line
    return out


def draw(work, style):
    buffer = bytearray(b"\x1b[?25l")
    if style == "native":
        buffer += panel(2, 4, "chelsea.png", "quad", "truecolor")
        buffer += panel(2, 78, "chelsea.png", "kitty")
    else:
        buffer += panel(2, 4, "coffee.png", "half", "truecolor")
        buffer += panel(2, 78, "coffee.png", "braille", "truecolor")
        buffer += panel(29, 4, "coffee.png", "half", "256")
        buffer += panel(29, 78, "coffee.png", "half", dither=True)
    sys.stdout.buffer.write(buffer)
    sys.stdout.buffer.flush()
    (work / "ready").touch()
    wait_until(lambda: (work / "done").exists())


def main():
    if len(sys.argv) == 4 and sys.argv[1] == "--draw":
        return draw(Path(sys.argv[2]), sys.argv[3])
    if len(sys.argv) == 3 and sys.argv[1] == "--capture":
        output = Path(sys.argv[2])
        output.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory() as tmp:
            for style, height in (("native", 28), ("symbols", 55)):
                work = Path(tmp) / style
                work.mkdir()
                args = [sys.executable, str(THIS), "--draw", str(work), style]
                capture("kitty", work, output / (style + ".png"), args, COLS, height)
        return
    if len(sys.argv) != 2:
        raise SystemExit("usage: python3 bench/demo.py OUTPUT_DIRECTORY")
    subprocess.run(["xvfb-run", "-a", "-s", "-screen 0 1700x1280x24 -nolisten tcp",
                    sys.executable, str(THIS), "--capture", str(Path(sys.argv[1]).resolve())],
                   check=True)


if __name__ == "__main__":
    main()
