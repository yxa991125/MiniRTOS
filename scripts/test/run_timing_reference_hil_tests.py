"""Offline reference HIL contracts, shadow stages and no-interface Jim checks."""
import argparse
from datetime import datetime
import io
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/lib"))
import timing_hil as h
import timing_reference as p
import timing_reference_capture as c

RUN = None
ARGS = None
META = ROOT / "runs/build/20261110_161747_027d71_f411-nucleo_release_timing-probe/build_meta.json"
HOST = ROOT / "runs/host-tests/20261110-161738-e1d89b"
PROBE = "0483:374b:02290191523200213638414B"


def words():
    return list(struct.unpack("<192I", (HOST / "reference-packet.bin").read_bytes()))


def live(w):
    return w[22:29] + [1, 83, 0xFFFFFFFF, 1, 0, 0, 0, w[51], w[52]] + [0] * 8 + [0, 0x20, 0, 0, 0, 0]


def args(**changes):
    return SimpleNamespace(**{**vars(ARGS), "build_meta": META, "probe": PROBE, "port": "COM6",
        "clock_fixture": True, "clock_reference": True, "normal_build_meta": ROOT / c.NORMAL / "build_meta.json",
        "timing_protocol": "full-v1", "boundary": "none", "metrics": False,
        "metrics_load": "none", "target_connect_diagnostic": False, "read_latency_diagnostic": False,
        "budget_evidence": None, **changes})


def reply(w=None, l=None):
    w = words() if w is None else w
    return " ".join(map(str, w + (live(w) if l is None else l))).encode("ascii")


class Reader:
    def __init__(self, replies):
        self.replies, self.last_raw, self.failed, self.calls = list(replies), b"", False, []

    def _exchange(self, command):
        self.calls.append(command)
        value = self.replies.pop(0)
        if isinstance(value, Exception):
            raise value
        self.last_raw = value
        return value


