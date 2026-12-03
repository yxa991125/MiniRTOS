"""Offline controls for the explicit reference fixture; never opens hardware."""
import argparse
from contextlib import redirect_stderr, redirect_stdout
from datetime import datetime, timezone
from importlib.metadata import version
import io
import json
from pathlib import Path
import struct
import sys
import traceback
import unittest
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/lib"))
import timing_probe as legacy
import timing_reference as reference
from timing_calibration import require
from timing_calibration_image import sha

DATA = {}


class ReferenceTests(unittest.TestCase):
    def reject(self, words):
        with self.assertRaises(ValueError):
            reference.validate(words)

    def test_actual_layout_has_new_identity_and_record(self):
        self.assertEqual(DATA["plan"]["protocol"], "clock-reference-v1")
        self.assertEqual(DATA["plan"]["addresses"]["bytes"], 768)
        self.assertFalse(DATA["plan"]["hardware_entry_ready"])

    def test_independent_reader_decodes_actual_rust_host_packet(self):
        result = reference.validate(DATA["words"])
        self.assertEqual((result["counter_ticks"], result["reference_periods"]), (39060, 3720))
        self.assertFalse(result["physical_calibration_verified"])
        self.assertFalse(result["timing_performance_accepted"])

    def test_status_schema_count_failure_and_reserved_fields(self):
        for index in list(range(8)) + list(range(55, 64)):
            words = DATA["words"].copy()
            words[index] = 0 if words[index] else 1
            self.reject(words)

    def test_native_uints_and_full_length_are_required(self):
        for value in (True, -1, 1 << 32, 2.0, "2", None):
            for index in range(reference.WORDS):
                words = DATA["words"].copy()
                words[index] = value
                self.reject(words)
        self.reject(DATA["words"][:-1])
        self.reject(DATA["words"] + [0])

    def test_all_clock_acquisition_and_restoration_words_are_checked(self):
        for index in range(8, 29):
            words = DATA["words"].copy()
            words[index] ^= 1
            self.reject(words)

    def test_consistent_but_wrong_clock_source_is_not_accepted(self):
        words = DATA["words"].copy()
        for start in (8, 15, 22):
            words[start + 1] |= 1 << 22
        self.reject(words)
        words = DATA["words"].copy()
        for start in (8, 15, 22):
            words[start + 2] |= 4 << 13
        self.reject(words)

    def test_timer_filter_prescaler_irq_and_remap_are_checked(self):
        for index in range(29, 36):
            words = DATA["words"].copy()
            words[index] ^= 1
            self.reject(words)

    def test_all_preflight_context_fields_are_checked(self):
        changes = {45: 1, 46: 1, 47: 1, 48: 128, 49: 1, 50: 1,
                   51: 0, 52: 0, 53: 1 << 18, 54: 1}
        for index, value in changes.items():
            words = DATA["words"].copy()
            words[index] = value
            self.reject(words)

    def test_every_capture_checks_width_overcapture_poll_and_order(self):
        for sample in range(16):
            for offset, value in ((0, 65536), (1, 514), (2, 512), (3, 0),
                                  (4, 60_001), (5, 60_001), (6, 100_000), (7, 100_000)):
                words = DATA["words"].copy()
                words[64 + sample * 8 + offset] = value
                self.reject(words)

    def test_duplicate_and_reordered_records_fail(self):
        words = DATA["words"].copy()
        words[72:80] = words[64:72]
        self.reject(words)
        words = DATA["words"].copy()
        words[72:80], words[80:88] = words[80:88], words[72:80]
        self.reject(words)

    def test_whole_window_counter_wrap_requires_independent_bound(self):
        words = DATA["words"].copy()
        words[42] = 65000
        for index in range(16):
            at = 64 + 8 * index
            words[at] = (words[at] + 65000) & 65535
        self.assertEqual(reference.validate(words)["counter_ticks"], 39060)
        words[39] = 65536
        self.reject(words)

    def test_dwt_and_tim2_rollover_are_handled_without_signed_arithmetic(self):
        words = DATA["words"].copy()
        shift = reference.MASK - 20
        for index in range(36, 40):
            words[index] = (words[index] + shift) & reference.MASK
        for index in (40, 41):
            words[index] = (words[index] + shift) & reference.MASK
        for index in range(16):
            for offset in (4, 5, 6, 7):
                at = 64 + index * 8 + offset
                words[at] = (words[at] + shift) & reference.MASK
        self.assertEqual(reference.validate(words)["samples"], 16)

    def test_stopped_tim2_and_forged_ratio_or_initial_counter_fail(self):
        for index, value in ((41, 0), (41, 400), (41, 502), (42, 65536),
                             (43, 39061), (44, 3719)):
            words = DATA["words"].copy()
            words[index] = value
            self.reject(words)

    def test_unfinished_and_partial_failure_never_become_success(self):
        for status in (0, 1, 0x80000005, 0x80000006, 0x80000008):
            words = DATA["words"].copy()
            words[0], words[4], words[55] = status, 3, 4
            self.reject(words)

    def test_original_wfi_and_normal_app_are_not_new_reference_images(self):
        for data in (DATA["old_wfi"], DATA["ordinary"]):
            with self.assertRaises(ValueError):
                reference.layout(data)

    def test_legacy_fixture_admission_refuses_new_variant_offline(self):
        with self.assertRaises(ValueError):
            legacy.prepare(DATA["meta"], ROOT)
        with self.assertRaises(ValueError):
            legacy.layout(DATA["elf"], "wfi")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--build-meta", required=True)
    parser.add_argument("--host-result", required=True)
    args = parser.parse_args()
    run = ROOT / "runs/timing-reference-tests" / (datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid4().hex[:6])
    run.mkdir(parents=True, exist_ok=False)
    stream = io.StringIO()
    result = dict(status="incomplete", hardware_access=False, CPU_executions=0,
                  physical_calibration_verified=False, complete_goal=False, inputs={})
    code = 2
    try:
        with redirect_stdout(stream), redirect_stderr(stream):
            meta = Path(args.build_meta).resolve()
            host_path = Path(args.host_result).resolve()
            meta.relative_to(ROOT); host_path.relative_to(ROOT)
            plan = reference.prepare(meta, ROOT)
            host_bytes = host_path.read_bytes()
            host = json.loads(host_bytes.decode("utf-8-sig"))
            require(host["suite"] == "timing-reference-contract" and type(host["exit_code"]) is int
                    and host["exit_code"] == 0 and host["hardware_access"] is False, "focused host receipt required")
            packet = host["reference_packet"]
            packet_path = Path(packet["path"]).resolve()
            require(packet_path == host_path.parent / "reference-packet.bin"
                    and packet["synthetic_host_data"] is True, "owned synthetic host packet required")
            packet_bytes = packet_path.read_bytes()
            require(len(packet_bytes) == reference.WORDS * 4 and sha(packet_bytes) == packet["sha256"],
                    "Rust packet hash/size mismatch")
            inputs = dict(plan["inputs"])
            for row in host["sources"]:
                source = (ROOT / row["path"]).resolve()
                source.relative_to(ROOT)
                require(sha(source.read_bytes()) == row["sha256"].upper(), "host source drift: " + row["path"])
                inputs[source.relative_to(ROOT).as_posix()] = row["sha256"].upper()
            for path in [host_path, packet_path, Path(__file__),
                         ROOT / "scripts/lib/timing_reference.py", ROOT / "scripts/lib/timing_probe.py",
                         ROOT / "scripts/lib/timing_calibration.py", ROOT / "scripts/lib/timing_calibration_image.py"]:
                inputs[path.resolve().relative_to(ROOT).as_posix()] = sha(path.read_bytes())
            old_wfi_path = ROOT / "runs/build/20261028_162253_e3c64e_f411-nucleo_release_timing-probe/CortexOS.elf"
            ordinary_path = ROOT / "runs/build/20261103_183708_d6db81_f411-nucleo_release_protected-reference/CortexOS.elf"
            for path in (old_wfi_path, ordinary_path):
                inputs[path.relative_to(ROOT).as_posix()] = sha(path.read_bytes())
            (run / "rust-host-packet.bin").write_bytes(packet_bytes)
            DATA.update(words=list(struct.unpack("<192I", packet_bytes)), meta=meta, plan=plan,
                        elf=(meta.parent / "CortexOS.elf").read_bytes(),
                        old_wfi=old_wfi_path.read_bytes(), ordinary=ordinary_path.read_bytes())
            suite = unittest.defaultTestLoader.loadTestsFromTestCase(ReferenceTests)
            executed = unittest.TextTestRunner(stream=stream, verbosity=2).run(suite)
            result.update(status="passed" if executed.wasSuccessful() else "failed",
                          tests=executed.testsRun, inputs=inputs, plan=plan,
                          rust_packet_is_synthetic=True, hardware_entry_ready=False,
                          python=sys.version, pyelftools=version("pyelftools"))
            code = 0 if executed.wasSuccessful() else 1
    except Exception:
        traceback.print_exc(file=stream)
        result.update(status="failed-before-controls", tests=0)
    text = stream.getvalue()
    (run / "stdout.log").write_text(text, encoding="utf-8")
    (run / "result.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(text, end="")
    print("Artifacts:", run)
    return code


if __name__ == "__main__":
    sys.exit(main())
