#!/usr/bin/env python3
"""Build normalized Gauss starter lexicons from upstream AOSP LatinIME wordlists (Apache-2.0)."""
from __future__ import annotations

import argparse
import gzip
import hashlib
import json
from pathlib import Path
import shutil
import unicodedata

# Upstream AOSP LatinIME wordlist filename stem -> Gauss locale ID(s).
LOCALE_MAP: dict[str, list[str]] = {
    "cs": ["cs"],
    "da": ["da"],
    "de": ["de"],
    "el": ["el"],
    "en": ["en", "en@dv"],
    "en_US": ["en", "en@dv"],
    "en_GB": ["en", "en@dv"],
    "es": ["es"],
    "fi": ["fi"],
    "fr": ["fr", "fr-ch"],
    "hr": ["hr"],
    "it": ["it"],
    "iw": ["he"],
    "lt": ["lt"],
    "lv": ["lv"],
    "nb": ["nb"],
    "nl": ["nl"],
    "pl": ["pl"],
    "pt_BR": ["pt"],
    "pt_PT": ["pt"],
    "ro": ["ro"],
    "ru": ["ru"],
    "sl": ["sl"],
    "sr": ["sr"],
    "sv": ["sv"],
    "tr": ["tr"],
}

JOINERS = {"-", "'", "’"}


def normalize_word(locale: str, text: str) -> str:
    turkic = locale in ("tr", "az")
    chars: list[str] = []
    for ch in unicodedata.normalize("NFC", text):
        if ch == "I" and turkic:
            chars.append("ı")
        elif ch == "İ" and turkic:
            chars.append("i")
        elif ch in ("’", "‘", "ʼ"):
            chars.append("'")
        else:
            chars.append(ch.lower())
    return unicodedata.normalize("NFC", "".join(chars))


def is_valid_word(word: str, freq: int) -> bool:
    if freq <= 0 or not word or len(word) > 64:
        return False
    if not word[0].isalpha() or word[-1] in JOINERS:
        return False
    for ch in word:
        if ch.isalpha() or ch in JOINERS:
            continue
        if unicodedata.category(ch).startswith("M"):
            continue
        return False
    return True


def parse_combined_lines(lines, locale: str) -> dict[str, int]:
    words: dict[str, int] = {}
    for raw in lines:
        line = raw.strip()
        if not line.startswith("word="):
            continue
        fields: dict[str, str] = {}
        for part in line.split(","):
            if "=" in part:
                k, v = part.split("=", 1)
                fields[k] = v
        if fields.get("possibly_offensive") == "true" or fields.get("not_a_word") == "true":
            continue
        flags = fields.get("flags", "")
        if "offensive" in flags:
            continue
        word_raw = fields.get("word", "")
        freq_raw = fields.get("f", "")
        if not word_raw or not freq_raw.isdigit():
            continue
        freq = int(freq_raw)
        word = normalize_word(locale, word_raw)
        if not is_valid_word(word, freq):
            continue
        prev = words.get(word, 0)
        if freq > prev:
            words[word] = freq
    return words


def build(aosp_dir: Path, out_dir: Path, commit: str, max_words: int = 15000) -> dict:
    dict_dir = aosp_dir / "dictionaries"
    notice_src = aosp_dir / "NOTICE"
    if not dict_dir.is_dir() or not notice_src.is_file():
        raise SystemExit(f"Invalid AOSP LatinIME checkout: {aosp_dir}")

    merged: dict[str, dict[str, int]] = {}
    sources_used: dict[str, list[str]] = {}
    for gz in sorted(dict_dir.glob("*_wordlist.combined.gz")):
        stem = gz.name[: -len("_wordlist.combined.gz")]
        targets = LOCALE_MAP.get(stem)
        if not targets:
            continue
        with gzip.open(gz, "rt", encoding="utf-8", errors="strict") as handle:
            raw_lines = handle.readlines()
        for locale in targets:
            parsed = parse_combined_lines(raw_lines, locale)
            bucket = merged.setdefault(locale, {})
            for w, f in parsed.items():
                if f > bucket.get(w, 0):
                    bucket[w] = f
            sources_used.setdefault(locale, []).append(gz.name)

    out_dir.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(notice_src, out_dir / "NOTICE")

    summary: dict[str, dict] = {}
    for locale in sorted(merged):
        items = sorted(merged[locale].items(), key=lambda kv: (-kv[1], kv[0]))[:max_words]
        tsv_bytes = "".join(f"{w}\t{f}\n" for w, f in items).encode("utf-8")
        target_path = out_dir / f"{locale}.tsv"
        target_path.write_bytes(tsv_bytes)
        summary[locale] = {
            "sources": sorted(sources_used[locale]),
            "words": len(items),
            "sha256": hashlib.sha256(tsv_bytes).hexdigest(),
        }

    meta = {
        "upstream": "https://android.googlesource.com/platform/packages/inputmethods/LatinIME",
        "license": "Apache-2.0",
        "commit": commit,
        "max_words_per_locale": max_words,
        "notice_sha256": hashlib.sha256((out_dir / "NOTICE").read_bytes()).hexdigest(),
        "locales": summary,
    }
    (out_dir / "SOURCES.json").write_text(
        json.dumps(meta, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    return meta


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("aosp_dir", type=Path, help="Path to sparse AOSP LatinIME checkout")
    parser.add_argument(
        "--out-dir",
        type=Path,
        default=Path("data/lexicons/aosp-latinime"),
        help="Output directory for normalized TSV lexicons and NOTICE",
    )
    parser.add_argument("--commit", required=True, help="Pinned upstream AOSP LatinIME commit SHA")
    parser.add_argument("--max-words", type=int, default=15000)
    args = parser.parse_args()
    meta = build(args.aosp_dir, args.out_dir, args.commit, args.max_words)
    total = sum(v["words"] for v in meta["locales"].values())
    print(f"Built {len(meta['locales'])} AOSP locales ({total} total words) in {args.out_dir}")


if __name__ == "__main__":
    main()
