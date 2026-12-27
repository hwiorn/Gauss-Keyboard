#!/usr/bin/env python3
"""Rebuild CLDR starter priors without network access (Python 3.10+).

First populate a separate cache with --cache DIR --fetch. For an offline
byte-for-byte rebuild check, run the same command with --check instead.
Only extracted word priors and original notices belong in the repository.
"""
import argparse
import hashlib
import io
import json
import re
import tarfile
import tempfile
import unicodedata
import urllib.request
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "data/lexicons/cldr"
VERSION = "48.0.0"
LICENSE = "Unicode-3.0"
LICENSE_HASH = "b4c0ae8ef04f7059f96ce5bbe0467f9fe6f6d81bbe13517701dfeb961fb4d0b6"
DIGESTS = {
    "annotations": "6ada74c15f05e8007fae6bc311e044a94729b1e1df4ab4873f53cf77b723e487",
    "dates": "72fece9f1c86dc2a5e5ae71fdece65f0dc9907ce4371453b3033cb6ed0c2438b",
    "units": "702cec5d8caa9c1c323188eab426262003f45d1a58fc7ad073be4c7128ee8137",
    "localenames": "b79db910fe2ba45ef20ca2f34ee5c269920a232a43e9af47676b79dfa6c03ac7",
}
STEMS = {"annotations": ("annotations",), "dates": ("ca-gregorian", "dateFields"),
         "units": ("units",), "localenames": ("languages", "territories")}
ALIASES = {"chewing": "zh-Hant", "pinyin": "zh-Hans", "en@dv": "en-US",
           "fr-ch": "fr-CH", "sr": "sr-Cyrl"}
# CLDR 48 does not include Esperanto annotations. sr-Cyrl there is an
# identity-only entry; Serbian annotations use the base Cyrillic locale.
ANNOTATIONS = {"eo": None, "fr-ch": "fr", "nb": "no", "pinyin": "zh", "sr": "sr"}
SCRIPTS = {
    **dict.fromkeys("be bg mk ru sr uk".split(), ("CYRILLIC",)),
    **dict.fromkeys(("ar", "fa"), ("ARABIC",)),
    "el": ("GREEK",), "he": ("HEBREW",), "th": ("THAI",), "ko": ("HANGUL",),
    "pinyin": ("CJK",), "chewing": ("CJK",), "ja": ("CJK", "HIRAGANA", "KATAKANA"),
}
PUNCT = str.maketrans({"’": "'", "‘": "'", "ʼ": "'", "‐": "-", "‑": "-"})


def sha(data):
    return hashlib.sha256(data).hexdigest()


def validate_catalogue(entries):
    if len(entries) != 43 or len(dict(entries)) != len(entries):
        raise ValueError("Expected 43 unique pack IDs")
    for tag, locale in entries:
        if not (tag in ALIASES or re.fullmatch("[a-z]{2}", tag)):
            raise ValueError(f"Unexpected pack ID: {tag}")
        if locale != ALIASES.get(tag, tag):
            raise ValueError(f"Unrecognized locale mapping: {tag} => {locale}")
    return dict(entries)


def catalogue():
    source = (ROOT / "src/language/catalogue.rs").read_text(encoding="utf-8")
    return validate_catalogue(re.findall(r'^\s*\(\s*"([^"]+)"\s*,\s*"([^"]+)"', source, re.M))


def tokens(tag, label):
    """Split labels but never split mixed-script strings into invented words."""
    if tag in {"az", "tr"}:
        label = label.translate(str.maketrans({"I": "ı", "İ": "i"}))
    text = unicodedata.normalize("NFC", label.translate(PUNCT).lower())
    scripts = SCRIPTS.get(tag, ("LATIN",))
    words = set()
    token = []
    for ch in text + " ":
        if ch in "'-" or unicodedata.category(ch)[0] in "LMN":
            token.append(ch)
            continue
        if not token:
            continue
        word = "".join(token).strip("'-")
        token.clear()
        if not 1 <= len(word) <= 64 or not word[0].isalpha():
            continue
        for index, letter in enumerate(word):
            if letter in "'-" and word[index + 1].isalpha() and word[index - 1] not in "'-":
                continue
            if unicodedata.category(letter).startswith("M"):
                continue
            if not letter.isalpha() or not unicodedata.name(letter, "").startswith(scripts):
                break
        else:
            words.add(word)
    return words


