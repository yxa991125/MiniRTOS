"""Offline HIL observation contracts; real ELF bindings and synthetic snapshots only."""
import argparse
import copy
from datetime import datetime
import json
from pathlib import Path
import shutil
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/lib"))
import app_isolation_observation as observe
import app_isolation_image as image
from timing_calibration_image import sha


def snapshot(plan):
    spec, runtime = plan["inspection"], plan["runtime"]
    actor = image.ACTORS.index(spec["actor"])
    arena, size, stack, stack_size = spec["rows"][actor][:4]
    sp = stack + stack_size - 64
    result = {label: [0] * count for label, _, _, count in observe.read_spans(runtime)}
    result["record"] = [2, 0x4358464C, 1, 19 if spec["fault_address"] is None else 23,
                        4, spec["cfsr"], 0, 0xFFFFFFFD, sp, 1, actor + 1, arena, size, 0,
                        spec["fault_address"] or 0, 0, spec["fault_pc"], 0x2001FF00, sp]
    result["trace"][runtime["trace"]["indices"]["task_creates"]] = 5
    result["mpu_type"] = [8 << 8, 5]
    result["icsr"] = [4]
    result["cfsr"] = [spec["cfsr"], 0]
    result["fault_address"] = [spec["fault_address"] or 0, 0]
    result["optcr"] = [1 << 5]
    result["reset_reason"] = [runtime["reset_reason"]["software_value"]]
    return result


def wire(value, plan):
    return " ".join(str(v) for label, _, _, _ in observe.read_spans(plan["runtime"]) for v in value[label]).encode()


class VirtualTime:
    def __init__(self): self.now = 100_000_000_000
    def clock(self): return self.now
    def sleep(self, seconds): self.now += round(seconds * 1_000_000_000)


class Reader:
    def __init__(self, replies, virtual, duration=10_000_000):
        self.replies, self.time, self.duration = iter(replies), virtual, duration
        self.failed, self.last_raw, self.calls = False, b"", []
    def _exchange(self, request):
        if self.failed: raise ValueError("failed transport cannot be retried")
        self.calls.append(request)
        self.time.now += self.duration
        value = next(self.replies)
        if isinstance(value, Exception): raise value
        self.last_raw = value
        return value


