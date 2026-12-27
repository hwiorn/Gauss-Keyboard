import os
from pathlib import Path
import subprocess
import tempfile
import unittest


class Delivery(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name)
        self.binary = self.home / "gui"
        self.binary.write_text('#!/bin/sh\necho "gui: enabled"\n')
        self.binary.chmod(0o755)
        self.env = dict(HOME=tmp.name, XDG_CONFIG_HOME=str(self.home / ".config"),
                        PATH=f"{tmp.name}:/usr/bin:/bin", GAUSS_BINARY=str(self.binary))
        self.executable = self.home / ".local/bin/gauss-keyboard"
        self.helper = self.home / ".local/bin/gauss-kde"
        self.key = self.home / "key"
        for name, script in {
            "kreadconfig6": 'if test -e "$HOME/key"; then cat "$HOME/key"; else echo "${!#}"; fi',
            "kwriteconfig6": 'if [[ "${!#}" == --delete ]]; then rm "$HOME/key"; else echo "${!#}" > "$HOME/key"; fi'
        }.items():
            tool = self.home / name
            tool.write_text("#!/bin/bash\n" + script + "\n")
            tool.chmod(0o755)

    def execute(self, *args, ok=True):
        result = subprocess.run(args, capture_output=True, env=self.env, text=True)
        self.assertEqual(result.returncode == 0, ok, result.stderr)
        return result.stdout

    def test_upgrade_and_foreign_collision(self):
        self.execute("scripts/install.sh")
        self.assertIn("source", self.execute(self.helper, "status"))
        self.binary.write_text('#!/bin/sh\necho "gui: enabled"\n# next\n')
        self.execute("scripts/install.sh", "--upgrade")
        self.assertEqual(self.executable.read_bytes(), self.binary.read_bytes())
        self.executable.write_bytes(b"changed")
        self.execute("scripts/install.sh", "--upgrade", ok=False)
        self.assertEqual(self.executable.read_bytes(), b"changed")

    def test_restore(self):
        self.execute("scripts/install.sh")
        self.execute(self.helper, "activate", ok=False)
        self.assertFalse(self.key.exists())
        self.key.write_text("previous.desktop\n")
        self.execute(self.helper, "activate", "--confirm")
        active = self.key.read_text()
        self.assertIn("GaussKeyboard.desktop", active)
        self.execute("scripts/uninstall.sh", ok=False)
        self.key.write_text("other.desktop\n")
        self.execute(self.helper, "restore", "--confirm", ok=False)
        self.assertEqual(self.key.read_text(), "other.desktop\n")
        self.key.write_text(active)
        self.execute(self.helper, "restore", "--confirm")
        self.assertEqual(self.key.read_text(), "previous.desktop\n")
        self.execute("scripts/uninstall.sh")
        self.assertFalse(self.helper.is_symlink())

    def test_restore_absent_key(self):
        self.execute("scripts/install.sh")
        self.execute(self.helper, "activate", "--confirm")
        self.execute(self.helper, "restore", "--confirm")
        self.assertFalse(self.key.exists())

    def test_reject_unexpected_files_in_owned_directory(self):
        self.execute("scripts/install.sh")
        keep = self.executable.resolve().parent / "mine"
        keep.write_text("mine")
        self.execute("scripts/install.sh", "--upgrade", ok=False)
        self.assertEqual(keep.read_text(), "mine")
        self.execute("scripts/uninstall.sh", ok=False)
        self.assertTrue(self.executable.exists())

    def test_no_unexpected_arguments(self):
        self.execute("scripts/install.sh", "--force", ok=False)
        self.assertFalse(self.executable.exists())


if __name__ == "__main__":
    unittest.main()
