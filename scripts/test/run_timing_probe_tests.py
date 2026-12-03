"""Offline actual-image, fixture contract and formal-entry tests; no hardware access."""
import argparse
from datetime import datetime, timezone
import io
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/lib"))
import timing_hil as h
import timing_probe as p

METAS = []
PLANS = []
TOOLS = None
PROBE = "0483:374b:02290191523200213638414B"


def good(case):
    count = 16 if case in ("wfi", "sleep-gate") else 1
    pll = 16 | (336 << 6) | (1 << 16)
    words = [2, 1, p.CASES[case], 0, count, count, 0, int(case != "wfi"),
             0x100A, pll, 84 if case == "prescaler" else 83, int(case != "stopped"),
             int(case != "sleep-gate"), 0, 0, (1 << 19) | 1] + [0] * 128
    for i in range(count):
        words[16 + 8 * i:24 + 8 * i] = [0xFFFFFFFF, 0 if count == 16 else 1,
                                      0xFFFFFFF0, (0xFFFFFFF0 + (1000 if case == "wfi" else 100 if case != "stopped" else 0)) & p.MASK,
                                      0xFFFFFFF0, 20000, 255, 2]
    live = words[8:16] + [0x20, 0, 0, 0]
    return words, live


class Reader:
    def __init__(self, replies):
        self.replies = list(replies)
        self.last_raw, self.failed, self.calls = b"", False, []

    def _exchange(self, command):
        self.calls.append(command)
        value = self.replies.pop(0)
        if isinstance(value, Exception):
            raise value
        self.last_raw = value
        return value


def reply(case):
    words, live = good(case)
    return " ".join(str(v) for v in words + live).encode()


