"""Run offline via python3 -B tests/common_lex.py (Ubuntu 24.04)."""
import hashlib
import json
from pathlib import Path
import re
import runpy
import unittest
import unicodedata

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "data/lexicons/common"


class Frequencies(unittest.TestCase):
    def test_conversion(self):
        module = runpy.run_path(str(ROOT / "scripts/common_lex.py"))
        split = module["tokens"]
        self.assertEqual(split("Hello HELLO hello", "eng"), {"hello"})
        for bad in ("abc@example.com", "https://example.com", "@test", "+33612345678"):
            self.assertEqual(split(bad, "eng"), set())
        for lang, sentence in [("jpn", "明日は休みです"), ("cmn", "今天早上天气很好"), ("tha", "ฉันชอบกินข้าว")]:
            self.assertGreater(len(split(sentence, lang)), 1)

    def test_locale_tokens(self):
        split = runpy.run_path(str(ROOT / "scripts/common_lex.py"))["tokens"]
        for lang, sentence, expected in [
            ("eng", "Tom’s don't won't he's", {"don't", "won't", "he's"}),
            ("fra", "L’école d'accord", {"l'école", "d'accord"}),
            ("tur", "İYİ IŞIK", {"iyi", "ışık"}),
            ("aze", "İKİ QIZ", {"iki", "qız"}),
            ("srp", "Džak љубав ljubav", {"џак", "љубав"}),
            ("kor", "톰은 여기", {"여기"}),
            ("ara", "سامي هنا", {"هنا"}),
        ]:
            with self.subTest(lang=lang):
                self.assertEqual(split(sentence, lang), expected)

    def test_scripts(self):
        chars = lambda lang: set((DATA / (lang + ".tsv")).read_text())
        self.assertTrue("學" in chars("chewing") and "学" not in chars("chewing"))
        self.assertTrue("学" in chars("pinyin") and "學" not in chars("pinyin"))
        self.assertNotRegex("".join(chars("sr")), "[a-zA-Z]")
        for locale in ("en", "fr"):
            self.assertIn("'", chars(locale))
        for locale in ("tr", "az"):
            self.assertNotIn("\u0307", chars(locale))

    def test_data(self):
        manifest = json.loads((DATA / "sources.json").read_text())
        ids = set(re.findall(r'^\("([^"]+)"', (ROOT / "src/language/catalogue.rs").read_text(), re.M))
        self.assertEqual(set(manifest["tables"]), ids)
        for locale in ids:
            info = manifest["tables"][locale]
            src = manifest["inputs"][info["source"]]
            self.assertTrue(src["url"].startswith("https://downloads.tatoeba.org/exports/"))
            self.assertRegex(src["sha256"], "^[a-f0-9]{64}$")
            self.assertTrue(src["license"] == "CC0-1.0" or src["credits"])
            raw = (DATA / (locale + ".tsv")).read_bytes()
            self.assertEqual(hashlib.sha256(raw).hexdigest(), info["sha256"])
            rows = [line.split("\t") for line in raw.decode().splitlines()]
            self.assertTrue(0 < len(rows) <= 2048, locale)
            self.assertEqual(len({w.casefold() for w, _ in rows}), len(rows))
            self.assertEqual(rows, sorted(rows, key=lambda x: (-int(x[1]), x[0])))
            for word, count in rows:
                self.assertEqual(word, unicodedata.normalize("NFC", word))
                self.assertTrue(all(unicodedata.category(c)[0] in "LM" for c in word if c != "'"))
                self.assertTrue(1 <= len(word) <= 64 and 3 <= int(count) <= info["sentences"])
        self.assertIn("the\t", (DATA / "en.tsv").read_text())
        self.assertIn("나는\t", (DATA / "ko.tsv").read_text())


if __name__ == "__main__":
    unittest.main()
