"""Regressions against false success in advisory tooling; no physical evidence."""

import copy
import unittest

from scripts.check_advisories import inspect_report


def empty_report():
    return {"vulnerabilities": {"found": False, "count": 0, "list": []}, "warnings": {},
            "database": {"advisory-count": 1}, "lockfile": {"dependency-count": 1},
            "settings": {"ignore": [], "target_arch": [], "target_os": [], "severity": None,
                         "informational_warnings": ["unmaintained", "unsound", "notice"]}}


class AdvisoryFailures(unittest.TestCase):
    def test_nonzero_tool_exit_cannot_pass_with_empty_vulnerabilities(self):
        self.assertTrue(inspect_report(empty_report(), 1)[0])

    def test_missing_yank_metadata_error_blocks_even_with_zero_exit(self):
        actual_error = "error: couldn't check if the package is yanked: not found: No such crate in crates.io index: chrono"
        self.assertTrue(inspect_report(empty_report(), 0, actual_error)[0])

    def test_failed_or_missing_report_cannot_pass(self):
        for value in (None, {}, {"error": "network failed"}, []):
            self.assertTrue(inspect_report(value, 0)[0])

    def test_empty_coverage_or_disabled_unsoundness_cannot_pass(self):
        for section, field in (("database", "advisory-count"), ("lockfile", "dependency-count")):
            value = empty_report()
            value[section][field] = 0
            self.assertTrue(inspect_report(value, 0)[0])
        for settings in (None, {}, {**empty_report()["settings"], "informational_warnings": []},
                         {**empty_report()["settings"], "informational_warnings": ["unsound"]}):
            value = empty_report()
            value["settings"] = settings
            self.assertTrue(inspect_report(value, 0)[0])

    def test_found_and_count_cannot_disagree(self):
        for change in ({"found": True}, {"count": 1}, {"list": [{}]}, {"count": True}):
            value = empty_report()
            value["vulnerabilities"].update(change)
            self.assertTrue(inspect_report(value, 0)[0])

    def test_actual_vulnerability_blocks_even_with_zero_exit(self):
        value = empty_report()
        value["vulnerabilities"] = {"found": True, "count": 1, "list": [{}]}
        self.assertTrue(inspect_report(value, 0)[0])

    def test_unsound_warning_blocks_even_with_zero_exit(self):
        value = empty_report()
        value["warnings"]["unsound"] = [{"advisory": {"id": "TEST"}, "package": {"name": "fixture", "version": "1"}}]
        self.assertTrue(inspect_report(value, 0)[0])

    def test_informational_findings_remain_visible(self):
        value = empty_report()
        value["warnings"]["unmaintained"] = [{"advisory": {"id": "TEST"}, "package": {"name": "fixture", "version": "1"}}]
        reasons, findings = inspect_report(value, 0)
        self.assertEqual(reasons, [])
        self.assertEqual(findings, [{"kind": "unmaintained", "id": "TEST", "package": "fixture", "version": "1"}])

    def test_ignored_and_filtered_audits_cannot_pass(self):
        for field, changed in (("ignore", ["TEST"]), ("target_os", ["windows"]), ("target_arch", ["x86_64"]), ("severity", "critical")):
            value = copy.deepcopy(empty_report())
            value["settings"][field] = changed
            self.assertTrue(inspect_report(value, 0)[0])


