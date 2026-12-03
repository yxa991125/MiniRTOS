"""Offline exact-image, four-stop and cleanup tests. No target/interface is configured."""
import argparse
from copy import deepcopy
from datetime import datetime, timezone
import io
import json
from pathlib import Path
import subprocess
import sys
import tkinter
import unittest
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/lib"))
sys.path.insert(0, str(ROOT / "scripts/test"))
import svc_span_observation as span
import svc_span_transaction as tx
import svc_tail_transaction as owned
import run_svc_tail_transaction_tests as old_model
from run_svc_tail_tests import snapshots as old_snapshots
from timing_calibration_image import sha

RUN = PLAN = TOOL = None
TOKEN = "1"*32


def snapshots(warm=False, padding=False):
    begin, returned = old_snapshots(23, 0, plan=PLAN)
    psp = 0x2001BF08
    thread_psp = psp+32+(4 if padding else 0)
    thread_before, thread_after = PLAN["thread_sites"]
    words = [0, 0, 0, 0, 0x1111, 0x08002001, thread_after, 0x1000000 | (512 if padding else 0)]
    for value in (begin, returned):
        value["registers"].update(psp=psp, r0=0, r1=0, r2=0, r3=0)
        value.update(frame=list(words), ccr=512, icsr=11)
    before = deepcopy(begin)
    before["registers"].update(pc=thread_before, sp=thread_psp, psp=thread_psp, msp=span.tail.MSP_HIGH,
        lr=words[5], xpsr=0x1000000, control=3, r0=span.frames.SELECTOR, r1=span.frames.HANDLE, r12=words[4])
    before.update(frame=[0]*8, icsr=0, saved_lr=0, cycles=[83000]*2)
    before["window"][7] = 0
    after = deepcopy(before)
    after["registers"].update(pc=thread_after, r0=0, r1=0)
    after["svc"] = list(returned["svc"])
    after["window"] = list(returned["window"])
    after["cycles"] = [returned["cycles"][0]+100]*2
    if warm:
        # A preceding larger ClockNow witness must survive a smaller heartbeat.
        for value in (before, begin, returned, after):
            value["svc"][20+4] = 1
            value["svc"][20+16] = 20
            value["svc"][600:604] = [19, 1624, 20, 1]
        if span.tail.has_observer(PLAN):
            for value in (before, begin):
                value["window"][7] |= 2000 << 16
            for value in (returned, after):
                value["window"][7] = 2000 << 16
    return [before, begin, returned, after]


def target_init(values, **options):
    old_model.PLAN = PLAN
    script = old_model.target_init(values[1], values[2], **options)
    script += "set sim_mem(3758157076) 512\n"
    for phase, value in enumerate(values, 2):
        for name, word in value["registers"].items():
            script += "set sim_regs(%d,%s) %d\n" % (phase, "xPSR" if name == "xpsr" else name, word)
        memory = {0xE0001004: value["cycles"][0], 0xE000ED04: value["icsr"], 0xE000ED14: value["ccr"]}
        for name in ("window", "svc"):
            memory.update({PLAN["metrics"][name]["address"]+index*4: word for index,word in enumerate(value[name])})
        if phase in (3,4):
            memory.update({value["registers"]["psp"]+index*4: word for index,word in enumerate(value["frame"])})
        if phase == 3: memory[value["registers"]["msp"]+span.diagnostic_frame_bytes(PLAN)-4] = value["saved_lr"]
        for address, word in memory.items(): script += "set sim_snap(%d,%d) %d\n" % (phase,address,word)
    script += r'''
proc resume {} {
    global sim_mem sim_phase sim_resumes sim_resume_error
    incr sim_resumes
    set sim_mem(3758157296) 1
    if {$sim_phase < 6} {incr sim_phase}
    if {$sim_resume_error && $sim_phase == 6} {error {Resume acknowledgement lost}}
}
'''
    return script


