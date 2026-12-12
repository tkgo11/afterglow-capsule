"""Offline tests of the bootstrap unittest gate and its CLI contract."""
import contextlib
import io
import json
import runpy
import subprocess
import sys
import unittest
from unittest.mock import patch

from scripts import check_bootstrap as gate


def metadata():
    names = gate.CRATES | {"afterglow-builder", "afterglow-viewer"}
    packages = [{"name": n, "id": n, "version": "0.1.0",
                 "manifest_path": str(gate.ROOT / "crates" / n / "Cargo.toml")} for n in names]
    return {"packages": packages, "workspace_members": list(names),
            "resolve": {"nodes": [{"id": n, "dependencies": []} for n in names]}}


class BootstrapGateTests(unittest.TestCase):
    def run_gate(self, result=None, error=None, args=()):
        output = io.StringIO()
        with patch.object(sys, "argv", ["check_bootstrap.py", *args]), \
             patch("subprocess.check_output", return_value=json.dumps(result or metadata()).encode(), side_effect=error) as call, \
             contextlib.redirect_stderr(output):
            # runpy uses a separate module; real repository template and manifests are read.
            with self.assertRaises(SystemExit) as exit_status:
                runpy.run_module("scripts.check_bootstrap", run_name="__main__", alter_sys=True)
        return exit_status.exception.code, output.getvalue(), call

    def test_default_cli_success_and_locked_metadata(self):
        data = metadata()
        code, stderr, call = self.run_gate(data)
        self.assertEqual(code, 0, stderr)
        self.assertIn("OK", stderr)
        self.assertEqual(call.call_args.args[0], ["cargo", "metadata", "--locked", "--format-version", "1"])
        self.assertEqual(call.call_args.kwargs["timeout"], 120)

    def test_cli_rejects_unknown_argument(self):
        code, stderr, call = self.run_gate(args=("--unknown",))
        self.assertNotEqual(code, 0)
        self.assertIn("unrecognized arguments", stderr)
        call.assert_not_called()

    def test_metadata_failures_exit_nonzero_on_stderr(self):
        for error in (FileNotFoundError("cargo missing"), subprocess.CalledProcessError(1, "cargo"),
                      subprocess.TimeoutExpired("cargo", 120), json.JSONDecodeError("bad", "", 0)):
            with self.subTest(error=error):
                code, stderr, _ = self.run_gate(error=error)
                self.assertEqual(code, 5)
                self.assertIn("ERROR", stderr)

    def test_invalid_or_empty_json_fails(self):
        for raw in (b"", b"not json"):
            with self.subTest(raw=raw), patch("subprocess.check_output", return_value=raw), \
                 patch.object(sys, "argv", ["check_bootstrap.py"]), contextlib.redirect_stderr(io.StringIO()):
                with self.assertRaises(SystemExit) as exc:
                    runpy.run_module("scripts.check_bootstrap", run_name="__main__", alter_sys=True)
                self.assertNotEqual(exc.exception.code, 0)

    def test_topology_violation_fails(self):
        data = metadata()
        data["workspace_members"].remove("ag-schema")
        code, stderr, _ = self.run_gate(data)
        self.assertNotEqual(code, 0)
        self.assertIn("FAIL", stderr)

    def test_same_gate_behavior_across_platforms_and_python_versions(self):
        # The gate has no platform-specific branches; CI runs the same contract everywhere.
        for platform in ("linux", "darwin", "win32"):
            for version in ((3, 11, 0, "final", 0), (3, 12, 0, "final", 0)):
                with self.subTest(platform=platform, version=version), \
                     patch.object(sys, "platform", platform), patch.object(sys, "version_info", version):
                    code, stderr, _ = self.run_gate()
                    self.assertEqual(code, 0, stderr)
                    self.assertIn("OK", stderr)
