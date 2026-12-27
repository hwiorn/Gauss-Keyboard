"""Synthetic tests of optical evidence validation. Never device evidence."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


class DisplayTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.manifest = {}
        for i, name in enumerate(("bazzite", "surface")):
            starts = [100 * n + i for n in range(101)]
            rows = [f"{name},1000,{s},{s+29},{s+59}" for s in starts]
            self.manifest[name] = dict(build="1.0", condition="normal", fps=1000, frames=10100, contacts=starts,
                camera_sha256=hashlib.sha256(name.encode()).hexdigest(),
                hardware=["Ryzen reference", "Microsoft Surface Pro"][i])
            (self.root/name).write_text("device,fps,contact,app,candidates\n"+"\n".join(rows))

    def run_gate(self, code):
        path = self.root/"manifest.json"
        path.write_text(json.dumps(self.manifest))
        script = Path(__file__).resolve().parents[1]/"scripts/measure_display.py"
        p = subprocess.run([sys.executable, script, "bazzite", "surface", "--manifest", path],
                           cwd=self.root, text=True, capture_output=True)
        self.assertEqual(p.returncode, code, p.stderr)
        if code != 2:
            return json.loads(p.stdout)

    def test_limit_and_nearest_rank(self):
        self.assertTrue(self.run_gate(0)["pass"])
        path = self.root/"surface"
        lines = path.read_text().splitlines()
        for n in range(1,7):
            row = lines[n].split(",")
            row[3] = str(int(row[3])+1)
            lines[n] = ",".join(row)
            path.write_text("\n".join(lines))
            if n == 5:
                self.run_gate(0)
        self.assertFalse(self.run_gate(1)["pass"])

    def test_missing_trial_above_minimum(self):
        path = self.root/"surface"
        path.write_text("\n".join(path.read_text().splitlines()[:-1]))
        self.run_gate(2)

    def test_metadata_mismatch(self):
        surface = self.manifest["surface"]
        for k,v in [("fps",240),("frames",9000),("build","mismatch"),("condition","battery"),("hardware","emulator"),
                    ("camera_sha256",self.manifest["bazzite"]["camera_sha256"])]:
            old = surface[k]
            surface[k] = v
            self.run_gate(2)
            surface[k] = old

    def test_relabelled_copy(self):
        (self.root/"surface").write_text((self.root/"bazzite").read_text().replace("bazzite","surface"))
        self.manifest["surface"]["contacts"] = self.manifest["bazzite"]["contacts"]
        self.run_gate(2)


if __name__ == "__main__":
    unittest.main()