class Tests(unittest.TestCase):
    def folder(self, suffix=""):
        folder = RUN / (self._testMethodName + suffix)
        folder.mkdir()
        return folder

    def backend(self, **changes):
        backend = h.ReferenceFixtureBackend(args(**changes), self.folder())
        backend.preflight()
        self.assertFalse(backend.hardware_access)
        return backend

    def test_actual_preflight_pins_stack_normal_restore_and_all_consumed_sources(self):
        b = self.backend()
        self.assertEqual(b.plan["resources"]["msp_upper_bytes"], 2664)
        self.assertEqual(b.plan["resources"]["margin_bytes"], 5528)
        self.assertEqual(b.plan["normal_restore"]["firmware_sha256"], c.NORMAL_SHA)
        self.assertIn(str((ROOT / "scripts/test/run_app_smoke.ps1").resolve()), b.pins)
        self.assertEqual(b.plan["timing_protocol"], p.PROTOCOL)

    def test_wrong_image_has_no_resource_admission(self):
        for digest in (c.NORMAL_SHA, "0" * 64, True):
            with self.assertRaises(ValueError):
                c.resources(ROOT, digest)

    def test_wrong_normal_receipt_refused_before_hardware(self):
        with self.assertRaises(ValueError):
            c.restore_plan(META, ROOT)
        with self.assertRaises(ValueError):
            h.ReferenceFixtureBackend(args(normal_build_meta=META), self.folder()).preflight()

    def test_exclusive_modes_and_missing_restore_refused(self):
        for change in ({"clock_fixture": False}, {"metrics": True}, {"normal_build_meta": None},
                       {"clock_reference": False}, {"target_connect_diagnostic": True},
                       {"read_latency_diagnostic": True}, {"boundary": "reset"}, {"timing_protocol": "endpoint-v2"}):
            with self.assertRaises(ValueError):
                h.validate_reference_options(args(**change))

    def test_fixed_command_has_no_writes_register_reads_or_halt(self):
        plan = p.prepare(META, ROOT)
        command = c.command(plan["addresses"])
        self.assertEqual(sum(count for _, count in c.LIVE), 30)
        self.assertEqual(command.count("read_memory"), 23)
        for forbidden in ("mww", "halt", "resume", "get_reg", "reset", "write_memory"):
            self.assertNotIn(forbidden, command)
        for bad in (True, 0x2001E000 - 764, 0x20000001, 0x40000000):
            with self.assertRaises(ValueError):
                c.command({"record": bad, "bytes": 768})

    def test_two_stable_reads_and_raw_events_not_a_calibration_claim(self):
        plan = p.prepare(META, ROOT)
        events, reader = [], Reader([reply(), reply()])
        result = c.collect(reader, plan, events.append, clock_ns=lambda: 0, sleep=lambda _: None)
        self.assertEqual(result["stable_reads"], 2)
        self.assertEqual(result["counter_ticks"], 39060)
        self.assertFalse(result["physical_calibration_verified"])
        self.assertEqual(len(events), 2)
        self.assertEqual(len(reader.calls), 2)

    def test_each_live_configuration_and_irq_fault_refusal(self):
        w = words(); good = live(w)
        for index in list(range(25)) + [27, 28, 29]:
            changed = good.copy(); changed[index] ^= 1
            # SysTick clock-source-only changes are permitted, but CEN is not.
            with self.subTest(index=index), self.assertRaises(ValueError):
                c.validate(w, changed)
        for value in (8, 1 << 17, 1 << 18, 1 << 19):
            changed = good.copy(); changed[26] = value
            with self.assertRaises(ValueError):
                c.validate(w, changed)
        changed = good.copy(); changed[25] = 0
        with self.assertRaises(ValueError): c.validate(w, changed)

    def test_first_failure_stops_without_second_read_or_replay(self):
        plan = p.prepare(META, ROOT)
        for bad in (b"", reply(words()[:-1]), RuntimeError("transport-failure")):
            reader, events = Reader([bad, reply()]), []
            with self.assertRaises(Exception):
                c.collect(reader, plan, events.append, clock_ns=lambda: 0, sleep=lambda _: None)
            self.assertTrue(reader.failed)
            self.assertEqual(len(reader.calls), 1)
            self.assertIn("error", events[-1])

    def test_changed_valid_packet_and_read_timeout_are_failures(self):
        plan = p.prepare(META, ROOT)
        changed = words(); changed[67] += 1
        reader = Reader([reply(), reply(changed)])
        with self.assertRaises(ValueError):
            c.collect(reader, plan, lambda _: None, clock_ns=lambda: 0, sleep=lambda _: None)
        clock = iter([0, 0, 1_000_000_001])
        with self.assertRaises(ValueError):
            c.collect(Reader([reply()]), plan, lambda _: None, clock_ns=lambda: next(clock), sleep=lambda _: None)

    def test_restore_never_runs_when_process_ownership_unknown(self):
        b = self.backend()
        b.process_tree_unknown = True
        with patch.object(b, "invoke") as invoke, self.assertRaises(ValueError):
            b.restore_normal()
        invoke.assert_not_called()

    def test_formal_restore_uses_flash_full_readback_and_five_commands_in_order(self):
        b = self.backend()
        b.reference_epoch_resumed = b.reference_observer_stopped = True
        calls = []
        def invoke(name, arguments, timeout):
            calls.append((name, list(map(str, arguments))))
            return "shadow smoke output", ""
        with patch.object(b, "invoke", side_effect=invoke), \
                patch.object(b, "readback_image", side_effect=lambda data, prefix: calls.append((prefix + "readback", []))), \
                patch.object(c, "smoke_summary", return_value={"synthetic": True}):
            b.restore_normal()
        self.assertEqual([name for name, _ in calls], ["normal-restore-flash", "normal-readback", "normal-restore-smoke"])
        self.assertIn(str(ROOT / "scripts/build/flash_board.ps1"), calls[0][1])
        self.assertIn("-ResetBeforeCapture", calls[2][1])
        self.assertIn("-RequireBootBanner", calls[2][1])
        self.assertNotIn("-Flash", calls[2][1])

    def test_restore_flash_or_readback_failure_prevents_later_stages(self):
        for failing in ("flash", "readback"):
            b = h.ReferenceFixtureBackend(args(), self.folder("-" + failing))
            b.plan = {"normal_restore": c.restore_plan(ROOT / c.NORMAL / "build_meta.json", ROOT)}
            b.board = {"name": "f411-nucleo"}
            b.reference_epoch_resumed = b.reference_observer_stopped = True
            with patch.object(b, "invoke", side_effect=ValueError("flash") if failing == "flash" else None) as invoke, \
                    patch.object(b, "readback_image", side_effect=ValueError("readback")), self.assertRaises(ValueError):
                b.restore_normal()
            self.assertEqual(invoke.call_count, 1)

    def test_normal_prefix_full_flash_comparison_uses_the_normal_image(self):
        b = h.ReferenceFixtureBackend(args(), self.folder())
        data = (ROOT / c.NORMAL / "CortexOS.elf").read_bytes()
        span, loads = h.flash_geometry(data)
        raw = bytearray(b"\xff" * span)
        for address, block in loads:
            raw[address - 0x08000000:address - 0x08000000 + len(block)] = block
        lines = ["DEBUG_FREEZE_ORIGINAL=00000000"]
        for offset in range(0, span, 256):
            block = raw[offset:offset + 256]
            values = struct.unpack("<" + "I" * (len(block) // 4), block)
            lines.append("FLASH_CHUNK_%08X=%s" % (0x08000000 + offset, " ".join(map(str, values))))
        lines += ["FLASH_WORD_READ_COMPLETE", "DEBUG_FREEZE_RESTORED=00000000", "DEBUG_FREEZE_RESTORED_AND_RESUMED"]
        with patch.object(b, "invoke", return_value=("\n".join(lines), "")) as invoke:
            b.readback_image(data, "normal-")
        self.assertEqual(invoke.call_args.args[0], "normal-flash-readback")
        comparison = json.loads((b.run / "normal-flash-comparison.json").read_text())
        self.assertEqual(comparison["elf_sha256"], c.NORMAL_SHA)
        self.assertEqual((b.run / "normal-flash-readback.bin").read_bytes(), raw)

    def test_failure_cleanup_requires_owned_epoch_and_never_retries_a_restore(self):
        for epoch, stopped, unknown, attempted, expected in (
                (False, False, False, False, False), (True, False, False, False, False),
                (True, True, True, False, False), (True, True, False, True, False),
                (True, True, False, False, True)):
            b = h.ReferenceFixtureBackend(args(), RUN)
            b.reference_epoch_resumed, b.reference_observer_stopped = epoch, stopped
            b.process_tree_unknown, b.normal_restore_attempted = unknown, attempted
            with patch.object(b, "restore_normal", return_value={"synthetic": True}) as restore:
                result = b.restore_failed_capture()
            self.assertEqual(result["attempted"], expected)
            self.assertEqual(restore.call_count, int(expected))
            if expected: self.assertTrue(result["measurement_failure_preserved"])

    def test_restore_without_verified_epoch_or_observer_refuses_before_any_command(self):
        b = self.backend()
        with patch.object(b, "invoke") as invoke, self.assertRaises(ValueError): b.restore_normal()
        invoke.assert_not_called()

    def test_resource_and_source_mutation_before_next_stage_refuses_without_process(self):
        b = self.backend()
        b.pins[str(META)] = "0" * 64
        with patch.object(h.subprocess, "Popen") as popen, self.assertRaises(ValueError):
            b.invoke("must-not-run", [ARGS.openocd], 1)
        popen.assert_not_called()

    def test_new_capture_does_not_dispatch_legacy_collectors(self):
        b = h.ReferenceFixtureBackend(args(), self.folder())
        b.plan = p.prepare(META, ROOT)
        with patch.object(h.probe_fixture, "collect") as legacy, patch.object(h.clock, "collect") as normal:
            name, result = b.capture(Reader([reply(), reply()]), lambda _: None, False)
        self.assertEqual(name, "clock-reference.json")
        self.assertEqual(result["stable_reads"], 2)
        legacy.assert_not_called(); normal.assert_not_called()

    def test_formal_ps_modifier_refusals_do_not_reach_device_tools(self):
        base = [str(ARGS.powershell), "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File",
                str(ROOT / "scripts/test/run_mpu_hil.ps1"), "-BuildMeta", str(META), "-Probe", PROBE, "-Port", "COM6"]
        for flags in (["-TimingReferenceCapture"], ["-TimingProbe", "-TimingReferenceCapture"],
                      ["-TimingRestoreBuildMeta", str(ROOT / c.NORMAL / "build_meta.json")]):
            result = subprocess.run(base + flags, capture_output=True, timeout=15,
                                    env=dict(os.environ, PATH=""), creationflags=subprocess.CREATE_NO_WINDOW)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("Timing", (result.stdout + result.stderr).decode("utf-8", errors="replace"))

    def test_native_jim_reset_branches_no_interface_no_target(self):
        self.assertEqual(h.image.sha(ARGS.openocd.read_bytes()), h.OPENOCD_HASH)
        data = (META.parent / "CortexOS.elf").read_bytes()
        _, loads = h.flash_geometry(data)
        sp, pc = struct.unpack("<II", loads[0][1][:8])
        reset = c.reset_config(PROBE, "init\n", sp, pc).removeprefix("init\n")
        for variant in ("good", "fpb", "dwt", "freeze2", "wrong-sp"):
            folder = self.folder("-" + variant)
            stubs = f"""noinit
gdb_port disabled
telnet_port disabled
tcl_port disabled
set variant {variant}
set resumes 0
proc reset {{args}} {{}}
proc wait_halt {{args}} {{}}
proc stm32f4x.cpu {{args}} {{ global variant; return [dict create pc {pc & ~1} sp [expr {{$variant eq "wrong-sp" ? 0x2001fff8 : {sp}}}]] }}
proc read_memory {{address bits count}} {{
    global variant
    if {{$address == 0xE000EDF0}} {{ return 0x20001 }}
    if {{$address == 0xE0002000}} {{ return 0x261 }}
    if {{$address == 0xE0002008}} {{ return [list [expr {{$variant eq "fpb" ? 1 : 0}}] 0 0 0 0 0 0 0] }}
    if {{$address == 0xE0001000}} {{ return 0x40000001 }}
    if {{$address == 0xE0001028 && $variant eq "dwt"}} {{ return 5 }}
    if {{$address == 0xE004200C && $variant eq "freeze2"}} {{ return 1 }}
    return 0
}}
proc mww {{address value}} {{ if {{$address != 0xE0042004 || $value != 0}} {{ error {{Unexpected write}} }} }}
proc resume {{}} {{ global resumes; incr resumes }}
"""
            script = stubs + reset.replace("shutdown\n", "puts RESUMES=$resumes\nshutdown\n")
            path = folder / "synthetic-nointerface.tcl"
            path.write_text(script, encoding="ascii")
            result = subprocess.run([str(ARGS.openocd), "-f", str(path)], capture_output=True,
                                    timeout=15, creationflags=subprocess.CREATE_NO_WINDOW)
            (folder / "stdout.log").write_bytes(result.stdout)
            (folder / "stderr.log").write_bytes(result.stderr)
            text = (result.stdout + result.stderr).decode("ascii")
            if variant == "good":
                self.assertEqual(result.returncode, 0, text)
                self.assertIn("RESUMES=1", text)
            else:
                self.assertNotEqual(result.returncode, 0, text)
                self.assertNotIn("FIXTURE_RESET_VECTOR_DEBUG_CHECKED_AND_RESUMED", text)


def main():
    global ARGS, RUN
    parser = argparse.ArgumentParser()
    for name in ("openocd", "openocd-scripts", "probe-rs", "powershell"):
        parser.add_argument("--" + name, type=Path, required=True)
    ARGS = parser.parse_args()
    RUN = ROOT / "runs/timing-reference-hil-tests" / (datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid4().hex[:6])
    RUN.mkdir(parents=True)
    stream = io.StringIO()
    executed = unittest.TextTestRunner(stream=stream, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    text = stream.getvalue()
    (RUN / "tests.log").write_text(text, encoding="utf-8")
    sources = {}
    for path in [Path(__file__), Path(h.__file__), Path(p.__file__), Path(c.__file__),
                 ROOT / "scripts/test/run_mpu_hil.ps1", HOST / "reference-packet.bin"]:
        source = path.resolve().relative_to(ROOT)
        target = RUN / "inputs" / source
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(path.read_bytes())
        sources[source.as_posix()] = h.image.sha(path.read_bytes())
    result = dict(status="passed" if executed.wasSuccessful() else "failed", tests=executed.testsRun,
                  failures=len(executed.failures), errors=len(executed.errors), sources=sources,
                  hardware_access=False, CPU_execution=False, synthetic_shadows_only=True,
                  physical_calibration_verified=False, complete_goal=False,
                  tools={str(path): h.image.sha(path.read_bytes()) for path in
                         (ARGS.openocd, ARGS.probe_rs, ARGS.powershell)})
    (RUN / "result.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(text, end=""); print("Artifacts:", RUN)
    return 0 if executed.wasSuccessful() else 1


if __name__ == "__main__":
    sys.exit(main())
