"""Offline current-ELF resource decoder, ordering and formal-entry refusals."""
import argparse
import copy
import io
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest
import shutil
from types import SimpleNamespace

ROOT=Path(__file__).resolve().parents[2]
sys.dont_write_bytecode=True
sys.path.insert(0,str(ROOT/"scripts/lib"))
import reference_resources as r
import reference_resource_hil as h

PLAN=None
META=None
BUDGET=None
EVIDENCE=None
OUTPUT=None
TOOLS=None
DEBUG_META=None
DEBUG_EVIDENCE=None
DEBUG_PLAN=None


def transcript(plan,changes=None,raw_free=1024):
    layout=plan["layout"];state=bytearray(64)
    values=dict(total=2048,free=1024,cursor=0,passes=10,tick=100000,valid=1,saturated=0,borrow=0,observer_boundary=0)
    values.update(changes or {})
    for name,value in values.items():
        off,size=layout["fields"][name];state[off:off+size]=value.to_bytes(size,"little")
    blobs=dict(STATE=state,COOKIE=struct.pack("<I",0x4d535031),TICKS=struct.pack("<I",100001),
        MSP=struct.pack("<2048I",*([0xa55ab007]*raw_free+[0]*(2048-raw_free))))
    rows=["RESOURCE_FREEZE_ORIGINAL=00000000","RESOURCE_REGISTERS=pc 0x08000100 msp 0x2001ff00 psp 0x20019f00 control 3 xPSR 0x01000000"]
    for p in (1,2):
        for label,at,size in r.ranges(layout):
            for off in range(0,size,256):
                data=blobs[label][off:off+256];words=struct.unpack("<"+str(len(data)//4)+"I",data)
                rows.append("RESOURCE_%s_%d_%08X="%(label,p,at+off)+" ".join(hex(w) for w in words))
    rows.extend(("RESOURCE_WORD_READ_COMPLETE","RESOURCE_FREEZE_RESTORED=00000000","RESOURCE_RESTORED_AND_RESUMED"))
    return "\n".join(rows)


class Tests(unittest.TestCase):
    def test_actual_normal_elf_and_fixed_dwarf_fields(self):
        self.assertEqual(PLAN["mode"],"protected-reference")
        self.assertEqual(PLAN["layout"]["msp"],0x2001e000)
        self.assertEqual(PLAN["layout"]["msp_bytes"],8192)
        self.assertEqual(PLAN["msp_static_bound"],4264)
        manifests=[json.loads(p.read_text(encoding="utf-8-sig"))["inputs"] for p in (BUDGET,EVIDENCE)]
        expected={name:digest.upper() for manifest in manifests for name,digest in manifest.items()}
        self.assertEqual(PLAN["historical_inputs"],expected)

    def test_invalid_build_metadata_refused_before_devices(self):
        original=json.loads(META.read_text(encoding="utf-8-sig"))
        for name,field,value,message in (("exit-bool","exit_code",False,"passed runnable"),
            ("not-runnable","runnable",False,"passed runnable"),("wrong-profile","profile","debug","normal reference release")):
            meta=copy.deepcopy(original);meta[field]=value
            path=OUTPUT/(name+".json");path.write_text(json.dumps(meta),encoding="utf-8")
            with self.subTest(name=name),self.assertRaisesRegex(ValueError,message):r.prepare(path,BUDGET,EVIDENCE,ROOT)

    def test_timing_identity_is_not_normal(self):
        rows=json.loads((ROOT/"runs/mpu-boot-policy-budget/20261031-v2/closeout.json").read_text())["native"]
        for row in rows:
            if row["mode"]=="protected-reference-timing":
                with self.subTest(profile=row["profile"]),self.assertRaises(ValueError):
                    r.geometry((ROOT/row["directory"]/"CortexOS.elf").read_bytes())

    def test_valid_two_copy_observation(self):
        value=r.decode(transcript(PLAN),PLAN)
        self.assertEqual((value["raw_used_bytes"],value["cached_used_bytes"],value["cached_age_ticks"]),(4096,4096,1))
        self.assertFalse(value["runtime_margin_accepted"])

    def test_cache_unknown_busy_stale_and_capacity_rejections(self):
        for changes in ({"borrow":1},{"valid":0},{"saturated":1},{"observer_boundary":2},
                        {"total":2047},{"free":64},{"cursor":1025},{"passes":0},{"tick":90000}):
            with self.subTest(changes=changes),self.assertRaises(ValueError):r.decode(transcript(PLAN,changes),PLAN)
        with self.assertRaises(ValueError):r.decode(transcript(PLAN,raw_free=900),PLAN)

    def test_transcript_completeness_order_and_error_rejections(self):
        text=transcript(PLAN)
        lines=text.splitlines()
        marker="RESOURCE_WORD_READ_COMPLETE"
        mutations=[text.replace(marker,""),text+"\n"+marker,"Error: test\n"+text,
            "\n".join(lines[:2]+[lines[3],lines[2]]+lines[4:]),text.replace("RESOURCE_COOKIE_1_","RESOURCE_COOKIE_2_",1),
            text.replace("0x4d535031","0x0"),text.replace("RESOURCE_FREEZE_RESTORED=00000000","RESOURCE_FREEZE_RESTORED=00001800")]
        for i,bad in enumerate(mutations):
            with self.subTest(i=i),self.assertRaises(ValueError):r.decode(bad,PLAN)

    def test_basic_context_and_fixed_stack_rejections(self):
        text=transcript(PLAN)
        for old,new in (("control 3","control 7"),("psp 0x20019f00","psp 0x20000000"),
            ("msp 0x2001ff00","msp 0x20010000"),("xPSR 0x01000000","xPSR 0x01000003")):
            with self.subTest(new=new),self.assertRaises(ValueError):r.decode(text.replace(old,new),PLAN)

    def test_sequence_never_flashes_or_resets_and_stops_at_failure(self):
        order=["preflight","identify","readback","load","read_resources"]
        class Fake:
            def __init__(self,failure):self.calls=[];self.failure=failure
            def __getattr__(self,name):
                def stage():
                    self.calls.append(name)
                    if name==self.failure:raise ValueError("injected")
                    return dict(fake=True)
                return stage
        for failure in (None,*order):
            backend=Fake(failure)
            if failure:
                with self.assertRaises(ValueError):h.sequence(backend,True,True)
            else:h.sequence(backend,True,True)
            self.assertEqual(backend.calls,order if failure is None else order[:order.index(failure)+1])
        for flags in ((False,True),(True,False)):
            backend=Fake(None)
            with self.assertRaises(ValueError):h.sequence(backend,*flags)
            self.assertEqual(backend.calls,[])

    def test_backend_cannot_flash_or_repaint(self):
        backend=h.Backend(None,None)
        with self.assertRaises(ValueError):backend.flash()
        with self.assertRaises(ValueError):backend.reset()
        script=r.script(PLAN["layout"],"")
        self.assertEqual(script.count("mww "),2)
        self.assertNotIn("reset",script)
        self.assertIn("mww 0xE0042008 $prior",script)

    def test_actual_backend_offline_preflight(self):
        folder=OUTPUT/"backend-preflight";folder.mkdir()
        args=SimpleNamespace(build_meta=META,resource_budget=BUDGET,resource_evidence=EVIDENCE,
            probe="0483:374b:02290191523200213638414B",port="COM6",probe_rs=Path(shutil.which("probe-rs")),
            powershell=Path(shutil.which("powershell.exe")),
            openocd=TOOLS.openocd,openocd_scripts=TOOLS.openocd_scripts)
        backend=h.Backend(args,folder)
        backend.preflight()
        self.assertFalse(backend.hardware_access)
        self.assertEqual(backend.plan["timing_protocol"],r.PROTOCOL)
        self.assertTrue((folder/"historical-inputs.json").exists())

    def test_busy_observation_is_not_retried_and_transport_cleanup_is_not_pass(self):
        for busy in (True,False):
            folder=OUTPUT/("busy-observation" if busy else "failed-transport");folder.mkdir()
            args=SimpleNamespace(probe="0483:374b:02290191523200213638414B",openocd=Path("unused"),openocd_scripts=Path("unused"))
            backend=h.Backend(args,folder);backend.plan=PLAN;backend.last_tick=100000;backend.load_directory=folder
            calls=[]
            def invoke(name,arguments,timeout):
                calls.append(name)
                if name=="resource-cleanup":return "RESOURCE_FAILURE_CLEANED_AND_RESUMED",""
                text=transcript(PLAN,{"borrow":1}) if busy else "RESOURCE_FREEZE_ORIGINAL=00000000"
                (folder/"resource-read.stdout.log").write_text(text,encoding="utf-8")
                if not busy:raise ValueError("transport failure")
                return text,""
            backend.invoke=invoke
            with self.assertRaises(ValueError):backend.read_resources()
            self.assertEqual(calls,["resource-read"] if busy else ["resource-read","resource-cleanup"])
            self.assertIn("no-acceptance",backend.board_state)

    def test_actual_entry_rejects_other_modes_before_devices(self):
        base=["powershell.exe","-NoProfile","-ExecutionPolicy","Bypass","-File",str(ROOT/"scripts/test/run_mpu_hil.ps1"),
            "-BuildMeta",str(META),"-Port","COM6","-Probe","0483:374b:02290191523200213638414B","-ConfirmF411","-MotionDisconnected"]
        cases=[(["-ReferenceResourceObservation"],"requires explicit ResourceBudgetEvidence"),
            (["-ResourceEvidence",str(EVIDENCE)],"requires explicit ResourceBudgetEvidence"),
            (["-ReferenceResourceObservation","-ResourceBudgetEvidence",str(BUDGET),"-ResourceEvidence",str(EVIDENCE),"-TimingCalibration"],"cannot be combined"),
            ([],"Only dedicated F411 MPU fixtures")]
        for flags,message in cases:
            result=subprocess.run(base+flags,capture_output=True,timeout=20,creationflags=subprocess.CREATE_NO_WINDOW)
            text=(result.stdout+result.stderr).decode("utf-8",errors="replace")
            self.assertNotEqual(result.returncode,0)
            self.assertIn(message,text)


class DebugTests(unittest.TestCase):
    def test_actual_debug_identity_and_distinct_protocol(self):
        self.assertEqual(DEBUG_PLAN["profile"],"debug")
        self.assertEqual(DEBUG_PLAN["resource_protocol"],r.DEBUG_PROTOCOL)
        self.assertEqual(DEBUG_PLAN["msp_static_bound"],7824)
        self.assertFalse(DEBUG_PLAN["runtime_margin_accepted"])
        self.assertEqual(r.decode(transcript(DEBUG_PLAN),DEBUG_PLAN)["protocol"],r.DEBUG_PROTOCOL)

    def test_cross_profile_evidence_never_becomes_endurance(self):
        for meta,evidence in ((DEBUG_META,EVIDENCE),(META,DEBUG_EVIDENCE)):
            with self.subTest(meta=meta),self.assertRaises(ValueError):r.prepare(meta,BUDGET,evidence,ROOT)

    def test_short_wrong_identity_and_missing_receipt_refused(self):
        original=json.loads(DEBUG_EVIDENCE.read_text(encoding="utf-8-sig"))
        for name,change in (("short",lambda e:e.__setitem__("observed_ms",59999)),
            ("bool-duration",lambda e:e.__setitem__("observed_ms",True)),
            ("wrong-image",lambda e:e.__setitem__("elf_sha256","0"*64)),
            ("wrong-evidence-profile",lambda e:e.__setitem__("profile","release")),
            ("unbound-receipt",lambda e:e["inputs"].pop(DEBUG_META.relative_to(ROOT).as_posix()))):
            e=copy.deepcopy(original);change(e);path=OUTPUT/("debug-"+name+".json");path.write_text(json.dumps(e),encoding="utf-8")
            with self.subTest(name=name),self.assertRaises(ValueError):r.prepare(DEBUG_META,BUDGET,path,ROOT)

    def test_debug_fixed_snapshot_limits_remain(self):
        for changes in ({"borrow":1},{"valid":0},{"saturated":1},{"free":64},{"tick":90000}):
            with self.subTest(changes=changes),self.assertRaises(ValueError):r.decode(transcript(DEBUG_PLAN,changes),DEBUG_PLAN)
        with self.assertRaises(ValueError):r.decode(transcript(DEBUG_PLAN,raw_free=64),DEBUG_PLAN)

    def test_actual_debug_backend_offline_preflight(self):
        folder=OUTPUT/"debug-backend-preflight";folder.mkdir()
        args=SimpleNamespace(build_meta=DEBUG_META,resource_budget=BUDGET,resource_evidence=DEBUG_EVIDENCE,
            probe="0483:374b:02290191523200213638414B",port="COM6",probe_rs=Path(shutil.which("probe-rs")),
            powershell=Path(shutil.which("powershell.exe")),openocd=TOOLS.openocd,openocd_scripts=TOOLS.openocd_scripts)
        backend=h.Backend(args,folder);backend.preflight()
        self.assertFalse(backend.hardware_access)
        self.assertEqual(backend.plan["timing_protocol"],r.DEBUG_PROTOCOL)


class OrdinaryBudgetTests(unittest.TestCase):
    def test_explicit_ordinary_budget_does_not_accept_timing_or_margins(self):
        budget=json.loads(BUDGET.read_text(encoding="utf-8-sig"))
        for row in budget["profiles"]:
            bound=r.budget_profile(budget,row["profile"],row["elf_sha256"])
            self.assertEqual(bound["kind"],"ordinary-basic-context")
            self.assertEqual(bound["msp_static_bound"],row["msp_bytes"])
        self.assertEqual(PLAN["budget_kind"],"ordinary-basic-context")
        for key in ("runtime_margin_accepted","full_resource_accepted","timing_performance_accepted"):
            self.assertIs(PLAN[key],False)

    def test_malformed_budget_refusals(self):
        original=json.loads(BUDGET.read_text(encoding="utf-8-sig"))
        mutations=[]
        for key in ("hardware_access","runtime_margin_accepted","timing_instrumentation_budget_accepted",
                    "full_resource_accepted","complete_goal"):
            mutations.append((key,lambda b,k=key:b.__setitem__(k,True)))
        for key in ("basic_psp_only","timer_source_unchanged_during_analysis"):
            mutations.append((key,lambda b,k=key:b.__setitem__(k,False)))
        for field,values in (("msp_bytes",(0,-4,True,8196,4265)),("msp_capacity_bytes",(8196,True)),
                             ("kernel_static_bytes",(0,True,65540)),("assumptions",("",)),
                             ("elf_sha256",("invalid",))):
            for value in values:
                mutations.append((field+str(value),lambda b,f=field,v=value:b["profiles"][0].__setitem__(f,v)))
        mutations.extend((
            ("missing-role",lambda b:b["profiles"][0]["basic_psp"].pop("idle")),
            ("wrong-psp-capacity",lambda b:b["profiles"][0]["basic_psp"]["tx"].__setitem__("usable_bytes",2048)),
            ("bool-psp",lambda b:b["profiles"][0]["basic_psp"]["tx"].__setitem__("bound_bytes",True)),
            ("excess-psp",lambda b:b["profiles"][0]["basic_psp"]["tx"].__setitem__("bound_bytes",2020)),
            ("duplicate-profile",lambda b:b["profiles"][0].__setitem__("profile",b["profiles"][1]["profile"])),
            ("missing-profile",lambda b:b["profiles"].pop()),
            ("wrong-selected-image",lambda b:b["profiles"][1].__setitem__("elf_sha256","0"*64)),
            ("unknown-budget-kind",lambda b:b.__setitem__("status","ordinary-budget-unreviewed"))))
        for name,mutate in mutations:
            budget=copy.deepcopy(original);mutate(budget)
            with self.subTest(name=name),self.assertRaises(ValueError):
                r.budget_profile(budget,"release",PLAN["firmware_sha256"])
        print("ordinary malformed budget controls:",len(mutations))

    def test_legacy_paired_budget_branch_remains_distinct(self):
        budget=json.loads((ROOT/"runs/mpu-normal-resource-acceptance/20261101-v1/budget-immutable.json").read_text())
        for row in budget["profiles"]:
            bound=r.budget_profile(budget,row["profile"],row["normal_elf_sha256"])
            self.assertEqual(bound["kind"],"paired-timing-prerequisite")
            self.assertEqual(bound["msp_static_bound"],row["normal_lifecycle_msp_bytes"])
            with self.assertRaises(ValueError):r.budget_profile(budget,row["profile"],row["elf_sha256"])
        budget["supported_bound_difference_gate_bytes"]=65
        with self.assertRaises(ValueError):r.budget_profile(budget,"release",PLAN["firmware_sha256"])

    def test_budget_must_bind_actual_receipt_sources_and_image(self):
        original=json.loads(BUDGET.read_text(encoding="utf-8-sig"))
        for name in (META,META.parent/"source_hashes.json",META.parent/"CortexOS.elf"):
            budget=copy.deepcopy(original);budget["inputs"].pop(name.relative_to(ROOT).as_posix())
            path=OUTPUT/("unbound-"+name.stem+".json");path.write_text(json.dumps(budget),encoding="utf-8")
            with self.subTest(name=name),self.assertRaisesRegex(ValueError,"must bind receipt"):
                r.prepare(META,path,EVIDENCE,ROOT)
        budget=copy.deepcopy(original)
        next(row for row in budget["profiles"] if row["profile"]=="release")["build_meta"]="runs/wrong/build_meta.json"
        path=OUTPUT/"wrong-budget-receipt.json";path.write_text(json.dumps(budget),encoding="utf-8")
        with self.assertRaisesRegex(ValueError,"receipt path mismatch"):r.prepare(META,path,EVIDENCE,ROOT)

    def test_ordinary_release_requires_bound_healthy_full_load(self):
        original=json.loads(EVIDENCE.read_text(encoding="utf-8-sig"))
        folder=OUTPUT/"release-evidence-negative";folder.mkdir()
        for name,change in (("short",lambda e:e.__setitem__("observed_ms",3599999)),
                            ("bool",lambda e:e.__setitem__("observed_ms",True))):
            evidence=copy.deepcopy(original);change(evidence)
            path=folder/(name+".json");path.write_text(json.dumps(evidence),encoding="utf-8")
            with self.subTest(name=name),self.assertRaisesRegex(ValueError,"endurance evidence"):
                r.prepare(META,BUDGET,path,ROOT)
        health_source=EVIDENCE.parent/"soak/session/health_summary.json"
        summary_source=EVIDENCE.parent/"soak/session/summary.json"
        for name,change in (("error",lambda h,s:h["last_stat"].__setitem__("rxerr",1)),
                            ("watchdog",lambda h,s:h["last_stat"].__setitem__("wd",False)),
                            ("short-summary",lambda h,s:s.__setitem__("duration_sec",60)),
                            ("flashed",lambda h,s:s.__setitem__("flashed",True)),
                            ("summary-unbound",lambda h,s:None)):
            evidence=copy.deepcopy(original);health=json.loads(health_source.read_text(encoding="utf-8-sig"))
            summary=json.loads(summary_source.read_text(encoding="utf-8-sig"));change(health,summary)
            case=folder/name;destination=case/"soak/session";destination.mkdir(parents=True)
            for file,data in (("health_summary.json",health),("summary.json",summary)):
                path=destination/file;path.write_text(json.dumps(data),encoding="utf-8")
                if not (name=="summary-unbound" and file=="summary.json"):
                    evidence["inputs"][path.relative_to(ROOT).as_posix()]=h.common.image.sha(path.read_bytes())
            path=case/"evidence.json";path.write_text(json.dumps(evidence),encoding="utf-8")
            with self.subTest(name=name),self.assertRaises(ValueError):r.prepare(META,BUDGET,path,ROOT)


def main():
    global PLAN,META,BUDGET,EVIDENCE,OUTPUT,TOOLS,DEBUG_META,DEBUG_EVIDENCE,DEBUG_PLAN
    parser=argparse.ArgumentParser()
    parser.add_argument("--build-meta",type=Path,required=True);parser.add_argument("--budget",type=Path,required=True)
    parser.add_argument("--evidence",type=Path,required=True);parser.add_argument("--output",type=Path,required=True)
    parser.add_argument("--openocd",type=Path,required=True);parser.add_argument("--openocd-scripts",type=Path,required=True)
    parser.add_argument("--debug-build-meta",type=Path);parser.add_argument("--debug-evidence",type=Path)
    args=parser.parse_args();META,BUDGET,EVIDENCE=args.build_meta.resolve(),args.budget.resolve(),args.evidence.resolve()
    out=args.output.resolve();out.relative_to(ROOT/"runs");out.mkdir()
    OUTPUT=out
    TOOLS=args
    code=1
    result=dict(status="incomplete",hardware_access=False,new_cpu_executions=0)
    try:
        PLAN=r.prepare(META,BUDGET,EVIDENCE,ROOT)
        h.common.write_json(out/"plan.json",PLAN)
        suite=unittest.defaultTestLoader.loadTestsFromTestCase(Tests)
        if json.loads(BUDGET.read_text(encoding="utf-8-sig")).get("status")==r.ORDINARY_BUDGET:
            suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(OrdinaryBudgetTests))
        if args.debug_build_meta or args.debug_evidence:
            r.require(args.debug_build_meta is not None and args.debug_evidence is not None,"both debug test inputs required")
            DEBUG_META=args.debug_build_meta.resolve();DEBUG_EVIDENCE=args.debug_evidence.resolve()
            DEBUG_PLAN=r.prepare(DEBUG_META,BUDGET,DEBUG_EVIDENCE,ROOT)
            suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(DebugTests))
        stream=io.StringIO();tests=unittest.TextTestRunner(stream=stream,verbosity=2).run(suite)
        (out/"tests.log").write_text(stream.getvalue(),encoding="utf-8");print(stream.getvalue(),end="")
        result.update(status="passed" if tests.wasSuccessful() else "failed",tests=tests.testsRun,failures=len(tests.failures),errors=len(tests.errors))
        code=0 if tests.wasSuccessful() else 1
    except Exception as error:result.update(status="preflight-failed",error=repr(error))
    finally:
        h.common.write_json(out/"result.json",result);print(json.dumps(result,indent=2))
    return code


if __name__=="__main__":raise SystemExit(main())
