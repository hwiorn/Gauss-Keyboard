"""Offline checks for the separately licensed CLDR starter data."""
import hashlib
import importlib.util
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts/build-cldr-lexicons.py"
OUTPUT = ROOT / "data/lexicons/cldr"


class StarterTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        spec = importlib.util.spec_from_file_location("cldr", SCRIPT)
        cls.cldr = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(cls.cldr)

    def test_only_normalized_words_in_the_expected_script(self):
        tokens = self.cldr.tokens
        self.assertEqual(tokens("fr", "Café CAFÉ l’été avant-hier"), {"café", "l'été", "avant-hier"})
        self.assertEqual(tokens("tr", "İZMİR IŞIK"), {"izmir", "ışık"})
        self.assertEqual(tokens("ko", "세계 hello 243"), {"세계"})
        self.assertEqual(tokens("pinyin", "今天 TODAY"), {"今天"})
        self.assertEqual(tokens("ja", "明日 キーボード"), {"明日", "キーボード"})
        self.assertEqual(tokens("en", "x" * 65), set())
        self.assertEqual(tokens("en", "hеllo"), set())  # Cyrillic е, not Latin e

    def test_repeated_keywords_count_once_per_concept(self):
        sample = {"annotations": {"identity": {"language": "en"}, "annotations": {
            "🐈": {"default": ["Cat", "cat"], "tts": ["cat"]},
            "🐱": {"default": ["cat", "smile"], "tts": ["cat face"]},
        }}}
        groups = self.cldr.concepts("annotations", "en", sample)
        self.assertEqual(sum("cat" in self.cldr.tokens("en", g) for g in groups), 2)
        with self.assertRaises(ValueError):
            list(self.cldr.concepts("annotations", "ko", sample))

    def test_unit_disambiguation_is_not_scored_as_a_word(self):
        sample = {"main": {"eo": {"identity": {"language": "eo"}, "units": {"long": {
            "length-rin": {"displayName": "rin [JP]", "unitPattern-count-other": "{0} rin [JP]"}
        }}}}}
        text = next(self.cldr.concepts("units", "eo", sample))
        self.assertEqual(self.cldr.tokens("eo", text), {"rin"})

    def test_cache_never_falls_back_to_network(self):
        with tempfile.TemporaryDirectory() as d, patch("urllib.request.urlopen", side_effect=AssertionError):
            cache = Path(d)
            with self.assertRaises(FileNotFoundError):
                self.cldr.archive(cache, "annotations", False)
            (cache / "cldr-annotations-full-48.0.0.tgz").write_bytes(b"not CLDR")
            with self.assertRaisesRegex(ValueError, "SHA-256"):
                self.cldr.archive(cache, "annotations", False)
            with self.assertRaisesRegex(ValueError, "SHA-256"):
                self.cldr.archive(cache, "annotations", True)

    def test_invalid_ids_and_duplicates_are_rejected(self):
        for ids in [[("en", "en")] * 43, [("../x", "eo")], [("en", "zh")]]:
            with self.assertRaises(ValueError):
                self.cldr.validate_catalogue(ids)

    def test_each_pack_has_auditable_content_and_a_real_checksum(self):
        manifest = json.loads((OUTPUT / "SOURCES.json").read_bytes())
        self.assertEqual(manifest["license"], "Unicode-3.0")
        self.assertEqual(len(manifest["sources"]), 4)
        self.assertEqual(manifest["version"], "48.0.0")
        self.assertEqual(len(manifest["packs"]), 43)
        self.assertEqual(set(manifest["packs"]), set(self.cldr.catalogue()))
        self.assertEqual(hashlib.sha256((OUTPUT / "LICENSE.txt").read_bytes()).hexdigest(),
                         "b4c0ae8ef04f7059f96ce5bbe0467f9fe6f6d81bbe13517701dfeb961fb4d0b6")
        for locale, info in manifest["packs"].items():
            raw = (OUTPUT / f"{locale}.tsv").read_bytes()
            with self.subTest(locale=locale):
                self.assertEqual(hashlib.sha256(raw).hexdigest(), info["sha256"])
                rows = raw.decode().splitlines()
                self.assertTrue(raw.endswith(b"\n"))
                self.assertEqual(len(rows), info["words"])
                self.assertGreater(len(rows), 300)
                self.assertGreater(info["category_words"]["dates"], 5)
                if locale != "eo":
                    self.assertGreater(info["category_words"]["annotations"], 300)
                words = []
                for row in rows:
                    word, weight = row.split("\t")
                    words.append(word)
                    self.assertEqual(self.cldr.tokens(locale, word), {word})
                    self.assertTrue(0 < int(weight) <= 0xffffffff)
                self.assertEqual(words, sorted(set(words)))

    def test_regional_and_input_method_aliases_preserve_real_scripts(self):
        def words(tag):
            return set(row.split("\t")[0] for row in (OUTPUT / f"{tag}.tsv").read_text().splitlines())
        for locale, expected in {"ja":"明日", "chewing":"今天", "pinyin":"今天", "ko":"오늘",
                                  "en@dv":"tomorrow", "fr-ch":"demain", "eo":"morgaŭ",
                                  "sr":"данас", "nb":"i"}.items():
            with self.subTest(locale=locale):
                self.assertIn(expected, words(locale))
        self.assertEqual(words("en"), words("en@dv"))
        self.assertIn("電話", words("chewing"))
        self.assertIn("电话", words("pinyin"))

    def test_changes_including_unexpected_files_block_offline_verification(self):
        with tempfile.TemporaryDirectory() as d:
            tmp = Path(d)
            (tmp / "LICENSE.txt").write_bytes(b"wrong")
            with self.assertRaises(ValueError):
                self.cldr.check(tmp, {"LICENSE.txt": b"license"})
            with self.assertRaises(ValueError):
                self.cldr.check(tmp, {})


if __name__ == "__main__":
    unittest.main()
