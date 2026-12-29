"""Unix PTY integration tests. Run after cargo build using Python 3.10+."""

import base64
import errno
import fcntl
import os
from pathlib import Path
import re
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time
import tty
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


def gif(delays):
    """One-pixel frames. Clear, color index and EOI each fit in three bits."""
    data = bytearray(b"GIF89a\x01\0\x01\0\x81\0\0" + bytes.fromhex("ff0000 00ff00 0000ff ffffff"))
    for i, delay in enumerate(delays):
        data += b"\x21\xf9\x04\0" + struct.pack("<H", delay) + b"\0\0"
        data += b"\x2c" + struct.pack("<HHHHB", 0, 0, 1, 1, 0)
        data += b"\x02\x02" + struct.pack("<H", 4 | ((i % 4) << 3) | (5 << 6)) + b"\0"
    return bytes(data + b"\x3b")


def environment(**values):
    env = {k: v for k, v in os.environ.items()
           if k in {"PATH", "LANG", "HOME", "TMPDIR", "RUST_BACKTRACE"}}
    env.update({"TERM": "xterm-256color", **values})
    return env


def resize(fd, cols, rows, px=0, py=0):
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, px, py))


def run_pty(args, *, size=(20, 12), on_read=None, timeout=6, raw=False, **env):
    """Feed stdout through a real line discipline, without a shell."""
    master, slave = os.openpty()
    if raw:
        tty.setraw(slave)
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
        self.assertIn(b"38;2;", self.render(TERM="xterm", XTERM_VERSION="XTerm(398)"))
        self.assertIn(b"38;5;", self.render(TERM="xterm", XTERM_VERSION="XTerm(320)"))
        self.assertIn(b"38;5;", self.render(TERM="tmux-256color", XTERM_VERSION="XTerm(398)"))
        self.assertIn(b"38;2;", self.render(WT_SESSION="1"))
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
        self.assertIn(b"8;5;", self.render("--dither", TERM="xterm-kitty"))
        self.assertIn(b"\x1b_G", self.render("-m", "kitty"))
        self.assertNotIn(b"\x1b_G", self.render("-m", "half", TERM="xterm-kitty"))

    def test_gif_timing_and_resize(self):
        self.image.write_bytes(gif([12, 24, 0]))
        arrivals = []

        def on_read(_, master, data):
            if data.count(b"a=T") > len(arrivals):
                arrivals.append(time.monotonic())
                if len(arrivals) == 1:
                    resize(master, 8, 10)

        out = self.render("-m", "kitty", on_read=on_read)
        self.assertEqual(len(arrivals), 3)
        self.assertGreater(arrivals[1] - arrivals[0], 0.07)
        self.assertGreater(arrivals[2] - arrivals[1], 0.17)
        self.assertLess(arrivals[2] - arrivals[0], 2.0)
        packets = re.findall(rb"\x1b_G(.*?)\x1b\\", out)
        self.assertEqual(len(packets), 3)
        self.assertIn(b"c=20,r=10", packets[0])
        self.assertIn(b"c=8,r=4", packets[1])
        ids = set()
        for packet, expected in zip(packets, ["ff0000ff", "00ff00ff", "0000ffff"]):
            header, data = packet.split(b";")
            ids.add(int(re.search(rb",i=(\d+),", header)[1]))
            self.assertEqual(base64.b64decode(data, validate=True), bytes.fromhex(expected))
        self.assertEqual(len(ids), 1)
        self.assertNotIn(0, ids)
        self.assertTrue(out.endswith(b"\x1b[?25h"))

    def test_symbol_resize_clears_only_previous_rows(self):
        self.image.write_bytes(gif([14, 2]))
        resized = []

        def shrink(_, master, data):
            if not resized and data.count(b"\x1b[0m") >= 8:
                resize(master, 8, 10)
                resized.append(True)

        wire = self.render("-m", "quad", size=(16, 12), on_read=shrink)
        self.assertTrue(resized)
        self.assertEqual(wire.count(b"\x1b[16X"), 8)
        self.assertEqual(wire.count(b"\x1b[0m"), 8 + 4)
        self.assertNotIn(b"\x1b[2J", wire)
        self.assertNotIn(b"\x1b[J", wire)
        self.assertTrue(wire.endswith(b"\x1b[?25h"))

    def test_gif_redirect_still_and_forced(self):
        self.image.write_bytes(gif([3, 4, 2]))
        def pipe(*flags):
            return subprocess.check_output([BIN, "-w2", "-c256", *flags, self.image],
                                           env=environment())
        self.assertEqual(pipe(), pipe("--still"))
        self.assertNotIn(b"?25", self.render("--still"))
        self.assertNotIn(b"?25", self.render(TERM="dumb"))
        self.assertEqual(pipe("--animate").count(b"\x1b[0m"), 3)
        self.assertEqual(self.render().count(b"\x1b[0m"), 30)

    def test_interrupts_cleanup(self):
        self.image.write_bytes(gif([65000, 1]))
        for mode, sig in (("half", signal.SIGINT), ("kitty", signal.SIGTERM),
                          ("quad", signal.SIGHUP)):
            sent = []

            def cancel(process, _, data):
                if not sent and b"?25l" in data:
                    sent.append(time.monotonic())
                    process.send_signal(sig)

            out, code, err = run_pty(["-m", mode, self.image], on_read=cancel, timeout=3)
            self.assertEqual((code, err), (128 + sig, b""))
            self.assertLess(time.monotonic() - sent[0], 1.0)
            self.assertTrue(out.endswith(b"\x1b[?25h"))
            self.assertEqual(out.count(b"?25h"), 1)
            self.assertNotIn(b"\x1b[2J", out)
            if mode == "kitty":
                image_id = re.search(rb",i=(\d+),p=1", out)[1]
                self.assertIn(b"a=d,d=I,i=" + image_id + b",q=2", out)
                self.assertNotIn(b"a=d,d=A", out)
            else:
                self.assertIn(b"\x1b[0m", out)

    def test_raw_tty_newlines(self):
        wire = self.render("-w", "10", raw=True)
        self.assert_shape(wire, 10, 5)
        self.assertEqual(wire.count(b"\r\n"), 5)

    def test_stalled_animation_consumer(self):
        self.image.write_bytes(gif([65000, 2]))
        for target in ("pipe", "pty"):
            master, slave = os.openpty()
            try:
                resize(slave, 512, 300)
                output = subprocess.PIPE if target == "pipe" else slave
                with subprocess.Popen([BIN, "-w512", "--animate", "-mhalf", self.image],
                                      stdout=output, stderr=subprocess.PIPE,
                                      env=environment()) as process:
                    try:
                        reader = process.stdout.fileno() if target == "pipe" else master
                        self.assertTrue(select.select([reader], [], [], 5)[0])
                        # Let the kernel queue fill, keeping the reader open.
                        time.sleep(.04)
                        process.send_signal(signal.SIGINT)
                        self.assertEqual(process.wait(timeout=1.5), 130)
                        self.assertEqual(process.stderr.read(), b"")
                    finally:
                        if process.poll() is None:
                            process.kill()
            finally:
                os.close(master)
                os.close(slave)

    def test_bad_second_frame(self):
        self.image.write_bytes(gif([5, 9])[:-5])
        out, code, err = run_pty([self.image])
        self.assertNotEqual(code, 0)
        self.assertIn(b"silkcell:", err)
        self.assertNotIn(b"panic", err)
        self.assertTrue(out.endswith(b"\x1b[?25h"))

    def test_redirect_and_stdin(self):
        output = subprocess.check_output(
            [BIN, "-w", "8", "-"], input=self.image.read_bytes(),
            env=environment(TERM="xterm-kitty", KITTY_WINDOW_ID="5"))
        self.assert_shape(output, 8, 4)
        self.assertNotIn(b"\x1b_G", output)
        self.assertNotIn(b"\r", output)


if __name__ == "__main__":
    unittest.main()
