"""Offline formal-entry/preflight/owned-process controls for the four-stop observer."""
import argparse
from copy import deepcopy
from datetime import datetime
import io
import json
from pathlib import Path
import subprocess
import sys
import tkinter
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT / "scripts/lib"))
sys.path.insert(0,str(ROOT / "scripts/test"))
import svc_span_hil as hil
import run_svc_span_tests as model
from timing_calibration_image import sha

META=ROOT / "runs/build/20261111_152316_b28d61_f411-nucleo_release_protected-reference-timing/build_meta.json"
NORMAL=ROOT / "runs/build/20261111_152459_4edfb5_f411-nucleo_release_protected-reference/build_meta.json"
RUN=ARGS=PREPARED=None


def arguments(**changes):
    return SimpleNamespace(**{**vars(ARGS),"build_meta":META,"restore_build_meta":NORMAL,
        "probe":"0483:374b:02290191523200213638414B","port":"COM6",
        "clock_fixture":False,"clock_reference":False,"metrics":False,"read_latency_diagnostic":False,
        "normal_build_meta":None,"budget_evidence":None,"metrics_load":"none","boundary":"none",
        "timing_protocol":"full-v1",**changes})


class Tests(unittest.TestCase):
    def backend(self):
        folder=RUN / self._testMethodName / uuid4().hex[:6]; folder.mkdir(parents=True)
        b=hil.Backend(arguments(),folder)
        b.plan=deepcopy(PREPARED.plan); b.pins=deepcopy(PREPARED.pins)
        b.initial_debug_cr=0
        return b

    def shadow(self,b,**options):
        model.PLAN=b.plan
        interp=tkinter.Tcl(); init=model.target_init(model.snapshots(True,True),**options)
        (b.run / "host-model.tcl").write_text(init,encoding="ascii"); interp.eval(init)
        calls=[]
        def invoke(name,args,timeout):
            calls.append(name)
            self.assertIn(name,("span-transaction","span-external-cleanup"))
            script=Path(args[-1]).read_text(encoding="ascii").split("set st_owner ",1)[1].split("\nputs $st_output",1)[0]
            text=interp.eval("set st_owner "+script)
            (b.run / (name+".stdout.log")).write_text(text,encoding="ascii")
            (b.run / (name+".stderr.log")).write_text("",encoding="ascii")
            hil.h.write_json(b.run / (name+".result.json"),dict(started=True,pid=12345,exit_code=0,
                parent_live=False,process_tree_unknown=False,host_shadow_only=True))
            return text,""
        return interp,calls,invoke

    def test_actual_preflight_exact_pair_and_consumed_modules(self):
        b=PREPARED
        self.assertFalse(b.hardware_access)
        self.assertEqual(b.plan["firmware_sha256"],sha((META.parent / "CortexOS.elf").read_bytes()))
        self.assertEqual(b.plan["normal_restore"]["firmware_sha256"],sha((NORMAL.parent / "CortexOS.elf").read_bytes()))
        self.assertEqual(b.plan["sampling"]["waits"],4)
        self.assertEqual(b.plan["sampling"]["observation_retry_count"],0)
        self.assertEqual(b.plan["timing_protocol"],hil.span.PROTOCOL)
        self.assertNotIn("cold_svc_pairs",b.plan["sampling"])
        for path in hil.SOURCES:
            self.assertIn(str((ROOT / path).resolve()),b.pins)

    def test_exact_pair_rejects_other_ordinary_image(self):
        if PREPARED.plan["firmware_sha256"] in (hil.span.tail.DEFERRED_ELF_SHA, hil.span.tail.OBSERVER_ELF_SHA):
            wrong = ROOT / "runs/build/20261111_152459_4edfb5_f411-nucleo_release_protected-reference/build_meta.json"
        else:
            wrong = ROOT / "runs/build/20261112_164123_ae2219_f411-nucleo_release_protected-reference/build_meta.json"
        folder = RUN / self._testMethodName
        folder.mkdir()
        backend = hil.Backend(arguments(restore_build_meta=wrong), folder)
        with self.assertRaises(ValueError):
            backend.preflight()
        self.assertFalse(backend.hardware_access)

    def test_shadow_complete_and_cleanup_admit_separate_restore(self):
        b=self.backend(); interp,calls,invoke=self.shadow(b)
        with patch.object(b,"invoke",side_effect=invoke): b.reset()
        self.assertEqual(calls,["span-transaction"])
        self.assertTrue(b.reference_epoch_resumed and b.reference_observer_stopped)
        self.assertEqual(int(interp.eval("set sim_waits")),4)
        observation=b.observe()
        self.assertFalse(observation["preceding_bank_cold"])
        self.assertFalse(observation["cycle_cost_observed"])
        self.assertFalse(observation["hardware_access"])
        self.assertFalse(observation["timing_performance_accepted"])

    def test_timeout_at_each_stop_does_not_retry(self):
        for stop in range(1,5):
            b=self.backend(); _,calls,invoke=self.shadow(b,timeout=stop)
            with patch.object(b,"invoke",side_effect=invoke),self.assertRaisesRegex(ValueError,"native SVC span rejected"):
                b.reset()
            self.assertEqual(calls,["span-transaction"])
            self.assertTrue(b.reference_epoch_resumed and b.reference_observer_stopped)
            with patch.object(b,"restore_normal",return_value={"ordinary":True}) as restore:
                self.assertTrue(b.restore_failed_capture()["normal_app_restored"])
            self.assertEqual(restore.call_count,1)

    def test_external_owned_cleanup_does_not_retry_measurement(self):
        b=self.backend(); _,calls,invoke=self.shadow(b,failure=14)
        with patch.object(b,"invoke",side_effect=invoke),self.assertRaises(ValueError): b.reset()
        self.assertEqual(calls,["span-transaction","span-external-cleanup"])
        self.assertTrue(b.reference_epoch_resumed and b.reference_observer_stopped)
        with self.assertRaises(ValueError): b.observe()

    def test_foreign_or_unverified_reset_does_not_take_over(self):
        for options in (dict(reset_sp=0x20012000),dict(memory={0xE0002008:1})):
            b=self.backend(); _,calls,invoke=self.shadow(b,**options)
            with patch.object(b,"invoke",side_effect=invoke),self.assertRaises(ValueError): b.reset()
            self.assertEqual(calls,["span-transaction"])
            self.assertFalse(b.restore_failed_capture()["attempted"])

    def test_unknown_or_live_process_prevents_cleanup(self):
        b=self.backend()
        def unknown(*_):
            b.process_tree_unknown=True
            raise ValueError("unknown owned process")
        with patch.object(b,"invoke",side_effect=unknown) as invoke,self.assertRaises(ValueError): b.reset()
        self.assertEqual(invoke.call_count,1)
        self.assertFalse(b.restore_failed_capture()["attempted"])
        b=self.backend()
        with self.assertRaises(ValueError): b._terminal_process("missing")
        for index,change in enumerate((dict(pid=True),dict(parent_live=True),dict(exit_code=None),dict(process_tree_unknown=True))):
            stage="live-%d" % index
            hil.h.write_json(b.run / (stage+".result.json"),{**dict(started=True,pid=12345,exit_code=0,
                parent_live=False,process_tree_unknown=False),**change})
            with self.assertRaises(ValueError): b._terminal_process(stage)

    def test_entry_rejects_mixed_and_orphaned_mode_before_tools(self):
        base=[str(ARGS.powershell),"-NoProfile","-ExecutionPolicy","Bypass","-File",str(ROOT / "scripts/test/run_mpu_hil.ps1"),
              "-BuildMeta","unused","-Port","COM6","-Probe","unused"]
        for index,extra in enumerate((["-SvcSpanRestoreBuildMeta","unused"],
            ["-SvcSpanObservation"], ["-SvcSpanObservation","-SvcSpanRestoreBuildMeta","unused","-TimingMetrics"],
            ["-SvcSpanObservation","-SvcSpanRestoreBuildMeta","unused","-ReferenceSerialByteDiagnostic"])):
            process=subprocess.run(base+extra,capture_output=True,timeout=15,creationflags=subprocess.CREATE_NO_WINDOW)
            (RUN / ("entry-refusal-%d.stdout.log" % index)).write_bytes(process.stdout)
            (RUN / ("entry-refusal-%d.stderr.log" % index)).write_bytes(process.stderr)
            self.assertNotEqual(process.returncode,0)
            self.assertIn("SvcSpan",(process.stdout+process.stderr).decode("utf-8",errors="replace"))


