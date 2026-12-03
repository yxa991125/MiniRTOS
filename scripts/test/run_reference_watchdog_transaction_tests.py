"""Copied-data and owned Tcl transaction tests, with no hardware interface."""
from copy import deepcopy
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import struct
import subprocess
import sys
import tkinter
import unittest
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'scripts/lib'))
import reference_watchdog as w
import reference_watchdog_capture as c
import reference_watchdog_transaction as t

RUN = ROOT/'runs/reference-watchdog-transaction-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
BUILD = ROOT/'runs/build/20261103_183708_d6db81_f411-nucleo_release_protected-reference'
TOOL = Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe')
TOKEN = '1'*32
FIXTURE = ROOT/'scripts/test/fixtures/reference_watchdog_target.tcl'


def snapshot(case, elf_sha256=w.ELF_SHA256):
    plan = c.plan(case, elf_sha256)
    site = plan['stimulus']['site']
    psp = site['stack_end']-256
    registers = dict(pc=site['pc'], msp=0x20020000, psp=psp, sp=psp, control=3,
        xpsr=0x61000000, basepri=0, primask=0, faultmask=0,
        r0=w.CLOCK_SLEEP, r1=w.CLOCK_HANDLE, r2=psp+site['request_offset'], r3=4)
    raw = bytearray(1060)
    for pid in range(8):
        at = 4+132*pid
        struct.pack_into('<I',raw,at+8,2 if pid>=5 else int(pid>0))
        if pid >= 5: continue
        fields = dict(pid=pid, sp=0x2001ff00, state=3, has_timeout=0,
            in_ready_queue=0,in_timeout_queue=0,stack_start=0,stack_end=0,
            runtime_ticks=100,heartbeat_registered=0,heartbeat_timeout_ticks=0,heartbeat_last_seen_tick=0)
        if pid:
            arena,size,stack,stack_size = c.DOMAINS[pid-1]
            struct.pack_into('<5I',raw,at+12,arena,size,stack,stack_size,0)
            fields.update(sp=stack+stack_size-72, stack_start=stack+32, stack_end=stack+stack_size,
                          heartbeat_registered=1,heartbeat_timeout_ticks=1000,heartbeat_last_seen_tick=99900)
        if pid == site['pid']: fields['state'] = 1
        for name,(offset,width) in c.FIELDS.items(): raw[at+offset:at+offset+width] = fields[name].to_bytes(width,'little')
    result = {name:[0]*count for name,(_,_,count) in c.READS.items()}
    result.update(tasks=list(struct.unpack('<265I',raw)),registers=list(registers.values()),
        current_pid=[site['pid']], ticks=[100000],feeds=[42],watchdog_enabled=[1],mpu_type=[8<<8],
        mpu_ctrl=[5],mpu_rnr=[2],cpacr=[5<<20],fpccr=[1<<31],dhcsr=[0x20001],dfsr=[2],freeze=[0x1800],request=[site['original_ms']])
    arena,size,stack,_ = c.DOMAINS[site['pid']-1]
    result['mpu'] = [0x08000000,0x06080025,arena|1,0x13080000|((size.bit_length()-2)<<1)|1,stack|2,0x10000009]
    result['mpu'] += [n for bank in range(3,8) for n in (bank,0)]
    return plan,result