class AdvisoryGateTests(unittest.TestCase):
    def setUp(self):
        import contextlib
        import io
        import json
        from pathlib import Path
        import sys
        import tempfile
        from scripts.gate_test_resources import track_temp
        from unittest.mock import patch
        from scripts import check_advisories as gate
        self.gate, self.json = gate, json
        self.temp = track_temp(tempfile.TemporaryDirectory())
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.db = self.root / "db"
        self.out = self.root / "out"
        for relative in gate.LOCKS.values():
            path = self.root / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("locked")
        self.stack = contextlib.ExitStack()
        self.addCleanup(self.stack.close)
        self.stack.enter_context(patch.object(gate, "ROOT", self.root))
        self.stack.enter_context(patch.object(sys, "argv", ["check_advisories.py", "--db", str(self.db), "--output", str(self.out)]))
        self.stdout = self.stack.enter_context(contextlib.redirect_stdout(io.StringIO()))

    def execute(self, report=None, rc=0, error=None, version=None):
        import subprocess
        from unittest.mock import patch
        gate = self.gate
        def check(command, **kwargs):
            if error:
                raise error
            if command[-1] == "--version":
                return gate.VERSION if version is None else version
            if command[-1] == "get-url" or "get-url" in command:
                return "https://github.com/RustSec/advisory-db.git"
            if command[-1] == "--porcelain":
                return ""
            return "abc123"
        def run(command, **kwargs):
            if isinstance(report, Exception):
                raise report
            kwargs["stdout"].write(self.json.dumps(empty_report() if report is None else report).encode())
            return subprocess.CompletedProcess(command, rc)
        with patch.object(gate.subprocess, "check_output", side_effect=check) as checks, \
             patch.object(gate.subprocess, "run", side_effect=run) as scans:
            gate.main()
        return checks, scans

    def test_success_default_binary_and_unfiltered_scans(self):
        checks, scans = self.execute()
        self.assertEqual(checks.call_args_list[0].args[0], ["cargo-audit", "--version"])
        self.assertEqual(scans.call_count, len(self.gate.LOCKS))
        for call in scans.call_args_list:
            command = call.args[0]
            self.assertIn("--no-fetch", command)
            self.assertEqual(command.count("--deny"), 2)
            self.assertEqual(call.kwargs["timeout"], 180)
        self.assertEqual(self.json.loads((self.out / "summary.json").read_text())["status"], "PASS")

    def test_failed_nonzero_malformed_and_timeout_scans(self):
        import subprocess
        for report, rc in ((None, 1), ([], 0), (subprocess.TimeoutExpired("audit", 180), 0)):
            with self.subTest(report=report, rc=rc), self.assertRaises(SystemExit) as exc:
                self.execute(report, rc)
            self.assertEqual(exc.exception.code, 1)
            summary = self.json.loads((self.out / "summary.json").read_text())
            self.assertEqual(summary["status"], "FAIL")
            self.assertTrue(all(result["reasons"] for result in summary["results"]))
            if isinstance(report, Exception):
                self.assertIn("deadline", (self.out / "root-audit.stderr.log").read_text())

    def test_preflight_failures(self):
        import subprocess
        for error in (FileNotFoundError("missing"), subprocess.CalledProcessError(1, "git"), subprocess.TimeoutExpired("git", 10)):
            with self.subTest(error=error), self.assertRaises(type(error)):
                self.execute(error=error)
        with self.assertRaisesRegex(RuntimeError, "Expected"):
            self.execute(version="")

    def test_cli_required_arguments_and_external_error_stderr(self):
        import contextlib
        import io
        import runpy
        import sys
        from unittest.mock import patch
        for args, expected in (([], "required"), (["--db", "db", "--output", "out", "--audit-bin", "missing"], "missing tool")):
            stderr = io.StringIO()
            with self.subTest(args=args), patch.object(sys, "argv", ["check_advisories.py", *args]), \
                 patch("pathlib.Path.mkdir"), patch("subprocess.check_output", side_effect=FileNotFoundError("missing tool")), \
                 contextlib.redirect_stderr(stderr), self.assertRaises(SystemExit) as exc:
                runpy.run_module("scripts.check_advisories", run_name="__main__")
            self.assertNotEqual(exc.exception.code, 0)
            self.assertIn(expected, stderr.getvalue())

    def test_warning_classification_and_ignore_policy(self):
        entry = {"advisory": {"id": "TEST"}, "package": {"name": "fixture", "version": "1"}}
        for kind, denied in (("unsound", True), ("yanked", True), ("unmaintained", False), ("notice", False)):
            with self.subTest(kind=kind):
                report = empty_report()
                report["warnings"][kind] = [entry]
                reasons, findings = self.gate.inspect_report(report, 0)
                self.assertEqual(bool(reasons), denied)
                self.assertEqual(findings[0]["kind"], kind)
        report = empty_report()
        report["settings"]["ignore"] = ["TEST"]
        self.assertTrue(self.gate.inspect_report(report, 0)[0])

    def test_invalid_json_and_scanner_stderr_fail(self):
        import subprocess
        from unittest.mock import patch
        for raw, stderr in ((b"", b""), (b"not json", b""),
                            (self.json.dumps(empty_report()).encode(), b"error: scanner failed\n")):
            def scan(command, **kwargs):
                kwargs["stdout"].write(raw)
                kwargs["stderr"].write(stderr)
                return subprocess.CompletedProcess(command, 0)
            def check(command, **kwargs):
                if command[-1] == "--version":
                    return self.gate.VERSION
                if "get-url" in command:
                    return "https://github.com/RustSec/advisory-db"
                return "" if command[-1] == "--porcelain" else "abc"
            with self.subTest(raw=raw, stderr=stderr), patch.object(self.gate.subprocess, "check_output", side_effect=check), \
                 patch.object(self.gate.subprocess, "run", side_effect=scan), self.assertRaises(SystemExit) as exc:
                self.gate.main()
            self.assertEqual(exc.exception.code, 1)
            self.assertEqual(self.json.loads((self.out / "summary.json").read_text())["status"], "FAIL")


if __name__ == "__main__":
    unittest.main()