def concepts(stem, locale, payload):
    """Yield one text per semantic concept, not one per spelling/inflection."""
    item = payload["annotations"] if stem == "annotations" else payload["main"][locale]
    identity = item["identity"]
    if "-".join(identity[k] for k in ("language", "script", "territory")
                if k in identity) != locale:
        raise ValueError(f"CLDR identity mismatch: {stem}/{locale}")
    if stem == "annotations":
        for record in item["annotations"].values():
            yield " ".join(record["default"] + record.get("tts", []))
    elif stem == "ca-gregorian":
        calendar = item["dates"]["calendars"]["gregorian"]
        for name in ("months", "days", "dayPeriods"):
            yield from calendar[name]["format"]["wide"].values()
    elif stem == "dateFields":
        for field, data in item["dates"]["fields"].items():
            if field.endswith(("-narrow", "-short")):
                continue
            for key, value in data.items():
                if key == "displayName" or key.startswith("relative-type-"):
                    yield value
    elif stem == "units":
        for unit in item["units"]["long"].values():
            if "displayName" in unit:
                # For example, "rin [JP]" names the unit, not a word "jp".
                names = (v for k, v in unit.items()
                         if k == "displayName" or k.startswith("unitPattern-count-"))
                yield " ".join(re.sub(r"\[[A-Z]{2}\]", "", v).replace("{0}", " ") for v in names)
    elif stem in ("languages", "territories"):
        for key, value in item["localeDisplayNames"][stem].items():
            if "-alt-" not in key:
                yield value
    else:
        raise ValueError(f"Unknown source field: {stem}")


def package(kind):
    return f"cldr-{kind}-full"


def url(kind):
    name = package(kind)
    return f"https://registry.npmjs.org/{name}/-/{name}-{VERSION}.tgz"


def archive(cache, kind, fetch):
    path = cache / url(kind).rsplit("/", 1)[1]
    if path.is_symlink():
        raise ValueError(f"Refusing symlink: {path}")
    if not path.exists() and fetch:
        cache.mkdir(parents=True, exist_ok=True)
        with urllib.request.urlopen(url(kind), timeout=60) as response:
            raw = response.read(16 << 20)
        if sha(raw) != DIGESTS[kind]:
            raise ValueError(f"Downloaded SHA-256 mismatch: {path.name}")
        with path.open("xb") as dest:
            dest.write(raw)
    raw = path.read_bytes()
    if sha(raw) != DIGESTS[kind]:
        raise ValueError(f"SHA-256 mismatch: {path.name}")
    return raw


def source_locale(kind, tag, locale):
    base = "en" if tag == "en@dv" else locale
    return ANNOTATIONS.get(tag, base) if kind == "annotations" else base


def collect(kind, raw, packs, counters):
    inputs = {}
    for tag, locale in packs.items():
        lc = source_locale(kind, tag, locale)
        if lc is None:
            continue
        for stem in STEMS[kind]:
            folder = "annotations" if kind == "annotations" else "main"
            path = f"package/{folder}/{lc}/{stem}.json"
            inputs.setdefault(path, []).append((tag, lc, stem))
    wanted = set(inputs) | {"package/LICENSE", "package/package.json"}
    found = set()
    notice = None
    # Never unpack downloaded paths. Read only the exact, expected members.
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r|gz") as src:
        for member in src:
            if member.name not in wanted:
                continue
            if member.name in found or not member.isfile() or not 0 < member.size <= 2 << 20:
                raise ValueError(f"Invalid archive member: {member.name}")
            found.add(member.name)
            with src.extractfile(member) as handle:
                contents = handle.read()
            if member.name == "package/LICENSE":
                if sha(contents) != LICENSE_HASH:
                    raise ValueError(f"Unexpected license notice: {kind}")
                notice = contents
            elif member.name == "package/package.json":
                meta = json.loads(contents)
                if (meta["name"], meta["version"], meta["license"]) != (package(kind), VERSION, LICENSE):
                    raise ValueError(f"Wrong package or license: {kind}")
            else:
                obj = json.loads(contents)
                for tag, lc, stem in inputs[member.name]:
                    for label in concepts(stem, lc, obj):
                        counters[tag][kind].update(tokens(tag, label))
    if found != wanted or not notice:
        raise ValueError(f"Missing members: {sorted(wanted - found)}")
    return notice


