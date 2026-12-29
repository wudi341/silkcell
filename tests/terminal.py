"""Unix PTY integration tests. Run after cargo build using Python 3.10+."""

import base64
import errno
import fcntl
import os
from pathlib import Path
import re
import select
import struct
import subprocess
import sys
import tempfile
import termios
import time
import unittest
import zlib


BIN = Path(sys.argv.pop(1) if len(sys.argv) > 1 else "target/debug/silkcell").resolve()
SGR = re.compile(rb"\x1b\[[0-9;]*m")


def sample_png():
    def chunk(name, data):
        return (struct.pack(">I", len(data)) + name + data
                + struct.pack(">I", zlib.crc32(name + data)))
    return (b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", struct.pack(">IIBBBBB", 2, 2, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(b"\0\xff\0\0\0\xff\0\0\0\0\xff\xff\xff\xff"))
            + chunk(b"IEND", b""))


def environment(**values):
    env = {k: v for k, v in os.environ.items()
           if k in {"PATH", "LANG", "HOME", "TMPDIR", "RUST_BACKTRACE"}}
    env.update({"TERM": "xterm-256color", **values})
    return env


def resize(fd, cols, rows, px=0, py=0):
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, px, py))


def run_pty(args, *, size=(20, 12), on_read=None, timeout=6, **env):
    """Feed stdout through a real line discipline, without a shell."""
    master, slave = os.openpty()
    resize(slave, *size)
    output = bytearray()
    try:
        with subprocess.Popen([BIN, *args], stdin=subprocess.DEVNULL, stdout=slave,
                              stderr=subprocess.PIPE, env=environment(**env)) as process:
            os.close(slave)
            slave = None
            deadline = time.monotonic() + timeout
            try:
                while True:
                    left = deadline - time.monotonic()
                    if left <= 0 or not select.select([master], [], [], left)[0]:
                        raise TimeoutError(f"no PTY EOF within {timeout}s")
                    try:
                        block = os.read(master, 65536)
                    except OSError as error:
                        if error.errno == errno.EIO:
                            break
                        raise
                    if not block:
                        break
                    output.extend(block)
                    if on_read:
                        on_read(process, master, output)
                code = process.wait(timeout=2)
                return bytes(output), code, process.stderr.read()
            finally:
                if process.poll() is None:
                    process.kill()
    finally:
        os.close(master)
        if slave is not None:
            os.close(slave)


class TerminalTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.image = Path(directory.name) / "example"
        self.image.write_bytes(sample_png())

    def render(self, *args, **kwargs):
        out, code, err = run_pty([*args, self.image], **kwargs)
        self.assertEqual((code, err), (0, b""))
        return out

    def assert_shape(self, out, width, height):
        lines = SGR.sub(b"", out).decode().splitlines()
        self.assertEqual(list(map(len, lines)), [width] * height)

    def test_sizing(self):
        for mode in ("half", "quad", "braille"):
            out = self.render("-w", "999", "-m", mode, COLUMNS="120")
            self.assert_shape(out, 20, 10)
            self.assertIn(b"8;5;", out)
            self.assertNotIn(b"8;2;", out)
            self.assertEqual(out.count(b"\x1b[0m"), 10)
        self.assert_shape(self.render(size=(40, 6)), 10, 5)
        self.assert_shape(self.render(size=(12, 10, 96, 144)), 12, 7)
        self.assert_shape(self.render(size=(1, 1)), 1, 1)
        self.assert_shape(self.render(size=(0, 0), COLUMNS="14", LINES="10"), 14, 7)

    def test_depth(self):
        self.assertIn(b"38;2;", self.render(COLORTERM="truecolor"))
        for env in ({"NO_COLOR": "1"}, {"TERM": "dumb"}):
            out = self.render(**env)
            self.assert_shape(out, 20, 10)
            self.assertNotIn(b"\x1b", out)
            self.assertIn(b"8;2;", self.render("-c", "truecolor", **env))

    def test_kitty_wire_and_fallbacks(self):
        for env in ({"TERM": "xterm-kitty"}, {"KITTY_WINDOW_ID": "1"},
                    {"TERM": "xterm-ghostty"}):
            out = self.render(**env)
            packet, = re.findall(rb"\x1b_G(.*?)\x1b\\", out)
            header, data = packet.split(b";")
            fields = dict(kv.split("=") for kv in header.decode().split(","))
            self.assertEqual(fields, dict(a="T", t="d", f="24", s="2", v="2",
                                          c="20", r="10", C="1", q="2", m="0"))
            self.assertEqual(base64.b64decode(data, validate=True),
                             bytes.fromhex("ff0000 00ff00 0000ff ffffff"))
            self.assertNotIn(b"/", header)
        for env in ({"TMUX": "1"}, {"STY": "1"}, {"NO_COLOR": "yes"},
                    {"TERM": "screen-256color"}, {"TERM": "tmux-256color"}):
            out = self.render(**{"TERM": "xterm-kitty", "KITTY_WINDOW_ID": "1", **env})
            self.assertNotIn(b"\x1b_G", out)
            self.assert_shape(out, 20, 10)
        self.assertIn(b"8;5;", self.render("-c", "256", TERM="xterm-kitty"))
        self.assertIn(b"\x1b_G", self.render("-m", "kitty"))
        self.assertNotIn(b"\x1b_G", self.render("-m", "half", TERM="xterm-kitty"))

    def test_redirect_and_stdin(self):
        output = subprocess.check_output(
            [BIN, "-w", "8", "-"], input=self.image.read_bytes(),
            env=environment(TERM="xterm-kitty", KITTY_WINDOW_ID="5"))
        self.assert_shape(output, 8, 4)
        self.assertNotIn(b"\x1b_G", output)
        self.assertNotIn(b"\r", output)


if __name__ == "__main__":
    unittest.main()
