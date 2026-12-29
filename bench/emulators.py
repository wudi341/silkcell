"""Run the three executables inside fresh real terminal emulators on a private Xvfb."""

import argparse
from contextlib import suppress
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import time

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
THIS = Path(__file__).resolve()
PHOTO = ROOT / "bench/images/chelsea.png"


def flags(tool):
    if tool == "silkcell":
        return [str(ROOT / "target/release/silkcell"), "-w96", "-H32", "--still"]
    if tool == "chafa":
        return ["chafa", "--animate", "off", "-s", "96x32", "--scale", "max"]
    if tool == "viu":
        return ["viu", "--static", "-w96", "-h32"]
    raise ValueError(tool)


def wire_type(data):
    if re.search(rb"\x1b_G[^;]*a=[Tt]", data):
        return "kitty"
    if re.search(rb"\x1bP[0-9;]*q", data):
        return "sixel"
    if b"\x1b]1337;" in data:
        return "iTerm2"
    if re.search(rb"\x1b\[[0-9;]*[34]8;2;", data):
        return "rgb"
    if re.search(rb"\x1b\[[0-9;]*[34]8;5;", data):
        return "indexed"
    return "other"


def wait_until(check, seconds=15):
    deadline = time.monotonic() + seconds
    while not check():
        if time.monotonic() >= deadline:
            raise TimeoutError("terminal capture deadline")
        time.sleep(0.05)


def child(work, tool):
    """Executed by the test terminal. util-linux script records the nested PTY."""
    width, height = os.get_terminal_size()
    print(f"  {tool}  /  {os.environ['TERM']}  /  {width} x {height}", flush=True)
    wire = work / "capture.log"
    command = shlex.join([*flags(tool), str(PHOTO)])
    res = subprocess.run(["script", "-qefc", command, str(wire)], timeout=12)
    print(f"  END  exit {res.returncode}", flush=True)
    data = wire.read_bytes()
    report = {
        "term": os.environ["TERM"], "protocol": wire_type(data),
        "exit": res.returncode, "width": width, "height": height,
    }
    (work / "record.json").write_text(json.dumps(report))
    (work / "ready").touch()
    wait_until(lambda: (work / "done").exists())


def emulator(program, title, cols, rows):
    if program == "xterm":
        return ["xterm", "-title", title, "-fa", "DejaVu Sans Mono", "-fs", "11",
                "-geometry", f"{cols}x{rows}", "-bg", "#101720", "-fg", "#eff4fb", "-e"]
    args = ["kitty", "--config", "NONE", "--title", title]
    for setting in ("linux_display_server=x11", "remember_window_size=no",
                    f"initial_window_width={cols}c", f"initial_window_height={rows}c",
                    "font_family=DejaVu Sans Mono", "font_size=11", "shell_integration=disabled",
                    "background=#101720", "allow_remote_control=no", "enable_audio_bell=no"):
        args.extend(["-o", setting])
    return args


def capture(app, work, destination, child_cmd, cols=100, rows=38):
    title = "silkcell-check"
    env = {k: v for k, v in os.environ.items()
           if k in {"DISPLAY", "XAUTHORITY", "TERMINFO_DIRS", "PATH"}}
    env.update(HOME=str(work), XDG_CACHE_HOME=str(work.parent / "cache"),
               LIBGL_ALWAYS_SOFTWARE="1", LANG="C.UTF-8", SHELL="/bin/sh")
    cmd = emulator(app, title, cols, rows)
    if app == "tmux":
        config = work / "tmux.conf"
        config.write_text("set -g status off\nset -g default-terminal tmux-256color\n")
        cmd.extend(["tmux", "-S", str(work / "socket"), "-f", str(config),
                    "new-session", "--"])
    cmd.extend(child_cmd)
    with (work / "emulator.log").open("wb") as log:
        proc = subprocess.Popen(cmd, env=env, cwd=work, stderr=log, stdout=log)
        try:
            wait_until(lambda: (work / "ready").exists() or proc.poll() is not None, 30)
            if not (work / "ready").exists():
                raise RuntimeError((work / "emulator.log").read_text(errors="replace")[-1200:])
            time.sleep(0.8)  # allow multiplexers and the GL compositor to repaint
            tree = subprocess.check_output(["xwininfo", "-root", "-tree"], env=env).decode()
            xid = re.search(r'(0x[0-9a-f]+) "' + title + '"', tree)[1]
            started = time.monotonic()

            def painted():
                subprocess.run(["import", "-silent", "-window", xid, "-strip", str(destination)],
                               env=env, check=True, timeout=10)
                with Image.open(destination) as image:
                    # A mapped GL window can precede the first swap by several hundred ms.
                    rgb = image.convert("RGB")
                    if rgb.getcolors(128) is not None:
                        return False
                    # Some multiplexers deliver a placement a little later than text.
                    # Keep a blank or placeholder result if it persists for 2 seconds.
                    if time.monotonic() - started > 2:
                        return True
                    return rgb.getcolors(500) is None
            wait_until(painted, 8)
        finally:
            (work / "done").touch()
            try:
                proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                proc.terminate()
                with suppress(subprocess.TimeoutExpired):
                    proc.wait(timeout=2)
                if proc.poll() is None:
                    proc.kill()
                    proc.wait()


def matrix(output):
    output.mkdir(parents=True, exist_ok=True)
    results = []
    with tempfile.TemporaryDirectory() as tmp:
        for app in ("kitty", "xterm", "tmux"):
            for tool in ("silkcell", "chafa", "viu"):
                name = app + "-" + tool
                work = Path(tmp) / name
                work.mkdir()
                args = [sys.executable, str(THIS), "--child", str(work), tool]
                capture(app, work, output / (name + ".png"), args)
                record = json.loads((work / "record.json").read_text())
                with Image.open(output / (name + ".png")) as image:
                    rgb = image.convert("RGB")
                    counts = rgb.getcolors(rgb.width * rgb.height)
                    dominant = max(count for count, _ in counts)
                    record.update(colors=len(counts),
                                  non_dominant_percent=round(100 * (1-dominant/(rgb.width*rgb.height)), 1))
                record.update(host=app, tool=tool)
                print(record, flush=True)
                results.append(record)
    (output / "sessions.json").write_text(json.dumps(results, indent=2) + "\n")


def main():
    if len(sys.argv) == 4 and sys.argv[1] == "--child":
        return child(Path(sys.argv[2]), sys.argv[3])
    if len(sys.argv) == 3 and sys.argv[1] == "--matrix":
        return matrix(Path(sys.argv[2]))
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    for tool in ("xvfb-run", "xterm", "kitty", "tmux", "xwininfo", "script", "import",
                 "chafa", "viu"):
        if not shutil.which(tool):
            raise SystemExit(f"missing {tool}")
    subprocess.run(["xvfb-run", "-a", "-s", "-screen 0 1480x1040x24 -nolisten tcp",
                    sys.executable, str(THIS), "--matrix", str(args.output.resolve())], check=True)


if __name__ == "__main__":
    main()
