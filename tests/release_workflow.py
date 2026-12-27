"""Run from repository root with python3 tests/release_workflow.py and PyYAML."""
import os
from pathlib import Path
import subprocess
import unittest
from tempfile import TemporaryDirectory

import yaml


class ReleaseWorkflow(unittest.TestCase):
    def setUp(self):
        self.workflow = yaml.load(Path(".github/workflows/release.yml").read_text(), Loader=yaml.BaseLoader)
        self.jobs = self.workflow["jobs"]

    def test_release_policy(self):
        gate = self.jobs["build"]["steps"][1]["run"]
        for event, ref, version, ok in [
            ("workflow_dispatch", "main", "0.1.0", True),
            ("push", "v1.01.0", "1.01.0", False),
            ("push", "v1.0.0+local", "1.0.0+local", False),
            ("push", "v0.1.0", "0.1.0", False),
            ("push", "v1.0.0-rc1", "1.0.0-rc1", False),
            ("push", "v2.3.4", "2.3.5", False),
            ("push", "v1.0.0", "1.0.0", True),
            ("push", "v12.3.40", "12.3.40", True),
        ]:
            with self.subTest(ref=ref):
                with TemporaryDirectory() as tmp:
                    Path(tmp, "Cargo.toml").write_text(f'[package]\nversion="{version}"\n')
                    result = subprocess.run(["bash", "-euo", "pipefail", "-c", gate],
                                            cwd=tmp, env=dict(os.environ, GITHUB_EVENT_NAME=event,
                                                              GITHUB_REF_NAME=ref, VERSION="1.0.0"))
                self.assertEqual(result.returncode == 0, ok)

    def test_gui_packaging(self):
        steps = self.jobs["build"]["steps"]
        commands = "\n".join(s.get("run", "") for s in steps)
        self.assertIn("--features gui", commands)
        self.assertIn("packaging/build.sh", commands)
        self.assertIn("tests/packaging.py", commands)
        self.assertIn("rpm", commands)
        self.assertIn("GAUSS_REQUIRE_GUI", commands)
        self.assertIn("desktop-file-validate", commands)
        self.assertIn("rpm -qpR", commands)
        self.assertIn("*.deb", self.jobs["draft"]["steps"][-1]["run"])

    def test_optional_tools(self):
        commands = "\n".join(s.get("run", "") for s in self.jobs["build"]["steps"])
        self.assertIn("for tool in gauss-vad gauss-asr", commands)
        self.assertIn("cargo test --offline --locked", commands)
        self.assertIn("THIRD_PARTY_NOTICES", commands)
        self.assertNotIn("safetensors", commands)
        self.assertIn("gauss-asr", self.jobs["draft"]["steps"][-1]["run"])

    def test_native_runners_and_permissions(self):
        self.assertEqual(self.workflow["permissions"], {"contents": "read"})
        runners = self.jobs["build"]["strategy"]["matrix"]["include"]
        self.assertEqual({x["runner"]: x["arch"] for x in runners},
                         {"ubuntu-24.04": "x86_64", "ubuntu-24.04-arm": "aarch64"})
        draft = self.jobs["draft"]
        self.assertEqual(draft["if"], "github.event_name == 'push' && github.ref_type == 'tag'")
        self.assertEqual(draft["needs"], "recipes")
        self.assertEqual(self.jobs["recipes"]["needs"], "build")
        self.assertIn("packaging/recipes.py", self.jobs["recipes"]["steps"][2]["run"])
        self.assertIn("--draft", draft["steps"][-1]["run"])
        for job in self.jobs.values():
            for step in job["steps"]:
                if "uses" in step:
                    self.assertRegex(step["uses"], r"^actions/[a-z-]+@[a-f0-9]{40}$")


if __name__ == "__main__":
    unittest.main()
