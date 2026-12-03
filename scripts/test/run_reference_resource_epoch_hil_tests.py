"""Offline orchestration tests for existing v3 Release qualification. No hardware."""
import argparse
from copy import deepcopy
from datetime import datetime
import io
import json
from pathlib import Path
import shutil
import subprocess
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT / "scripts/lib"))
import reference_resource_epoch_hil as hil
from timing_calibration_image import sha

META=ROOT / "runs/build/20261111_152459_4edfb5_f411-nucleo_release_protected-reference/build_meta.json"
BUDGET=ROOT / "runs/mpu-coalesced-resource-pressure/20261111-v1/normal-budget.json"
EVIDENCE=ROOT / "runs/mpu-current-release-endurance/20261111-v1/release-evidence.json"
TEMPLATE=ROOT / "runs/soak/20261103_062410_a1ebbf"
NAMES=("summary.json","health_summary.json","soak_meta.json","image_preflight.json","serial.jsonl",
       "session.log","stat_frames.jsonl","pressure_summary.json","pressure_bursts.jsonl")
RUN=ARGS=PREPARED=None


def args(**changes):
    return SimpleNamespace(**{**vars(ARGS),"build_meta":META,"resource_budget":BUDGET,"resource_evidence":EVIDENCE,
        "probe":"0483:374b:02290191523200213638414B","port":"COM6",**changes})


class Tests(unittest.TestCase):
    def backend(self):
        folder=RUN / self._testMethodName / uuid4().hex[:6]; folder.mkdir(parents=True)
        b=hil.Backend(args(),folder); b.plan=deepcopy(PREPARED.plan); b.pins=deepcopy(PREPARED.pins)
        return b

    def fixture(self,label):
        folder=ROOT / "runs/soak" / ("epoch-bootstrap-offline-"+RUN.name+"-"+label+"-"+uuid4().hex[:6])
        folder.mkdir()
        for name in NAMES: shutil.copyfile(TEMPLATE / name,folder / name)
        for name in ("summary.json","soak_meta.json","image_preflight.json"):
            path=folder / name; value=json.loads(path.read_text(encoding="utf-8-sig"))
            if name=="summary.json": value["firmware_sha256"]=hil.CURRENT
            elif name=="image_preflight.json": value["firmware_sha256"]=hil.CURRENT
            else: value["image_preflight"]["firmware_sha256"]=hil.CURRENT
            path.write_text(json.dumps(value,indent=2),encoding="utf-8")
        (folder / "OFFLINE_MODEL_ONLY.json").write_text(json.dumps(dict(
            source=str(TEMPLATE.relative_to(ROOT)),modified_identity_for_host_model=True,hardware_access=False)),encoding="utf-8")
        return folder

    def admit(self,b,folder,cached=False):
        original=hil.resource.prepare
        def dispatch(meta,budget,evidence,root):
            if cached and Path(evidence).resolve()==EVIDENCE: return deepcopy(PREPARED.plan)
            return original(meta,budget,evidence,root)
        with patch.object(hil.resource,"prepare",side_effect=dispatch): return b.admit_baseline(folder)

    def test_actual_hour_budget_and_exact_image_preflight(self):
        self.assertFalse(PREPARED.hardware_access)
        self.assertEqual(PREPARED.plan["firmware_sha256"],hil.CURRENT)
        self.assertEqual(PREPARED.plan["profile"],"release")
        self.assertEqual(PREPARED.plan["msp_static_bound"],4264)
        self.assertIn(str((ROOT / "scripts/lib/reference_resource_epoch_hil.py").resolve()),PREPARED.pins)

    def test_actual_existing_v3_validator_admits_only_new_epoch_fields(self):
        b=self.backend(); folder=self.fixture("positive")
        evidence=self.admit(b,folder)
        self.assertEqual(b.plan["evidence_protocol"],hil.resource.RELEASE_EPOCH_EVIDENCE)
        self.assertEqual(b.plan["endurance_tick"],PREPARED.plan["endurance_tick"])
        self.assertNotEqual(b.plan["resource_epoch"]["tick"],b.plan["endurance_tick"])
        self.assertIs(b.plan["endurance_qualification"]["same_epoch_claimed"],False)
        self.assertEqual(b.plan["layout"],PREPARED.plan["layout"])
        self.assertEqual(b.plan["msp_static_bound"],PREPARED.plan["msp_static_bound"])
        self.assertTrue(evidence.is_file())
        self.assertFalse(b.plan["full_resource_accepted"])

    def test_baseline_negative_cases_use_existing_validator(self):
        cases=(("summary.json","serial_byte_diagnostic",True),("summary.json","duration_sec",59),
               ("summary.json","protocol_passed",False),("summary.json","reset",True),
               ("summary.json","firmware_sha256","0"*64),("health_summary.json","observed_ms",59999),
               ("health_summary.json","completed",False),("soak_meta.json","reset_requested",True))
        for index,(name,key,value) in enumerate(cases):
            b=self.backend(); folder=self.fixture(str(index))
            path=folder / name; data=json.loads(path.read_text(encoding="utf-8-sig")); data[key]=value
            path.write_text(json.dumps(data),encoding="utf-8")
            with self.subTest(name=name,key=key),self.assertRaises(ValueError): self.admit(b,folder,cached=True)
            self.assertNotIn("resource_epoch",b.plan)

    def test_bridge_cannot_change_static_budget_or_scope(self):
        b=self.backend(); folder=self.fixture("bound")
        b.plan["msp_static_bound"]-=4
        with self.assertRaisesRegex(ValueError,"changed a resource bound"): self.admit(b,folder,cached=True)
        b=self.backend()
        with self.assertRaises(ValueError): self.admit(b,RUN,cached=True)

    def test_sequence_has_one_baseline_then_original_load(self):
        b=self.backend(); folder=self.fixture("sequence"); calls=[]
        def invoke(name,arguments,timeout):
            calls.append(name); self.assertEqual(name,"resource-epoch-baseline"); self.assertEqual(timeout,120)
            self.assertIn("-NoFlash",arguments); self.assertIn("-NoReset",arguments)
            return "summaryj: "+str(folder / "summary.json"),""
        original=hil.resource.prepare
        def prepare(meta,budget,evidence,root):
            if Path(evidence).resolve()==EVIDENCE: return deepcopy(PREPARED.plan)
            return original(meta,budget,evidence,root)
        with patch.object(b,"invoke",side_effect=invoke),patch.object(hil.resource,"prepare",side_effect=prepare),\
             patch.object(hil.parent.Backend,"load") as load:
            b.load()
            self.assertEqual(load.call_count,1)
            self.assertEqual(b.plan["resource_epoch"]["load_directory"],folder.relative_to(ROOT).as_posix())
        self.assertEqual(calls,["resource-epoch-baseline"])

    def test_baseline_failure_stops_before_resource_load_or_reader(self):
        b=self.backend()
        with patch.object(b,"invoke",side_effect=ValueError("baseline failed")) as invoke,\
             patch.object(hil.parent.Backend,"load") as load,patch.object(b,"read_resources") as reader:
            with self.assertRaises(ValueError): b.load()
        self.assertEqual(invoke.call_count,1);load.assert_not_called();reader.assert_not_called()
        self.assertFalse((b.run / "resource-epoch-evidence.json").exists())

    def test_formal_mode_mixed_missing_and_diagnostic_refused_before_tools(self):
        base=[str(ARGS.powershell),"-NoProfile","-ExecutionPolicy","Bypass","-File",str(ROOT / "scripts/test/run_mpu_hil.ps1"),
              "-BuildMeta","unused","-Port","COM6","-Probe","unused","-ReferenceResourceEpochObservation"]
        for index,extra in enumerate(([],["-ReferenceResourceObservation"],["-ReferenceSerialByteDiagnostic"],["-SvcSpanObservation"])):
            p=subprocess.run(base+extra,capture_output=True,timeout=15,creationflags=subprocess.CREATE_NO_WINDOW)
            (RUN / ("entry-%d.stdout.log" % index)).write_bytes(p.stdout)
            (RUN / ("entry-%d.stderr.log" % index)).write_bytes(p.stderr)
            self.assertNotEqual(p.returncode,0)
            self.assertIn("ReferenceResourceEpochObservation",(p.stdout+p.stderr).decode("utf-8",errors="replace"))


