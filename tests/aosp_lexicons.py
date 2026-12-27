#!/usr/bin/env python3
"""Unit and contract tests for AOSP LatinIME wordlist conversion."""
from __future__ import annotations

import gzip
import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "data/lexicons/aosp-latinime"


def load_builder():
    spec = importlib.util.spec_from_file_location(
        "build_aosp_lexicons", ROOT / "scripts/build-aosp-lexicons.py"
    )
    mod = importlib.util.module_from_spec(spec)
    assert spec and spec.loader
    spec.loader.exec_module(mod)
    return mod


class AospLexiconsTest(unittest.TestCase):
    def test_parser_filters_offensive_normalizes_and_maps_locales(self):
        mod = load_builder()
        with tempfile.TemporaryDirectory() as tmp:
            aosp = Path(tmp) / "aosp"
            (aosp / "dictionaries").mkdir(parents=True)
            (aosp / "NOTICE").write_text("Apache License 2.0\n", encoding="utf-8")

            with gzip.open(aosp / "dictionaries/en_US_wordlist.combined.gz", "wt", encoding="utf-8") as f:
                f.write("dictionary=main:en_us,locale=en_US\n")
                f.write(" word=Hello,f=200,flags=\n")
                f.write(" word=badword,f=150,possibly_offensive=true\n")
                f.write(" word=nope,f=120,not_a_word=true\n")
                f.write("  bigram=world,f=90\n")
                f.write(" word=can’t,f=180,flags=\n")
            with gzip.open(aosp / "dictionaries/en_GB_wordlist.combined.gz", "wt", encoding="utf-8") as f:
                f.write("dictionary=main:en_gb,locale=en_GB\n")
                f.write(" word=hello,f=210,flags=\n")
                f.write(" word=colour,f=140,flags=\n")
            with gzip.open(aosp / "dictionaries/iw_wordlist.combined.gz", "wt", encoding="utf-8") as f:
                f.write("dictionary=main:iw,locale=iw\n")
                f.write(" word=שלום,f=190,flags=\n")
            with gzip.open(aosp / "dictionaries/tr_wordlist.combined.gz", "wt", encoding="utf-8") as f:
                f.write("dictionary=main:tr,locale=tr\n")
                f.write(" word=Irmak,f=170,flags=\n")
                f.write(" word=İstanbul,f=195,flags=\n")

            out = Path(tmp) / "out"
            meta = mod.build(aosp, out, "deadbeef", max_words=100)
            self.assertEqual(meta["license"], "Apache-2.0")
            self.assertIn("en", meta["locales"])
            self.assertIn("en@dv", meta["locales"])
            self.assertIn("he", meta["locales"])
            self.assertIn("tr", meta["locales"])

            en_rows = dict(
                line.split("\t") for line in (out / "en.tsv").read_text(encoding="utf-8").splitlines()
            )
            self.assertEqual(en_rows["hello"], "210")
            self.assertEqual(en_rows["colour"], "140")
            self.assertEqual(en_rows["can't"], "180")
            self.assertNotIn("badword", en_rows)
            self.assertNotIn("nope", en_rows)
            self.assertNotIn("world", en_rows)

            he_rows = dict(
                line.split("\t") for line in (out / "he.tsv").read_text(encoding="utf-8").splitlines()
            )
            self.assertEqual(he_rows["שלום"], "190")

            tr_rows = dict(
                line.split("\t") for line in (out / "tr.tsv").read_text(encoding="utf-8").splitlines()
            )
            self.assertEqual(tr_rows["ırmak"], "170")
            self.assertEqual(tr_rows["istanbul"], "195")

    def test_generated_aosp_lexicons_contract(self):
        self.assertTrue((DATA / "NOTICE").is_file())
        self.assertTrue((DATA / "SOURCES.json").is_file())
        meta = json.loads((DATA / "SOURCES.json").read_text(encoding="utf-8"))
        self.assertEqual(meta["license"], "Apache-2.0")
        self.assertEqual(len(meta["commit"]), 40)
        self.assertEqual(
            hashlib.sha256((DATA / "NOTICE").read_bytes()).hexdigest(),
            meta["notice_sha256"],
        )
        self.assertGreaterEqual(len(meta["locales"]), 24)
        for locale, info in meta["locales"].items():
            path = DATA / f"{locale}.tsv"
            raw = path.read_bytes()
            self.assertEqual(hashlib.sha256(raw).hexdigest(), info["sha256"], locale)
            self.assertTrue(raw.endswith(b"\n"), locale)
            self.assertNotIn(b"\r", raw, locale)
            lines = raw.decode("utf-8").splitlines()
            self.assertEqual(len(lines), info["words"], locale)
            self.assertGreater(len(lines), 100, locale)
            self.assertLessEqual(len(lines), 15000, locale)


if __name__ == "__main__":
    unittest.main()