def main():
    global RUN,ARGS,PREPARED,META,NORMAL
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build-meta", type=Path, default=META)
    parser.add_argument("--restore-build-meta", type=Path, default=NORMAL)
    for name in ("openocd","openocd-scripts","probe-rs","powershell"):
        parser.add_argument("--"+name,type=Path,required=True)
    ARGS=parser.parse_args()
    META,NORMAL=ARGS.build_meta.resolve(),ARGS.restore_build_meta.resolve()
    RUN=ROOT / "runs/svc-span-hil-tests" / (datetime.now().strftime("%Y%m%d-%H%M%S-")+uuid4().hex[:6]); RUN.mkdir(parents=True)
    output=io.StringIO(); record=dict(status="incomplete",hardware_access=False,synthetic_only=True,
        new_CPU_executions=0,timing_performance_accepted=False,complete_goal=False)
    try:
        folder=RUN / "actual-preflight"; folder.mkdir()
        PREPARED=hil.Backend(arguments(),folder); PREPARED.preflight()
        paths={Path(__file__),ROOT / "scripts/test/run_svc_span_tests.py",ROOT / "scripts/test/fixtures/svc_tail_target.tcl"}
        for path in paths:
            dest=RUN / "inputs" / path.relative_to(ROOT); dest.parent.mkdir(parents=True,exist_ok=True); dest.write_bytes(path.read_bytes())
        (RUN / "inputs.json").write_text(json.dumps({p.relative_to(ROOT).as_posix():sha(p.read_bytes()) for p in paths},indent=2),encoding="utf-8")
        result=unittest.TextTestRunner(stream=output,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        record.update(status="passed" if result.wasSuccessful() else "failed",tests=result.testsRun,
                      failures=len(result.failures),errors=len(result.errors))
    except Exception as error: record.update(status="failed",error=str(error))
    (RUN / "tests.log").write_text(output.getvalue(),encoding="utf-8")
    (RUN / "result.json").write_text(json.dumps(record,indent=2),encoding="utf-8")
    print(output.getvalue()); print(json.dumps(record,indent=2)); print("Artifacts:",RUN)
    return int(record["status"]!="passed")


if __name__=="__main__": raise SystemExit(main())
