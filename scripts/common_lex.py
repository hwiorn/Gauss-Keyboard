"""Offline converter. See data/lexicons/common/NOTICE.md."""
import argparse
import bz2
from collections import Counter
import ctypes as ct
import hashlib
import json
from pathlib import Path
import re
import tarfile
import unicodedata as ud

OUTPUT = Path(__file__).resolve().parents[1] / "data/lexicons/common"
LOCALES = dict(x.split(":") for x in "ar:ara az:aze be:bel bg:bul bs:bos ca:cat chewing:cmn cs:ces da:dan de:deu el:ell en:eng en@dv:eng eo:epo es:spa fa:pes fi:fin fr:fra fr-ch:fra gd:gla he:heb hr:hrv hu:hun is:isl it:ita ja:jpn ko:kor lt:lit lv:lvs mk:mkd nb:nob nl:nld pinyin:cmn pl:pol pt:por ro:ron ru:rus sl:slv sr:srp sv:swe th:tha tr:tur uk:ukr".split())
CC0 = {"eng", "rus", "fra", "bel", "fin"}
ICU = ct.CDLL("libicuuc.so.74")
OPEN = ICU.ubrk_open_74
OPEN.restype = ct.c_void_p
OPEN.argtypes = [ct.c_int32, ct.c_char_p, ct.c_char_p, ct.c_int32, ct.POINTER(ct.c_int32)]
NEXT = ICU.ubrk_next_74
NEXT.argtypes = [ct.c_void_p]
CLOSE = ICU.ubrk_close_74
CLOSE.argtypes = [ct.c_void_p]
CLOSE.restype = None