def build(cache, fetch):
    packs = catalogue()
    counts = {tag: {k: Counter() for k in DIGESTS} for tag in packs}
    manifest = {
        "version": VERSION,
        "license": LICENSE,
        "license_sha256": LICENSE_HASH,
        "origin": "https://github.com/unicode-org/cldr-json/releases/tag/" + VERSION,
        "sources": {kind: {"url": url(kind), "sha256": digest} for kind, digest in DIGESTS.items()},
        "generator": "python3 scripts/build-cldr-lexicons.py --cache DIR [--fetch | --check]",
        "format": "UTF-8 NFC lowercase word, TAB, positive u32 weight, LF; sorted by word.",
        "weight": "Distinct CLDR concepts containing this word. A starter prior, not usage frequency.",
        "coverage": "Character keywords/short names, dates, units, language and territory labels. Not a full dictionary.",
        "packs": {},
    }
    files = {}
    for kind in DIGESTS:
        files["LICENSE.txt"] = collect(kind, archive(cache, kind, fetch), packs, counts)
    for tag, locale in packs.items():
        words = Counter()
        sizes = {}
        sources = {}
        for kind, counter in counts[tag].items():
            sources[kind] = source_locale(kind, tag, locale)
            sizes[kind] = len(counter)
            if sources[kind] and not counter:
                raise ValueError(f"Empty category: {tag}/{kind}")
            words.update(counter)
        if not 300 < len(words) <= 100_000 or max(words.values()) > 0xffffffff:
            raise ValueError(f"Unexpected vocabulary size: {tag}")
        data = "".join(f"{w}\t{words[w]}\n" for w in sorted(words)).encode()
        files[tag + ".tsv"] = data
        manifest["packs"][tag] = {
            "locale": locale, "source_locales": sources, "category_words": sizes,
            "words": len(words), "sha256": sha(data),
        }
    files["SOURCES.json"] = (json.dumps(manifest, sort_keys=True, indent=2) + "\n").encode()
    return files


def check(folder, files):
    if folder.is_symlink() or {p.name for p in folder.iterdir()} != set(files):
        raise ValueError(f"Unexpected files in {folder}")
    for name, data in files.items():
        item = folder / name
        if item.is_symlink() or not item.is_file() or item.read_bytes() != data:
            raise ValueError(f"CLDR rebuild mismatch: {name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", required=True, type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--fetch", action="store_true", help="Download missing pinned source archives")
    mode.add_argument("--check", action="store_true", help="Compare checked-in files without writing")
    args = parser.parse_args()
    try:
        files = build(args.cache, args.fetch)
        if not args.check:
            OUTPUT.mkdir(parents=True, exist_ok=True)
            if OUTPUT.is_symlink() or any(p.name not in files or p.is_symlink() for p in OUTPUT.iterdir()):
                raise ValueError(f"Unexpected entries in {OUTPUT}")
            with tempfile.TemporaryDirectory(dir=OUTPUT.parent) as staging:
                folder = Path(staging)
                for name, raw in files.items():
                    (folder / name).write_bytes(raw)
                for item in folder.iterdir():
                    item.replace(OUTPUT / item.name)
        check(OUTPUT, files)
        print(f"Verified {len(files) - 2} CLDR {VERSION} starter packs and license.")
    except (OSError, ValueError, KeyError, TypeError, tarfile.TarError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
