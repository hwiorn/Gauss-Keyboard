#!/usr/bin/env python3
"""Linux-native release preflight; never executes binaries under inspection.

Inspect unstripped outputs on the build host. This is not proof against C-only
ABIs, hidden symbols, LTO, runtime dlopen (including OS graphics drivers), or
source provenance. Independently verify an isolated runtime and third-party notices.
"""
import argparse
import hashlib
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]
GAUSS_ROOT = "4501177d0bd401e336e84b4c50ad473c2bbc2f86"
MIT = "933198bfbcc25f4280b4269e356ff2791a7a399174847c8de3ffd15382996eab"
CPP_LIB = re.compile(r"lib(?:stdc\+\+|c\+\+(?:abi)?|supc\+\+|cxxrt)\.")
CPP_SYMBOL = re.compile(r"^(?:_Z[A-Za-z0-9]|__gxx_personality|__cxa_(?:throw|begin_catch|guard)|_GLOBAL__sub_I_)")
EXCLUDED = re.compile(r"\b(?:ocr|translat(?:e|or|ion)|handwrit(?:e|ing))\b|번역|필기\s*인식", re.I)


def run(*args):
    return subprocess.check_output(args, text=True, errors="replace", env={**os.environ, "LC_ALL": "C"})


def check_history(roots):
    if roots != [GAUSS_ROOT]:
        raise ValueError("Unexpected ancestry; use fetch-depth: 0 and the independent Gauss root")


def check_license(text, license_id):
    if license_id != "MIT" or hashlib.sha256(text.encode()).hexdigest() != MIT:
        raise ValueError("Review changes to Gauss MIT notice or package declaration")


def project(root):
    check_history(run("git", "-C", root, "rev-list", "--max-parents=0", "HEAD").splitlines())
    license_text = (root / "LICENSE").read_text()
    for manifest in ("Cargo.toml", "tools/gauss-asr/Cargo.toml", "tools/gauss-vad/Cargo.toml"):
        check_license(license_text, tomllib.loads((root / manifest).read_text())["package"]["license"])


def check_ui(text):
    if match := EXCLUDED.search(text.replace("_", " ")):
        raise ValueError(f"Review excluded 1.0 feature: {match.group()}")


def scope(root):
    # Literal UI and CLI surface only, not language dictionaries or third-party code.
    for src in (root / "src/main.rs", root / "src/desktop.rs", *(root / "src/desktop").glob("*.rs")):
        for line in src.read_text().splitlines():
            if not line.strip().startswith("//"):
                check_ui(line)


def empty_object(path):
    """Compiler stubs may have a FILE entry but no nm-visible symbols."""
    if path.suffix != ".o":
        return False
    elf = run("readelf", "-hSW", path)
    if not re.search(r"Type:\s+REL\b", elf):
        return False
    # Only allow non-empty metadata. Unknown sections, LTO and payload fail closed.
    metadata = {(".symtab", "SYMTAB"), (".strtab", "STRTAB"), (".shstrtab", "STRTAB"),
                (".comment", "PROGBITS"), (".note.gnu.property", "NOTE")}
    symtab = False
    for row in elf.splitlines():
        match = re.match(r"\s*\[\s*(\d+)\]\s+(.*)", row)
        if not match or int(match[1]) == 0:
            continue
        fields = match[2].split()
        if len(fields) < 9 or not re.fullmatch("[0-9a-fA-F]+", fields[4]):
            return False
        if int(fields[4], 16):
            kind = tuple(fields[:2])
            if kind not in metadata or (len(fields) > 9 and "X" in fields[6]):
                return False
            symtab |= kind == (".symtab", "SYMTAB")
    return symtab


def symbols(path):
    data = run("nm", "-P", path)
    if not data.strip() and not empty_object(path):
        raise ValueError(f"{path}: stripped or missing symbol table")
    for line in data.splitlines():
        if CPP_SYMBOL.match(line):
            raise ValueError(f"{path}: C++ symbol {line.split()[0]}")


def products(directory):
    if not directory.is_dir():
        raise ValueError(f"Missing build directory: {directory}")
    found = []
    for path in sorted(directory.rglob("*")):
        if path.suffix in (".a", ".o"):
            symbols(path)
            found.append(path)
    return found


def closure(binaries):
    # Native glibc hosts only. Refuse unresolved paths rather than guessing.
    cache = {}
    for line in run("/sbin/ldconfig", "-p").splitlines():
        if " => " in line:
            cache.setdefault(line.split()[0], Path(line.split(" => ")[1]))
    todo = [p.resolve(strict=True) for p in binaries]
    for p in todo:
        symbols(p)
    seen = set()
    while todo:
        p = todo.pop()
        if p in seen:
            continue
        seen.add(p)
        info = run("readelf", "-dW", p)
        dirs = []
        for value in re.findall(r"\((?:RUNPATH|RPATH)\).*?\[(.*?)\]", info):
            for d in value.split(":"):
                d = d.replace("$ORIGIN", str(p.parent)).replace("${ORIGIN}", str(p.parent))
                if "$" in d or not Path(d).is_absolute():
                    raise ValueError(f"{p}: unsupported library search path")
                dirs.append(Path(d))
        for name in re.findall(r"\(NEEDED\).*?\[(.*?)\]", info):
            if CPP_LIB.match(name):
                raise ValueError(f"{p}: C++ runtime {name}")
            lib = next((d / name for d in dirs if (d / name).is_file()), cache.get(name))
            if lib is None or "/" in name:
                raise ValueError(f"{p}: unresolved library {name}")
            todo.append(lib.resolve(strict=True))
    return sorted(seen)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build-dir", action="append", type=Path, default=[])
    parser.add_argument("binaries", type=Path, nargs="+")
    args = parser.parse_args()
    project(ROOT)
    scope(ROOT)
    for d in args.build_dir:
        print(f"{d}: {len(products(d))} native archives/objects inspected")
    for path in closure(args.binaries):
        print("ELF", path)
    print("Static preflight only; runtime-loaded plugins and third-party licenses remain unverified.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"Distribution audit failed: {error}")
