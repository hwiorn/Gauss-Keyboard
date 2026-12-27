"""Run at repository root after building gauss-keyboard in release mode."""
import os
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

    def test_roundtrip(self):
        self.call("install")
        self.assertEqual(self.exe.read_bytes(), self.source.read_bytes())
        notice = self.exe.resolve().parent / "THIRD_PARTY_NOTICES"
        self.assertIn("2024-2026 from104", notice.read_text())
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
            if path.startswith("PKGBUILD"):
                subprocess.run(["bash", "-n", self.root / path], check=True)

    def test_deb_and_archive(self):
        subprocess.run(["packaging/build.sh", self.tmp.name, "deb"], check=True, env=dict(os.environ, GAUSS_BINARY=str(self.source)))
        deb, = self.root.glob("*.deb")
        subprocess.run(["dpkg-deb", "-x", deb, self.root], check=True)
        self.assertEqual((self.root / "usr/bin/gauss-keyboard").read_bytes(), self.source.read_bytes())
        self.assertIn("2024-2026 from104", (self.root / "usr/share/doc/gauss-keyboard/copyright").read_text())
        self.assertEqual((self.root / "usr/share/applications" / self.desktop.name).exists(), self.gui)
        archive, = self.root.glob("*.tar.gz")
        subprocess.run(["tar", "-xzf", archive, "-C", self.root], check=True)
        self.assertEqual((self.root / "gauss-keyboard").read_bytes(), self.source.read_bytes())
        self.assertEqual((self.root / "LICENSE").read_bytes(), Path("LICENSE").read_bytes())
        for filename in ("install.sh", "uninstall.sh"):
            subprocess.run([self.root / filename], cwd="/", env=dict(os.environ, HOME=self.tmp.name), check=True)


if __name__ == "__main__":
    unittest.main()
