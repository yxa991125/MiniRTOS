"""Offline exact-image and Tcl/Jim transaction controls. No interface or device."""
import argparse
from copy import deepcopy
from datetime import datetime, timezone
import io
import json
from pathlib import Path
import struct
import subprocess
import sys
import tkinter
import unittest
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/lib"))
sys.path.insert(0, str(ROOT / "scripts/test"))
import svc_tail_observation as tail
import svc_tail_transaction as transaction
from run_svc_tail_tests import snapshots as synthetic_snapshots
from timing_calibration_image import sha
from elftools.elf.elffile import ELFFile

FIXTURE = ROOT / "scripts/test/fixtures/svc_tail_target.tcl"
TOKEN = "1" * 32
TOOL_SHA = "8E0EFE3B28FBFC20D0148A1FDB007838A097B19D208FBC3065EEA0B2700DD17F"
RUN = PLAN = META = TOOL = None


def snapshots(*args, **kwargs):
    return synthetic_snapshots(*args, plan=PLAN, **kwargs)


def target_init(before, after_snapshot, **options):
    memory = {0xE0002000: 608, 0xE000EDF0: 1, 0xE0042004: 0, 0xE0042008: 0, 0xE004200C: 0,
              0xE000ED28: 0, 0xE000ED2C: 0, 0xE000ED30: 0,
              0xE0001000: 0x40000001, 0xE000EDFC: 1 << 24}
    memory.update({0xE0002008 + 4 * index: 0 for index in range(8)})
    memory.update({0xE0001028 + 16 * index: 0 for index in range(4)})
    memory.update(dict(zip((0xE000ED1F, 0xE000ED23, 0xE000ED22, 0xE000E406, 0xE000E426), tail.PRIORITIES)))
    memory[0xE0002000] = options.pop("fpb", 608)
    memory.update(options.pop("memory", {}))
    registers, ram = {}, {}
    for phase, snapshot in ((2, before), (3, after_snapshot)):
        for key, value in snapshot["registers"].items():
            registers[(phase, "xPSR" if key == "xpsr" else key)] = value
        for name, count in (("window", 8), ("svc", 606)):
            for index, word in enumerate(snapshot[name]):
                ram[(phase, PLAN["metrics"][name]["address"] + index * 4)] = word
        ram[(phase, 0xE0001004)] = snapshot["cycles"][0]
    ram[(2, before["registers"]["msp"] + tail.frame_bytes(PLAN)-4)] = before["saved_lr"]
    script = "array set sim_mem {" + " ".join("%d %d" % pair for pair in memory.items()) + "}\n"
    script += "array set sim_regs {" + " ".join("%d,%s %d" % (*key, value) for key, value in registers.items()) + "}\n"
    script += "array set sim_snap {" + " ".join("%d,%d %d" % (*key, value) for key, value in ram.items()) + "}\n"
    config = dict(phase=0, write_count=0, writes="{}", reads="{}", failure=0, failed=0,
                  after=0, malformed=0, reset_pc=transaction.RESET_PC, reset_sp=transaction.RESET_SP,
                  bad_pc=0, timeout=0, resume_error=0, waits=0, resets=0, resumes=0, halts=0)
    require_unknown = set(options) - set(config)
    if require_unknown:
        raise ValueError("Unknown fixture options: " + str(require_unknown))
    config.update(options)
    script += "".join("set sim_%s %s\n" % pair for pair in config.items())
    return script + FIXTURE.read_text(encoding="ascii") + "\n"


