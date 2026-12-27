"""Run on a full-history checkout with Python 3.11+, binutils, gcc and g++."""
from pathlib import Path
import runpy
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]


class Distribution(unittest.TestCase):
    def setUp(self):
        self.audit = runpy.run_path(str(ROOT / "scripts/audit-distribution.py"))
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.tmp = Path(temp.name)

    def compile(self, name, code, *flags, cpp=False):
        dest = self.tmp / name
        subprocess.run(["g++" if cpp else "gcc", "-x", "c++" if cpp else "c",
                        "-", *flags, "-o", dest], check=True, input=code, text=True)
        return dest

    def test_independent_mit(self):
        self.audit["project"](ROOT)
        with self.assertRaisesRegex(ValueError, "ancestry"):
            self.audit["check_history"](["cbb0bbfa"])
        with self.assertRaisesRegex(ValueError, "MIT"):
            self.audit["check_license"]("GPL", "GPL-3.0")

    def test_exclusions(self):
        self.audit["scope"](ROOT)
        for feature in ("OCR", "translate", "handwriting", "번역", "필기 인식"):
            with self.subTest(feature=feature), self.assertRaisesRegex(ValueError, "excluded"):
                self.audit["check_ui"]('button("--' + feature + '")')

    def test_no_cpp(self):
        binary = self.compile("test", "int main(void){return 0;}")
        self.assertGreater(len(self.audit["closure"]([binary])), 1)
        self.assertEqual(len(self.audit["products"](self.tmp)), 0)
        subprocess.run(["strip", binary], check=True)
        with self.assertRaisesRegex(ValueError, "stripped"):
            self.audit["closure"]([binary])

    def test_transitive_cpp(self):
        self.compile("libgate.so", '#include <iostream>\nextern "C" void gate(){std::cout << 1;}',
                     "-shared", "-fPIC", cpp=True)
        binary = self.compile("test", "void gate(void); int main(){gate();}",
                              "-L" + str(self.tmp), "-lgate", "-Wl,-rpath,$ORIGIN")
        with self.assertRaisesRegex(ValueError, "C[+][+]"):
            self.audit["closure"]([binary])

    def test_empty_object(self):
        self.compile("blank.o", "", "-c")
        self.assertEqual(len(self.audit["products"](self.tmp)), 1)

    def test_stripped_objects(self):
        for source in ("int widget(){return 1;}", "int payload = 1;", "int buffer[64];"):
            with self.subTest(source=source):
                obj = self.compile("unknown.o", source, "-c")
                subprocess.run(["strip", obj], check=True)
                with self.assertRaisesRegex(ValueError, "stripped"):
                    self.audit["products"](self.tmp)

    def test_static_cpp(self):
        obj = self.compile("widget.o", "int widget(){return 8;}", "-c", cpp=True)
        with self.assertRaisesRegex(ValueError, "C[+][+]"):
            self.audit["products"](self.tmp)
        subprocess.run(["ar", "rcs", self.tmp / "libwidget.a", obj], check=True)
        obj.unlink()
        with self.assertRaisesRegex(ValueError, "C[+][+]"):
            self.audit["products"](self.tmp)


if __name__ == "__main__":
    unittest.main()
