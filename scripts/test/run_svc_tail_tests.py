"""Offline native-layout and synthetic snapshot controls; no hardware access."""
import argparse
from copy import deepcopy
from datetime import datetime
import io
import json
from pathlib import Path
import re
import sys
import unittest
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/lib"))
import svc_tail_observation as tail
import svc_tail_transaction as transaction
from timing_calibration_image import sha

PLAN = None
META = None
LEGACY_INPUTS = {}


def snapshots(operation=2, outcome=2, upper=10, *, plan=None):
    selected = PLAN if plan is None else plan
    begin, returned = tail.checked_sites(selected) if selected is not None else (tail.BEGIN, tail.RETURN)
    start, span = 84000, (upper - 1) * 84 + 28
    size = tail.frame_bytes(selected) if selected is not None else 44
    before = dict(
        registers=dict(pc=begin, msp=tail.MSP_HIGH - size, sp=tail.MSP_HIGH - size,
                       psp=0x2001BF00, lr=0, xpsr=0x100000B, control=1, primask=0, basepri=0,
                       faultmask=0, r6=1000 + upper - 1, r12=start + span),
        cycles=[start + span + 26] * 2, counter_gap_ns=10_000_000,
        faults=[0, 0, 2], window=[1000, 0, start, 120001000, 0, 2, 0, 0x80 | operation | (outcome << 5)],
        svc=[0] * 606, saved_lr=0xFFFFFFFD, dhcsr=0x20001, dwtctrl=0x40000001,
        demcr=1 << 24, freeze=0x1800, priorities=list(tail.PRIORITIES))
    after = deepcopy(before)
    after["registers"].update(pc=returned, msp=tail.MSP_HIGH, sp=tail.MSP_HIGH, lr=0xFFFFFFFD)
    after["cycles"] = [before["cycles"][0] + 540] * 2
    after["saved_lr"] = 0
    after["window"][7] = 0
    if selected is not None and tail.has_observer(selected):
        after["window"][7] = (span + 200) << 16
    base = operation * 20
    after["svc"][base + min(15, upper.bit_length() - 1)] = 1
    after["svc"][base + 16] = upper
    after["svc"][base + 17] = int(upper > 100)
    after["svc"][base + 18] = int(outcome == 1)
    after["svc"][base + 19] = int(outcome == 2)
    after["svc"][600:604] = [upper - 1, span, upper, operation]
    after["svc"][604] = (1 << 31) if upper > 100 else 0
    return before, after


