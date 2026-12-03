"""Offline preflight, shadow transaction and restoration tests for formal SVC-tail HIL."""
import argparse
from contextlib import nullcontext
from datetime import datetime, timezone
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tkinter
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/lib"))
sys.path.insert(0, str(ROOT / "scripts/test"))
import svc_tail_hil as hil
import svc_tail_transaction as transaction
import run_svc_tail_transaction_tests as model
from run_svc_tail_tests import snapshots

META = ROOT / "runs/build/20261110_161501_1e8ac0_f411-nucleo_release_protected-reference-timing/build_meta.json"
NORMAL = ROOT / hil.restore.NORMAL / "build_meta.json"
PROBE = "0483:374b:02290191523200213638414B"
RUN = ARGS = None
EXTRA_INPUTS = set()


def args(**changes):
    return SimpleNamespace(**{**vars(ARGS), "build_meta": META, "restore_build_meta": NORMAL,
        "probe": PROBE, "port": "COM6", "clock_fixture": False, "clock_reference": False,
        "metrics": False, "read_latency_diagnostic": False, "normal_build_meta": None,
        "budget_evidence": None, "metrics_load": "none", "boundary": "none",
        "timing_protocol": "full-v1", **changes})


class Tests(unittest.TestCase):
    def backend(self, **changes):
        folder = RUN / self._testMethodName / uuid4().hex[:6]
        folder.mkdir(parents=True)
        backend = hil.Backend(args(**changes), folder)
        backend.preflight()
        self.assertFalse(backend.hardware_access)
        return backend

    def shadow(self, backend, **options):
        model.PLAN = backend.plan
        interp = tkinter.Tcl()
        init = model.target_init(*snapshots(plan=backend.plan), **options)
        (backend.run / "host-model.tcl").write_text(init, encoding="ascii")
        interp.eval(init)
        backend.initial_debug_cr = 0
        calls = []

        def invoke(name, arguments, timeout):
            calls.append(name)
            self.assertIn(name, ("tail-transaction", "tail-external-cleanup"))
            path = Path(arguments[-1])
            body = path.read_text(encoding="ascii").split("set st_owner ", 1)[1].split("\nputs $st_output", 1)[0]
            text = interp.eval("set st_owner " + body)
            (backend.run / (name + ".stdout.log")).write_text(text, encoding="ascii")
            (backend.run / (name + ".stderr.log")).write_text("", encoding="ascii")
            hil.h.write_json(backend.run / (name + ".result.json"), dict(
                started=True, pid=12345, exit_code=0, parent_live=False, process_tree_unknown=False,
                timed_out=False, host_shadow_only=True))
            return text, ""
        return interp, calls, invoke

    def test_actual_preflight_owns_images_sources_tools_and_normal_restore(self):
        b = self.backend()
        self.assertIn(b.plan["firmware_sha256"], hil.tail.PROFILES)
        self.assertEqual(b.plan["reset_vector"], [0x20020000, 0x08000199])
        expected = {
            hil.tail.ELF_SHA: hil.restore.NORMAL_SHA,
            hil.tail.CURRENT_ELF_SHA: hil.restore.CURRENT_NORMAL_SHA,
            hil.tail.DEFERRED_ELF_SHA: hil.restore.DEFERRED_NORMAL_SHA,
            hil.tail.OBSERVER_ELF_SHA: hil.restore.DEFERRED_NORMAL_SHA,
        }[b.plan["firmware_sha256"]]
        self.assertEqual(b.plan["normal_restore"]["firmware_sha256"], expected)
        for name in hil.SOURCES + tuple(hil.FROZEN):
            self.assertIn(str((ROOT / name).resolve()), b.pins)
        self.assertEqual(b.plan["sampling"]["cold_svc_pairs"], 1)
        self.assertEqual(b.plan["sampling"]["observation_retry_count"], 0)
        self.assertEqual(b.plan["timing_protocol"], "svc-return-tail-diagnostic-v1")

    def test_ordinary_or_other_restore_image_refused_before_hardware(self):
        with self.assertRaises(ValueError): self.backend(build_meta=NORMAL)
        with self.assertRaises(ValueError): self.backend(restore_build_meta=META)

    def test_shadow_completed_pair_and_cleanup_admit_restore(self):
        b = self.backend()
        interp, calls, invoke = self.shadow(b)
        with patch.object(b, "invoke", side_effect=invoke): b.reset()
        observed = b.observe()
        self.assertEqual(observed["snapshot_active_cycles"], 540)
        self.assertEqual(calls, ["tail-transaction"])
        self.assertTrue(b.reference_epoch_resumed and b.reference_observer_stopped)
        self.assertTrue(observed["halted_wall_clock_metrics_tainted"])
        self.assertFalse(observed["timing_performance_accepted"])
        self.assertEqual(int(interp.eval("set sim_waits")), 2)

    def test_measurement_timeout_restored_but_never_retried(self):
        b = self.backend()
        _, calls, invoke = self.shadow(b, timeout=1)
        with patch.object(b, "invoke", side_effect=invoke), self.assertRaisesRegex(
                ValueError, "native SVC tail rejected: Synthetic breakpoint timeout"): b.reset()
        self.assertEqual(calls, ["tail-transaction"])
        self.assertTrue(b.reference_epoch_resumed and b.reference_observer_stopped)
        with patch.object(b, "restore_normal", return_value={"ordinary": True}) as restore:
            result = b.restore_failed_capture()
        self.assertTrue(result["measurement_failure_preserved"])
        self.assertEqual(restore.call_count, 1)

    def test_external_debug_recovery_is_not_measurement_retry(self):
        b = self.backend()
        _, calls, invoke = self.shadow(b, failure=9)
        with patch.object(b, "invoke", side_effect=invoke), self.assertRaises(ValueError): b.reset()
        self.assertEqual(calls, ["tail-transaction", "tail-external-cleanup"])
        self.assertTrue(b.reference_epoch_resumed and b.reference_observer_stopped)
        with self.assertRaises(ValueError): b.observe()

    def test_early_or_foreign_failure_does_not_take_over_or_restore(self):
        for options in (dict(reset_sp=0x20012000), dict(memory={0xE0002008: 1})):
            b = self.backend()
            _, calls, invoke = self.shadow(b, **options)
            with patch.object(b, "invoke", side_effect=invoke), self.assertRaises(ValueError): b.reset()
            self.assertEqual(calls, ["tail-transaction"])
            self.assertFalse(b.restore_failed_capture()["attempted"])

    def test_resume_acknowledgement_loss_refuses_restore(self):
        b = self.backend()
        _, calls, invoke = self.shadow(b, resume_error=1)
        with patch.object(b, "invoke", side_effect=invoke), self.assertRaises(ValueError): b.reset()
        self.assertEqual(calls, ["tail-transaction", "tail-external-cleanup"])
        self.assertFalse(b.restore_failed_capture()["attempted"])

    def test_missing_or_live_process_receipt_refuses_without_next_command(self):
        b = self.backend()
        with self.assertRaises(ValueError): b._terminal_process("absent")
        path = b.run / "test.result.json"
        good = dict(started=True, pid=12345, exit_code=0, parent_live=False, process_tree_unknown=False)
        for change in (dict(started=False), dict(pid=True), dict(exit_code=None), dict(parent_live=True),
                       dict(process_tree_unknown=True)):
            path.write_text(json.dumps({**good, **change}), encoding="utf-8")
            with self.assertRaises(ValueError): b._terminal_process("test")
        path.write_text(json.dumps(good), encoding="utf-8")
        b.process_tree_unknown = True
        with self.assertRaises(ValueError): b._terminal_process("test")

    def test_unknown_process_tree_has_no_external_cleanup(self):
        b = self.backend()
        b.initial_debug_cr = 0
        def unknown(*_):
            b.process_tree_unknown = True
            raise ValueError("unknown process tree")
        with patch.object(b, "invoke", side_effect=unknown) as invoke, self.assertRaises(ValueError): b.reset()
        self.assertEqual(invoke.call_count, 1)
        self.assertFalse(b.restore_failed_capture()["attempted"])

    def test_cleanup_receipt_rejects_duplicate_foreign_and_failed_restore(self):
        good = "SVC_TAIL_TOKEN=%s\nSVC_TAIL_STATUS=failed\nSVC_TAIL_CLEANUP=restored-resumed" % ("1" * 32)
        self.assertTrue(transaction.cleanup_receipt(good, "1" * 32)["measurement_failure_preserved"])
        for bad in (good + "\n" + good, good + "\nSVC_TAIL_UNKNOWN=0",
                    good.replace("restored-resumed", "unverified-or-not-owned"),
                    good.replace("failed", "cleanup-only"), good.replace("1" * 32, "2" * 32)):
            with self.assertRaises(ValueError): transaction.cleanup_receipt(bad, "1" * 32)

    def test_source_changed_before_next_stage_prevents_process_start(self):
        b = self.backend()
        b.pins[str((ROOT / hil.SOURCES[0]).resolve())] = "0" * 64
        with patch.object(hil.h.subprocess, "Popen") as popen, self.assertRaises(ValueError):
            b.invoke("must-not-start", [ARGS.openocd], 1)
        popen.assert_not_called()

    def test_normal_restore_requires_admission_and_has_no_retry(self):
        b = self.backend()
        with patch.object(b, "invoke") as invoke, self.assertRaises(ValueError): b.restore_normal()
        invoke.assert_not_called()
        b.reference_epoch_resumed = b.reference_observer_stopped = True
        with patch.object(b, "invoke", side_effect=ValueError("restore transport failure")) as invoke:
            with self.assertRaises(ValueError): b.restore_normal()
            with self.assertRaises(ValueError): b.restore_normal()
        self.assertEqual(invoke.call_count, 1)
        self.assertFalse(b.restore_failed_capture()["attempted"])

    def test_current_image_requires_its_exact_paired_restore(self):
        digest = json.loads(META.read_text(encoding="utf-8-sig"))["firmware_sha256"]
        expected = {hil.tail.CURRENT_ELF_SHA: hil.restore.CURRENT_NORMAL_SHA,
                    hil.tail.DEFERRED_ELF_SHA: hil.restore.DEFERRED_NORMAL_SHA,
                    hil.tail.OBSERVER_ELF_SHA: hil.restore.DEFERRED_NORMAL_SHA}.get(digest)
        if expected is None:
            self.skipTest("paired-image control requires a nonlegacy test selection")
        for wrong, (directory, _, _) in hil.restore.RESTORE_PROFILES.items():
            if wrong != expected:
                with self.subTest(restore=wrong), self.assertRaises(ValueError):
                    self.backend(restore_build_meta=ROOT / directory / "build_meta.json")
        with self.assertRaises(ValueError): hil.restore.restore_plan(NORMAL, ROOT)
        for digest in ("0" * 64, True, []):
            with self.assertRaises(ValueError): hil.restore.restore_plan(NORMAL, ROOT, expected_sha=digest)
        plan = hil.restore.restore_plan(NORMAL, ROOT, expected_sha=expected)
        self.assertEqual(plan["firmware_sha256"], expected)

    def test_legacy_live_receipt_with_stale_sources_remains_refused(self):
        legacy_meta = ROOT / "runs/build/20261110_161501_1e8ac0_f411-nucleo_release_protected-reference-timing/build_meta.json"
        legacy_normal = ROOT / hil.restore.NORMAL / "build_meta.json"
        with self.assertRaises(ValueError): self.backend(build_meta=legacy_meta, restore_build_meta=legacy_normal)

    def test_current_restore_alias_still_requires_exact_receipt_and_live_sources(self):
        if json.loads(META.read_text(encoding="utf-8-sig"))["firmware_sha256"] != hil.tail.OBSERVER_ELF_SHA:
            return
        plan = hil.restore.restore_plan(NORMAL, ROOT, expected_sha=hil.restore.DEFERRED_NORMAL_SHA)
        self.assertEqual(len([p for p in plan["inputs"] if p.startswith("src/")]) > 0, True)
        with patch.object(hil.restore, "RESTORE_ALIASES", {}), self.assertRaises(ValueError):
            hil.restore.restore_plan(NORMAL, ROOT, expected_sha=hil.restore.DEFERRED_NORMAL_SHA)
        with patch.object(hil.restore, "sha", return_value="0" * 64), self.assertRaises(ValueError):
            hil.restore.restore_plan(NORMAL, ROOT, expected_sha=hil.restore.DEFERRED_NORMAL_SHA)

    def test_successful_restore_checks_the_selected_image_not_legacy_default(self):
        b = self.backend()
        b.reference_epoch_resumed = b.reference_observer_stopped = True
        selected = b.plan["normal_restore"]["firmware_sha256"]
        if selected == hil.restore.NORMAL_SHA:
            self.skipTest("selected restore control requires a nonlegacy test selection")
        context = (nullcontext(ROOT / "runs/smoke/20261111_173144_a89809_f411-nucleo")
                   if selected == hil.restore.CURRENT_NORMAL_SHA else
                   tempfile.TemporaryDirectory(prefix="svc-tail-test-only-", dir=ROOT / "runs/smoke"))
        with context as directory:
            smoke = Path(directory)
            if selected == hil.restore.CURRENT_NORMAL_SHA:
                EXTRA_INPUTS.add(smoke / "summary.json")
            else:
                summary = dict(mode="protected-reference", firmware_sha256=selected,
                    commands_sent=5, commands_passed=5, commands_failed=0, boot_seen=True, test_only=True)
                raw = json.dumps(summary, indent=2)
                (smoke / "summary.json").write_text(raw, encoding="utf-8")
                fixture = b.run / "synthetic-smoke-summary.json"
                fixture.write_text(raw, encoding="utf-8")
                EXTRA_INPUTS.add(fixture)
            reply = "smoke ok: " + str(smoke) + "\n"
            with patch.object(b, "invoke", side_effect=[("", ""), (reply, "")]) as invoke, \
                    patch.object(b, "readback_image") as readback:
                observed = b.restore_normal()
            self.assertEqual(invoke.call_count, 2)
            readback.assert_called_once_with(Path(b.plan["normal_restore"]["image"]).read_bytes(), "normal-")
            self.assertEqual(observed["summary"]["firmware_sha256"], selected)
            self.assertIn("ordinary-reference-restored", b.board_state)
            with self.assertRaises(ValueError): hil.restore.smoke_summary(reply, ROOT)

    def test_legacy_smoke_default_remains_exact_43E(self):
        path = ROOT / "runs/mpu-svc-tail-hil/20261110-191538-64f939/normal-restore.json"
        original = json.loads(path.read_text(encoding="utf-8"))
        EXTRA_INPUTS.update((path, Path(original["directory"]) / "summary.json"))
        result = hil.restore.smoke_summary("smoke ok: " + original["directory"] + "\n", ROOT)
        self.assertEqual(result["summary"]["firmware_sha256"], hil.restore.NORMAL_SHA)
        with self.assertRaises(ValueError):
            hil.restore.smoke_summary("smoke ok: " + original["directory"] + "\n", ROOT,
                                     expected_sha=hil.restore.CURRENT_NORMAL_SHA)

    def test_formal_modifier_conflicts_rejected_before_tools(self):
        base = [str(ARGS.powershell), "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File",
                str(ROOT / "scripts/test/run_mpu_hil.ps1"), "-BuildMeta", str(META), "-Probe", PROBE, "-Port", "COM6"]
        variants = (["-SvcTailObservation"], ["-SvcTailRestoreBuildMeta", str(NORMAL)],
                    ["-SvcTailObservation", "-SvcTailRestoreBuildMeta", str(NORMAL), "-TimingProbe"],
                    ["-SvcTailObservation", "-SvcTailRestoreBuildMeta", str(NORMAL), "-ReferenceWatchdogObservation"])
        for index, flags in enumerate(variants):
            process = subprocess.run(base + flags, capture_output=True, timeout=15,
                                     creationflags=subprocess.CREATE_NO_WINDOW, env=dict(os.environ, PATH=""))
            (RUN / ("formal-%d.stdout.log" % index)).write_bytes(process.stdout)
            (RUN / ("formal-%d.stderr.log" % index)).write_bytes(process.stderr)
            self.assertNotEqual(process.returncode, 0)
            self.assertIn("SvcTail", (process.stdout + process.stderr).decode("utf-8", errors="replace"))


