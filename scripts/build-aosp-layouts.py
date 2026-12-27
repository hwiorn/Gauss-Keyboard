#!/usr/bin/env python3
"""Resolve AOSP LatinIME XML keyboard layouts and locale moreKeys into declarative JSON."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import unicodedata
import xml.etree.ElementTree as ET

LATIN_NS = "{http://schemas.android.com/apk/res/com.android.inputmethod.latin}"

# Gauss locale -> (AOSP keyboard_layout_set name, AOSP values-<dir> locale suffix)
LOCALE_LAYOUT_SETS: dict[str, tuple[str, str]] = {
    "ar": ("arabic", "ar"),
    "az": ("qwerty", "az"),
    "be": ("east_slavic", "be"),
    "bg": ("bulgarian", "bg"),
    "bs": ("qwertz", "hr"),
    "ca": ("spanish", "ca"),
    "cs": ("qwertz", "cs"),
    "da": ("nordic", "da"),
    "de": ("qwertz", "de"),
    "el": ("greek", "el"),
    "en": ("qwerty", "en"),
    "en@dv": ("dvorak", "en"),
    "eo": ("spanish", "eo"),
    "es": ("spanish", "es"),
    "fa": ("farsi", "fa"),
    "fi": ("nordic", "fi"),
    "fr": ("azerty", "fr"),
    "fr-ch": ("swiss", "fr"),
    "gd": ("qwerty", "en"),
    "he": ("hebrew", "iw"),
    "hr": ("qwertz", "hr"),
    "hu": ("qwertz", "hu"),
    "is": ("qwerty", "is"),
    "it": ("qwerty", "it"),
    "lt": ("qwerty", "lt"),
    "lv": ("qwerty", "lv"),
    "mk": ("south_slavic", "mk"),
    "nb": ("nordic", "nb"),
    "nl": ("qwerty", "nl"),
    "pl": ("qwerty", "pl"),
    "pt": ("qwerty", "pt"),
    "ro": ("qwerty", "ro"),
    "ru": ("east_slavic", "ru"),
    "sl": ("qwertz", "sl"),
    "sr": ("south_slavic", "sr"),
    "sv": ("nordic", "sv"),
    "th": ("thai", "th"),
    "tr": ("qwerty", "tr"),
    "uk": ("east_slavic", "uk"),
}


def load_text_table(res_dir: Path, aosp_locale: str) -> dict[str, str]:
    table: dict[str, str] = {}
    candidates = [res_dir / "values" / "donottranslate-more-keys.xml"]
    if aosp_locale:
        candidates.append(res_dir / f"values-{aosp_locale}" / "donottranslate-more-keys.xml")
    for xml_path in candidates:
        if not xml_path.is_file():
            continue
        root = ET.parse(xml_path).getroot()
        for elem in root.findall("string"):
            name = elem.attrib.get("name", "")
            val = "".join(elem.itertext()).strip()
            if val.startswith('"') and val.endswith('"') and len(val) >= 2:
                val = val[1:-1]
            if name:
                table[name] = val
    return table


def unescape_spec(raw: str) -> str:
    # AOSP XML escapes like \, \| \\ \!
    return re.sub(r"\\(.)", r"\1", raw)


def resolve_text_refs(raw: str, table: dict[str, str], depth: int = 0) -> str:
    if not raw or depth > 6:
        return raw

    def repl(match: re.Match[str]) -> str:
        key = match.group(1)
        val = table.get(key, "")
        return resolve_text_refs(val, table, depth + 1)

    return re.sub(r"!text/([A-Za-z0-9_]+)", repl, raw)


def split_unescaped_commas(raw: str) -> list[str]:
    parts: list[str] = []
    buf: list[str] = []
    escaped = False
    for ch in raw:
        if escaped:
            buf.append("\\" + ch)
            escaped = False
        elif ch == "\\":
            escaped = True
        elif ch == ",":
            parts.append("".join(buf))
            buf.clear()
        else:
            buf.append(ch)
    if buf:
        parts.append("".join(buf))
    return parts


def parse_more_keys(raw: str, table: dict[str, str]) -> list[str]:
    resolved = resolve_text_refs(raw, table)
    out: list[str] = []
    seen: set[str] = set()
    for item in split_unescaped_commas(resolved):
        token = item.strip()
        if not token or token == "%" or token.startswith("!"):
            continue
        if "|" in token:
            label, code = token.split("|", 1)
            token = code if (code and not code.startswith("!")) else label
        token = unescape_spec(token).strip()
        if not token or len(token) > 8:
            continue
        if any(unicodedata.category(c).startswith("C") for c in token):
            continue
        token = unicodedata.normalize("NFC", token)
        if token not in seen:
            seen.add(token)
            out.append(token)
    return out


def parse_key_spec(raw: str, table: dict[str, str]) -> str:
    resolved = resolve_text_refs(raw, table).strip()
    if not resolved or resolved.startswith("!"):
        return ""
    if "|" in resolved:
        resolved = resolved.split("|", 1)[0]
    resolved = unescape_spec(resolved).strip()
    if not resolved or len(resolved) > 8:
        return ""
    if any(unicodedata.category(c).startswith("C") for c in resolved):
        return ""
    return unicodedata.normalize("NFC", resolved)


def resolve_xml_keys(
    xml_dir: Path,
    xml_name: str,
    table: dict[str, str],
    visited: set[str] | None = None,
) -> list[tuple[str, list[str]]]:
    if visited is None:
        visited = set()
    if xml_name in visited:
        raise ValueError(f"Cyclic XML include detected: {xml_name}")
    path = xml_dir / f"{xml_name}.xml"
    if not path.is_file():
        return []
    visited = visited | {xml_name}
    root = ET.parse(path).getroot()
    return _collect_keys(root, xml_dir, table, visited)


def _collect_keys(
    elem: ET.Element,
    xml_dir: Path,
    table: dict[str, str],
    visited: set[str],
) -> list[tuple[str, list[str]]]:
    tag = elem.tag.split("}")[-1]
    if tag == "Key":
        spec_raw = elem.attrib.get(f"{LATIN_NS}keySpec", "")
        if not spec_raw:
            return []
        spec = parse_key_spec(spec_raw, table)
        if not spec:
            return []
        more_raw = elem.attrib.get(f"{LATIN_NS}moreKeys", "")
        more = parse_more_keys(more_raw, table) if more_raw else []
        return [(spec, more)]
    if tag == "include":
        target = elem.attrib.get(f"{LATIN_NS}keyboardLayout", "")
        if target.startswith("@xml/"):
            name = target[len("@xml/") :]
            if name.startswith(("key_styles_", "row_qwerty4")):
                return []
            return resolve_xml_keys(xml_dir, name, table, visited)
        return []
    if tag == "switch":
        default = elem.find("default")
        if default is not None:
            return _collect_keys(default, xml_dir, table, visited)
        for child in elem:
            if child.tag.split("}")[-1] == "case":
                return _collect_keys(child, xml_dir, table, visited)
        return []

    keys: list[tuple[str, list[str]]] = []
    for child in elem:
        keys.extend(_collect_keys(child, xml_dir, table, visited))
    return keys


def resolve_layout_set(
    xml_dir: Path,
    res_dir: Path,
    layout_set: str,
    aosp_locale: str,
) -> dict:
    table = load_text_table(res_dir, aosp_locale)
    set_path = xml_dir / f"keyboard_layout_set_{layout_set}.xml"
    if not set_path.is_file():
        raise FileNotFoundError(f"Missing layout set: {set_path}")
    set_root = ET.parse(set_path).getroot()
    kbd_name = None
    for elem in set_root.findall("Element"):
        if elem.attrib.get(f"{LATIN_NS}elementName") == "alphabet":
            target = elem.attrib.get(f"{LATIN_NS}elementKeyboard", "")
            if target.startswith("@xml/"):
                kbd_name = target[len("@xml/") :]
                break
    if not kbd_name:
        raise ValueError(f"No alphabet element in {set_path}")

    kbd_root = ET.parse(xml_dir / f"{kbd_name}.xml").getroot()
    rows_name = None
    for inc in kbd_root.iter("include"):
        target = inc.attrib.get(f"{LATIN_NS}keyboardLayout", "")
        if target.startswith("@xml/rows_"):
            rows_name = target[len("@xml/") :]
            break
    if not rows_name:
        raise ValueError(f"No rows include in {kbd_name}.xml")

    rows_root = ET.parse(xml_dir / f"{rows_name}.xml").getroot()
    rows: list[list[str]] = []
    more_keys: dict[str, list[str]] = {}
    for row_elem in rows_root.findall("Row"):
        entries = _collect_keys(row_elem, xml_dir, table, {rows_name})
        row_specs = [spec for spec, _ in entries]
        if not row_specs:
            continue
        rows.append(row_specs)
        for spec, mores in entries:
            if mores:
                existing = more_keys.setdefault(spec, [])
                for m in mores:
                    if m != spec and m not in existing:
                        existing.append(m)
        if len(rows) == 3:
            break

    return {
        "layout_set": layout_set,
        "rows": rows,
        "more_keys": dict(sorted(more_keys.items())),
    }


def build(aosp_dir: Path, out_dir: Path, commit: str) -> dict:
    xml_dir = aosp_dir / "java/res/xml"
    res_dir = aosp_dir / "tools/make-keyboard-text/res"
    if not xml_dir.is_dir() or not res_dir.is_dir():
        raise SystemExit(f"Invalid AOSP LatinIME XML checkout: {aosp_dir}")

    layouts: dict[str, dict] = {}
    for locale, (layout_set, aosp_locale) in sorted(LOCALE_LAYOUT_SETS.items()):
        layouts[locale] = resolve_layout_set(xml_dir, res_dir, layout_set, aosp_locale)

    out_dir.mkdir(parents=True, exist_ok=True)
    payload = json.dumps(layouts, ensure_ascii=False, indent=2, sort_keys=True) + "\n"
    layouts_path = out_dir / "layouts.json"
    layouts_path.write_text(payload, encoding="utf-8")

    meta = {
        "upstream": "https://android.googlesource.com/platform/packages/inputmethods/LatinIME",
        "license": "Apache-2.0",
        "notice": "data/lexicons/aosp-latinime/NOTICE",
        "commit": commit,
        "locales": len(layouts),
        "more_keys_entries": sum(len(v["more_keys"]) for v in layouts.values()),
        "layouts_sha256": hashlib.sha256(layouts_path.read_bytes()).hexdigest(),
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
        default=Path("data/layouts/aosp"),
        help="Output directory for resolved declarative AOSP layouts JSON",
    )
    parser.add_argument("--commit", required=True, help="Pinned upstream AOSP LatinIME commit SHA")
    args = parser.parse_args()
    meta = build(args.aosp_dir, args.out_dir, args.commit)
    print(
        f"Resolved {meta['locales']} AOSP layouts ({meta['more_keys_entries']} moreKeys entries) in {args.out_dir}"
    )


if __name__ == "__main__":
    main()