def main():
    global RUN,ARGS,PREPARED
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ("openocd","openocd-scripts","probe-rs","powershell"): parser.add_argument("--"+name,type=Path,required=True)
    ARGS=parser.parse_args()
    RUN=ROOT / "runs/reference-resource-epoch-hil-tests" / (datetime.now().strftime("%Y%m%d-%H%M%S-")+uuid4().hex[:6])
    RUN.mkdir(parents=True); stream=io.StringIO()
    record=dict(status="incomplete",hardware_access=False,synthetic_baselines_only=True,new_CPU_executions=0,
                full_resource_accepted=False,timing_performance_accepted=False,complete_goal=False)
    try:
        folder=RUN / "actual-preflight"; folder.mkdir(); PREPARED=hil.Backend(args(),folder); PREPARED.preflight()
        paths=[Path(__file__),ROOT / "scripts/lib/reference_resource_epoch_hil.py"]
        for path in paths:
            dest=RUN / "inputs" / path.relative_to(ROOT); dest.parent.mkdir(parents=True,exist_ok=True);dest.write_bytes(path.read_bytes())
        (RUN / "inputs.json").write_text(json.dumps({p.relative_to(ROOT).as_posix():sha(p.read_bytes()) for p in paths},indent=2),encoding="utf-8")
        result=unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        record.update(status="passed" if result.wasSuccessful() else "failed",tests=result.testsRun,failures=len(result.failures),errors=len(result.errors))
    except Exception as error: record.update(status="failed",error=str(error))
    (RUN / "tests.log").write_text(stream.getvalue(),encoding="utf-8")
    (RUN / "result.json").write_text(json.dumps(record,indent=2),encoding="utf-8")
    print(stream.getvalue()); print(json.dumps(record,indent=2)); print("Artifacts:",RUN)
    return int(record["status"]!="passed")


if __name__=="__main__":raise SystemExit(main())
