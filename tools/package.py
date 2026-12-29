"""Offline Linux release build from Git HEAD. No remote, tag or publishing operations."""

import argparse
import gzip
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib


ROOT = Path(__file__).resolve().parents[1]


def output(*args, cwd=ROOT):
    return subprocess.check_output(args, cwd=cwd, text=True).strip()


def run(*args, cwd=ROOT, env=None):
    subprocess.run(args, cwd=cwd, check=True, env=env)


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def unpack(archive, destination):
    with tarfile.open(archive, "r:gz") as f:
        f.extractall(destination, filter="data")


def source_archive(revision, name, epoch, stage, work):
    raw = work / "project.tar"
    archive = stage / (name + "-source.tar.gz")
    run("git", "-c", "tar.umask=0022", "archive", "--format=tar",
        f"--prefix={name}/", "-o", raw, revision)
    with raw.open("rb") as src, archive.open("wb") as dst:
        with gzip.GzipFile(fileobj=dst, filename="", mode="wb", mtime=epoch) as compressed:
            shutil.copyfileobj(src, compressed)
    unpack(archive, work)
    tree = work / name
    listed = set(subprocess.check_output(["git", "ls-tree", "-r", "--name-only", "-z", revision],
                                         cwd=ROOT).decode().split("\0")) - {""}
    files = {str(p.relative_to(tree)) for p in tree.rglob("*") if p.is_file()}
    require(files == listed, "source archive does not match the commit inventory")
    return tree


def binary_archive(tree, revision, name, version, compiler, epoch, stage, work):
    cargo_home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
    remap = [f"--remap-path-prefix={cargo_home}/registry/src=crates",
             f"--remap-path-prefix={work}=build",
             f"--remap-path-prefix={tree}=silkcell"]
    env = {k: v for k, v in os.environ.items() if not k.startswith(("GH_", "GITHUB_"))}
    env.update(CARGO_NET_OFFLINE="true", CARGO_TARGET_DIR=str(work / "build"),
               CARGO_ENCODED_RUSTFLAGS="\x1f".join(remap), SOURCE_DATE_EPOCH=str(epoch))
    run("cargo", "build", "--release", "--locked", "--offline", env=env, cwd=tree)
    built = work / "build/release/silkcell"
    require(output(built, "--version") == f"silkcell {version}", "binary version mismatch")
    for location in (cargo_home, work):
        require(str(location).encode() not in built.read_bytes(), "unmapped local build path")
    dist = work / name
    dist.mkdir()
    shutil.copyfile(built, dist / "silkcell")
    for item in ("LICENSE", "THIRD-PARTY-NOTICES.txt", "RELEASE_NOTES.md"):
        shutil.copyfile(tree / item, dist / item)
    docs = Path(output("rustc", "--print", "sysroot")) / "share/doc/rust"
    shutil.copyfile(docs / "COPYRIGHT-library.html", dist / "COPYRIGHT-library.html")
    shutil.copytree(docs / "licenses", dist / "licenses")
    (dist / "README.txt").write_text(
        f"silkcell {version}\n{compiler}\nGit revision {revision}\n\n"
        "Linux x86-64 GNU build. Requires the system C runtime and libgcc_s.\n"
        "Built on Debian 13. Check the provided SHA256SUMS before use.\n\n"
        "  ./silkcell --help\n"
        "  ./silkcell image.png\n"
        "  ./silkcell --mode quad -w 80 photo.jpg\n"
        "  ./silkcell -c 256 --dither image.webp\n"
        "  ./silkcell --still animation.gif\n\n"
        "Keep LICENSE, THIRD-PARTY-NOTICES.txt, COPYRIGHT-library.html and the\n"
        "licenses directory with redistributions. The binary contains no test photos.\n")

    def normalize(info):
        info.uid = info.gid = 0
        info.uname = info.gname = ""
        info.mtime = epoch
        info.mode = 0o755 if info.isdir() or info.name == f"{name}/silkcell" else 0o644
        return info

    archive = stage / (name + ".tar.gz")
    with archive.open("wb") as dst:
        with gzip.GzipFile(fileobj=dst, filename="", mode="wb", mtime=epoch) as compressed:
            with tarfile.open(fileobj=compressed, mode="w") as tar:
                tar.add(dist, arcname=name, filter=normalize)
    unpack(archive, work / "verify")
    extracted = work / "verify" / name
    for file in dist.rglob("*"):
        if file.is_file():
            require(digest(file) == digest(extracted / file.relative_to(dist)), "file mismatch")
    exe = extracted / "silkcell"
    require(output(exe, "--version") == f"silkcell {version}", "archive version mismatch")
    for test in ("terminal.py", "oracle.py", "robustness.py"):
        run(sys.executable, tree / "tests" / test, exe, cwd=tree)


def bundle(stage, work, name, revision):
    archive = stage / (name + ".bundle")
    run("git", "bundle", "create", archive, "refs/heads/main", "HEAD")
    run("git", "bundle", "verify", archive)
    clone = work / "clone"
    run("git", "clone", "-q", "--branch", "main", archive, clone)
    require(output("git", "rev-parse", "HEAD", cwd=clone) == revision, "bundle tip mismatch")
    run("git", "fsck", "--full", cwd=clone)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, help="new directory for verified archives")
    args = parser.parse_args()
    require(sys.version_info >= (3, 12), "use Python 3.12 or later")
    require(not output("git", "status", "--porcelain"), "commit the intended changes first")
    require(output("git", "branch", "--show-current") == "main", "package the local main branch")
    host = output("rustc", "-vV").split("host: ")[1].splitlines()[0]
    require(host == "x86_64-unknown-linux-gnu", "this packaging recipe targets Linux x86-64 GNU")
    compiler = output("rustc", "--version")
    revision = output("git", "rev-parse", "HEAD")
    epoch = int(output("git", "log", "-1", "--format=%ct", revision))
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
    name = f"silkcell-v{version}"
    final = (args.out or ROOT / "dist" / f"v{version}").resolve()
    require(not final.exists(), "the output path already exists, choose a new --out directory")
    run(sys.executable, ROOT / "tools/notices.py", "--check")
    run("git", "fsck", "--full")
    (ROOT / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as tmp:
        work = Path(tmp)
        stage = work / "artifacts"
        stage.mkdir()
        tree = source_archive(revision, name, epoch, stage, work)
        bundle(stage, work, name, revision)
        binary_archive(tree, revision, f"{name}-{host}", version, compiler, epoch, stage, work)
        files = sorted(stage.iterdir())
        checks = "".join(f"{digest(file)}  {file.name}\n" for file in files)
        (stage / "SHA256SUMS").write_text(checks)
        run("sha256sum", "-c", "SHA256SUMS", cwd=stage)
        shutil.copytree(stage, final)
        run("sha256sum", "-c", "SHA256SUMS", cwd=final)
    print(f"Verified local artifacts for {revision} in {final}")


if __name__ == "__main__":
    main()