class Tests(unittest.TestCase):
    def target(self, values=None, **options):
        folder = RUN / self._testMethodName / uuid4().hex[:6]
        folder.mkdir(parents=True)
        init = target_init(values or snapshots(), **options)
        interp = tkinter.Tcl()
        interp.eval(init)
        (folder / "fixture.tcl").write_text(init, encoding="ascii")
        return folder,interp,init

    def execute(self, target, cleanup=False):
        folder,interp,_ = target
        script = (tx.cleanup_script if cleanup else tx.transaction_script)(PLAN,TOKEN,folder / "svc-tail.owned")
        (folder / ("cleanup.tcl" if cleanup else "transaction.tcl")).write_text(script, encoding="ascii")
        text = interp.eval(script)
        (folder / ("cleanup.txt" if cleanup else "transaction.txt")).write_text(text, encoding="ascii")
        return text

    def restored(self,target):
        interp = target[1]
        for address in (0xE0002008,0xE000200C,0xE0042008,0xE0042004):
            self.assertEqual(int(interp.eval("set sim_mem(%d)" % address)),0)
        self.assertEqual(int(interp.eval("set sim_mem(3758157296)")),1)

    def test_exact_image_cold_warm_and_padding(self):
        self.assertEqual(PLAN["thread_sites"],list(span.THREAD_SITES[PLAN["firmware_sha256"]]))
        for warm in (False,True):
            for padding in (False,True):
                target=self.target(snapshots(warm,padding))
                result=tx.parse(self.execute(target),PLAN,TOKEN)
                self.assertEqual(result["preceding_bank_cold"],not warm)
                self.assertEqual(result["frame"]["padding_bytes"],4 if padding else 0)
                self.assertEqual(result["prefix_to_original_Start_active_cycles"],1000)
                self.assertEqual(result["before_BX_to_Thread_active_cycles"],100)
                self.assertFalse(result["cycle_cost_observed"])
                self.assertFalse(result["timing_performance_accepted"])
                self.assertEqual(int(target[1].eval("set sim_waits")),4)
                self.restored(target)

    def test_exact_image_and_site_allowlist_rejects_mixed_plans(self):
        for change in (dict(firmware_sha256="0"*64),
                       dict(firmware_sha256=span.tail.ELF_SHA),
                       dict(begin_pc=PLAN["begin_pc"]+2),
                       dict(return_pc=PLAN["return_pc"]+2),
                       dict(thread_sites=[span.BEFORE+2, span.AFTER]),
                       dict(registered_health_stack=[span.frames.LOW+4, span.frames.HIGH])):
            with self.subTest(change=change), self.assertRaises(ValueError):
                span.checked_plan({**deepcopy(PLAN), **change})

    def test_each_write_failure_before_and_after_effect(self):
        target=self.target()
        tx.parse(self.execute(target),PLAN,TOKEN)
        count=int(target[1].eval("set sim_write_count"))
        for at in range(1,count+1):
            for after in (0,1):
                target=self.target(failure=at,after=after)
                text=self.execute(target)
                with self.subTest(write=at,after=after):
                    self.assertIn("SVC_TAIL_STATUS=failed",text)
                    with self.assertRaises(ValueError): tx.parse(text,PLAN,TOKEN)
                    if "SVC_TAIL_CLEANUP=restored-resumed" not in text:
                        self.assertIn("SVC_TAIL_CLEANUP=restored-resumed",self.execute(target,cleanup=True))
                    self.restored(target)
        (RUN / "write-controls.json").write_text(json.dumps(dict(write_sites=count,before_after_failures=2*count)),encoding="utf-8")

    def test_all_four_timeouts_no_retry(self):
        for point in range(1,5):
            target=self.target(timeout=point)
            text=self.execute(target)
            self.assertIn("SVC_TAIL_STATUS=failed",text)
            self.assertEqual(int(target[1].eval("set sim_waits")),point)
            self.restored(target)

    def test_foreign_debug_refused_and_cleanup_idempotent(self):
        for address,value in ((0xE0002008,1),(0xE0002010,1),(0xE0042008,1),(0xE0042004,7),(0xE000ED28,1)):
            target=self.target(memory={address:value})
            self.assertIn("SVC_TAIL_STATUS=failed",self.execute(target))
            self.assertEqual(int(target[1].eval("set sim_resets")),0)
            self.assertEqual(int(target[1].eval("set sim_write_count")),0)
        target=self.target()
        tx.parse(self.execute(target),PLAN,TOKEN)
        count=int(target[1].eval("set sim_write_count"))
        self.assertIn("already-restored-running",self.execute(target,cleanup=True))
        self.assertEqual(int(target[1].eval("set sim_write_count")),count)
        target[1].eval("set sim_mem(3758104584) 123")
        self.assertIn("SVC_TAIL_STATUS=failed",self.execute(target,cleanup=True))

    def test_pointer_derived_frame_read_after_range_check(self):
        values=snapshots()
        values[1]["registers"]["psp"]=0x2001B018
        target=self.target(values)
        text=self.execute(target)
        self.assertIn("Handler frame outside registered stacks",text)
        self.assertNotIn(str(0x2001B018),target[1].eval("set sim_reads"))
        self.assertEqual(int(target[1].eval("set sim_waits")),2)
        self.restored(target)

    def test_missing_duplicate_ordered_and_forged_receipts(self):
        text=self.execute(self.target())
        tx.parse(text,PLAN,TOKEN)
        lines=text.splitlines()
        for at in range(len(lines)):
            with self.subTest(missing=at),self.assertRaises(ValueError):
                tx.parse("\n".join(lines[:at]+lines[at+1:]),PLAN,TOKEN)
        for changed in (text+"\n"+text,"\n".join(reversed(lines)),text+"\nSVC_SPAN_UNKNOWN=0",
                        text.replace("SVC_TAIL_STATUS=ok","SVC_TAIL_STATUS=failed"),
                        text.replace(TOKEN,"2"*32),text.replace("SVC_SPAN_AFTER_CYCLES=85450 85450","SVC_SPAN_AFTER_CYCLES=85450 85451")):
            with self.assertRaises(ValueError): tx.parse(changed,PLAN,TOKEN)

    def test_native_identity_register_stack_and_bank_mutations(self):
        mutations=[(0,"registers","pc",0x080017F2),(0,"registers","r0",0x43580102),
                   (1,"registers","control",3),(2,"registers","lr",0xFFFFFFED),
                   (3,"registers","psp",0x2001BF08),(3,"registers","r12",0)]
        for at,key,field,value in mutations:
            values=snapshots(); values[at][key][field]=value
            with self.subTest(at=at,field=field),self.assertRaises(ValueError): span.validate(PLAN,values)
        for at,key,index in ((1,"frame",6),(2,"frame",4),(3,"svc",23*20+3),(3,"cycles",1),(1,"priorities",0)):
            values=snapshots(); values[at][key][index]^=1
            with self.subTest(at=at,key=key,index=index),self.assertRaises(ValueError): span.validate(PLAN,values)

    def test_independent_maximum_update_and_preservation(self):
        if not span.tail.has_observer(PLAN):
            return
        for warm in (False, True):
            values = snapshots(warm)
            span.validate(PLAN, values)
            for site, packed in ((1, 0), (2, 0), (2, 65535 << 16), (2, 65000 << 16),
                                 (2, (2000 << 16) | 256), (3, 0)):
                changed = deepcopy(values)
                changed[site]["window"][7] = packed
                with self.subTest(warm=warm,site=site,packed=packed), self.assertRaises(ValueError):
                    span.validate(PLAN, changed)
        values = snapshots()
        values[1]["registers"]["msp"] += 8
        values[1]["registers"]["sp"] += 8
        with self.assertRaises(ValueError): span.validate(PLAN, values)

    def test_private_frame_sites_do_not_mutate_archived_contract(self):
        original = dict(span.frames.SITES)
        contract = span.frame_contract(PLAN)
        self.assertEqual(span.frames.SITES, original)
        if span.tail.has_observer(PLAN):
            self.assertEqual(contract.SITES, dict([tuple(PLAN["thread_sites"])]))
            self.assertEqual(contract.returned.__code__, span.frames.returned.__code__)
            values = snapshots()
            values[0]["registers"]["pc"] = span.BEFORE
            with self.assertRaises(ValueError): span.validate(PLAN, values)

    def test_native_jim_without_interface_or_target(self):
        self.assertEqual(sha(TOOL.read_bytes()),old_model.TOOL_SHA)
        for index,options in enumerate(({},dict(timeout=4),dict(failure=12,after=1))):
            folder=RUN / self._testMethodName / str(index); folder.mkdir(parents=True)
            script="noinit\ngdb_port disabled\ntelnet_port disabled\ntcl_port disabled\n"+target_init(snapshots(True,True),**options)
            script+=tx.transaction_script(PLAN,TOKEN,folder / "svc-tail.owned")
            script+="\nputs NATIVE_BEGIN\nputs $st_output\nputs NATIVE_END\nshutdown\n"
            config=folder / "synthetic-only.tcl"; config.write_text(script,encoding="ascii")
            process=subprocess.run([str(TOOL),"-f",str(config)],capture_output=True,timeout=15,creationflags=subprocess.CREATE_NO_WINDOW)
            (folder / "stdout.log").write_bytes(process.stdout); (folder / "stderr.log").write_bytes(process.stderr)
            text=(process.stdout+b"\n"+process.stderr).decode("ascii").replace("\r\n","\n")
            self.assertEqual(process.returncode,0,text)
            framed=text.split("NATIVE_BEGIN\n",1)[1].split("NATIVE_END",1)[0]
            if not options: tx.parse(framed,PLAN,TOKEN)
            else:
                self.assertIn("SVC_TAIL_STATUS=failed",framed)
                with self.assertRaises(ValueError): tx.parse(framed,PLAN,TOKEN)