def main():
    global ARGS, RUN, META, NORMAL
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("openocd", "openocd-scripts", "probe-rs", "powershell"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--build-meta", type=Path, default=META)
    parser.add_argument("--restore-build-meta", type=Path, default=NORMAL)
    ARGS = parser.parse_args()
    META, NORMAL = ARGS.build_meta.resolve(), ARGS.restore_build_meta.resolve()
    RUN = ROOT / "runs/svc-tail-hil-tests" / (datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid4().hex[:6])
    RUN.mkdir(parents=True)
    output = io.StringIO()
    tests = unittest.TextTestRunner(stream=output, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    inputs = {}
    paths = {Path(__file__).resolve(), model.FIXTURE, ROOT / "scripts/test/run_mpu_hil.ps1"} | EXTRA_INPUTS
    for module in tuple(sys.modules.values()):
        source = getattr(module, "__file__", None)
        if source:
            path = Path(source).resolve()
            if path.is_relative_to(ROOT / "scripts") and path.suffix == ".py": paths.add(path)
    for path in paths:
        name = path.relative_to(ROOT).as_posix()
        data = path.read_bytes()
        inputs[name] = hil.h.image.sha(data)
        target = RUN / "inputs" / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
    result = dict(status="passed" if tests.wasSuccessful() else "failed", tests=tests.testsRun,
                  failures=len(tests.failures), errors=len(tests.errors), inputs=inputs,
                  hardware_access=False, new_CPU_executions=0, host_shadows_only=True,
                  physical_calibration_verified=False, timing_performance_accepted=False, complete_goal=False,
                  finished_utc=datetime.now(timezone.utc).isoformat())
    (RUN / "tests.log").write_text(output.getvalue(), encoding="utf-8")
    (RUN / "result.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(output.getvalue(), end="")
    print("Artifacts:", RUN)
    return 0 if tests.wasSuccessful() else 1


if __name__ == "__main__":
    raise SystemExit(main())
