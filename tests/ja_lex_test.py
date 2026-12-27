import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "data/lexicons/ja"
BUILD = ROOT / "scripts/build-ja-lexicon.py"


class JapaneseLexicon(unittest.TestCase):
    def test_contract(self):
        rows = []
        candidates = {}
        raw = (DATA / "readings.tsv").read_bytes()
        self.assertEqual(hashlib.sha256(raw).hexdigest(),
                         "6ba958dc4d9d519fcf9d319933ecdaa5fa8f04a0ef6a0f8c27ce7467b01a7e78")
        self.assertTrue(raw.endswith(b"\n"))
        self.assertNotIn(b"\r", raw)
        for line in raw.decode().splitlines():
            reading, surface, cost = line.split("\t")
            self.assertRegex(reading, r"^[ぁ-ゖー]{1,24}$")
            self.assertRegex(surface, r"^[一-龯々ぁ-ゖァ-ヺー]{1,32}$")
            self.assertTrue(0 <= int(cost) <= 65535)
            rows.append((reading, int(cost), surface))
            group = candidates.setdefault(reading, [])
            self.assertNotIn(surface, group)
            group.append(surface)
            self.assertLessEqual(len(group), 8)
        self.assertEqual(rows, sorted(rows))
        self.assertTrue(60000 <= len(rows) <= 100000)
        self.assertGreaterEqual(len(candidates), 40000)
        for key, expected in [
            ("にほん", "日本"), ("きょう", "今日"), ("とうきょう", "東京"),
            ("かんじ", "漢字"), ("よろしくおねがいします", "よろしくお願いします"),
            ("がっこう", "学校"), ("にほんご", "日本語"), ("たべる", "食べる")
        ]:
            self.assertEqual(candidates[key][0], expected)
        self.assertIn("感じ", candidates["かんじ"])

    def test_notice(self):
        self.assertEqual(hashlib.sha256((DATA / "LICENSE").read_bytes()).hexdigest(),
                         "fca02d9adb601d101eccdf3131119abfff2d9c825ef5c759d7a89ebbaa972099")

    def test_bad_source(self):
        with tempfile.TemporaryDirectory() as tmp:
            fixture = Path(tmp) / "archive"
            fixture.write_bytes(b"unverified")
            output = Path(tmp) / "out"
            result = subprocess.run([sys.executable, BUILD, fixture, "--out-dir", output],
                                    capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("SHA-256", result.stderr)
            self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
