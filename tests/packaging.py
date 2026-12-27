"""Run at repository root after building gauss-keyboard in release mode."""
import os
import shutil
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest


class Packaging(unittest.TestCase):
    def setUp(self):
        self.tmp = TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.exe = self.root / ".local/bin/gauss-keyboard"
        self.source = Path(os.environ.get("GAUSS_BINARY", "target/release/gauss-keyboard")).resolve()
        self.desktop = self.root / ".local/share/applications/io.github.hwiorn.GaussKeyboard.desktop"
        self.gui = "gui: enabled" in subprocess.check_output([self.source, "--help"], text=True).splitlines()

    def call(self, name, ok=True):
        result = subprocess.run(["scripts/" + name + ".sh"], env=dict(os.environ, HOME=self.tmp.name, GAUSS_BINARY=str(self.source)),
                                capture_output=True, text=True)
        self.assertEqual(result.returncode == 0, ok, result.stderr)

    def verify_notices(self, path):
        notices = path.read_bytes()
        for name in ("ja/LICENSE", "ja/README.md", "zh/LICENSE.txt", "zh/README.md",
                     "cldr/LICENSE.txt", "cldr/SOURCES.json", "common/NOTICE.md", "common/sources.json"):
            self.assertIn(Path("data/lexicons", name).read_bytes(), notices, name)

    def test_reject_raw_corpus(self):
        generator = self.root / "packaging/lexicon-notices.py"
        generator.parent.mkdir()
        shutil.copy("packaging/lexicon-notices.py", generator)
        lex = self.root / "data/lexicons"
        shutil.copytree("data/lexicons", lex)
        subprocess.run(["python3", "-I", generator], stdout=subprocess.DEVNULL, check=True)
        (lex / "common/sentences_CC0.csv").write_text("raw fixture")
        result = subprocess.run(["python3", "-I", generator], capture_output=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"Unexpected lexicon", result.stderr)

    def test_roundtrip(self):
        self.call("install")
        self.assertEqual(self.exe.read_bytes(), self.source.read_bytes())
        notice = self.exe.resolve().parent / "THIRD_PARTY_NOTICES"
        self.assertIn("2024-2026 from104", notice.read_text())
        self.verify_notices(notice.parent / "LEXICON_NOTICES")
        self.assertEqual(self.desktop.is_file(), self.gui)
        self.call("install", False)
        self.call("uninstall")
        self.assertFalse(self.exe.is_symlink() or self.exe.exists())

    def test_desktop_collision_and_cleanup(self):
        self.source = self.root / "fixture"
        self.source.write_text('#!/bin/sh\necho "gui: enabled"\n')
        self.source.chmod(0o755)
        self.desktop.parent.mkdir(parents=True)
        self.desktop.write_text("mine")
        self.call("install", False)
        self.assertEqual(self.desktop.read_text(), "mine")
        self.desktop.unlink()
        self.call("install")
        text = self.desktop.read_text()
        self.assertIn("X-KDE-Wayland-VirtualKeyboard=true", text)
        self.assertIn(f'Exec="{self.exe}" --keyboard', text)
        self.desktop.write_text("changed")
        self.call("uninstall", False)
        self.desktop.write_text(text)
        self.call("uninstall")
        self.assertFalse(self.desktop.exists())

    def test_foreign_files_are_preserved(self):
        self.exe.parent.mkdir(parents=True)
        self.exe.write_text("mine")
        self.call("install", False)
        self.call("uninstall", False)
        self.assertEqual(self.exe.read_text(), "mine")
        self.exe.unlink()
        self.exe.symlink_to("foreign")
        self.call("install", False)
        self.assertEqual(str(self.exe.readlink()), "foreign")

    def test_modified_binary(self):
        self.call("install")
        self.exe.write_bytes(b"changed")
        self.call("uninstall", False)
        self.assertEqual(self.exe.read_bytes(), b"changed")

    def test_templates_require_stable_version_and_real_files(self):
        args = ["python3", "packaging/recipes.py", "v1.2.3", self.tmp.name]
        self.assertNotEqual(subprocess.call(args, stderr=subprocess.PIPE), 0)
        for arch in ["x86_64", "aarch64"]:
            (self.root / f"gauss-keyboard-linux-{arch}.tar.gz").write_text(arch)
        (self.root / "gauss-keyboard-1.2.3-source.tar.gz").write_text("source")
        self.assertNotEqual(subprocess.call(args[:2] + ["v0.1.0", self.tmp.name], stderr=subprocess.PIPE), 0)
        subprocess.run(args, check=True)
        import hashlib
        for path, inputs in [("PKGBUILD", ["source"]),
                             ("PKGBUILD-bin", ["x86_64", "aarch64"]),
                             ("gauss-keyboard.rb", ["x86_64", "aarch64"])]:
            recipe = (self.root / path).read_text()
            for contents in inputs:
                self.assertIn(hashlib.sha256(contents.encode()).hexdigest(), recipe)
            self.assertIn("LEXICON_NOTICES", (self.root / path).read_text())
            if path.startswith("PKGBUILD"):
                subprocess.run(["bash", "-n", self.root / path], check=True)

    def test_deb_and_archive(self):
        subprocess.run(["packaging/build.sh", self.tmp.name, "deb"], check=True, env=dict(os.environ, GAUSS_BINARY=str(self.source)))
        deb, = self.root.glob("*.deb")
        subprocess.run(["dpkg-deb", "-x", deb, self.root], check=True)
        self.assertEqual((self.root / "usr/bin/gauss-keyboard").read_bytes(), self.source.read_bytes())
        self.assertIn("2024-2026 from104", (self.root / "usr/share/doc/gauss-keyboard/copyright").read_text())
        self.assertEqual((self.root / "usr/share/applications" / self.desktop.name).exists(), self.gui)
        self.verify_notices(self.root / "usr/share/doc/gauss-keyboard/LEXICON_NOTICES")
        archive, = self.root.glob("*.tar.gz")
        subprocess.run(["tar", "-xzf", archive, "-C", self.root], check=True)
        self.assertEqual((self.root / "gauss-keyboard").read_bytes(), self.source.read_bytes())
        self.assertEqual((self.root / "LICENSE").read_bytes(), Path("LICENSE").read_bytes())
        self.verify_notices(self.root / "LEXICON_NOTICES")
        refused = subprocess.run([self.root / "install.sh"], cwd="/", env=dict(HOME=self.tmp.name))
        self.assertNotEqual(refused.returncode, 0)
        if os.environ.get("GAUSS_REQUIRE_GUI") == "1":
            for tool in ("gauss-asr", "gauss-vad"):
                self.assertEqual((self.root / (tool + ".NOTICES")).read_bytes(),
                                 Path("tools", tool, "THIRD_PARTY_NOTICES").read_bytes())
                self.assertTrue(os.access(self.root / tool, os.X_OK))


if __name__ == "__main__":
    unittest.main()
