"""Build locked crate notices. Run cargo fetch --locked first. Requires Python 3.11+."""

import argparse
import json
from pathlib import Path
import re
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "THIRD-PARTY-NOTICES.txt"
# These optional, target-specific packages refer to terms in their monorepo.
# The versions below omit the repository license file from the crates.io archive.
OBJC = {("objc2", "0.6.5"), ("objc2-encode", "4.1.0"),
        ("block2", "0.6.2"), ("dispatch2", "0.3.1")}
INTRO = """Third-party notices for silkcell

The original Rust application and its documentation are covered by LICENSE.
This inventory covers every registry entry in Cargo.lock, including optional,
build-only and platform-specific packages. A particular executable uses a
subset. One permitted alternative is selected for each dual-licensed package.
The corresponding upstream copyright and permission notices follow.

The image crate includes a JPEG encoder derived from the Independent JPEG
Group's software. For acknowledgment, this software is based in part on the
work of the Independent JPEG Group. The renderer uses JPEG decoding.

The Rust standard library has additional notices. The Linux distribution
archive carries the compiler-supplied COPYRIGHT-library.html and license files.
The test photographs have separate public-domain dedications and credits in
bench/images/README.md. Chafa and Viu are external comparison programs.
Their source and executables are not distributed here.
"""


def copyrights(folder):
    """Retain additional file-level copyright statements in the Rust sources."""
    found = set()
    for source in (folder / "src").rglob("*.rs"):
        for match in re.finditer(
                r"^\s*(?:(?://[!/]*|\*)\s*)+(Copyright\s+(?:\([cC]\)|\d{4}|©).*)$",
                source.read_text(encoding="utf-8"), re.MULTILINE | re.IGNORECASE):
            line = match[1].strip()
            if line.endswith("See the COPYRIGHT"):
                line = line.removesuffix(" See the COPYRIGHT")
            found.add(line)
    return sorted(found)


def license_for(package, folder, kind):
    if (package["name"], package["version"]) in OBJC:
        commit = json.loads((folder / ".cargo_vcs_info.json").read_text())["git"]["sha1"]
        if package["repository"] != "https://github.com/madsmtm/objc2":
            raise ValueError("review the upstream licensing for objc2")
        terms = (ROOT / "LICENSE").read_text().split("Permission is hereby", 1)[1]
        return "\n".join((
            "MIT terms referenced by upstream",
            f"https://github.com/madsmtm/objc2/blob/{commit}/LICENSE.md",
            "Permission is hereby" + terms))
    for name in ("LICENSE-MIT", "license-mit", "LICENSE-MIT.md", "LICENSE.md", "LICENSE"):
        path = folder / name
        if path.is_file():
            text = path.read_text(encoding="utf-8")
            expected = {"MIT": "permission is hereby granted",
                        "Zlib": "misrepresented",
                        "BSD-3-Clause": "redistribution and use"}
            if expected[kind] not in " ".join(text.lower().split()):
                raise ValueError(f"check {path}")
            return text
    raise ValueError(f"missing terms for {folder.name}")


def notice(package, folder):
    name, version = package["name"], package["version"]
    declared = package["license"]
    # Do not automatically discard an additional required license.
    choices = declared.replace("MIT/Apache-2.0", "MIT OR Apache-2.0").split(" OR ")
    kind = next((k for k in ("MIT", "BSD-3-Clause", "Zlib") if k in choices), None)
    if not kind or " AND " in declared:
        raise ValueError(f"review {name} {declared}")
    authors = ", ".join(re.sub(r"\s*(?:<.*?>|\S+@\S+)", "", a).strip() for a in package["authors"])
    lines = ["=" * 76, f"{name} {version}  |  {kind}",
             f"https://crates.io/crates/{name}/{version}",
             f"Declared license expression  {declared}"]
    if authors:
        lines.append(f"Package authors  {authors}")
    license_text = license_for(package, folder, kind)
    lines += [line for line in copyrights(folder) if line not in license_text]
    lines += ["", license_text.strip("\n")]
    for filename in ("NOTICES.md", "NOTICE", "NOTICE.txt", "COPYRIGHT"):
        path = folder / filename
        if path.is_file():
            lines.extend(["", filename, path.read_text().strip("\n")])
    if name == "image":
        source = (folder / "src/codecs/jpeg/transform.rs").read_text()
        header, sep, _ = source.partition("*/")
        if not sep or not header.startswith("/*") or "Independent JPEG Group" not in header:
            raise ValueError("review the JPEG notices in image")
        lines += ["", "JPEG encoder notice in image", header[2:].strip()]
    return "\n".join(lines)


def generate():
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text())
    items = [(p["name"], p["version"]) for p in lock["package"] if "source" in p]
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--offline", "--format-version", "1"], cwd=ROOT))
    packages = {(p["name"], p["version"]): p for p in metadata["packages"] if p["source"]}
    if set(items) != packages.keys() or len(items) != len(packages):
        raise ValueError("metadata does not match the lockfile, check all target packages")
    out = [INTRO.rstrip()]
    for key in items:
        package = packages[key]
        out.append(notice(package, Path(package["manifest_path"]).parent))
    # Normalize whitespace for text diffs while preserving the terms.
    return "\n".join(line.rstrip() for line in "\n\n".join(out).splitlines()).rstrip() + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    text = generate()
    if args.check:
        if not OUTPUT.exists() or OUTPUT.read_text() != text:
            raise SystemExit("third-party notices changed, review tools/notices.py output")
    else:
        OUTPUT.write_text(text, encoding="utf-8", newline="\n")
    print(f"Verified {text.count('=' * 76)} registry package notices")


if __name__ == "__main__":
    main()
