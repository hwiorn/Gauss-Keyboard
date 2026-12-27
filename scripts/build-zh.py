"""Build the Gauss toneless Chinese indices offline from Unicode 17.0.0."""
import argparse
import hashlib
import re
import unicodedata
import zipfile
from collections import defaultdict
from pathlib import Path

DATA = Path(__file__).resolve().parents[1] / "data/lexicons/zh"
SHA256 = "f7a48b2b545acfaa77b2d607ae28747404ce02baefee16396c5d2d7a8ef34b5e"
INITIALS = dict(zip("zh ch sh b p m f d t n l g k h j q x r z c s".split(),
                    "ㄓㄔㄕㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄖㄗㄘㄙ", strict=True))
FINALS = dict(zip(
    ("a o e ai ei ao ou an en ang eng er i u v ia ie iao iu ian in iang ing "
     "iong ua uo uai ui uan un uang ong ve van vn").split(),
    ("ㄚ ㄛ ㄜ ㄞ ㄟ ㄠ ㄡ ㄢ ㄣ ㄤ ㄥ ㄦ ㄧ ㄨ ㄩ ㄧㄚ ㄧㄝ ㄧㄠ ㄧㄡ ㄧㄢ ㄧㄣ ㄧㄤ ㄧㄥ "
     "ㄩㄥ ㄨㄚ ㄨㄛ ㄨㄞ ㄨㄟ ㄨㄢ ㄨㄣ ㄨㄤ ㄨㄥ ㄩㄝ ㄩㄢ ㄩㄣ").split(), strict=True))


def plain(marked):
    decomposed = unicodedata.normalize("NFD", marked.lower()).replace("u\u0308", "v")
    return re.sub("[\u0300\u0301\u0304\u030c]", "", decomposed)


def numbered(marked):
    marks = "\u0304\u0301\u030c\u0300"
    tones = [str(marks.index(c) + 1) for c in unicodedata.normalize("NFD", marked) if c in marks]
    if len(tones) > 1:
        raise ValueError("expected a single syllable")
    return plain(marked) + (tones[0] if tones else "5")


def add_reading(rows, syllables, word, weight, zhuyin):
    keyed = "".join((bopomofo(s[:-1]) if zhuyin else s[:-1]) + s[-1] for s in syllables)
    for key in (keyed, re.sub("[1-5]", "", keyed)):
        rows[key, word] = max(rows[key, word], weight)


def bopomofo(s):
    if s == "yo":
        return "ㄧㄛ"
    if s.startswith("y"):
        s = {"you": "iu", "yong": "iong"}.get(s, s)
        if s.startswith("yu"):
            s = "v" + s[2:]
        elif s.startswith("y"):
            s = s[1:] if s.startswith("yi") else "i" + s[1:]
    elif s.startswith("w"):
        s = {"wu": "u", "wei": "ui", "wen": "un", "weng": "ong"}.get(s, "u" + s[1:])
    initial = next((k for k in INITIALS if s.startswith(k)), "")
    final = s[len(initial):]
    if initial in ("zh", "ch", "sh", "r", "z", "c", "s") and final == "i":
        return INITIALS[initial]
    if initial in ("j", "q", "x") and final.startswith("u"):
        final = "v" + final[1:]
    if final not in FINALS:
        raise ValueError(f"unsupported syllable: {s}")
    return INITIALS.get(initial, "") + FINALS[final]


def phrase(line):
    spelling, simple, traditional, weight = line.split("\t")
    syllables = spelling.split(" ")
    if not (len(syllables) == len(simple) == len(traditional) and
            re.fullmatch("[一-鿿]+", simple + traditional) and
            all(re.fullmatch("[a-z]+[1-5]", s) for s in syllables) and
            0 < int(weight) <= 65535):
        raise ValueError(f"bad phrase: {line}")
    return syllables, (simple, traditional), int(weight)


def read_unihan(path):
    if hashlib.sha256(path.read_bytes()).hexdigest() != SHA256:
        raise ValueError("expected Unicode 17.0.0 Unihan.zip")
    fields = defaultdict(dict)
    with zipfile.ZipFile(path) as archive:
        for part in ("Readings", "Variants"):
            with archive.open(f"Unihan_{part}.txt") as stream:
                for raw in stream:
                    if not raw.startswith(b"U+"):
                        continue
                    code, field, data = raw.decode().strip().split("\t")
                    if field not in ("kMandarin", "kHanyuPinlu", "kTraditionalVariant", "kSimplifiedVariant"):
                        continue
                    ch = chr(int(code[2:], 16))
                    if "一" <= ch <= "鿿":
                        fields[ch][field] = data
    return fields


def build(path, output):
    fields = read_unihan(path)
    phrases = [phrase(line) for line in (DATA / "phrases.tsv").read_text(encoding="utf8").splitlines()]
    for i, (name, variant) in enumerate([("pinyin", "kSimplifiedVariant"), ("chewing", "kTraditionalVariant")]):
        rows = defaultdict(int)
        for ch, data in fields.items():
            if "kMandarin" not in data:
                continue
            variants = [v.split("<")[0] for v in data.get(variant, "").split()]
            if variants and f"U+{ord(ch):04X}" not in variants:
                continue
            reading = numbered(data["kMandarin"].split()[-i])
            if i and reading[:-1] in {"m", "ng", "hm"}:
                continue  # Syllabic consonants are outside our standard zhuyin mapping.
            # Use the more frequent simplified variant's score when available.
            group = [data] + [fields.get(chr(int(v[2:], 16)), {})
                              for v in data.get("kSimplifiedVariant", "").split()]
            frequencies = [int(n) for item in group for n in
                           re.findall(r"\((\d+)\)", item.get("kHanyuPinlu", ""))]
            add_reading(rows, [reading], ch, min(59000, max(frequencies, default=0) + 1), i)
        for syllables, words, weight in phrases:
            add_reading(rows, syllables, words[i], weight, i)
        ordered = sorted(rows, key=lambda p: (p[0], -rows[p], p[1]))
        result = "".join(f"{k}\t{w}\t{rows[k,w]}\n" for k, w in ordered)
        (output / f"{name}.tsv").write_bytes(result.encode())
        print(name, len(rows), "rows,", len({k for k, _ in rows}), "keys")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--output", type=Path, default=DATA)
    args = parser.parse_args()
    build(args.archive, args.output)