def main():
    global RUN,PLAN,TOOL
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build-meta",type=Path,required=True)
    parser.add_argument("--openocd",type=Path,required=True)
    args=parser.parse_args(); TOOL=args.openocd.resolve()
    RUN=ROOT / "runs/svc-span-tests" / (datetime.now().strftime("%Y%m%d-%H%M%S-")+uuid4().hex[:6])
    RUN.mkdir(parents=True)
    output=io.StringIO()
    record=dict(status="incomplete",hardware_access=False,synthetic_only=True,new_CPU_executions=0,
                timing_performance_accepted=False,complete_goal=False)
    try:
        PLAN=span.prepare(args.build_meta.resolve(),ROOT)
        (RUN / "plan.json").write_text(json.dumps(PLAN,indent=2),encoding="utf-8")
        paths={Path(__file__),ROOT / span.FRAME_PATH,ROOT / "scripts/test/fixtures/svc_tail_target.tcl"}
        paths.update(Path(m.__file__) for m in tuple(sys.modules.values()) if getattr(m,"__file__",None)
                     and Path(m.__file__).resolve().is_relative_to(ROOT / "scripts") and Path(m.__file__).suffix==".py")
        for path in paths:
            dest=RUN / "inputs" / path.resolve().relative_to(ROOT); dest.parent.mkdir(parents=True,exist_ok=True); dest.write_bytes(path.read_bytes())
        (RUN / "inputs.json").write_text(json.dumps({p.resolve().relative_to(ROOT).as_posix():sha(p.read_bytes()) for p in paths},indent=2),encoding="utf-8")
        result=unittest.TextTestRunner(stream=output,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        record.update(status="passed" if result.wasSuccessful() else "failed",tests=result.testsRun,
                      failures=len(result.failures),errors=len(result.errors))
    except Exception as error: record.update(status="failed",error=str(error))
    (RUN / "tests.log").write_text(output.getvalue(),encoding="utf-8")
    record["finished_utc"]=datetime.now(timezone.utc).isoformat()
    (RUN / "result.json").write_text(json.dumps(record,indent=2),encoding="utf-8")
    print(output.getvalue()); print(json.dumps(record,indent=2)); print("Artifacts:",RUN)
    return int(record["status"]!="passed")


if __name__=="__main__": raise SystemExit(main())