class Tests(unittest.TestCase):
    def test_four_real_elf_dwarf_role_and_case_bindings(self):
        for meta, plan in zip(METAS, PLANS):
            with self.subTest(case=plan["timing_case"]):
                self.assertEqual(p.prepare(meta, ROOT), plan)
                self.assertEqual(plan["addresses"]["bytes"], 576)
                h.flash_geometry((meta.parent / "CortexOS.elf").read_bytes())

    def test_each_real_identity_word_corruption_and_wrong_case_rejected(self):
        from elftools.elf.elffile import ELFFile
        for meta, plan in zip(METAS, PLANS):
            original = (meta.parent / "CortexOS.elf").read_bytes()
            identity = ELFFile(io.BytesIO(original)).get_section_by_name(".cortexos.identity")
            for i in range(8):
                data = bytearray(original)
                data[identity["sh_offset"] + i * 4] ^= 1
                with self.subTest(case=plan["timing_case"], word=i), self.assertRaises(h.clock.Refusal):
                    p.layout(bytes(data), plan["timing_case"])
            with self.assertRaises(h.clock.Refusal):
                p.layout(original, "stopped" if plan["timing_case"] == "wfi" else "wfi")

    def test_result_symbol_size_address_and_dwarf_offset_mutations(self):
        from elftools.elf.elffile import ELFFile
        data = (METAS[0].parent / "CortexOS.elf").read_bytes()
        elf = ELFFile(io.BytesIO(data))
        table = elf.get_section_by_name(".symtab")
        i = next(i for i, symbol in enumerate(table.iter_symbols()) if symbol.name == "CORTEXOS_TIMING_PROBE_RESULT")
        at = table["sh_offset"] + i * table["sh_entsize"]
        for field, value in ((4, 0x2001FF00), (8, 572)):
            changed = bytearray(data)
            struct.pack_into("<I", changed, at + field, value)
            with self.assertRaises(h.clock.Refusal):
                p.layout(bytes(changed), "wfi")
        die = next(d for cu in elf.get_dwarf_info().iter_CUs() for d in cu.iter_DIEs()
                   if d.offset == PLANS[0]["addresses"]["type_die"])
        field = next(d for d in die.iter_children() if d.tag == "DW_TAG_member"
                     and d.attributes["DW_AT_name"].value == b"words")
        attr = field.attributes["DW_AT_data_member_location"]
        self.assertEqual(attr.form, "DW_FORM_data1")
        changed = bytearray(data)
        changed[elf.get_section_by_name(".debug_info")["sh_offset"] + attr.offset] = 8
        with self.assertRaises(h.clock.Refusal):
            p.layout(bytes(changed), "wfi")

    def test_actual_measurement_and_normal_images_not_fixture(self):
        for name in ("20261028_162142_e7f9f8_f411-nucleo_release_protected-app-timing",
                     "20261028_162218_f75f90_f411-nucleo_release_protected-app"):
            with self.assertRaises(h.clock.Refusal):
                p.prepare(ROOT / "runs/build" / name / "build_meta.json", ROOT)

    def test_receipt_and_source_corruption_refused(self):
        original = json.loads(METAS[0].read_text(encoding="utf-8-sig"))
        with tempfile.TemporaryDirectory(dir=ROOT / "runs") as folder:
            folder = Path(folder)
            meta = folder / "build_meta.json"
            value = dict(original, output_dir=str(folder), snapshot=str(folder / "CortexOS.elf"))
            (folder / "CortexOS.elf").write_bytes((METAS[0].parent / "CortexOS.elf").read_bytes())
            sources = json.loads((METAS[0].parent / "source_hashes.json").read_text(encoding="utf-8-sig"))
            (folder / "source_hashes.json").write_text(json.dumps(sources))
            for key, replacement in (("status", "failed"), ("runnable", False), ("exit_code", True),
                                     ("mode", "protected-app-timing"), ("profile", "debug"), ("timing_case", "bad"),
                                     ("firmware_sha256", "0" * 64), ("timing_verified", True)):
                meta.write_text(json.dumps(dict(value, **{key: replacement})))
                with self.subTest(key=key), self.assertRaises((h.clock.Refusal, KeyError)):
                    p.prepare(meta, ROOT)
            meta.write_text(json.dumps(value))
            for changed in ([dict(sources[0], sha256="0" * 64), *sources[1:]],
                            sources + [sources[0]], [row for row in sources if not row["path"].endswith("contract.rs")]):
                (folder / "source_hashes.json").write_text(json.dumps(changed))
                with self.assertRaises(h.clock.Refusal):
                    p.prepare(meta, ROOT)

    def test_four_contracts_and_modular_samples(self):
        for case in p.CASES:
            words, live = good(case)
            result = p.validate(words, live, case)
            self.assertEqual(len(result["samples"]), words[4])
            self.assertFalse(result["physical_calibration_verified"])
            self.assertFalse(result["complete_goal"])

    def test_every_header_has_an_independent_refusal(self):
        for case in p.CASES:
            words, live = good(case)
            for index in range(16):
                wrong = words.copy()
                wrong[index] ^= 1
                with self.subTest(case=case, header=index), self.assertRaises(h.clock.Refusal):
                    p.validate(wrong, live, case)

    def test_each_wfi_sample_tick_timer_core_sleep_bounds(self):
        for case in ("wfi", "sleep-gate"):
            words, live = good(case)
            for index in range(16):
                for offset, value in ((1, 2), (3, 0xFFFFFFF0), (5, 0xFFFFFFF0), (6, 256), (7, 256)):
                    if case == "sleep-gate" and offset == 3:
                        value = (0xFFFFFFF0 + 250) & p.MASK
                    changed = words.copy()
                    changed[16 + index * 8 + offset] = value
                    with self.subTest(case=case, sample=index, field=offset), self.assertRaises(h.clock.Refusal):
                        p.validate(changed, live, case)

    def test_no_sleep_and_unused_samples_cannot_pass(self):
        for case in p.CASES:
            words, live = good(case)
            if case in ("wfi", "sleep-gate"):
                words[5] = 0
                for i in range(16):
                    words[23 + i * 8] = 255
            else:
                words[24] = 1
            with self.assertRaises(h.clock.Refusal):
                p.validate(words, live, case)

    def test_live_clock_debug_fault_watchdog_rejections_even_if_header_matches(self):
        for case in p.CASES:
            for index, value in ((0, 0), (1, 0), (2, 0), (3, 7), (4, int(case == "sleep-gate")),
                                 (5, 1), (6, 0x1801), (7, 1), (8, 0), (9, 1 << 17), (10, 1), (11, 1)):
                words, live = good(case)
                live[index] = value
                if index < 8:
                    words[8 + index] = value
                with self.subTest(case=case, index=index), self.assertRaises(h.clock.Refusal):
                    p.validate(words, live, case)

    def test_unknown_shape_non_u32_and_result_addresses_rejected(self):
        words, live = good("wfi")
        for bad in (words[:-1], words + [0], tuple(words), [True] + words[1:], [-1] + words[1:], [1 << 32] + words[1:]):
            with self.assertRaises(h.clock.Refusal):
                p.validate(bad, live, "wfi")
        for at in (0x1FFFFFFC, 0x2001FE00, 0x20000001, "0x20000000", True):
            with self.assertRaises(h.clock.Refusal):
                p.command({"record": at})

    def test_fixed_two_reads_and_three_tenths_settle_no_writes(self):
        events, sleeps = [], []
        reader = Reader([reply("wfi")] * 2)
        result = p.collect(reader, PLANS[0], events.append, clock_ns=lambda: 0, sleep=sleeps.append)
        self.assertEqual(sleeps, [0.2, 0.1])
        self.assertEqual(result["stable_reads"], 2)
        self.assertEqual(len(reader.calls), 2)
        self.assertEqual(len(events), 2)
        self.assertTrue(all("read_memory" in c and not any(token in c for token in ("mww", "halt", "reset", "resume")) for c in reader.calls))

    def test_sleep_clock_read_is_apb1lpenr_not_apb1enr(self):
        spans = {name: (at, count) for name, at, count in h.clock.spans(
            {"boot": 0x20000100, "epoch": 0x20000200, "source": 0x2000020C})}
        self.assertEqual(p.LIVE[4], (0x40023860, 1))
        self.assertEqual(p.LIVE[4], spans["sleep_enable"])
        self.assertNotEqual(p.LIVE[4], spans["enable"])
        self.assertIn("read_memory 0x40023860 32 1", p.command(PLANS[0]["addresses"]))

    def test_changed_record_incomplete_error_and_budget_stop_without_retry(self):
        changed = reply("wfi").replace(b"4294967280", b"4294967279", 1)
        cases = (([reply("wfi"), changed], [0] * 5, 2),
                 ([b"2 1"], [0] * 3, 1), ([h.clock.Refusal("wire")], [0] * 2, 1),
                 ([reply("wfi")], [0, 0, 1_000_000_001], 1),
                 ([reply("wfi")], [0, 2_500_000_000, 3_000_000_001], 1))
        for replies, times, calls in cases:
            reader, events = Reader(replies), []
            iterator = iter(times)
            with self.assertRaises(h.clock.Refusal):
                p.collect(reader, PLANS[0], events.append, clock_ns=lambda: next(iterator), sleep=lambda _: None)
            self.assertEqual(len(reader.calls), calls)
            self.assertTrue(reader.failed)
            self.assertIn("error", events[-1])

    def test_fixture_preflight_uses_four_current_real_images_and_pins(self):
        for meta, plan in zip(METAS, PLANS):
            with tempfile.TemporaryDirectory() as folder:
                args = SimpleNamespace(**vars(TOOLS), build_meta=meta, probe=PROBE, port="COM6")
                backend = h.FixtureBackend(args, Path(folder))
                backend.preflight()
                self.assertFalse(backend.hardware_access)
                self.assertEqual(backend.plan["timing_protocol"], "clock-fixture-v1")
                self.assertEqual(backend.plan["firmware_sha256"], plan["firmware_sha256"])
                for name, digest in backend.pins.items():
                    self.assertEqual(p.sha(Path(name).read_bytes()), digest)

    def test_fixture_watchdog_precheck_must_precede_formal_flash(self):
        for raw, accepted in (("TIMING_FIXTURE_OPTCR=00000020", True),
                              ("TIMING_FIXTURE_OPTCR=00000000", False), ("", False),
                              ("Error: denied\nTIMING_FIXTURE_OPTCR=00000020", False),
                              ("TIMING_FIXTURE_OPTCR=00000020\nTIMING_FIXTURE_OPTCR=00000020", False)):
            with tempfile.TemporaryDirectory() as folder:
                backend = h.FixtureBackend(SimpleNamespace(probe=PROBE, openocd=Path("not-run"), openocd_scripts=Path("not-run")), Path(folder))
                raw += "\nTIMING_FIXTURE_DBGCR=00000000"
                with patch.object(backend, "invoke", return_value=(raw, "")) as invoke, patch.object(h.Backend, "flash") as flash:
                    if accepted:
                        backend.flash()
                    else:
                        with self.assertRaises(h.clock.Refusal):
                            backend.flash()
                    self.assertEqual(flash.call_count, int(accepted))
                    self.assertEqual(invoke.call_count, 1)
                    script = (Path(folder) / "watchdog-precondition.tcl").read_text()
                    self.assertIn("read_memory 0x40023c14 32 1", script)
                    self.assertFalse(any(token in script for token in ("mww", "halt", "reset halt", "program")))

    def test_cross_mode_rejected_before_preflight_hardware(self):
        for diagnostic, protocol in ((True, "full-v1"), (False, "endpoint-v2")):
            with tempfile.TemporaryDirectory() as folder:
                backend = h.FixtureBackend(SimpleNamespace(read_latency_diagnostic=diagnostic, timing_protocol=protocol), Path(folder))
                with self.assertRaises(h.clock.Refusal):
                    backend.prepare_plan()
                self.assertFalse(backend.hardware_access)

    def test_fixture_reset_holds_actual_vector_then_checks_debug_before_resume(self):
        with tempfile.TemporaryDirectory() as folder:
            backend = h.FixtureBackend(SimpleNamespace(probe=PROBE, openocd=Path("not-run"), openocd_scripts=Path("not-run")), Path(folder))
            backend.data = (METAS[0].parent / "CortexOS.elf").read_bytes()
            with patch.object(backend, "invoke") as invoke:
                with self.assertRaises(h.clock.Refusal):
                    backend.reset()
                invoke.assert_not_called()
            backend.initial_debug_cr = 0
            with patch.object(backend, "invoke", return_value=("FIXTURE_RESET_VECTOR_DEBUG_CHECKED_AND_RESUMED", "")), patch.object(h.time, "sleep") as sleep:
                backend.reset()
                sleep.assert_called_once_with(0.1)
            script = (Path(folder) / "fixture-reset.tcl").read_text()
            self.assertIn("get_reg -force {pc sp}", script)
            self.assertLess(script.index("reset halt"), script.index("mww 0xE0042004 0"))
            self.assertLess(script.index("if {$restored != 0}"), script.index("\nresume\n"))
            self.assertNotIn("mww 0xE0042008", script)

    def test_fixture_reset_failed_marker_or_error_cannot_begin_observation(self):
        for text in ("", "FIXTURE_RESET_VECTOR_DEBUG_CHECKED_AND_RESUMED\nError: failed",
                     "FIXTURE_RESET_VECTOR_DEBUG_CHECKED_AND_RESUMED\nFIXTURE_RESET_VECTOR_DEBUG_CHECKED_AND_RESUMED"):
            with tempfile.TemporaryDirectory() as folder:
                backend = h.FixtureBackend(SimpleNamespace(probe=PROBE, openocd=Path("not-run"), openocd_scripts=Path("not-run")), Path(folder))
                backend.data = (METAS[0].parent / "CortexOS.elf").read_bytes()
                backend.initial_debug_cr = 0
                with patch.object(backend, "invoke", return_value=(text, "")), self.assertRaises(h.clock.Refusal):
                    backend.reset()

    def test_reset_vector_inputs_and_nonzero_initial_debug_are_rejected(self):
        prefix = h.observer_config(PROBE)
        for sp, pc in ((0x20020004, 0x08000101), (0x20020000, 0x08000100), (True, 0x08000101)):
            with self.assertRaises(h.clock.Refusal):
                p.reset_config(PROBE, prefix, sp, pc)
        with tempfile.TemporaryDirectory() as folder:
            backend = h.FixtureBackend(SimpleNamespace(probe=PROBE, openocd=Path("not-run"), openocd_scripts=Path("not-run")), Path(folder))
            with patch.object(backend, "invoke", return_value=("TIMING_FIXTURE_OPTCR=00000020\nTIMING_FIXTURE_DBGCR=00000007", "")), \
                    patch.object(h.Backend, "flash") as flash, self.assertRaises(h.clock.Refusal):
                backend.flash()
            flash.assert_not_called()

    def test_invalid_pll_vco_cannot_pass_with_correct_cpu_rate(self):
        words, live = good("wfi")
        live[1] = words[9] = 8 | (336 << 6) | (3 << 16)
        with self.assertRaises(h.clock.Refusal):
            p.validate(words, live, "wfi")

    def test_default_calibration_still_refuses_actual_fixture_before_devices(self):
        with tempfile.TemporaryDirectory() as folder:
            args = SimpleNamespace(**vars(TOOLS), build_meta=METAS[0], probe=PROBE, port="COM6")
            backend = h.Backend(args, Path(folder))
            with self.assertRaises(h.clock.Refusal):
                backend.preflight()
            self.assertFalse(backend.hardware_access)

    def test_fixture_capture_dispatch_does_not_call_calibration_collectors(self):
        with tempfile.TemporaryDirectory() as folder:
            backend = h.FixtureBackend(SimpleNamespace(), Path(folder))
            backend.plan = PLANS[0]
            with patch.object(p, "collect", return_value={"status": "injected-only"}) as fixture, \
                    patch.object(h.clock, "collect") as legacy, patch.object(h.endpoints, "collect") as endpoint:
                filename, result = backend.capture(object(), lambda _: None, False)
                self.assertEqual(filename, "clock-fixture.json")
                self.assertEqual(result["status"], "injected-only")
                self.assertEqual((fixture.call_count, legacy.call_count, endpoint.call_count), (1, 0, 0))
                with self.assertRaises(h.clock.Refusal):
                    backend.capture(object(), lambda _: None, True)

    def test_formal_ps_early_refusals_without_tool_path(self):
        base = [str(TOOLS.powershell), "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(ROOT / "scripts/test/run_mpu_hil.ps1"),
                "-BuildMeta", str(METAS[0]), "-Port", "COM6", "-Probe", PROBE]
        env = dict(os.environ, PATH="")
        for switches, message in ((["-TimingProbe"], "Explicit F411"),
                                  (["-TimingProbe", "-ConfirmF411", "-MotionDisconnected", "-TimingCalibration"], "cannot be combined"),
                                  (["-TimingProbe", "-ConfirmF411", "-MotionDisconnected", "-TimingReadDiagnostic"], "cannot be combined"),
                                  (["-TimingProbe", "-ConfirmF411", "-MotionDisconnected", "-TimingProtocol", "endpoint-v2"], "cannot be combined"),
                                  (["-ConfirmF411", "-MotionDisconnected"], "Only dedicated F411"),
                                  (["-TimingProbe", "-ConfirmF411", "-MotionDisconnected"], "explicit OpenOcd")):
            result = subprocess.run(base + switches, capture_output=True, env=env, timeout=15, creationflags=subprocess.CREATE_NO_WINDOW)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(message, (result.stdout + result.stderr).decode("utf-8", errors="replace"))


