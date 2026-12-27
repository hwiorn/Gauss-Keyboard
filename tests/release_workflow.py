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

    def test_tag_only_provenance_and_audits(self):
        job = self.jobs["attest"]
        self.assertEqual(job["if"], "github.event_name == 'push' && github.ref_type == 'tag'")
        self.assertEqual(job["needs"], "recipes")
        self.assertEqual(job["permissions"]["id-token"], "write")
        self.assertEqual(job["permissions"]["attestations"], "write")
        self.assertIn("actions/attest@", str(job))
        self.assertIn("bundle-path", str(job))
        self.assertIn("provenance.jsonl", str(self.jobs["draft"]))
        build = self.jobs["build"]["steps"]
        self.assertEqual(build[0]["with"]["fetch-depth"], "0")
        for command in ("tests/packaging_update.py", "tests/acceptance_trace.py",
                        "tests/distribution_audit.py", "scripts/audit-distribution.py"):
            self.assertIn(command, str(build))

    def test_lexicons_offline(self):
        for name in ("cldr_lexicons", "zh_lex", "ja_lex_test", "common_lex"):
            self.assertIn(f"tests/{name}.py", str(self.jobs["build"]))
        self.assertIn("LEXICON_NOTICES", Path("packaging/gauss.spec").read_text())
        self.assertIn("LEXICON_NOTICES", str(self.jobs["build"]))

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

    def test_offline_indices_and_delivery(self):
        steps = self.jobs["build"]["steps"]
        commands = "\n".join(step.get("run", "") for step in steps)
        self.assertIn("packaging/offline-index.sh", commands)
        self.assertIn("tests/packaging_delivery.py", commands)
        self.assertIn("createrepo-c", commands)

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
        self.assertLess(commands.index("for tool in gauss-vad gauss-asr"), commands.index("packaging/build.sh"))
        self.assertIn("cargo test --offline --locked", commands)
        self.assertIn("THIRD_PARTY_NOTICES", commands)
        self.assertNotIn("safetensors", commands)
        self.assertIn("gauss-asr", self.jobs["draft"]["steps"][-1]["run"])

    def test_attribution_files_follow_vendor(self):
        for name in ("LICENSE-APACHE", "NOTICE-GAUSS"):
            vendor = Path("vendor/gpui_platform_linux", name)
            self.assertGreater(vendor.stat().st_size, 0)
            for path in ("scripts/install.sh", "scripts/uninstall.sh", "packaging/build.sh",
                         "packaging/gauss.spec", "packaging/recipes.py"):
                self.assertIn(name, Path(path).read_text(), path)

    def test_native_target_gate(self):
        build = self.jobs["build"]["steps"]
        gate = next(step["run"] for step in build if step.get("name") == "Check native toolchain")
        for machine, expected in [("x86_64", "x86_64"), ("aarch64", "aarch64"), ("aarch64", "x86_64")]:
            script = f'uname() {{ echo {machine}; }}; rustc() {{ echo "host: {machine}-unknown-linux-gnu"; }}\n'
            result = subprocess.run(["bash", "-euo", "pipefail", "-c", script + gate],
                                    env=dict(os.environ, ARCH=expected))
            self.assertEqual(result.returncode == 0, machine == expected)

    def test_source_and_tool_locks(self):
        build = self.jobs["build"]["steps"]
        commands = "\n".join(step.get("run", "") for step in build)
        self.assertIn('tools/$tool/Cargo.lock', commands)
        self.assertIn('readelf -h', commands)
        self.assertIn('Cargo.lock', self.jobs["recipes"]["steps"][2]["run"])

    def test_native_runners_and_permissions(self):
        self.assertEqual(self.workflow["permissions"], {"contents": "read"})
        runners = self.jobs["build"]["strategy"]["matrix"]["include"]
        self.assertEqual({x["runner"]: x["arch"] for x in runners},
                         {"ubuntu-24.04": "x86_64", "ubuntu-24.04-arm": "aarch64"})
        draft = self.jobs["draft"]
        self.assertEqual(draft["if"], "github.event_name == 'push' && github.ref_type == 'tag'")
        self.assertEqual(draft["needs"], "attest")
        self.assertEqual(self.jobs["recipes"]["needs"], "build")
        self.assertIn("packaging/recipes.py", self.jobs["recipes"]["steps"][2]["run"])
        self.assertIn("--draft", draft["steps"][-1]["run"])
        for job in self.jobs.values():
            for step in job["steps"]:
                if "uses" in step:
                    self.assertRegex(step["uses"], r"^actions/[a-z-]+@[a-f0-9]{40}$")


if __name__ == "__main__":
    unittest.main()