class Tests(unittest.TestCase):
    plans = []
    control_root = None
    meta_relative = None

    def test_all_thirty_snapshots_and_exact_serial_lines(self):
        for plan in self.plans:
            value = snapshot(plan)
            self.assertEqual(observe.decode(wire(value, plan), plan["runtime"]), value)
            self.assertEqual(observe.validate(value, plan)["fault_case"], plan["inspection"]["fault_case"])
            serial = b"boot ok reset=software\r\n" + observe.expected_fault_line(plan)
            self.assertTrue(observe.validate_serial(serial, plan)["serial_verified"])
            self.assertFalse(plan["hardware_access"])
            self.assertFalse(plan["isolation_verified"])

    def test_record_mutations_and_frame_bounds(self):
        for plan in self.plans:
            original = snapshot(plan)
            for index in range(19):
                bad = copy.deepcopy(original)
                bad["record"][index] = 0xFFFFFFFF
                with self.assertRaises(ValueError, msg=str((plan["inspection"]["variant"], index))):
                    observe.validate(bad, plan)
            bad = copy.deepcopy(original)
            bad["record"][8] = plan["inspection"]["rows"][image.ACTORS.index(plan["inspection"]["actor"])][2]
            bad["record"][18] = bad["record"][8]
            with self.assertRaises(ValueError): observe.validate(bad, plan)

    def test_live_wrong_domain_mpu_halt_watchdog_and_field_shapes(self):
        plan = self.plans[0]
        original = snapshot(plan)
        changes = (("mpu_type", [0, 5]), ("mpu_type", [2048, 0]), ("dhcsr", [1 << 17]), ("dhcsr", [2]),
                   ("dhcsr", [1 << 18]), ("dhcsr", [1 << 19]),
                   ("icsr", [3]), ("cfsr", [0x82, 1]), ("fault_address", [0, 0]),
                   ("debug_cr", [7, 0]), ("debug_cr", [0, 0x1800]),
                   ("optcr", [0]), ("rcc_csr", [1 << 29]), ("rcc_csr", [1 << 30]),
                   ("enabled", [1]), ("feeds", [1]), ("reset_reason", [255]))
        for key, value in changes:
            bad = copy.deepcopy(original)
            bad[key] = value
            with self.assertRaises(ValueError, msg=str((key, value))): observe.validate(bad, plan)
        for key in original:
            for value in ([], [True], [0x100000000], "0"):
                bad = copy.deepcopy(original)
                bad[key] = value
                with self.assertRaises(ValueError): observe.validate(bad, plan)
        for field in ("task_creates", "task_deletes"):
            bad = copy.deepcopy(original)
            bad["trace"][plan["runtime"]["trace"]["indices"][field]] = 6 if field == "task_creates" else 1
            with self.assertRaises(ValueError): observe.validate(bad, plan)

    def test_xn_does_not_treat_invalid_mmfar_or_bfar_as_valid(self):
        plan = next(p for p in self.plans if p["inspection"]["fault_case"] == "execute")
        value = snapshot(plan)
        value["fault_address"] = [0xDEADBEEF, 0xCAFEBABE]
        observe.validate(value, plan)
        self.assertIsNone(observe.validate(value, plan)["fault_address"])

    def test_three_reads_span_and_ram_only_result(self):
        for plan in self.plans:
            virtual, events = VirtualTime(), []
            reader = Reader([wire(snapshot(plan), plan)] * 3, virtual)
            result = observe.collect(reader, plan, events.append, virtual.clock, virtual.sleep, resolution_ns=100)
            self.assertEqual(len(reader.calls), 3)
            self.assertTrue(all(c == observe.command(plan["runtime"]) for c in reader.calls))
            self.assertGreaterEqual(result["conservative_pc_span_ns"], observe.MIN_SPAN_NS)
            self.assertEqual(result["status"], "ram-observation-only")
            self.assertFalse(result["serial_verified"] or result["isolation_verified"] or result["stable_halt_verified"])
            self.assertEqual(len(events), 3)

    def test_change_at_second_or_third_sample_stops_without_retry(self):
        plan = self.plans[0]
        good = wire(snapshot(plan), plan)
        for changed in ("tick", "trace", "record", "feeds", "reset_reason", "enabled"):
            for index in (1, 2):
                bad = snapshot(plan)
                bad[changed][-1] += 1
                replies = [good] * index + [wire(bad, plan)] + [good] * 3
                virtual, events = VirtualTime(), []
                reader = Reader(replies, virtual)
                with self.assertRaises(ValueError): observe.collect(reader, plan, events.append, virtual.clock, virtual.sleep)
                self.assertTrue(reader.failed)
                self.assertEqual(len(reader.calls), index + 1)
                with self.assertRaises(ValueError): reader._exchange("cannot retry")

    def test_transport_error_late_missing_extra_and_tcl_errors(self):
        plan = self.plans[0]
        good = wire(snapshot(plan), plan)
        for reply in (b"", good + b" 0", b"error: read failed", b"\x80", OSError("connection lost")):
            virtual, events = VirtualTime(), []
            reader = Reader([reply, good, good], virtual)
            with self.assertRaises((OSError, ValueError)):
                observe.collect(reader, plan, events.append, virtual.clock, virtual.sleep)
            self.assertEqual(len(reader.calls), 1)
            self.assertTrue(reader.failed)
        virtual, events = VirtualTime(), []
        reader = Reader([good] * 3, virtual, duration=observe.READ_NS + 1)
        with self.assertRaises(ValueError): observe.collect(reader, plan, events.append, virtual.clock, virtual.sleep)
        self.assertEqual(len(reader.calls), 1)
        self.assertTrue(reader.failed)

    def test_short_span_overall_budget_backwards_clock_and_resolution(self):
        plan = self.plans[0]
        good = wire(snapshot(plan), plan)
        virtual, events = VirtualTime(), []
        reader = Reader([good] * 3, virtual)
        with patch.object(observe, "PERIOD_NS", 5_000_000_000), self.assertRaisesRegex(ValueError, "ten seconds"):
            observe.collect(reader, plan, events.append, virtual.clock, virtual.sleep)
        self.assertTrue(reader.failed)
        self.assertEqual(len(reader.calls), 3)
        virtual, events = VirtualTime(), []
        reader = Reader([good] * 3, virtual)
        def too_late(seconds): virtual.now += observe.TOTAL_NS + 1
        with self.assertRaises(ValueError): observe.collect(reader, plan, events.append, virtual.clock, too_late)
        self.assertTrue(reader.failed)
        self.assertEqual(len(reader.calls), 0)
        virtual, events = VirtualTime(), []
        reader = Reader([good] * 3, virtual, duration=-1)
        with self.assertRaises(ValueError): observe.collect(reader, plan, events.append, virtual.clock, virtual.sleep)
        self.assertTrue(reader.failed)
        self.assertEqual(len(reader.calls), 1)
        for resolution in (0, True, 1_000_001):
            with self.assertRaises(ValueError):
                observe.collect(reader, plan, events.append, virtual.clock, virtual.sleep, resolution_ns=resolution)

    def test_dhcsr_read_clear_flags_are_raw_but_new_resets_still_reject(self):
        plan = self.plans[0]
        first, second, third = snapshot(plan), snapshot(plan), snapshot(plan)
        first["dhcsr"] = [(1 << 25) | (1 << 24)]
        third["dhcsr"] = [1 << 24]
        virtual, events = VirtualTime(), []
        reader = Reader([wire(v, plan) for v in (first, second, third)], virtual)
        observe.collect(reader, plan, events.append, virtual.clock, virtual.sleep)
        self.assertTrue(events[0]["raw_hex"] != events[1]["raw_hex"])
        second["dhcsr"] = [1 << 25]
        virtual, events = VirtualTime(), []
        reader = Reader([wire(v, plan) for v in (first, second, third)], virtual)
        with self.assertRaisesRegex(ValueError, "new reset"):
            observe.collect(reader, plan, events.append, virtual.clock, virtual.sleep)
        self.assertTrue(reader.failed)
        self.assertEqual(len(reader.calls), 2)

    def test_read_plan_has_only_bounded_reads_and_rejects_arbitrary_addresses(self):
        self.assertIn(("cfsr", 0xE000ED28, 2), observe.LIVE)
        self.assertIn(("fault_address", 0xE000ED34, 2), observe.LIVE)
        # SCB has DFSR at 0xE000ED30; MMFAR is not adjacent to HFSR.
        self.assertNotIn(("cfsr", 0xE000ED28, 4), observe.LIVE)
        for plan in self.plans:
            request = observe.command(plan["runtime"])
            self.assertTrue(request.startswith("list {*}[read_memory "))
            terms = [f"{{*}}[read_memory 0x{at + i * (bits // 8):08x} {bits} 1]"
                     for _, at, bits, count in observe.read_spans(plan["runtime"]) for i in range(count)]
            self.assertEqual(request, "list " + " ".join(terms))
            self.assertNotRegex(request, r"halt|reset|mww|write|DCRSR")
            for address in (0, 0x40000000, 0x20010000, 0x20000001, 0xFFFFFFFF):
                runtime = copy.deepcopy(plan["runtime"])
                runtime["record"]["address"] = address
                with self.assertRaises(ValueError): observe.command(runtime)

    def test_serial_duplicates_corruption_truncation_and_wrong_site(self):
        for plan in self.plans:
            good = observe.expected_fault_line(plan)
            for bad in (b"", good + good, good[:-1], good + b"panic", b"\x00" + good,
                        good.replace(b"exception=4", b"exception=3"), b"prefix " + good,
                        good.replace(b"pc=Some(", b"pc=None("), good + b"PONG\r\n", b"x" * 65537):
                with self.assertRaises(ValueError): observe.validate_serial(bad, plan)

    def test_piece_locations_and_fail_closed_unknown_expressions(self):
        op = lambda name, *args: SimpleNamespace(op_name=name, args=list(args))
        at, plus, piece = op("DW_OP_addr", 0x20000000), op("DW_OP_plus_uconst", 16), op("DW_OP_piece", 1)
        self.assertEqual(observe.location_piece([at, plus], 4, 0, 4), 0x20000010)
        self.assertEqual(observe.location_piece([op("DW_OP_piece", 4), at, plus, piece], 8, 4, 1), 0x20000010)
        for operations, size, offset, count in (([op("DW_OP_piece", 4), at, piece], 8, 0, 4),
                ([at, op("DW_OP_deref")], 4, 0, 4), ([at, at], 4, 0, 4), ([plus], 4, 0, 4),
                ([at, op("DW_OP_piece", 8)], 4, 0, 4), ([at, piece, at], 8, 0, 1),
                ([at], 4, 3, 2), ([op("DW_OP_piece", 0)], 4, 0, 4)):
            with self.assertRaises(ValueError): observe.location_piece(operations, size, offset, count)

    def test_actual_receipt_and_source_manifest_refusals(self):
        root = self.control_root
        path = root / self.meta_relative
        original = path.read_bytes()
        base = json.loads(original.decode("utf-8-sig"))
        for key, value in (("status", "failed"), ("exit_code", True), ("runnable", False), ("flash_allowed", False),
                           ("board", "f103c8-bluepill"), ("mode", "protected-app"), ("profile", "debug"),
                           ("app_actor", "other"), ("fault_case", "other"), ("fault_case", "guard"),
                           ("firmware_sha256", "0" * 64), ("timing_stage", "measurement"), ("timing_verified", True)):
            bad = {**base, key: value}
            path.write_text(json.dumps(bad), encoding="utf-8")
            with self.assertRaises(ValueError, msg=key): observe.prepare(path, root)
        path.write_bytes(original)
        manifest = path.parent / "source_hashes.json"
        raw = manifest.read_bytes()
        rows = json.loads(raw.decode("utf-8-sig"))
        for bad in (rows[:-1], rows + [rows[0]], [{**rows[0], "path": "../outside"}] + rows[1:],
                    [{**rows[0], "sha256": "0" * 64}] + rows[1:]):
            manifest.write_text(json.dumps(bad), encoding="utf-8")
            with self.assertRaises(ValueError): observe.prepare(path, root)
        manifest.write_bytes(raw)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    selection = parser.add_mutually_exclusive_group(required=True)
    selection.add_argument("--build-matrix", type=Path)
    selection.add_argument("--build-meta", type=Path)
    args = parser.parse_args()
    run = ROOT / "runs/app-isolation-observation-tests" / (datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid4().hex[:6])
    run.mkdir(parents=True)
    paths = [Path(__file__).resolve(), (args.build_matrix or args.build_meta).resolve(),
             *(ROOT / p for p in ("scripts/lib/app_isolation_observation.py", "scripts/lib/app_isolation_image.py",
                                  "scripts/lib/timing_calibration.py", "scripts/lib/timing_calibration_image.py"))]
    inputs = {}
    for path in paths:
        relative = path.relative_to(ROOT)
        target = run / "inputs" / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(path.read_bytes())
        inputs[relative.as_posix()] = sha(path.read_bytes())
    plans, error, successful, count = [], None, False, 0
    try:
        if args.build_matrix:
            matrix = json.loads(args.build_matrix.read_text(encoding="utf-8-sig"))
            entries = [(ROOT / "runs/build" / item["directory"] / "build_meta.json", item["elf"])
                       for item in matrix if item["mode"] == "app-isolation-probe"]
        else:
            raw_meta = json.loads(args.build_meta.read_text(encoding="utf-8-sig"))
            entries = [(args.build_meta.resolve(), raw_meta["firmware_sha256"])]
        for meta, digest in entries:
            plan = observe.prepare(meta, ROOT)
            if plan["firmware_sha256"] != digest: raise ValueError("matrix/image hash mismatch")
            target = run / ("variant-" + str(plan["inspection"]["variant"]) + ".json")
            target.write_text(json.dumps(plan, indent=2) + "\n", encoding="utf-8")
            plans.append(plan)
        if args.build_matrix and sorted(p["inspection"]["variant"] for p in plans) != list(range(1, 31)):
            raise ValueError("exactly thirty distinct current release plans required")
        Tests.plans = plans
        if args.build_meta:
            # Pure model coverage is separate from the single actual ELF plan.
            models = []
            for variant in range(1, 31):
                inspection = plans[0]["inspection"]
                words = [1, variant, (variant - 1) // 6, (variant - 1) % 6, 0]
                words.extend(v for row in inspection["rows"] for v in row)
                spec = image.descriptor(words, variant)
                if spec["fault_pc"] is None:
                    spec["fault_pc"] = inspection["access_sites"]["write" if spec["fault_case"] == "peer-write" else "read"]
                models.append({**plans[0], "inspection": spec})
            Tests.plans = models
        root = run / "control-root"
        first_meta = next(p for p in plans[0]["inputs"] if p.endswith("/build_meta.json"))
        for relative in plans[0]["inputs"]:
            target = root / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / relative, target)
        path = root / first_meta
        meta = json.loads(path.read_text(encoding="utf-8-sig"))
        meta["output_dir"], meta["snapshot"] = str(path.parent), str(path.parent / "CortexOS.elf")
        path.write_text(json.dumps(meta), encoding="utf-8")
        # Confirm the control root is initially valid before testing corruptions.
        observe.prepare(path, root)
        Tests.control_root, Tests.meta_relative = root, first_meta
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(Tests)
        count = suite.countTestCases()
        with (run / "unittest.log").open("x", encoding="utf-8") as log:
            result = unittest.TextTestRunner(stream=log, verbosity=2).run(suite)
        successful = result.wasSuccessful()
        if not successful: raise ValueError("offline observation contract tests failed")
    except Exception as failure:
        error = repr(failure)
        raise
    finally:
        for plan in plans:
            inputs.update(plan["inputs"])
        (run / "result.json").write_text(json.dumps({"status": "passed" if successful else "failed", "error": error,
             "model_tests": count, "elf_plans": len(plans), "model_variants": len(Tests.plans), "inputs": inputs,
             "matrix_complete": bool(args.build_matrix) and len(plans) == 30,
             "hardware_access": False, "stable_halt_verified": False, "isolation_verified": False,
             "complete_goal": False}, indent=2) + "\n", encoding="utf-8")
        print("Artifacts:", run)


if __name__ == "__main__": main()