def main():
    global METAS, PLANS, TOOLS
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build-meta", type=Path, action="append", required=True)
    for name in ("openocd", "openocd-scripts", "probe-rs", "powershell"):
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    METAS = [path.resolve() for path in args.build_meta]
    TOOLS = SimpleNamespace(**{k: v for k, v in vars(args).items() if k != "build_meta"})
    run = ROOT / "runs/timing-probe-tests" / (datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid4().hex[:6])
    run.mkdir(parents=True)
    result = {"started_utc": datetime.now(timezone.utc).isoformat(), "status": "incomplete", "hardware_access": False}
    try:
        PLANS = [p.prepare(meta, ROOT) for meta in METAS]
        h.clock.require([plan["timing_case"] for plan in PLANS] == list(p.CASES), "exact four cases in fixed order required")
        files = {Path(__file__), Path(p.__file__), Path(h.__file__), Path(h.boundary.__file__), Path(h.image.__file__), Path(h.clock.__file__),
                 Path(h.endpoints.__file__), ROOT / "scripts/test/run_mpu_hil.ps1", ROOT / "scripts/lib/windows_serial.py"}
        for plan in PLANS:
            files.update(ROOT / name for name in plan["inputs"])
        sources = {}
        for path in files:
            name = path.resolve().relative_to(ROOT).as_posix()
            data = path.read_bytes()
            target = run / "inputs" / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
            sources[name] = p.sha(data)
        result["sources"] = sources
        output = io.StringIO()
        tests = unittest.TextTestRunner(stream=output, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        (run / "tests.log").write_text(output.getvalue(), encoding="utf-8")
        print(output.getvalue(), end="")
        result.update(status="passed" if tests.wasSuccessful() else "failed", tests=tests.testsRun,
                      failures=len(tests.failures), errors=len(tests.errors))
    except Exception as error:
        result.update(status="preflight-failed", error=str(error))
    finally:
        result.update(finished_utc=datetime.now(timezone.utc).isoformat(), physical_calibration_verified=False,
                      performance_accepted=False, complete_goal=False)
        result["external_tools"] = {str(path.resolve()): p.sha(path.read_bytes())
                                    for path in (args.openocd, args.probe_rs, args.powershell) if path.is_file()}
        result["openocd_config"] = {name: p.sha((args.openocd_scripts / name).read_bytes())
                                    for name in h.CONFIG_HASHES if (args.openocd_scripts / name).is_file()}
        h.write_json(run / "result.json", result)
        print(f"Artifacts: {run}")
    return 0 if result["status"] == "passed" else 1


if __name__ == "__main__":
    raise SystemExit(main())