class Tests(unittest.TestCase):
    def target(self, *, pair=None, **options):
        folder = RUN / self._testMethodName / uuid4().hex[:6]
        folder.mkdir(parents=True)
        before, after = pair or snapshots()
        init = target_init(before, after, **options)
        (folder / "fixture.tcl").write_text(init, encoding="ascii")
        interp = tkinter.Tcl()
        interp.eval(init)
        return folder, interp, init

    def execute(self, target, cleanup=False):
        folder, interp, _ = target
        script = (transaction.cleanup_script if cleanup else transaction.transaction_script)(PLAN, TOKEN, folder / "svc-tail.owned")
        stem = "cleanup" if cleanup else "transaction"
        (folder / (stem + ".tcl")).write_text(script, encoding="ascii")
        text = interp.eval(script)
        (folder / (stem + ".txt")).write_text(text, encoding="ascii")
        return text

    def restored(self, target):
        _, interp, _ = target
        for address in (0xE0002008, 0xE000200C, 0xE0042008, 0xE0042004):
            self.assertEqual(int(interp.eval("set sim_mem(%d)" % address)), 0)
        self.assertEqual(int(interp.eval("set sim_mem(3758157296)")) & 0x20000, 0)

    def test_reset_vector_matches_actual_linked_msp_top(self):
        data = (META.parent / "CortexOS.elf").read_bytes()
        self.assertEqual(sha(data), PLAN["firmware_sha256"])
        elf = ELFFile(io.BytesIO(data))
        vector = [s for s in elf.iter_sections() if s["sh_addr"] == 0x08000000]
        self.assertEqual(len(vector), 1)
        sp, pc = struct.unpack("<II", vector[0].data()[:8])
        self.assertEqual((sp, pc & ~1), (transaction.RESET_SP, transaction.RESET_PC))
        self.assertEqual(sp, tail.MSP_HIGH)
        table = elf.get_section_by_name(".symtab")
        self.assertEqual(table.get_symbol_by_name("_stack_end")[0]["st_value"], tail.MSP_LOW)

    def test_two_sites_and_original_fpb_enable_restored(self):
        for fpb in (608, 609):
            target = self.target(fpb=fpb)
            result = transaction.parse(self.execute(target), PLAN, TOKEN)
            self.assertTrue(result["debugger_transaction_complete"])
            self.assertTrue(result["halted_wall_clock_metrics_tainted"])
            self.assertFalse(result["cycle_cost_observed"])
            self.assertFalse(result["timing_performance_accepted"])
            self.assertEqual(result["snapshot_active_cycles"], 540)
            self.assertEqual(int(target[1].eval("set sim_waits")), 2)
            self.assertEqual(int(target[1].eval("set sim_mem(3758104576)")), fpb)
            self.restored(target)

    def test_each_mmio_write_failure_before_and_after_effect(self):
        target = self.target()
        transaction.parse(self.execute(target), PLAN, TOKEN)
        count = int(target[1].eval("set sim_write_count"))
        for at in range(1, count + 1):
            for after in (0, 1):
                target = self.target(failure=at, after=after)
                text = self.execute(target)
                with self.subTest(write=at, after=after):
                    self.assertIn("SVC_TAIL_STATUS=failed", text)
                    with self.assertRaises(ValueError): transaction.parse(text, PLAN, TOKEN)
                    if "SVC_TAIL_CLEANUP=restored-resumed" not in text:
                        self.assertIn("SVC_TAIL_CLEANUP=restored-resumed", self.execute(target, cleanup=True))
                    self.restored(target)
        (RUN / "write-failure-coverage.json").write_text(json.dumps(dict(
            normal_write_sites=count, before_after_failures=2 * count,
            external_cleanup_is_host_model=True, hardware_access=False), indent=2), encoding="utf-8")

    def test_timeout_once_at_either_site_no_measurement_retry(self):
        for point in (1, 2):
            target = self.target(timeout=point)
            text = self.execute(target)
            self.assertIn("SVC_TAIL_STATUS=failed", text)
            self.assertIn("SVC_TAIL_CLEANUP=restored-resumed", text)
            self.assertEqual(int(target[1].eval("set sim_waits")), point)
            self.restored(target)

    def test_foreign_debug_halt_and_fault_refused_before_reset(self):
        for address, value in ((0xE0002008, 1), (0xE0002024, 1), (0xE0001000, 0x30000001),
                               (0xE0001028, 5), (0xE0042008, 1), (0xE004200C, 1), (0xE0042004, 7),
                               (0xE000EDF0, 0x20001), (0xE000ED28, 1), (0xE000ED2C, 1)):
            target = self.target(memory={address: value})
            text = self.execute(target)
            self.assertIn("SVC_TAIL_STATUS=failed", text)
            self.assertEqual(int(target[1].eval("set sim_resets")), 0)
            self.assertEqual(int(target[1].eval("set sim_write_count")), 0)

    def test_wrong_reset_stack_has_no_debug_write_or_automatic_resume(self):
        target = self.target(reset_sp=0x20012000)
        text = self.execute(target)
        self.assertIn("Actual Reset vector differs", text)
        self.assertIn("SVC_TAIL_CLEANUP=unverified-or-not-owned", text)
        self.assertEqual(int(target[1].eval("set sim_write_count")), 0)
        self.assertEqual(int(target[1].eval("set sim_resumes")), 0)

    def test_bad_first_site_and_read_words_fail_without_next_wait(self):
        for options in (dict(bad_pc=1), dict(malformed=1)):
            target = self.target(**options)
            text = self.execute(target)
            self.assertIn("SVC_TAIL_STATUS=failed", text)
            self.assertEqual(int(target[1].eval("set sim_waits")), 1)
            self.restored(target)
        for control in (0, 2, 3, 5, 7):
            pair = snapshots()
            pair[0]["registers"]["control"] = control
            target = self.target(pair=pair)
            text = self.execute(target)
            self.assertIn("Not the protected basic SVC boundary:", text)
            self.assertIn("SVC_TAIL_STATUS=failed", text)
            self.assertEqual(int(target[1].eval("set sim_waits")), 1)
            self.restored(target)

    def test_saved_lr_not_read_before_full_msp_range_proved(self):
        before, after = snapshots()
        before["registers"].update(msp=tail.MSP_HIGH - 4, sp=tail.MSP_HIGH - 4)
        target = self.target(pair=(before, after))
        text = self.execute(target)
        self.assertIn("Saved EXC_RETURN outside MSP", text)
        self.assertNotIn(str(tail.MSP_HIGH + 36), target[1].eval("set sim_reads"))
        self.assertIn("SVC_TAIL_CLEANUP=restored-resumed", text)

    def test_cold_bank_irq_priority_and_window_are_checked_before_second_resume(self):
        for kind in ("bank", "window", "priority"):
            before, after = snapshots()
            options = {}
            if kind == "bank": before["svc"][1] = 1
            if kind == "window": before["window"][6] = 1
            if kind == "priority": options["memory"] = {0xE000ED1F: 0}
            target = self.target(pair=(before, after), **options)
            self.assertIn("SVC_TAIL_STATUS=failed", self.execute(target))
            self.assertEqual(int(target[1].eval("set sim_waits")), 1)
            self.restored(target)

    def test_external_cleanup_is_idempotent_and_rejects_foreign_state(self):
        target = self.target()
        transaction.parse(self.execute(target), PLAN, TOKEN)
        count = int(target[1].eval("set sim_write_count"))
        self.assertIn("SVC_TAIL_CLEANUP=already-restored-running", self.execute(target, cleanup=True))
        self.assertEqual(int(target[1].eval("set sim_write_count")), count)
        target[1].eval("set sim_mem(3758104592) 123")
        self.assertIn("SVC_TAIL_STATUS=failed", self.execute(target, cleanup=True))
        self.assertEqual(int(target[1].eval("set sim_write_count")), count)

    def test_wrong_token_owner_and_resume_ack_loss_are_not_recovered_by_guessing(self):
        target = self.target()
        self.execute(target)
        count = int(target[1].eval("set sim_write_count"))
        script = transaction.cleanup_script(PLAN, "2" * 32, target[0] / "svc-tail.owned")
        self.assertIn("SVC_TAIL_STATUS=failed", target[1].eval(script))
        self.assertEqual(int(target[1].eval("set sim_write_count")), count)
        target = self.target(resume_error=1)
        text = self.execute(target)
        self.assertIn("SVC_TAIL_STATUS=failed", text)
        self.assertIn("SVC_TAIL_CLEANUP=unverified-or-not-owned", text)
        self.restored(target)
        count = int(target[1].eval("set sim_write_count"))
        self.assertIn("SVC_TAIL_STATUS=failed", self.execute(target, cleanup=True))
        self.assertEqual(int(target[1].eval("set sim_write_count")), count)

    def test_plan_path_and_token_cannot_expand_fixed_target_scope(self):
        for key in ("begin_pc", "return_pc", "firmware_sha256"):
            plan = deepcopy(PLAN)
            plan[key] = "unreviewed"
            with self.assertRaises(ValueError): transaction.transaction_script(plan, TOKEN, RUN / "svc-tail.owned")
        for token in ("", "1" * 31, "A" * 32, TOKEN + "\n"):
            with self.assertRaises(ValueError): transaction.transaction_script(PLAN, token, RUN / "svc-tail.owned")
        for path in (ROOT / "svc-tail.owned", RUN / "other.owned"):
            with self.assertRaises(ValueError): transaction.transaction_script(PLAN, TOKEN, path)
        plan = deepcopy(PLAN)
        plan["metrics"]["svc"]["address"] += 4
        with self.assertRaises(ValueError): transaction.transaction_script(plan, TOKEN, RUN / "svc-tail.owned")
        plan = deepcopy(PLAN)
        plan["msp_bounds"] = [0x20010000, 0x20012000]
        with self.assertRaises(ValueError): transaction.transaction_script(plan, TOKEN, RUN / "svc-tail.owned")
        for control in (True, 3):
            plan = deepcopy(PLAN)
            plan["handler_control"] = control
            with self.assertRaises(ValueError): transaction.transaction_script(plan, TOKEN, RUN / "svc-tail.owned")

    def test_parser_refuses_missing_duplicate_reordered_unknown_and_forged_receipts(self):
        target = self.target()
        text = self.execute(target)
        transaction.parse(text, PLAN, TOKEN)
        lines = text.splitlines()
        for at in range(len(lines)):
            damaged = lines[:at] + lines[at + 1:]
            with self.assertRaises(ValueError): transaction.parse("\n".join(damaged), PLAN, TOKEN)
        for damaged in (text + "\n" + text, "\n".join(reversed(lines)),
                        text.replace("SVC_TAIL_TOKEN=" + TOKEN, "SVC_TAIL_TOKEN=" + "2" * 32),
                        text.replace("SVC_TAIL_STATUS=ok", "SVC_TAIL_STATUS=failed"),
                        text + "\nSVC_TAIL_UNKNOWN=0",
                        text.replace("SVC_TAIL_BEGIN_CYCLES=84810 84810", "SVC_TAIL_BEGIN_CYCLES=0"),
                        text.replace("SVC_TAIL_BEGIN_SAVED_LR=4294967293", "SVC_TAIL_BEGIN_SAVED_LR=4294967296")):
            if damaged != text:
                with self.assertRaises(ValueError): transaction.parse(damaged, PLAN, TOKEN)

    def test_native_openocd_jim_without_interface_or_target(self):
        self.assertEqual(sha(TOOL.read_bytes()), TOOL_SHA)
        cases = (dict(), dict(fpb=609), dict(failure=4), dict(failure=4, after=1), dict(timeout=2), dict(resume_error=1))
        for index, options in enumerate(cases):
            folder = RUN / self._testMethodName / str(index)
            folder.mkdir(parents=True)
            script = "noinit\ngdb_port disabled\ntelnet_port disabled\ntcl_port disabled\n"
            script += target_init(*snapshots(), **options)
            script += transaction.transaction_script(PLAN, TOKEN, folder / "svc-tail.owned")
            script += "\nputs NATIVE_BEGIN\nputs $st_output\nputs NATIVE_END\n"
            script += "puts NATIVE_STATE=[list $sim_mem(3758366728) $sim_mem(3758366724) $sim_mem(3758104576) $sim_mem(3758157296)]\nshutdown\n"
            config = folder / "synthetic-only.tcl"
            config.write_text(script, encoding="ascii")
            command = [str(TOOL), "-f", str(config)]
            (folder / "command.json").write_text(json.dumps(dict(arguments=command, noinit=True,
                interface_configured=False, target_configured=False, timeout_seconds=15)), encoding="utf-8")
            process = subprocess.run(command, capture_output=True, timeout=15, creationflags=subprocess.CREATE_NO_WINDOW)
            (folder / "stdout.log").write_bytes(process.stdout)
            (folder / "stderr.log").write_bytes(process.stderr)
            text = (process.stdout + b"\n" + process.stderr).decode("ascii").replace("\r\n", "\n")
            self.assertEqual(process.returncode, 0, text)
            framed = text.split("NATIVE_BEGIN\n", 1)[1].split("NATIVE_END", 1)[0]
            if index < 2:
                transaction.parse(framed, PLAN, TOKEN)
            else:
                self.assertIn("SVC_TAIL_STATUS=failed", framed)
                with self.assertRaises(ValueError): transaction.parse(framed, PLAN, TOKEN)
            state = list(map(int, text.split("NATIVE_STATE=", 1)[1].splitlines()[0].split()))
            self.assertEqual(state, [0, 0, options.get("fpb", 608), 1])