def native_init(folder,plan,snap,*,fail=0,after=0,blocked=0,fpb=608,timeout=0,torn=0,resume_error=0):
    memory = {}
    for name,(address,width,count) in c.READS.items():
        for index,value in enumerate(snap[name]): memory[address+index*(width//8)] = value
    memory.update({0xe0002000:fpb,0xe000edf0:1,0xe0042008:0,0xe000ed30:0})
    address = snap['registers'][11]
    memory[address] = snap['request'][0]
    names = ['xPSR' if n=='xpsr' else n for n in w.REGISTERS]
    init = 'array set sim_mem {'+' '.join('%d %d'%p for p in memory.items())+'}\n'
    init += 'array set sim_regs {'+' '.join('%s %d'%p for p in zip(names,snap['registers']))+'}\n'
    init += 'array set sim_reads {}\nset sim_mpu {'+' '.join(map(str,snap['mpu']))+'}\n'
    init += 'set sim_owner {%s}\nset sim_request %d\n' % ((folder/'watchdog.owned').as_posix(),address)
    init += 'set sim_comparators {0 0 0 0 0 0}\nset sim_edits {}\n'
    for name,value in dict(writes=0,failure=fail,failed=0,after=after,block_cleanup=blocked,
            initial_fpb=fpb,timeout=timeout,torn=torn,resume_error=resume_error).items():
        init += 'set sim_%s %d\n'%(name,value)
    return init+FIXTURE.read_text(encoding='ascii')+'\n'


class Tests(unittest.TestCase):
    def target(self,case='member-heartbeat-loss',**options):
        folder = RUN/self._testMethodName/uuid4().hex[:6]
        folder.mkdir(parents=True)
        plan,snap = snapshot(case)
        interp = tkinter.Tcl()
        init = native_init(folder,plan,snap,**options)
        (folder/'fixture-init.tcl').write_text(init,encoding='ascii')
        interp.eval(init)
        return folder,plan,snap,interp

    def execute(self,target):
        folder,plan,_,interp = target
        script = t.transaction_script(plan,TOKEN,folder/'watchdog.owned')
        (folder/'transaction.tcl').write_text(script,encoding='ascii')
        text = interp.eval(script)
        (folder/'transaction.txt').write_text(text,encoding='ascii')
        return text

    def restored(self,target):
        _,_,_,interp = target
        self.assertEqual(int(interp.eval('set sim_mem(3758366728)')),0)
        self.assertEqual(int(interp.eval('set sim_mem(3758157296)')) & (1<<17),0)
        self.assertEqual(interp.eval('set sim_comparators'),'0 0 0 0 0 0')
        self.assertEqual(interp.eval('set sim_mem(3758104576)'),interp.eval('set sim_initial_fpb'))

    def test_exact_native_tcb_dwarf_and_both_sites(self):
        data = (BUILD/'CortexOS.elf').read_bytes()
        for case in w.SITES: self.assertEqual(c.geometry(data,case),c.plan(case))

    def test_both_snapshots_validate_without_mutation(self):
        for case in w.SITES:
            plan,snap = snapshot(case)
            before = deepcopy(snap)
            result = c.validate(plan,snap,deepcopy(snap))
            self.assertEqual(result['edit']['bytes'],4)
            self.assertEqual(snap,before)

    def test_actual_tcb_mpu_mode_and_borrow_refusals(self):
        plan,snap = snapshot('member-heartbeat-loss')
        variants = []
        for name in c.READS:
            if name in ('ticks','feeds'): continue
            bad = deepcopy(snap);bad[name][0] ^= (1 << 20) if name == 'cpacr' else 1;variants.append(bad)
        for index in range(16):
            bad=deepcopy(snap);bad['mpu'][index]^=1;variants.append(bad)
        for bad in variants:
            with self.subTest(name=bad),self.assertRaises(ValueError): c.validate(plan,bad,deepcopy(bad))

    def test_torn_or_malformed_copies(self):
        plan,snap = snapshot('member-heartbeat-loss')
        for name in snap:
            bad=deepcopy(snap);del bad[name]
            with self.subTest(name=name),self.assertRaises(ValueError): c.validate(plan,bad,deepcopy(bad))
        bad=deepcopy(snap);bad['feeds'][0]+=1
        with self.assertRaises(ValueError):c.validate(plan,snap,bad)

    def test_second_copy_requires_native_types_despite_numeric_equality(self):
        plan,snap=snapshot('member-heartbeat-loss')
        for name in snap:
            for index in range(len(snap[name])):
                bad=deepcopy(snap);bad[name][index]=float(bad[name][index])
                with self.subTest(name=name,index=index),self.assertRaises(ValueError):c.validate(plan,snap,bad)

    def test_real_tcl_both_successful_single_word_transactions(self):
        for case in w.SITES:
            for fpb in (608,609):
                target=self.target(case,fpb=fpb)
                parsed=t.parse(self.execute(target),target[1],TOKEN)
                self.assertTrue(parsed['debugger_transaction_complete'])
                self.restored(target)
                self.assertEqual(target[3].eval('llength $sim_edits'),'1')
                self.assertEqual(int(target[3].eval('set sim_mem($sim_request)')),10000)

    def test_each_write_failure_before_and_after_side_effect_restores(self):
        normal=self.target()
        t.parse(self.execute(normal),normal[1],TOKEN)
        writes=int(normal[3].eval('set sim_writes'))
        for at in range(1,writes+1):
            for after in (0,1):
                target=self.target(fail=at,after=after)
                text=self.execute(target)
                with self.subTest(at=at,after=after):
                    self.assertIn('WD_STATUS=failed',text)
                    self.assertIn('WD_CLEANUP=restored-resumed',text)
                    self.restored(target)
                    self.assertEqual(int(target[3].eval('set sim_mem($sim_request)')),20)

    def test_breakpoint_timeout_has_no_private_edit(self):
        target=self.target(timeout=1)
        text=self.execute(target)
        self.assertIn('WD_STATUS=failed',text)
        self.restored(target)
        self.assertEqual(target[3].eval('llength $sim_edits'),'0')

    def test_torn_data_stops_before_private_edit(self):
        target=self.target(torn=1)
        self.assertIn('WD_STATUS=failed',self.execute(target))
        self.restored(target)
        self.assertEqual(target[3].eval('llength $sim_edits'),'0')

    def test_tcl_and_python_refuse_actual_metadata_mutations(self):
        plan,snap=snapshot('member-heartbeat-loss')
        cases=[]
        for pid,offset,value in ((2,8,0),(2,12,0x2001a000),(2,28,1),
                (2,100,0x2001c800),(2,128,98999),(4,120,0),(5,8,0),(2,42,0)):
            bad=deepcopy(snap)
            at=4+132*pid+offset;index=at//4
            width=1 if offset in (42,120) else 4
            shift=8*(at%4);mask=((1<<(8*width))-1)<<shift
            bad['tasks'][index]=(bad['tasks'][index]&~mask)|(value<<shift)
            cases.append(('tasks',index,bad['tasks'][index],bad))
        for name,value in (('borrow_health',1),('borrow_tx',0xffffffff),('current_pid',4),('watchdog_enabled',0)):
            bad=deepcopy(snap);bad[name][0]=value;cases.append((name,0,value,bad))
        for name,index,value,bad in cases:
            with self.subTest(name=name,index=index):
                with self.assertRaises(ValueError):c.validate(plan,bad,deepcopy(bad))
                target=self.target();address,width,_=c.READS[name]
                target[3].eval('set sim_mem(%d) %d'%(address+index*(width//8),value))
                self.assertIn('WD_STATUS=failed',self.execute(target))
                self.restored(target)
                self.assertEqual(target[3].eval('llength $sim_edits'),'0')

    def test_deadline_and_wrap_use_original_heartbeat_rule(self):
        for age in (0,1000,1001):
            plan,snap=snapshot('member-heartbeat-loss')
            at=(4+2*132+128)//4
            snap['tasks'][at]=100000-age
            if age<=1000:c.validate(plan,snap,deepcopy(snap))
            else:
                with self.assertRaises(ValueError):c.validate(plan,snap,deepcopy(snap))
        plan,snap=snapshot('member-heartbeat-loss')
        snap['ticks']=[10]
        for pid in range(1,5):snap['tasks'][(4+pid*132+128)//4]=0xfffffff0
        c.validate(plan,snap,deepcopy(snap))

    def test_preexisting_or_foreign_journals_refuse_without_writes(self):
        for suffix in ('rnr-started','rnr-restored','edit','committed'):
            target=self.target();folder,_,_,interp=target
            (folder/('watchdog.owned.'+suffix)).write_text('foreign\n',encoding='ascii')
            self.assertIn('WD_STATUS=failed',self.execute(target))
            self.assertEqual(interp.eval('set sim_writes'),'0')
        for suffix in ('rnr-started','rnr-restored','edit','committed'):
            target=self.target();folder,plan,_,interp=target
            t.parse(self.execute(target),plan,TOKEN)
            (folder/('watchdog.owned.'+suffix)).write_text('foreign\n',encoding='ascii')
            before=interp.eval('set sim_writes')
            with self.assertRaises(tkinter.TclError):interp.eval(t.cleanup_script(plan,TOKEN,folder/'watchdog.owned'))
            self.assertEqual(interp.eval('set sim_writes'),before)

    def test_external_cleanup_after_link_recovers_held_owned_state(self):
        for at in (4,10,22,24,26):
            target=self.target(fail=at,blocked=1)
            text=self.execute(target)
            self.assertIn('WD_STATUS=failed',text)
            self.assertIn('WD_CLEANUP=unverified-or-not-owned',text)
            folder,plan,_,interp=target
            interp.eval('set sim_block_cleanup 0')
            script=t.cleanup_script(plan,TOKEN,folder/'watchdog.owned')
            (folder/'external-cleanup.tcl').write_text(script,encoding='ascii')
            result=interp.eval(script)
            (folder/'external-cleanup.txt').write_text(result,encoding='ascii')
            self.assertEqual(result,'restored-resumed')
            self.restored(target)
            self.assertEqual(int(interp.eval('set sim_mem($sim_request)')),20)

    def test_foreign_debug_state_refuses_before_any_cleanup_write(self):
        for command in ('set sim_mem(3758366728) 1','set sim_mem(3758104576) 610',
                        'set sim_comparators {0 1 0 0 0 0}'):
            target=self.target();folder,plan,_,interp=target
            t.parse(self.execute(target),plan,TOKEN)
            interp.eval(command)
            before=interp.eval('set sim_writes')
            with self.assertRaises(tkinter.TclError):interp.eval(t.cleanup_script(plan,TOKEN,folder/'watchdog.owned'))
            self.assertEqual(interp.eval('set sim_writes'),before)

    def test_foreign_ram_or_selector_not_overwritten_by_external_cleanup(self):
        for at,command in ((24,'set sim_mem($sim_request) 777'),(4,'set sim_mem(3758157208) 9')):
            target=self.target(fail=at,blocked=1)
            self.assertIn('WD_STATUS=failed',self.execute(target))
            folder,plan,_,interp=target
            interp.eval('set sim_block_cleanup 0')
            interp.eval(command)
            before=interp.eval('set sim_writes')
            with self.assertRaises(tkinter.TclError):interp.eval(t.cleanup_script(plan,TOKEN,folder/'watchdog.owned'))
            self.assertEqual(interp.eval('set sim_writes'),before)

    def test_preexisting_halt_freeze_fault_or_fpb_not_acquired(self):
        for command in ('set sim_mem(3758157296) 131073','set sim_mem(3758366728) 6144',
                'set sim_mem(3758157096) 1','set sim_mem(3758157100) 1',
                'set sim_mem(3758104576) 610','set sim_comparators {0 1 0 0 0 0}'):
            target=self.target()
            target[3].eval(command)
            self.assertIn('WD_STATUS=failed',self.execute(target))
            self.assertEqual(target[3].eval('set sim_writes'),'0')

    def test_foreign_owner_or_debug_state_never_taken_over(self):
        target=self.target()
        t.parse(self.execute(target),target[1],TOKEN)
        folder,plan,_,interp=target
        (folder/'watchdog.owned').write_text('foreign\n',encoding='ascii')
        before=interp.eval('set sim_writes')
        with self.assertRaises(tkinter.TclError):interp.eval(t.cleanup_script(plan,TOKEN,folder/'watchdog.owned'))
        self.assertEqual(interp.eval('set sim_writes'),before)

    def test_resume_link_loss_is_not_success_or_unsafe_ram_rollback(self):
        target=self.target(resume_error=1)
        text=self.execute(target)
        self.assertIn('WD_STATUS=failed',text)
        self.assertIn('WD_CLEANUP=unverified-or-not-owned',text)
        self.restored(target)
        self.assertEqual(int(target[3].eval('set sim_mem($sim_request)')),10000)
        self.assertEqual(target[3].eval('llength $sim_edits'),'1')

    def test_parser_rejects_missing_duplicate_reordered_or_forged_receipts(self):
        target=self.target()
        text=self.execute(target)
        for index in range(len(text.splitlines())):
            lines=text.splitlines();lines.pop(index)
            with self.subTest(index=index),self.assertRaises(ValueError):t.parse('\n'.join(lines),target[1],TOKEN)
        for damaged in (text+text,text.replace('WD_STATUS=ok','WD_STATUS=failed'),
                text.replace('WD_CLEANUP=committed-running','WD_CLEANUP=restored-resumed'),
                text.replace('WD_BEFORE=1','WD_BEFORE=1 1'),
                text.replace('WD_BEFORE=1','WD_BEFORE=4294967296'),
                text.replace('WD_TOKEN='+TOKEN,'WD_TOKEN='+'2'*32)):
            if damaged==text:continue
            with self.assertRaises(ValueError):t.parse(damaged,target[1],TOKEN)
        with self.assertRaises(ValueError):t.parse(text,target[1],'2'*32)

    def test_native_openocd_jim_isolated_without_interface(self):
        self.assertEqual(hashlib.sha256(TOOL.read_bytes()).hexdigest().upper(),
                         '8E0EFE3B28FBFC20D0148A1FDB007838A097B19D208FBC3065EEA0B2700DD17F')
        variants=[(case,0,0) for case in w.SITES]
        variants += [('member-heartbeat-loss',at,after) for at in (4,24) for after in (0,1)]
        for case,failed_at,after in variants:
            folder=RUN/self._testMethodName/(case+'-%d-%d'%(failed_at,after));folder.mkdir(parents=True)
            plan,snap=snapshot(case)
            script='noinit\ngdb_port disabled\ntelnet_port disabled\ntcl_port disabled\n'
            script+=native_init(folder,plan,snap,fail=failed_at,after=after)+t.transaction_script(plan,TOKEN,folder/'watchdog.owned')
            script+='\nputs NATIVE_BEGIN\nputs $wd_output\nputs NATIVE_END\n'
            script+='puts NATIVE_STATE=[list $sim_mem(3758366728) $sim_mem(3758104576) $sim_mem(3758157208) $sim_mem($sim_request)]\nshutdown\n'
            config=folder/'synthetic-only.tcl';config.write_text(script,encoding='ascii')
            args=[str(TOOL),'-f',str(config)]
            (folder/'command.json').write_text(json.dumps(dict(arguments=args,noinit=True,
                interface_configured=False,timeout_seconds=15)),encoding='utf-8')
            result=subprocess.run(args,capture_output=True,timeout=15,creationflags=subprocess.CREATE_NO_WINDOW)
            (folder/'stdout.log').write_bytes(result.stdout);(folder/'stderr.log').write_bytes(result.stderr)
            text=(result.stdout+b'\n'+result.stderr).decode('ascii').replace('\r\n','\n')
            self.assertEqual(result.returncode,0,text)
            frame=text.split('NATIVE_BEGIN\n',1)[1].split('NATIVE_END',1)[0]
            if failed_at:
                self.assertIn('WD_STATUS=failed',frame)
                self.assertIn('WD_CLEANUP=restored-resumed',frame)
                with self.assertRaises(ValueError):t.parse(frame.rstrip('\n'),plan,TOKEN)
            else:t.parse(frame.rstrip('\n'),plan,TOKEN)
            state=list(map(int,text.split('NATIVE_STATE=',1)[1].splitlines()[0].split()))
            self.assertEqual(state,[0,608,2,snap['request'][0] if failed_at else 10000])


def main():
    RUN.mkdir(parents=True)
    paths={Path(__file__).resolve(),FIXTURE,TOOL,BUILD/'CortexOS.elf'}
    for module in tuple(sys.modules.values()):
        source=getattr(module,'__file__',None)
        if source:
            path=Path(source).resolve()
            if path.is_relative_to(ROOT/'scripts') and path.suffix=='.py':paths.add(path)
    inputs={}
    for path in paths:
        key=path.relative_to(ROOT).as_posix() if path.is_relative_to(ROOT) else path.as_posix()
        data=path.read_bytes();inputs[key]=hashlib.sha256(data).hexdigest().upper()
        if path.is_relative_to(ROOT/'scripts'):
            dest=RUN/'inputs'/key;dest.parent.mkdir(parents=True,exist_ok=True);dest.write_bytes(data)
    with (RUN/'tests.log').open('x',encoding='utf-8') as stream:
        result=unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    payload=dict(passed=result.wasSuccessful(),tests=result.testsRun,errors=len(result.errors),
        failures=len(result.failures),inputs=inputs,hardware_access=False,CPU_runs=0,
        synthetic_only=True,hardware_entry_ready=False,watchdog_reset_verified=False,
        complete_goal=False,finished_utc=datetime.now(timezone.utc).isoformat())
    with (RUN/'result.json').open('x',encoding='utf-8') as stream:json.dump(payload,stream,indent=2)
    print(json.dumps({k:v for k,v in payload.items() if k!='inputs'},indent=2));print('Artifacts:',RUN)
    return 0 if result.wasSuccessful() else 1


if __name__=='__main__':raise SystemExit(main())