class Tests(unittest.TestCase):
    def reject(self, a, b):
        with self.assertRaises(ValueError): tail.validate(PLAN, a, b)

    def test_real_elf_dwarf_boundaries_and_reference_priorities(self):
        self.assertIn(PLAN["firmware_sha256"], tail.PROFILES)
        self.assertEqual(tail.checked_sites(PLAN), tail.PROFILES[PLAN["firmware_sha256"]][:2])
        self.assertEqual(PLAN["metrics"]["svc"]["bytes"], 2424)
        self.assertEqual(PLAN["metrics"]["window"]["bytes"], 32)
        self.assertFalse(PLAN["hardware_entry_ready"])
        self.assertEqual(PLAN["priorities"], [16, 240, 240, 32, 0])
        self.assertEqual(PLAN["msp_bounds"], [0x2001E000, 0x20020000])
        self.assertEqual(PLAN["handler_control"], 1)

    def test_single_cold_update_matches_end_register_witness(self):
        for operation in range(1, 30):
            for outcome in range(3):
                result = tail.validate(PLAN, *snapshots(operation, outcome))
                self.assertEqual(result["snapshot_active_cycles"], 540)
                self.assertEqual((result["operation"], result["outcome"]), (operation, outcome))
                self.assertFalse(result["BX_and_hardware_unstack_included"])
                self.assertFalse(result["WCET_proved"])
                self.assertFalse(result["cycle_cost_observed"])
                self.assertFalse(result["timing_performance_accepted"])

    def test_budget_exceeded_is_retained_not_filtered_out(self):
        result = tail.validate(PLAN, *snapshots(19, 0, 125))
        self.assertEqual(result["original_sample"]["upper_us"], 125)
        self.assertFalse(result["timing_performance_accepted"])

    def test_missing_extra_and_non_native_registers_refused(self):
        for key in tail.REGISTERS:
            a, b = snapshots(); del a["registers"][key]; self.reject(a, b)
            for bad in (True, -1, 1 << 32, "0", 0.0):
                a, b = snapshots(); a["registers"][key] = bad; self.reject(a, b)
        a, b = snapshots(); a["registers"]["extra"] = 0; self.reject(a, b)

    def test_pc_exception_thumb_and_privilege_masks_refused(self):
        for field, value in (("pc", PLAN["begin_pc"] + 2), ("xpsr", 11), ("xpsr", 0x100000F),
                             ("xpsr", 0x100040B), ("xpsr", 0x1000000), ("control", 0),
                             ("control", 2), ("control", 3), ("control", 5), ("control", 7),
                             ("basepri", 16), ("primask", 1), ("faultmask", 1)):
            a, b = snapshots(); a["registers"][field] = value; self.reject(a, b)

    def test_stack_bounds_alias_and_saved_exc_return_refused(self):
        for field, value in (("msp", tail.MSP_LOW - 4), ("sp", tail.MSP_HIGH),
                             ("psp", 0x08000000), ("psp", 0x20020000)):
            a, b = snapshots(); a["registers"][field] = value; self.reject(a, b)
        a, b = snapshots(); a["saved_lr"] = 0xFFFFFFED; self.reject(a, b)
        a, b = snapshots(); b["registers"]["lr"] = 0xFFFFFFF9; self.reject(a, b)
        a, b = snapshots()
        a["registers"].update(sp=0x20011FD4, msp=0x20011FD4)
        self.reject(a, b)
        a, b = snapshots(); a["registers"]["psp"] = tail.MSP_LOW; self.reject(a, b)

    def test_stack_must_unwind_exactly_and_no_thread_resume(self):
        a, b = snapshots(); b["registers"]["msp"] -= 4; b["registers"]["sp"] -= 4; self.reject(a, b)
        a, b = snapshots(); b["registers"]["psp"] += 8; self.reject(a, b)

    def test_counter_stability_enable_debug_and_reset_refused(self):
        for key, value in (("cycles", [1, 2]), ("dwtctrl", 0x40000000), ("demcr", 0),
                           ("counter_gap_ns", 999999), ("counter_gap_ns", True),
                           ("dhcsr", 1), ("dhcsr", 0x2020001), ("freeze", 0x1801)):
            a, b = snapshots(); a[key] = value; self.reject(a, b)

    def test_each_fault_and_wrong_breakpoint_cause_refused(self):
        for index in range(3):
            a, b = snapshots(); a["faults"][index] ^= 1; self.reject(a, b)
        a, b = snapshots(); b["faults"][2] = 10; self.reject(a, b)

    def test_no_legacy_equal_priority_assumption(self):
        a, b = snapshots(); a["priorities"] = [0, 240, 240, 0, 0]; self.reject(a, b)
        a, b = snapshots(); b["priorities"][0] = 0; self.reject(a, b)

    def test_window_owner_phase_or_epoch_changes_refused(self):
        for index, value in ((5, 1), (5, 258), (6, 1), (7, 0), (7, 0xE0)):
            a, b = snapshots(); a["window"][index] = value; self.reject(a, b)
        a, b = snapshots(); b["window"][0] += 1; self.reject(a, b)
        a, b = snapshots(); b["window"][7] = 0x82; self.reject(a, b)

    def test_cold_bank_and_exact_one_update_required(self):
        a, b = snapshots(); a["svc"][0] = 1; self.reject(a, b)
        a, b = snapshots(); b["svc"][0] = 1; b["svc"][16] = 1; self.reject(a, b)
        a, b = snapshots(); b["svc"][2 * 20 + 3] = 2; self.reject(a, b)

    def test_outcome_witness_and_original_raw_stamp_not_forged(self):
        for index in (2 * 20 + 18, 2 * 20 + 19, 600, 601, 602, 603, 605):
            a, b = snapshots(); b["svc"][index] += 1; self.reject(a, b)

    def test_cycle_rollover_is_valid_but_zero_or_reset_delta_is_not(self):
        a, b = snapshots(); a["cycles"] = [0xFFFFFF00] * 2; b["cycles"] = [0x100] * 2
        self.assertEqual(tail.validate(PLAN, a, b)["snapshot_active_cycles"], 512)
        for second in (a["cycles"][0], a["cycles"][0] - 1):
            b["cycles"] = [second] * 2; self.reject(a, b)

    def test_snapshot_sizes_and_native_words_refused(self):
        for name in ("window", "svc", "cycles", "faults"):
            a, b = snapshots(); a[name] = a[name][:-1]; self.reject(a, b)
            a, b = snapshots(); a[name][0] = True; self.reject(a, b)

    def test_only_four_exact_image_site_pairs_are_supported(self):
        self.assertEqual(len(tail.PROFILES), 4)
        self.assertEqual(tail.PROFILES[tail.DEFERRED_ELF_SHA], (0x08018BBA, 0x08018C1E, 0x204))
        self.assertEqual(tail.PROFILES[tail.OBSERVER_ELF_SHA], (0x08018C08, 0x08000220, None))
        for digest, (begin, returned, _) in tail.PROFILES.items():
            plan = dict(PLAN, firmware_sha256=digest, begin_pc=begin, return_pc=returned)
            self.assertEqual(tail.checked_sites(plan), (begin, returned))
            for field, bad in (("begin_pc", begin + 2), ("return_pc", returned + 2),
                               ("begin_pc", True), ("firmware_sha256", "0" * 64), ("firmware_sha256", [])):
                with self.assertRaises(ValueError): tail.checked_sites({**plan, field: bad})

    def test_exact_frame_and_observer_layout_cannot_be_substituted(self):
        transaction.checked_plan(PLAN)
        for value in (0, 44 if tail.has_observer(PLAN) else 52, True):
            with self.assertRaises(ValueError):
                transaction.checked_plan({**deepcopy(PLAN), "saved_frame_bytes": value})
        if tail.has_observer(PLAN):
            for packed in (0, 65535 << 16, 1 << 16, (2000 << 16) | 256):
                a, b = snapshots(); b["window"][7] = packed; self.reject(a, b)
            a, b = snapshots(); a["window"][7] |= 1 << 16; self.reject(a, b)
            a, b = snapshots(); a["registers"]["msp"] -= 8; a["registers"]["sp"] -= 8; self.reject(a, b)

    def test_current_and_legacy_sites_cannot_be_mixed(self):
        for digest, (begin, returned, _) in tail.PROFILES.items():
            for other, (wrong_begin, wrong_return, _) in tail.PROFILES.items():
                if digest == other:
                    continue
                for start, stop in ((wrong_begin, returned), (begin, wrong_return), (wrong_begin, wrong_return)):
                    with self.subTest(image=digest, other=other, start=start, stop=stop), self.assertRaises(ValueError):
                        tail.checked_sites(dict(PLAN, firmware_sha256=digest, begin_pc=start, return_pc=stop))

    def test_previous_coalesced_raw_pair_remains_readable(self):
        folder = ROOT / "runs/mpu-svc-tail-hil/20261111-181113-fa2217"
        def saved(name):
            path = folder / name
            raw = path.read_bytes()
            LEGACY_INPUTS[path.relative_to(ROOT).as_posix()] = sha(raw)
            return raw.decode("utf-8-sig")
        plan = json.loads(saved("plan.json"))
        text = saved("tail-transaction.stdout.log") + "\n" + saved("tail-transaction.stderr.log")
        token = re.findall(r"(?m)^SVC_TAIL_TOKEN=([0-9a-f]{32})\r?$", text)
        self.assertEqual(len(token), 1)
        observed = transaction.parse(text, plan, token[0])
        self.assertEqual(plan["firmware_sha256"], tail.CURRENT_ELF_SHA)
        self.assertEqual(observed["snapshot_active_cycles"], 220)
        self.assertFalse(observed["timing_performance_accepted"])

    def test_original_legacy_raw_pair_remains_readable_without_live_preflight(self):
        folder = ROOT / "runs/mpu-svc-tail-hil/20261110-191538-64f939"
        def saved(name):
            path = folder / name
            raw = path.read_bytes()
            LEGACY_INPUTS[path.relative_to(ROOT).as_posix()] = sha(raw)
            return raw.decode("utf-8-sig")
        plan = json.loads(saved("plan.json"))
        text = saved("tail-transaction.stdout.log") + "\n" + saved("tail-transaction.stderr.log")
        token = re.findall(r"(?m)^SVC_TAIL_TOKEN=([0-9a-f]{32})\r?$", text)
        self.assertEqual(len(token), 1)
        observed = transaction.parse(text, plan, token[0])
        self.assertEqual(plan["firmware_sha256"], tail.ELF_SHA)
        self.assertEqual(observed["snapshot_active_cycles"], 219)
        self.assertFalse(observed["timing_performance_accepted"])