def main():
    global RUN, PLAN, META, TOOL
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build-meta", type=Path, required=True)
    parser.add_argument("--openocd", type=Path, required=True)
    args = parser.parse_args()
    META, TOOL = args.build_meta.resolve(), args.openocd.resolve()
    RUN = ROOT / "runs/svc-tail-transaction-tests" / (datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid4().hex[:6])
    RUN.mkdir(parents=True)
    result = dict(status="incomplete", hardware_access=False, CPU_runs=0, synthetic_only=True,
                  hardware_entry_ready=False, cycle_cost_observed=False, timing_performance_accepted=False, complete_goal=False)
    output = io.StringIO()
    try:
        PLAN = tail.prepare(META, ROOT)
        transaction.checked_plan(PLAN)
        inputs = dict(PLAN["inputs"])
        paths = {Path(__file__).resolve(), FIXTURE, TOOL, META.parent / "CortexOS.elf"}
        for module in tuple(sys.modules.values()):
            source = getattr(module, "__file__", None)
            if source:
                path = Path(source).resolve()
                if path.is_relative_to(ROOT / "scripts") and path.suffix == ".py": paths.add(path)
        for path in paths:
            name = path.relative_to(ROOT).as_posix() if path.is_relative_to(ROOT) else path.as_posix()
            inputs[name] = sha(path.read_bytes())
        (RUN / "inputs.json").write_text(json.dumps(inputs, indent=2), encoding="utf-8")
        (RUN / "plan.json").write_text(json.dumps(PLAN, indent=2), encoding="utf-8")
        for path in paths:
            if path.is_relative_to(ROOT / "scripts"):
                dest = RUN / "inputs" / path.relative_to(ROOT)
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(path.read_bytes())
        tests = unittest.TextTestRunner(stream=output, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        for name, expected in inputs.items():
            if sha((ROOT / name).read_bytes()) != expected: raise ValueError("Input changed: " + name)
        result.update(status="passed" if tests.wasSuccessful() else "failed", tests=tests.testsRun,
                      failures=len(tests.failures), errors=len(tests.errors), inputs=inputs)
    except Exception as error:
        import traceback
        traceback.print_exc(file=output)
        result.update(status="preflight-failed", error=str(error))
    result["finished_utc"] = datetime.now(timezone.utc).isoformat()
    (RUN / "tests.log").write_text(output.getvalue(), encoding="utf-8")
    (RUN / "result.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(output.getvalue(), end="")
    print("Artifacts:", RUN)
    return 0 if result["status"] == "passed" else 1


if __name__ == "__main__":
    raise SystemExit(main())
