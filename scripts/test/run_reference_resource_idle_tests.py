"""Exact-ELF and noinit Tcl resource-boundary checks; never configures hardware."""
import argparse
from datetime import datetime, timezone
import hashlib
import io
import json
from pathlib import Path
import struct
import subprocess
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/lib"))
import reference_resource_idle as boundary
import reference_resources as resource
import reference_resource_hil as hil

DATA = None
PLAN = None
LAYOUT = None
OUTPUT = None
OPENOCD = None
COUNTER = 0


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest().upper()


class Tests(unittest.TestCase):
    def test_actual_native_chain_and_fixed_upper_halfword(self):
        self.assertEqual(boundary.geometry(DATA), boundary.FIXED)
        self.assertEqual(PLAN["pc"], 0x0803B1B2)
        self.assertEqual(PLAN["comparator"], 0x8803B1B1)

    def test_actual_code_mutations_rejected_even_with_digest_gate_stubbed(self):
        from elftools.elf.elffile import ELFFile
        elf = ELFFile(io.BytesIO(DATA))
        for address in (0x0803B1B2, 0x0803D7D8, 0x08045E78):
            segment = next(s for s in elf.iter_segments() if s["p_type"] == "PT_LOAD"
                           and s["p_vaddr"] <= address < s["p_vaddr"] + s["p_filesz"])
            offset = segment["p_offset"] + address - segment["p_vaddr"]
            changed = bytearray(DATA)
            changed[offset] ^= 1
            with self.subTest(address=address), patch.object(boundary, "sha", return_value=boundary.IMAGE):
                with self.assertRaisesRegex(ValueError, "instructions differ"):
                    boundary.geometry(bytes(changed))

    def test_unknown_image_and_changed_native_plan_refused(self):
        with self.assertRaisesRegex(ValueError, "exact bound"):
            boundary.geometry(DATA + b"x")
        for field in ("pc", "comparator", "idle_low", "msp_low", "borrow"):
            changed = dict(PLAN)
            changed[field] += 4
            with self.subTest(field=field), self.assertRaises(ValueError):
                boundary.checked(changed)

    def execute(self, case, cleanup=False):
        global COUNTER
        COUNTER += 1
        folder = OUTPUT / (str(COUNTER) + "-" + case)
        folder.mkdir()
        owner = folder / "resource-idle.owned"
        token = "0123456789abcdef0123456789abcdef"
        prefix = "resource-idle-v1|" + token + "|" + boundary.IMAGE
        if cleanup:
            owner.write_text(prefix + "|608\n", encoding="ascii")
            Path(str(owner) + ".armed").write_text(prefix + "\n", encoding="ascii")
            if case == "foreign-journal":
                owner.write_text("foreign\n", encoding="ascii")
            if case in ("after-resume", "already-cleaned"):
                Path(str(owner) + ".resume-started").write_text(prefix + "\n", encoding="ascii")
            if case == "already-cleaned":
                Path(str(owner) + ".cleaned").write_text(prefix + "\n", encoding="ascii")
            program = boundary.cleanup(PLAN, "", token, owner)
        else:
            program = boundary.script(PLAN, LAYOUT, "", token, owner)
        state = bytearray(64)
        fields = dict(total=2048, free=400, cursor=0, passes=10, tick=100000,
                      valid=1, saturated=0, observer_boundary=0,
                      borrow=0xFFFFFFFF if case == "busy" else 0)
        for name, value in fields.items():
            offset, size = LAYOUT["fields"][name]
            state[offset:offset + size] = value.to_bytes(size, "little")
        initial = ["set fixture_case {%s}" % case, "set fixture_pc %d" % PLAN["pc"],
                   "set fixture_comparator %d" % PLAN["comparator"],
                   "set fixture_idle_high %d" % PLAN["idle_high"], "set fixture_msp %d" % LAYOUT["msp"]]
        words = dict(zip(range(LAYOUT["state"], LAYOUT["state"] + 64, 4), struct.unpack("<16I", state)))
        words.update({LAYOUT["cookie"]: 0x4D535031, LAYOUT["ticks"]: 100001})
        initial.append("array set fixture_mem {%s}" % " ".join("%d %d" % row for row in words.items()))
        setup = folder / "setup.tcl"
        setup.write_text("\n".join(initial), encoding="ascii")
        target = ROOT / "scripts/test/fixtures/reference_resource_idle_target.tcl"
        self.assertTrue(program.endswith("shutdown\n"))
        # Capture final simulated state even when the unchanged transaction rejects.
        wrapper = "set fixture_result [catch {\n" + program.removesuffix("shutdown\n") + "\n} fixture_failure]\n"
        wrapper += 'echo "FIXTURE_FINAL=$fixture_waits,$fixture_resumes,$fixture_writes,$fixture_mem(3758104576),$fixture_mem(3758104584),$fixture_mem(3758366728),$fixture_mem(3758157296)"\n'
        wrapper += "if {$fixture_result} {error $fixture_failure}\nshutdown\n"
        generated = folder / "transaction.tcl"
        generated.write_text(wrapper, encoding="ascii")
        command = [str(OPENOCD), "-c", "noinit", "-f", str(setup), "-f", str(target), "-f", str(generated)]
        (folder / "command.json").write_text(json.dumps(command, indent=2), encoding="utf-8")
        result = subprocess.run(command, capture_output=True, timeout=10, creationflags=subprocess.CREATE_NO_WINDOW)
        (folder / "stdout.log").write_bytes(result.stdout)
        (folder / "stderr.log").write_bytes(result.stderr)
        text = (result.stdout + result.stderr).decode("utf-8")
        lines = [line for line in text.splitlines() if line.startswith("FIXTURE_FINAL=")]
        self.assertEqual(len(lines), 1, text[-1500:])
        final = [int(value, 0) for value in lines[0].split("=", 1)[1].split(",")]
        return result.returncode, text, final

    def test_success_original_decoder_and_restored_ownership(self):
        for case, original in (("ok", 608), ("enabled", 609)):
            code, text, final = self.execute(case)
            self.assertEqual(code, 0, text[-1500:])
            observed = resource.decode(text, dict(layout=LAYOUT, resource_protocol=resource.DEBUG_PROTOCOL, msp_static_bound=7824))
            self.assertEqual(boundary.validate_text(text, PLAN, observed)["pc"], PLAN["pc"])
            self.assertEqual(final[:2], [1, 1])
            self.assertEqual(final[3:6], [original, 0, 0])
            self.assertEqual(observed["raw_used_bytes"], 6592)

    def test_real_openocd_hex_words_preserve_canonical_owner(self):
        for case, original in (("hex", 608), ("hex-enabled", 609)):
            with self.subTest(case=case):
                code, text, final = self.execute(case)
                self.assertEqual(code, 0, text[-1500:])
                observed = resource.decode(text, dict(layout=LAYOUT, resource_protocol=resource.DEBUG_PROTOCOL, msp_static_bound=7824))
                boundary.validate_text(text, PLAN, observed)
                self.assertEqual(final[:2], [1, 1])
                self.assertEqual(final[3:6], [original, 0, 0])

    def test_boundary_receipt_missing_duplicate_and_context_changes_refused(self):
        code, text, _ = self.execute("ok")
        self.assertEqual(code, 0)
        observed = resource.decode(text, dict(layout=LAYOUT, resource_protocol=resource.DEBUG_PROTOCOL, msp_static_bound=7824))
        site = "RESOURCE_IDLE_SITE=%08X" % PLAN["pc"]
        row = next(line for line in text.splitlines() if line.startswith("RESOURCE_IDLE_REGISTERS="))
        fields = row.split("=", 1)[1].split()
        changes = [("pc", str(PLAN["pc"] + 2)), ("control", "3"), ("xPSR", "0x0100000F"),
                   ("primask", "1"), ("basepri", "1"), ("faultmask", "1"),
                   ("psp", "0x20019F00"), ("msp", "0x2001DFFC")]
        invalid = [text.replace(site, "REMOVED_SITE"), text + "\n" + site,
                   text.replace(row, "REMOVED_REGISTERS"), text + "\n" + row,
                   text.replace("RESOURCE_IDLE_CLEANED", "REMOVED_CLEANUP"), text + "\nRESOURCE_IDLE_CLEANED"]
        for key, value in changes:
            altered = list(fields)
            altered[altered.index(key) + 1] = value
            invalid.append(text.replace(row, "RESOURCE_IDLE_REGISTERS=" + " ".join(altered)))
        for index, changed in enumerate(invalid):
            with self.subTest(index=index), self.assertRaises(ValueError):
                boundary.validate_text(changed, PLAN, observed)

    def test_single_wait_refusals_restore_without_measurement_retry(self):
        for case in ("timeout", "wrong-pc", "handler", "unprivileged", "masked", "wrong-stack", "busy", "read-failure"):
            with self.subTest(case=case):
                code, text, final = self.execute(case)
                self.assertNotEqual(code, 0)
                self.assertEqual(final[0], 1)
                self.assertEqual(final[3:6], [608, 0, 0])
                self.assertIn("RESOURCE_IDLE_CLEANED", text)
                with self.assertRaises(ValueError):
                    resource.decode(text, dict(layout=LAYOUT, resource_protocol=resource.DEBUG_PROTOCOL, msp_static_bound=7824))

    def test_foreign_state_refused_before_register_writes(self):
        for case in ("foreign-fpb", "foreign-slot", "foreign-dwt", "prehalted"):
            with self.subTest(case=case):
                code, text, final = self.execute(case)
                self.assertNotEqual(code, 0)
                self.assertEqual(final[:3], [0, 0, 0])

    def test_cleanup_only_and_idempotence_do_not_reacquire(self):
        for case in ("cleanup-halted", "cleanup-running", "already-cleaned"):
            with self.subTest(case=case):
                code, text, final = self.execute(case, True)
                self.assertEqual(code, 0, text[-1500:])
                self.assertEqual(final[0], 0)
                self.assertEqual(final[3:6], [608, 0, 0])
                if case == "already-cleaned":
                    self.assertEqual(final[1:3], [0, 0])

    def test_cleanup_refuses_foreign_journal_and_new_halt_after_resume(self):
        for case in ("foreign-journal", "after-resume"):
            with self.subTest(case=case):
                code, text, final = self.execute(case, True)
                self.assertNotEqual(code, 0)
                self.assertEqual(final[:3], [0, 0, 0])

    def test_restore_failure_does_not_become_success(self):
        code, text, final = self.execute("restore-failure")
        self.assertNotEqual(code, 0)
        self.assertEqual(final[0], 1)
        self.assertNotIn("RESOURCE_RESTORED_AND_RESUMED", text)

    def test_backend_cleanup_requires_known_process_exit_and_own_journal(self):
        for unknown, owned in ((False, True), (True, True), (False, False)):
            folder = OUTPUT / ("backend-%s-%s" % (unknown, owned))
            folder.mkdir()
            args = SimpleNamespace(probe="0483:374b:02290191523200213638414B",
                                   openocd=Path("unused"), openocd_scripts=Path("unused"))
            backend = hil.Backend(args, folder)
            backend.plan = dict(layout=LAYOUT, resource_idle_boundary=PLAN)
            backend.process_tree_unknown = unknown
            calls = []

            def invoke(name, arguments, timeout):
                calls.append(name)
                if name == "resource-idle-cleanup":
                    self.assertEqual(timeout, 15)
                    return "RESOURCE_IDLE_FAILURE_CLEANED", ""
                self.assertEqual(name, "resource-read")
                self.assertEqual(timeout, 30)
                if owned:
                    (folder / "resource-idle.owned").write_text("fixture owner", encoding="ascii")
                (folder / "resource-read.stderr.log").write_text("fixture transport failure", encoding="ascii")
                raise ValueError("fixture transport failure")

            backend.invoke = invoke
            with self.subTest(unknown=unknown, owned=owned), self.assertRaisesRegex(ValueError, "transport failure"):
                backend.read_resources()
            self.assertEqual(calls, ["resource-read", "resource-idle-cleanup"] if owned and not unknown else ["resource-read"])
            self.assertNotIn("normal-reference-resources-observed", backend.board_state)


