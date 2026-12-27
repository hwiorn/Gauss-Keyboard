"""Static trace integrity only. Never imports test targets or runs mapped commands."""
import ast
from collections import Counter
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[1]


def read(path):
    source = (ROOT / path).resolve()
    if not source.is_relative_to(ROOT) or not source.is_file():
        raise ValueError(path)
    return source.read_text(encoding="utf-8")


class AcceptanceTrace(unittest.TestCase):
    def test_trace(self):
        rows = [line.strip("|").split("|") for line in
                read("docs/research/acceptance-status.md").splitlines()
                if line.startswith("|REQ-")]
        ids = re.findall(r"</a>(REQ-[A-Z]+-\d+)", read("docs/interviews/2026-12-27-gauss.md"))
        self.assertEqual(len(set(ids)), 71)
        self.assertEqual(Counter(row[0] for row in rows), Counter(ids))
        for req, kind, code, ref, scope, gap in rows:
            with self.subTest(req=req):
                self.assertTrue(scope.strip() and gap.strip())
                self.assertIn(kind, ("부분", "공백"))
                self.assertTrue(read(code))
                if kind == "공백":
                    self.assertEqual(ref, "-")
                    continue
                file, symbol = ref.split("::")
                source = read(file)
                if file.endswith(".rs"):
                    self.assertRegex(source, r"(?m)^\s*#\[test\]\s*(?:#\[[^\n]*\]\s*)*fn\s+"
                                     + re.escape(symbol) + r"\s*\(")
                else:
                    self.assertTrue(file.endswith(".py") and symbol.startswith("test_"))
                    self.assertIn(symbol, {f.name for f in ast.walk(ast.parse(source))
                                           if isinstance(f, ast.FunctionDef)})


if __name__ == "__main__":
    unittest.main()