def main():
    global META, PLAN
    parser = argparse.ArgumentParser()
    parser.add_argument("--build-meta", type=Path, required=True)
    args = parser.parse_args()
    META = args.build_meta.resolve()
    run = ROOT / "runs/svc-tail-tests" / (datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid4().hex[:6])
    run.mkdir(parents=True)
    output = io.StringIO()
    result = dict(status="incomplete", hardware_access=False, new_CPU_executions=0,
                  hardware_entry_ready=False, physical_calibration_verified=False,
                  timing_performance_accepted=False, complete_goal=False)
    try:
        PLAN = tail.prepare(META, ROOT)
        (run / "plan.json").write_text(json.dumps(PLAN, indent=2) + "\n", encoding="utf-8")
        tests = unittest.TextTestRunner(stream=output, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        inputs = {**PLAN["inputs"], **LEGACY_INPUTS}
        for path in [Path(__file__), Path(tail.__file__), Path(tail.image.__file__), Path(tail.metrics.__file__),
                     Path(tail.metric_image.__file__), Path(transaction.__file__), ROOT / "scripts/lib/timing_calibration.py"]:
            inputs[path.resolve().relative_to(ROOT).as_posix()] = sha(path.read_bytes())
        for name in inputs:
            path = ROOT / name
            target = run / "inputs" / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(path.read_bytes())
        result.update(status="passed" if tests.wasSuccessful() else "failed", tests=tests.testsRun,
                      failures=len(tests.failures), errors=len(tests.errors), inputs=inputs)
    except Exception as error:
        import traceback
        traceback.print_exc(file=output)
        result.update(status="preflight-failed", error=str(error))
    text = output.getvalue()
    (run / "tests.log").write_text(text, encoding="utf-8")
    (run / "result.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(text, end=""); print("Artifacts:", run)
    return 0 if result["status"] == "passed" else 1


if __name__ == "__main__":
    sys.exit(main())
