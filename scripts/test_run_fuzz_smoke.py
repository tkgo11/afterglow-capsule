"""Exercise fuzz evidence and failures without invoking Cargo."""
import contextlib
import io
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile

from scripts.gate_test_resources import track_temp
import unittest
from unittest.mock import patch

from scripts import run_fuzz_smoke as gate


class FuzzSmokeTests(unittest.TestCase):
    def setUp(self):
        self.tmp = track_temp(tempfile.TemporaryDirectory())
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        for name in ("Cargo.lock", "fuzz/Cargo.lock", "preparation/Cargo.lock"):
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("locked")
        vector = self.root / "preparation/object-crypto/tests/public-vector.json"
        vector.parent.mkdir(parents=True)
        vector.write_text('{"encrypted_object":"abcd"}')
        self.output = self.root / "evidence"
        self.stack = contextlib.ExitStack()
        self.addCleanup(self.stack.close)
        self.stack.enter_context(patch.object(gate, "ROOT", self.root))
        self.stack.enter_context(patch.object(gate, "OUTPUT", self.output))
        self.stack.enter_context(patch.object(sys, "argv", ["run_fuzz_smoke.py"]))
        self.stack.enter_context(contextlib.redirect_stdout(io.StringIO()))

    def execute(self, log=b"Loaded 1 modules (42 inline\nDone 9 runs in 1 second\n", rc=0, version="cargo-fuzz 0.13.2", error=None):
        def run(command, **kwargs):
            if "stdout" in kwargs:
                kwargs["stdout"].write(log)
                return subprocess.CompletedProcess(command, rc)
            return subprocess.CompletedProcess(command, 0)
        with patch.object(gate.subprocess, "check_output", return_value=version, side_effect=error) as check, \
             patch.object(gate.subprocess, "run", side_effect=run) as commands:
            gate.main()
        return check, commands

    def test_success_and_default_commands(self):
        check, commands = self.execute()
        self.assertEqual(check.call_args.kwargs["timeout"], 10)
        self.assertEqual(commands.call_count, 1 + len(gate.TARGETS))
        self.assertIn("--locked", commands.call_args_list[0].args[0])
        for call in commands.call_args_list[1:]:
            self.assertEqual(call.kwargs["env"]["CARGO_NET_OFFLINE"], "true")
        summary = json.loads((self.output / "summary.json").read_text())
        self.assertTrue(summary["lockfiles_unchanged"])
        self.assertTrue(all(r["status"] == "PASS" for r in summary["results"]))

    def test_failure_evidence_and_exit_code(self):
        for log, rc in ((b"", 0), (b"garbage", 0), (b"Loaded 1 modules (0 inline\nDone 1 runs in 1 second", 0),
                        (b"Loaded 1 modules (1 inline\nDone 1 runs in 1 second", 2)):
            with self.subTest(log=log, rc=rc), self.assertRaises(SystemExit) as exc:
                self.execute(log, rc)
            self.assertEqual(exc.exception.code, 1)
            self.assertTrue(all(r["status"] == "FAIL" for r in json.loads((self.output / "summary.json").read_text())["results"]))

    def test_wrong_version_and_external_failures(self):
        with self.assertRaisesRegex(RuntimeError, "pinned"):
            self.execute(version="")
        for error in (FileNotFoundError("cargo missing"), subprocess.CalledProcessError(1, "cargo"), subprocess.TimeoutExpired("cargo", 10)):
            with self.subTest(error=error), self.assertRaises(type(error)):
                self.execute(error=error)

    def test_cli_reports_external_failure_and_rejects_arguments(self):
        for args, error, expected in (([], FileNotFoundError("cargo missing"), "cargo missing"),
                                      (["--unknown"], None, "unrecognized arguments")):
            stderr = io.StringIO()
            with self.subTest(args=args), patch.object(sys, "argv", ["run_fuzz_smoke.py", *args]), \
                 patch("pathlib.Path.mkdir"), patch("pathlib.Path.read_bytes", return_value=b"lock"), \
                 patch("subprocess.check_output", side_effect=error), contextlib.redirect_stderr(stderr), \
                 self.assertRaises(SystemExit) as exc:
                runpy.run_module("scripts.run_fuzz_smoke", run_name="__main__")
            self.assertNotEqual(exc.exception.code, 0)
            self.assertIn(expected, stderr.getvalue())

    def test_fetch_and_target_timeouts_propagate(self):
        for failure_at in (1, 2):
            calls = 0
            def run(command, **kwargs):
                nonlocal calls
                calls += 1
                if calls == failure_at:
                    raise subprocess.TimeoutExpired(command, kwargs["timeout"])
                return subprocess.CompletedProcess(command, 0)
            with self.subTest(failure_at=failure_at), patch.object(gate.subprocess, "check_output", return_value="cargo-fuzz 0.13.2"), \
                 patch.object(gate.subprocess, "run", side_effect=run), self.assertRaises(subprocess.TimeoutExpired):
                gate.main()

    def test_lockfile_mutation_fails(self):
        def run(command, **kwargs):
            if "stdout" in kwargs:
                kwargs["stdout"].write(b"Loaded 1 modules (1 inline\nDone 1 runs in 1 second")
                (self.root / "Cargo.lock").write_text("changed")
            return subprocess.CompletedProcess(command, 0)
        with patch.object(gate.subprocess, "check_output", return_value="cargo-fuzz 0.13.2"), \
             patch.object(gate.subprocess, "run", side_effect=run), self.assertRaises(SystemExit) as exc:
            gate.main()
        self.assertEqual(exc.exception.code, 1)
        self.assertFalse(json.loads((self.output / "summary.json").read_text())["lockfiles_unchanged"])

    def test_exit_code_overrides_success_line_and_failure_text_is_not_exit_status(self):
        valid = b"Loaded 1 modules (42 inline\nDone 9 runs in 1 second\n"
        with self.assertRaises(SystemExit) as exc:
            self.execute(valid + b"SUCCESS\n", 7)
        self.assertEqual(exc.exception.code, 1)
        failed = json.loads((self.output / "summary.json").read_text())
        self.assertTrue(all(r["status"] == "FAIL" and r["exit_code"] == 7 for r in failed["results"]))
        self.execute(valid + b"FAILURE\n", 0)
        passed = json.loads((self.output / "summary.json").read_text())
        self.assertTrue(all(r["status"] == "PASS" and r["exit_code"] == 0 for r in passed["results"]))

    def test_real_timeout_kills_and_reaps_substitute_child_and_reports_error(self):
        from scripts.gate_test_resources import CHILDREN
        real_run, real_popen = subprocess.run, subprocess.Popen
        stderr = io.StringIO()

        def track_child(*args, **kwargs):
            child = real_popen(*args, **kwargs)
            CHILDREN.append(child)
            return child

        def substitute(command, **kwargs):
            if "stdout" not in kwargs:  # mocked cargo fetch
                return subprocess.CompletedProcess(command, 0)
            return real_run([sys.executable, "-c", "import time; time.sleep(30)"],
                            stdout=kwargs["stdout"], stderr=kwargs["stderr"], timeout=0.1)

        # Exercise the production CLI error handler with patched module globals.
        with patch.object(gate.subprocess, "check_output", return_value="cargo-fuzz 0.13.2"), \
             patch.object(gate.subprocess, "run", side_effect=substitute), \
             patch.object(gate.subprocess, "Popen", side_effect=track_child), \
             contextlib.redirect_stderr(stderr), self.assertRaises(SystemExit) as exc:
            gate.cli()
        self.assertEqual(exc.exception.code, 1)
        self.assertIn("timed out", stderr.getvalue())
        self.assertTrue(CHILDREN)
        self.assertIsNotNone(CHILDREN[-1].poll())

    def test_gate_exit_is_authoritative_when_output_is_contradictory(self):
        valid = b"Loaded 1 modules (42 inline\nDone 9 runs in 1 second\n"
        for fail_last in (True, False):
            output = io.StringIO()
            calls = 0
            def run(command, **kwargs):
                nonlocal calls
                if "stdout" not in kwargs:
                    return subprocess.CompletedProcess(command, 0)
                calls += 1
                kwargs["stdout"].write(valid)
                if not fail_last and calls == 1:
                    print("FAILURE: misleading child output")
                return subprocess.CompletedProcess(command, 1 if fail_last and calls == len(gate.TARGETS) else 0)
            with self.subTest(fail_last=fail_last), contextlib.redirect_stdout(output), \
                 patch.object(gate.subprocess, "check_output", return_value="cargo-fuzz 0.13.2"), \
                 patch.object(gate.subprocess, "run", side_effect=run):
                if fail_last:
                    with self.assertRaises(SystemExit) as exc:
                        gate.main()
                    self.assertEqual(exc.exception.code, 1)
                    self.assertIn('"status": "PASS"', output.getvalue())
                else:
                    self.assertIsNone(gate.main())  # normal CLI completion exits 0
                    self.assertIn("FAILURE", output.getvalue())
