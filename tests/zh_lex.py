import runpy
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "data/lexicons/zh"


class ChineseLexicon(unittest.TestCase):
    def test_tables(self):
        for table, pattern, examples, wrong in [
            ("pinyin", "(?:[a-z]+|(?:[a-z]+[1-5])+)", {"nihao":"你好", "zhongguo":"中国", "shijie":"世界",
                                   "chongqing":"重庆", "lv":"绿", "guo":"国"}, "國"),
            ("chewing", "(?:[ㄅ-ㄩ]+|(?:[ㄅ-ㄩ]+[1-5])+)", {"ㄋㄧㄏㄠ":"你好", "ㄓㄨㄥㄍㄨㄛ":"中國", "ㄕㄐㄧㄝ":"世界",
                                  "ㄔㄨㄥㄑㄧㄥ":"重慶", "ㄌㄩ":"綠", "ㄍㄨㄛ":"國"}, "国"),
        ]:
            rows = {}
            for line in (DATA / f"{table}.tsv").read_text(encoding="utf8").splitlines():
                key, word, weight = line.split("\t")
                self.assertRegex(key, "^" + pattern + "$")
                self.assertRegex(word, "^[一-鿿]+$")
                self.assertNotIn((key, word), rows)
                self.assertNotEqual(word, wrong)
                self.assertTrue(0 < int(weight) <= 65535)
                rows[key, word] = int(weight)
            self.assertGreater(len(rows), 15000)
            self.assertEqual(list(rows), sorted(rows, key=lambda p: (p[0], -rows[p], p[1])))
            for item in examples.items():
                self.assertIn(item, rows)

    def test_tones_and_compounds(self):
        mod = runpy.run_path(str(ROOT / "scripts/build-zh.py"))
        for text, key in [("nǐ hǎo", "ni3hao3"), ("nǚ hái", "nv3hai2"), ("mā ma", "ma1ma5")]:
            self.assertEqual("".join(map(mod["numbered"], text.split())), key)
        for name, mother, horse, hello, greeting, china, country in [
            ("pinyin", "妈", "马", "ni3hao3", "ni3hao3shi4jie4", "zhong1guo2", "中国"),
            ("chewing", "媽", "馬", "ㄋㄧ3ㄏㄠ3", "ㄋㄧ3ㄏㄠ3ㄕ4ㄐㄧㄝ4", "ㄓㄨㄥ1ㄍㄨㄛ2", "中國"),
        ]:
            pairs = {tuple(s.split("\t")[:2]) for s in
                     (DATA / f"{name}.tsv").read_text(encoding="utf8").splitlines()}
            ma = "ma" if name == "pinyin" else "ㄇㄚ"
            for key, word in [(ma+"1", mother), (ma+"3", horse), (hello, "你好"),
                              (greeting, "你好世界"), (china, country)]:
                self.assertIn((key, word), pairs)
                self.assertIn(("".join(c for c in key if not c.isdigit()), word), pairs)
            self.assertNotIn((ma+"3", mother), pairs)
            self.assertNotIn((ma+"1", horse), pairs)
        with self.assertRaises(ValueError):
            mod["phrase"]("ni3 hao9\t你好\t你好\t10")

    def test_phrase_tones(self):
        source = {r.split("\t")[0]: r.split("\t")[1] for r in
                  (DATA / "phrases.tsv").read_text(encoding="utf8").splitlines()}
        for spelling, word in [("mei2 guan1 xi5", "没关系"), ("shou3 ji1", "手机"),
                               ("lao3 shi1", "老师"), ("shang4 hai3", "上海"),
                               ("ri4 ben3", "日本")]:
            self.assertEqual(source.get(spelling), word)

    def test_conversion_and_rejection(self):
        mod = runpy.run_path(str(ROOT / "scripts/build-zh.py"))
        for marked, expected in [("nǚ","ㄋㄩ"), ("yǒu","ㄧㄡ"), ("wèi","ㄨㄟ"),
                                 ("zhī","ㄓ"), ("jùn","ㄐㄩㄣ"), ("yuán","ㄩㄢ")]:
            self.assertEqual(mod["bopomofo"](mod["plain"](marked)), expected)
        with self.assertRaises(ValueError):
            mod["bopomofo"]("xyz")
        with self.assertRaises(ValueError):
            mod["phrase"]("ni3 hao3\t你\t你好\t10")
        with self.assertRaises(ValueError):
            mod["read_unihan"](Path(__file__))


if __name__ == "__main__":
    unittest.main()