def han_transform(traditional):
    lib = ct.CDLL("libicui18n.so.74")
    name = ("Simplified-Traditional" if traditional else "Traditional-Simplified").encode("utf-16le")
    open_trans = lib.utrans_openU_74
    open_trans.restype = ct.c_void_p
    status = ct.c_int32()
    handle = open_trans(name, len(name)//2, 0, None, 0, None, ct.byref(status))
    if not handle or status.value > 0:
        raise ValueError("ICU Han conversion unavailable")

    def transform(text):
        raw = text.encode("utf-16le")
        buf = ct.create_string_buffer(raw, 2048)
        size = ct.c_int32(len(raw)//2)
        limit = ct.c_int32(size.value)
        status = ct.c_int32()
        lib.utrans_transUChars_74(ct.c_void_p(handle), buf, ct.byref(size), 1024,
                                 0, ct.byref(limit), ct.byref(status))
        if status.value > 0 or size.value > 1024:
            raise ValueError("Han conversion failed")
        return buf.raw[:size.value*2].decode("utf-16le")

    import atexit
    atexit.register(lib.utrans_close_74, ct.c_void_p(handle))
    return transform


SERBIAN = str.maketrans("abcčćdđefghijklmnoprsštuvzž", "абцчћдђефгхијклмнопрсштувзж")
NAMES = {"tom", "mary", "том", "мэри", "томе", "тома", "томом", "тому", "توم", "سامي", "ليلى",
         "ماري", "トム", "メアリー", "汤姆", "湯姆", "玛丽", "瑪麗", "톰", "메리"}


def segments(text, lang):
    if lang in {"eng", "fra"}:
        yield from re.findall(r"[^\W\d_]+(?:'[^\W\d_]+)*", text.replace("’", "'"))
        return
    if lang not in {"cmn", "tha", "jpn"}:
        yield from re.findall(r"[^\W\d_]+(?:[\u0300-\u036f\u0591-\u05bd\u064b-\u065f][^\W\d_]*)*", text)
        return
    raw = text.encode("utf-16le")
    err = ct.c_int32()
    code = {"cmn": b"zh", "jpn": b"ja", "tha": b"th"}[lang]
    iterator = OPEN(1, code, raw, len(raw) // 2, ct.byref(err))
    if not iterator or err.value > 0:
        raise ValueError(f"ICU failed for {lang}")
    start = 0
    try:
        while (end := NEXT(iterator)) >= 0:
            yield raw[2 * start:2 * end].decode("utf-16le")
            start = end
    finally:
        CLOSE(iterator)


def tokens(text, lang):
    if len(text) > 300 or re.search(r"[@#:/\\\d_]|www\.|https?|\w\.\w", text, re.I):
        return set()
    words = set()
    for word in segments(ud.normalize("NFC", text), lang):
        if not 1 <= len(word) <= 48 or not word[0].isalpha():
            continue
        if not all(ch == "'" or ud.category(ch)[0] in "LM" for ch in word):
            continue
        if lang in {"jpn", "cmn", "tha", "kor"} and word.isascii():
            continue
        if lang in {"tur", "aze"}:
            word = word.replace("İ", "i").replace("I", "ı")
        word = ud.normalize("NFC", word.lower())
        if lang == "srp":
            word = word.replace("lj", "љ").replace("nj", "њ").replace("dž", "џ").translate(SERBIAN)
            if not re.fullmatch("[а-яђјљњћџ]+", word):
                continue
        if word.split("'")[0] in NAMES or (lang == "kor" and word.startswith(("톰", "메리"))):
            continue
        words.add(word)
    return words


def records(source, lang, transform=None):
    credit = set()
    counts = Counter()
    used = 0
    total = 0
    for raw in source:
        total += len(raw)
        if total > 128_000_000:
            raise ValueError("decompression limit")
        fields = raw.rstrip(b"\n").split(b"\t")
        if len(fields) < 3 or fields[1] != lang.encode():
            continue
        if lang not in CC0:
            owner = fields[3].decode()
            if not re.fullmatch(r"[\w-]{2,48}", owner) or owner.isnumeric():
                continue
        text = fields[2].decode()
        if transform and len(text) <= 300:
            text = transform(text)
        words = tokens(text, lang)
        if not words:
            continue
        if lang not in CC0:
            credit.add(owner)
        counts.update(words)
        used += 1
        if used == 30000:
            break
    if not used:
        raise ValueError("No usable sentences: " + lang)
    ordered = []
    seen = {c.casefold() for c in credit}
    for w, n in sorted(counts.items(), key=lambda pair: (-pair[1], pair[0])):
        if n < 3 or len(ordered) == 2048:
            break
        if w.casefold() not in seen:
            ordered.append(f"{w}\t{n}\n")
            seen.add(w.casefold())
    if not ordered:
        raise ValueError("No eligible terms: " + lang)
    return "".join(ordered).encode(), used, sorted(credit)


def convert(cache, output):
    expected = json.loads((OUTPUT / "sources.json").read_text())
    manifest = {"inputs": {}, "tables": {}}
    tables = {}
    for lang, variant in sorted({(code, locale if code == "cmn" else "")
                                 for locale, code in LOCALES.items()}):
        name = "cc0" if lang in CC0 else lang
        item = expected["inputs"][name]
        path = cache / name
        if not 0 < path.stat().st_size <= 61_000_000 or hashlib.sha256(path.read_bytes()).hexdigest() != item["sha256"]:
            raise ValueError("Wrong snapshot: " + name)
        if name == "cc0":
            with tarfile.open(path, "r:bz2") as arc:
                first = arc.next()
                if not first.isfile() or first.name != "sentences_CC0.csv" or first.size > 50_000_000:
                    raise ValueError("Invalid CC0 export")
                rows, used, credits = records(arc.extractfile(first), lang)
        else:
            with bz2.open(path) as data:
                transform = han_transform(variant == "chewing") if variant else None
                rows, used, credits = records(data, lang, transform)
        previous = manifest["inputs"].get(name, {}).get("credits", [])
        manifest["inputs"][name] = {**item, "credits": sorted(set(credits + previous))}
        for locale, code in LOCALES.items():
            if code == lang and (not variant or variant == locale):
                tables[locale] = rows
                manifest["tables"][locale] = dict(source=name, sentences=used, code=code,
                                                   sha256=hashlib.sha256(rows).hexdigest())
    output.mkdir(parents=True, exist_ok=True)
    for locale, rows in tables.items():
        (output / (locale + ".tsv")).write_bytes(rows)
    (output / "sources.json").write_text(json.dumps(manifest, ensure_ascii=False, indent=2, sort_keys=True) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cache", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    convert(args.cache, args.output)
