"""Synthetic offline release metadata and test-only attestation verifier."""
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import runpy
import shutil
import subprocess
import tarfile
import tempfile
import unittest
from unittest.mock import patch


class Update(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name)
        env = patch.dict(os.environ, HOME=str(self.home), GAUSS_BINARY="")
        env.start()
        self.addCleanup(env.stop)
        self.archive = self.home / "archive"
        self.archive.mkdir()
        for path in ("scripts/install.sh", "scripts/uninstall.sh", "LICENSE",
                     "packaging/THIRD_PARTY_NOTICES", "packaging/gauss-kde",
                     "packaging/gauss-update", "packaging/io.github.hwiorn.GaussKeyboard.desktop",
                     "vendor/gpui_platform_linux/LICENSE-APACHE",
                     "vendor/gpui_platform_linux/NOTICE-GAUSS"):
            shutil.copy(path, self.archive)
        self.binary("1.0.0")
        subprocess.run([self.archive / "install.sh"], check=True)
        self.path = self.home / ".local/bin/gauss-update"
        self.data = self.path.resolve().parent
        self.main = runpy.run_path(str(self.path))["main"]
        self.binary("1.1.0")
        self.asset = f"gauss-keyboard-linux-{platform.machine()}.tar.gz"
        self.tag = "v1.1.0"
        self.urls = []
        self.package()
        network = patch.dict(self.main.__globals__, fetch=self.fetch)
        network.start()
        self.addCleanup(network.stop)
        self.verifier = self.home / "gh"
        self.verifier.write_text('#!/bin/sh\nprintf "%s\\n" "$@" > "$0.args"\n')
        self.verifier.chmod(0o755)
        self.assertEqual(self.main.__globals__.get("GH"), "/usr/bin/gh")
        self.main.__globals__["GH"] = str(self.verifier)

    def binary(self, version):
        path = self.archive / "gauss-keyboard"
        path.write_text(f'#!/bin/sh\necho "gauss-keyboard {version}"\n')
        path.chmod(0o755)

    def package(self, extra=None):
        output = io.BytesIO()
        with tarfile.open(fileobj=output, mode="w:gz") as tar:
            tar.add(self.archive, arcname=".")
            if extra:
                tar.addfile(extra)
        self.blobs = {self.asset: output.getvalue(), "provenance.jsonl": b"test-only"}
        self.digest = hashlib.sha256(self.blobs[self.asset]).hexdigest()

    def fetch(self, url, limit):
        self.urls.append(url)
        if url.endswith("/latest"):
            self.assertEqual(url, "https://api.github.com/repos/hwiorn/Gauss-Keyboard/releases/latest")
            return json.dumps(dict(tag_name=self.tag, draft=False, prerelease=False,
                                   assets=[dict(name=name, digest="sha256:" +
                                                (self.digest if name == self.asset else hashlib.sha256(blob).hexdigest()))
                                           for name, blob in self.blobs.items()])).encode()
        return self.blobs[url.rsplit("/", 1)[1]]

    def test_portable_ignores_override(self):
        subprocess.run([self.archive / "uninstall.sh"], check=True)
        os.environ["GAUSS_BINARY"] = "/bin/false"
        subprocess.run([self.archive / "install.sh"], check=True)
        self.assertEqual((self.data / "gauss-keyboard").read_bytes(),
                         (self.archive / "gauss-keyboard").read_bytes())

    def test_non_standalone_never_requests(self):
        for channel in ("source", "package", "unknown", ""):
            (self.data / "channel").write_text(channel + "\n")
            with self.assertRaises(ValueError):
                self.main(["check"])
        (self.data / "channel").write_text("standalone\n")
        (self.data / "gauss-keyboard").write_text("tampered")
        with self.assertRaises(ValueError):
            self.main(["check"])
        self.assertFalse(self.urls)

    def test_authenticated_upgrade(self):
        self.assertEqual(self.main(["check"]), "available v1.1.0")
        self.assertEqual(len(self.urls), 1)
        self.assertEqual(self.main(["install", self.tag, "--confirm"]), "installed v1.1.0")
        args = (self.home / "gh.args").read_text()
        for arg in ("--repo\nhwiorn/Gauss-Keyboard", "--source-ref\nrefs/tags/v1.1.0",
                    "--signer-workflow\nhwiorn/Gauss-Keyboard/.github/workflows/release.yml",
                    "--deny-self-hosted-runners", "--bundle"):
            self.assertIn(arg, args)
        self.assertEqual(self.main(["check"]), "current")
        subprocess.run([self.archive / "uninstall.sh"], check=True)
        self.assertFalse(self.path.is_symlink())

    def test_downgrade_mutable_tag_and_consent(self):
        with self.assertRaises(ValueError):
            self.main(["install", self.tag])
        self.assertFalse(self.urls)
        for self.tag in ("v0.9.9", "v1.0.0", "v2.0.0-rc1", "v1.01.0"):
            with self.assertRaises(ValueError):
                self.main(["install", self.tag, "--confirm"])
        self.assertFalse((self.home / "gh.args").exists())

    def test_bad_digest_or_signature(self):
        self.digest = "0" * 64
        with self.assertRaises(ValueError):
            self.main(["install", self.tag, "--confirm"])
        self.assertFalse((self.home / "gh.args").exists())
        self.package()
        self.verifier.write_text("#!/bin/sh\nexit 1\n")
        with self.assertRaises(subprocess.CalledProcessError):
            self.main(["install", self.tag, "--confirm"])
        self.assertIn("1.0.0", (self.data / "gauss-keyboard").read_text())

    def test_unsafe_archive(self):
        for name in ("../oops", "/oops", "gauss-keyboard", "extra", "link"):
            entry = tarfile.TarInfo(name)
            if name == "link":
                entry.type = tarfile.SYMTYPE
                entry.linkname = "/"
            self.package(entry)
            with self.assertRaises(ValueError):
                self.main(["install", self.tag, "--confirm"])
        self.assertIn("1.0.0", (self.data / "gauss-keyboard").read_text())


if __name__ == "__main__":
    unittest.main()