def main():
    global DATA, PLAN, LAYOUT, OUTPUT, OPENOCD
    parser = argparse.ArgumentParser()
    parser.add_argument("--build-meta", type=Path, required=True)
    parser.add_argument("--openocd", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    OUTPUT = args.output.resolve()
    OUTPUT.relative_to(ROOT / "runs")
    OUTPUT.mkdir()
    OPENOCD = args.openocd.resolve()
    files = [Path(__file__), ROOT / "scripts/lib/reference_resource_idle.py", ROOT / "scripts/lib/reference_resource_hil.py",
             ROOT / "scripts/lib/reference_resources.py", ROOT / "scripts/test/fixtures/reference_resource_idle_target.tcl",
             args.build_meta.resolve(), args.build_meta.resolve().parent / "CortexOS.elf"]
    pins = {str(path): digest(path) for path in files}
    for path in files:
        relative = path.relative_to(ROOT)
        destination = OUTPUT / "inputs" / relative
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(path.read_bytes())
    DATA = (args.build_meta.resolve().parent / "CortexOS.elf").read_bytes()
    PLAN = boundary.geometry(DATA)
    LAYOUT = resource.geometry(DATA)
    stream = io.StringIO()
    tests = unittest.TextTestRunner(stream=stream, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    (OUTPUT / "tests.log").write_text(stream.getvalue(), encoding="utf-8")
    print(stream.getvalue())
    assert all(digest(Path(path)) == expected for path, expected in pins.items())
    result = dict(utc=datetime.now(timezone.utc).isoformat(), status="passed" if tests.wasSuccessful() else "failed",
        tests=tests.testsRun, failures=len(tests.failures), errors=len(tests.errors), noinit_processes=COUNTER,
        hardware_access=False, new_cpu_executions=0, inputs=pins, openocd_sha256=digest(OPENOCD))
    (OUTPUT / "result.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    print(json.dumps({key: value for key, value in result.items() if key != "inputs"}, indent=2))
    return 0 if tests.wasSuccessful() else 1


if __name__ == "__main__":
    raise SystemExit(main())
