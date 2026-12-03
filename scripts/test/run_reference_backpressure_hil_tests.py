"""Offline native plans, real Tcl cleanup execution, and formal-entry refusal tests."""
import argparse
import copy
from datetime import datetime
import io
import json
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import tkinter
from types import SimpleNamespace
import unittest
from unittest import mock
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'scripts/lib'))
sys.path.insert(0, str(ROOT/'scripts/test'))
import reference_backpressure_hil as h
import reference_backpressure_capture as c
import run_reference_backpressure_tests as fixtures

PLAN = None
ARGS = None
RUN = None
DEBUG_PLAN = None


class Target:
    """Host Tcl command implementations. No process, probe or serial I/O."""
    def __init__(self, plan, failure=None, freeze=0, halted=False, comparator=0):
        self.plan, self.failure, self.failed = plan, failure, False
        self.memory, self.registers = fixtures.fixture(plan)
        self.freeze, self.fpb, self.halted = freeze, 0x260, halted
        self.comparators = [comparator]+[0]*5
        self.calls, self.echoes = [], []
        self.tcl = tkinter.Tcl()
        for name, callback in (('read_memory', self.read), ('get_reg', self.regs), ('mww', self.write),
            ('bp', self.bp), ('rbp', self.rbp), ('wait_halt', self.wait), ('resume', self.resume),
            ('echo', lambda value: self.echoes.append(value) or '')):
            self.tcl.createcommand(name, callback)

    def inject(self, label):
        if self.failure == label and not self.failed:
            self.failed = True
            raise tkinter.TclError('injected '+label)

    def read(self, address, width, count):
        address, width, count = int(address, 0), int(width), int(count)
        self.calls.append(('read', address, count))
        if width != 32:
            raise tkinter.TclError('unexpected read width')
        if address == 0xe0042008:
            return (self.freeze,)
        if address == 0xe0002000:
            return (self.fpb,)
        if 0xe0002008 <= address < 0xe0002020 and address % 4 == 0:
            offset = (address-0xe0002008)//4
            return tuple(self.comparators[offset:offset+count])
        if address == 0xe000edf0:
            return (0x10001 | (0x20000 if self.halted else 0),)
        if address == 0xe000ed30:
            return (2,)
        if address == 0xe000ed04:
            return (self.registers['icsr'],)
        if address == 0xe000ed28 and count == 2:
            return (self.registers['cfsr'], self.registers['hfsr'])
        self.inject('snapshot')
        rows = [row for row in self.plan['spans'] if row['address'] <= address
                and address+4*count <= row['address']+row['bytes']]
        if len(rows) != 1:
            raise tkinter.TclError('out-of-plan read')
        row = rows[0]
        return struct.unpack_from('<%dI' % count, self.memory[row['name']], address-row['address'])

    def regs(self, force, names):
        if force != '-force' or set(self.tcl.splitlist(names)) != set(c.REGISTERS):
            raise tkinter.TclError('unexpected register request')
        return tuple(item for name in c.REGISTERS for item in
            (name, hex(self.registers['xpsr' if name == 'xPSR' else name])))

    def write(self, address, value):
        address, value = int(address, 0), int(value, 0)
        self.calls.append(('write', address, value))
        self.inject('write')
        if address == 0xe0042008:
            self.freeze = value
        elif address == 0xe0002000:
            self.fpb = (self.fpb & ~1) | (value & 1)
        elif 0xe0002008 <= address < 0xe0002020 and address % 4 == 0 and value == 0:
            self.comparators[(address-0xe0002008)//4] = 0
        else:
            raise tkinter.TclError('unapproved write')
        return ''

    def bp(self, address, size, mode):
        pc = int(address, 0)
        if pc != self.plan['trigger']['breakpoint_pc'] or size != '2' or mode != 'hw':
            raise tkinter.TclError('not the fixed hardware breakpoint')
        self.calls.append(('bp', pc))
        self.comparators[0] = (pc & 0x1ffffffc) | 1 | (0x80000000 if pc & 2 else 0x40000000)
        self.fpb |= 1
        self.inject('bp')
        return ''

    def rbp(self, address):
        self.calls.append(('rbp', int(address, 0)))
        self.inject('rbp')
        self.comparators[0] = 0
        return ''

    def wait(self, milliseconds):
        if milliseconds != '10000':
            raise tkinter.TclError('wait deadline changed')
        self.calls.append(('wait',))
        self.inject('wait')
        self.halted = True
        return ''

    def resume(self):
        self.calls.append(('resume',))
        if not self.halted:
            raise tkinter.TclError('target not halted')
        self.halted = False
        return ''

    def execute(self):
        return self.tcl.eval(c.command(self.plan))


class Tests(unittest.TestCase):
    def preparation_fixture(self, label):
        folder = RUN/('preparation-'+label)
        folder.mkdir()
        files = {}
        for name in ('history','live','shared'):
            path = folder/(name+'.dat')
            path.write_bytes(name.encode('ascii'))
            files[name] = path
        plan = copy.deepcopy(PLAN)
        plan['inputs'] = {p.relative_to(ROOT).as_posix():h.common.image.sha(p.read_bytes())
                          for name,p in files.items() if name != 'history'}
        plan['historical_inputs'] = {p.relative_to(ROOT).as_posix():h.common.image.sha(p.read_bytes())
                                     for name,p in files.items() if name != 'live'}
        backend = SimpleNamespace(plan=plan,run=folder,
            pins={str(p):h.common.image.sha(p.read_bytes()) for p in files.values()},
            capture_attempted=False,capture_restored=False)
        class Connection:
            sent = None
            def getpeername(self):return ('127.0.0.1',12345)
            def settimeout(self,value):pass
            def sendall(self,value):self.sent=value
            def recv(self,size):return b'BACKPRESSURE_CLEANUP=restored-resumed\n\x1a'
        connection = Connection()
        return h.Reader(connection,backend),backend,connection,files

    def test_slow_history_verification_is_outside_the_unchanged_gate_window(self):
        reader,backend,connection,files = self.preparation_fixture('slow-history')
        original = h.common.image.sha
        elapsed,calls = [0],[]
        def hashing(raw):
            calls.append(raw)
            elapsed[0] += 6000 if raw == b'history' else 1
            return original(raw)
        with mock.patch.object(h.common.image,'sha',side_effect=hashing):
            reader.prepare()
            self.assertGreaterEqual(elapsed[0],6000)
            started = elapsed[0]
            with mock.patch.object(c,'parse',return_value=({},[],{})):
                reader.capture()
            self.assertLess(elapsed[0]-started,5000)
            self.assertEqual(calls.count(b'history'),1)
            self.assertEqual(calls.count(b'shared'),2)
            reader.verify(complete=True)
            self.assertEqual(calls.count(b'history'),2)
        self.assertIsNotNone(connection.sent)
        limits = h.Load(SimpleNamespace(plan=PLAN)).specification()
        self.assertEqual(limits['burst_deadline_ms'],3000)

    def test_prepared_capture_rejects_live_change_before_any_send(self):
        reader,backend,connection,files = self.preparation_fixture('changed-live')
        reader.prepare()
        files['live'].write_bytes(b'changed')
        with self.assertRaises(ValueError):reader.capture()
        self.assertIsNone(connection.sent)
        self.assertFalse(backend.capture_attempted)

    def test_changed_history_is_rejected_before_final_acceptance(self):
        reader,backend,connection,files = self.preparation_fixture('changed-history')
        reader.prepare()
        files['history'].write_bytes(b'changed')
        with mock.patch.object(c,'parse',return_value=({},[],{})):
            reader.capture()
        with self.assertRaises(ValueError):reader.verify(complete=True)
        self.assertIsNotNone(connection.sent)

    def test_prepared_inventory_plan_and_command_cannot_be_replaced(self):
        for kind in ('inventory','plan','command'):
            reader,backend,connection,files = self.preparation_fixture('changed-'+kind)
            reader.prepare()
            if kind == 'inventory':backend.pins['unexpected']= '0'*64
            elif kind == 'plan':backend.plan['event']['trigger']['breakpoint_pc'] += 4
            else:(backend.run/'capture-command.tcl').write_text('changed',encoding='ascii')
            with self.assertRaises(ValueError):reader.capture()
            self.assertIsNone(connection.sent)

    def test_capture_requires_single_explicit_preparation(self):
        reader,backend,connection,files = self.preparation_fixture('single')
        with self.assertRaises(ValueError):reader.capture()
        self.assertIsNone(connection.sent)
        reader.prepare()
        with self.assertRaises(ValueError):reader.prepare()
        with mock.patch.object(c,'parse',return_value=({},[],{})):
            reader.capture()
        with self.assertRaises(ValueError):reader.capture()

    def test_current_ordinary_plan_and_existing_budget(self):
        self.assertEqual(PLAN['firmware_sha256'], PLAN['event']['elf_sha256'])
        msp, tx = {'release': (4264, 212), 'debug': (7824, 1688)}[PLAN['profile']]
        if PLAN['firmware_sha256'] == '569F04B67AEA644C69D243136AFD3BBD3F4CB1D55368B69D747BF1F978DB5D3C': msp = 7848
        if PLAN['firmware_sha256'] == '3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92': msp = 4304
        self.assertEqual(PLAN['msp_static_bound'], msp)
        self.assertEqual(PLAN['tx_psp_static_bound'], tx)
        self.assertFalse(PLAN['full_resource_accepted'])
        manifests = [read['inputs'] for read in (json.loads(ARGS.resource_budget.read_text(encoding='utf-8-sig')),
                                                json.loads(ARGS.resource_evidence.read_text(encoding='utf-8-sig')))]
        self.assertEqual(PLAN['historical_inputs'],{name:digest.upper() for m in manifests for name,digest in m.items()})

    def test_failed_native_capture_is_content_regression_not_retroactive_acceptance(self):
        directory = ROOT/'runs/mpu-reference-backpressure-hil/20261101-052944-45ef93'
        failed = json.loads((directory/'result.json').read_text())
        self.assertEqual(failed['status'],'failed')
        raw = (directory/'capture-response.bin').read_bytes()
        original = json.loads((directory/'plan.json').read_text())['event']
        result,_,_ = c.parse(raw[:-1].decode('ascii'),original)
        self.assertEqual(result['requested_space'],140)
        self.assertEqual(result['tx_occupied_bytes'],1021)
        self.assertEqual(result['tx_psp_watermark_bytes'],184)
        self.assertFalse(result['hardware_verified'])
        self.assertFalse(result['full_resource_accepted'])

    def test_actual_tcl_transaction_success_and_cleanup(self):
        target = Target(PLAN['event'])
        text = target.execute()
        result, _, _ = c.parse(text, PLAN['event'])
        self.assertTrue(result['snapshot_fields_consistent'])
        self.assertFalse(result['hardware_verified'])
        self.assertEqual((target.freeze, target.fpb, target.halted, target.comparators), (0, 0x260, False, [0]*6))
        self.assertIn(('bp',PLAN['event']['trigger']['breakpoint_pc']), target.calls)
        self.assertIn(('rbp',PLAN['event']['trigger']['breakpoint_pc']), target.calls)
        with (RUN/'simulated-success.txt').open('x',encoding='ascii') as stream:
            stream.write(text)

    def test_actual_tcl_partial_failures_restore_and_resume_without_retry(self):
        for failure in ('write','bp','wait','snapshot'):
            target = Target(PLAN['event'], failure=failure)
            text = target.execute()
            with self.subTest(failure=failure),self.assertRaises(ValueError):c.parse(text,PLAN['event'])
            self.assertIn('BACKPRESSURE_STATUS=failed',text)
            self.assertIn('BACKPRESSURE_CLEANUP=restored-resumed',text)
            self.assertFalse(target.halted)
            self.assertEqual((target.freeze,target.comparators),(0,[0]*6))
            self.assertLessEqual(sum(call[0]=='bp' for call in target.calls),1)
            with (RUN/('simulated-failure-'+failure+'.txt')).open('x',encoding='ascii') as stream:stream.write(text)

    def test_trigger_is_bound_to_image_and_profile_not_an_address_allowlist(self):
        import copy
        for name,change in (
            ('other-pc',lambda p:p['trigger'].__setitem__('breakpoint_pc',p['trigger']['breakpoint_pc']+4)),
            ('other-image',lambda p:p.__setitem__('elf_sha256','0'*64)),
            ('other-profile',lambda p:p.__setitem__('profile','debug' if PLAN['profile']=='release' else 'release')),
            ('bool-pc',lambda p:p['trigger'].__setitem__('breakpoint_pc',True))):
            plan = copy.deepcopy(PLAN['event']);change(plan)
            with self.subTest(name=name),self.assertRaises(ValueError):c.command(plan)

    def test_preexisting_debug_state_is_not_claimed_or_resumed(self):
        for changes in (dict(freeze=0x1800),dict(halted=True),dict(comparator=0x48001235)):
            target = Target(PLAN['event'],**changes)
            text = target.execute()
            self.assertIn('BACKPRESSURE_CLEANUP=unverified',text)
            self.assertFalse(any(call[0] in ('write','bp','resume') for call in target.calls))
            with self.assertRaises(ValueError):c.parse(text,PLAN['event'])

    def test_remove_breakpoint_failure_never_counts_as_acceptance(self):
        target = Target(PLAN['event'],failure='rbp')
        text = target.execute()
        self.assertIn('BACKPRESSURE_CLEANUP=unverified',text)
        with self.assertRaises(ValueError):c.parse(text,PLAN['event'])

    def test_raw_transcript_corruption_and_missing_restore_are_refused(self):
        text = Target(PLAN['event']).execute()
        mutations = [text.replace('BACKPRESSURE_CLEANUP=restored-resumed','BACKPRESSURE_CLEANUP=unverified'),
            text.replace('BACKPRESSURE_STATUS=ok','BACKPRESSURE_STATUS=failed'),
            text+'BACKPRESSURE_STATUS=ok\n',text+'UNEXPECTED=1\n',
            text.replace('BACKPRESSURE_REGISTERS_AFTER=pc '+hex(PLAN['event']['trigger']['breakpoint_pc']),
                         'BACKPRESSURE_REGISTERS_AFTER=pc '+hex(PLAN['event']['trigger']['breakpoint_pc']+2)),
            text.replace('BACKPRESSURE_HALTED_AFTER=00030001','BACKPRESSURE_HALTED_AFTER=00010001'),
            text.replace('BACKPRESSURE_DFSR=00000002','BACKPRESSURE_DFSR=00000000'),
            text.replace('BACKPRESSURE_FPB_ARMED=', 'BACKPRESSURE_UNEXPECTED_ARMED='),
            text.replace('BACKPRESSURE_waits_1_','BACKPRESSURE_waits_2_',1)]
        for i,bad in enumerate(mutations):
            self.assertNotEqual(text,bad)
            with self.subTest(index=i),self.assertRaises(ValueError):c.parse(bad,PLAN['event'])

    def test_sequence_requires_preflight_endpoint_flash_before_owned_capture(self):
        for fail in (None,'preflight','identify','readback','observe'):
            calls = []
            class Fake:
                def __getattr__(self,name):
                    def call():
                        calls.append(name)
                        if name == fail:raise ValueError('stop')
                        return 'ok'
                    return call
            if fail is None:self.assertEqual(h.sequence(Fake(),True,True),'ok')
            else:
                with self.assertRaises(ValueError):h.sequence(Fake(),True,True)
            expected = ['preflight','identify','readback','observe']
            self.assertEqual(calls,expected if fail is None else expected[:expected.index(fail)+1])
        with self.assertRaises(ValueError):h.sequence(Fake(),False,True)

    def test_load_command_preserves_ordinary_image_frozen_pressure_and_deadlines(self):
        backend = SimpleNamespace(args=SimpleNamespace(**vars(ARGS),port='COM6',
            probe='0483:374b:02290191523200213638414B'),run=RUN,root=ROOT,plan=PLAN)
        load = h.Load(backend)
        command = load.command()
        self.assertEqual(command[command.index('-Mode')+1],'protected-reference')
        for flag in ('-NoFlash','-NoReset','-FullHealth','-ReferencePressure'):self.assertIn(flag,command)
        for key,value in (('-DurationSec','60'),('-Baud','115200'),('-PauseMs','100'),
                          ('-StatEvery','1'),('-ReadSliceMs','1800'),('-RetryLimit','0')):
            self.assertEqual(command[command.index(key)+1],value)
        self.assertEqual(load.specification()['burst_deadline_ms'],3000)

    def test_ordinary_load_validator_replays_retained_non_timing_sample(self):
        class Retained(h.Load):
            @property
            def directory(self):return ROOT/'runs/soak/20261101_040328_9339d5'
        historical = json.loads((ROOT/'runs/mpu-reference-resource-hil/20261101-040254-776e14/plan.json').read_text())
        historical['debug_backpressure_stimulus'] = False
        load = Retained(SimpleNamespace(plan=historical))
        result = load.validate()
        self.assertEqual(result['commands'],516)
        self.assertEqual(result['bursts'],129)
        self.assertTrue(result['observed'])
        self.assertFalse(result['timing_performance_accepted'])
        if PLAN['firmware_sha256'] != historical['firmware_sha256']:
            with self.assertRaises(ValueError):Retained(SimpleNamespace(plan=PLAN)).validate()

    def test_actual_backend_preflight_archives_inputs_without_device_access(self):
        folder = RUN/'backend-preflight';folder.mkdir()
        args = SimpleNamespace(**vars(ARGS),port='COM6',probe='0483:374b:02290191523200213638414B',
                               probe_rs=Path(shutil.which('probe-rs')))
        backend = h.Backend(args,folder)
        backend.preflight()
        self.assertFalse(backend.hardware_access)
        self.assertEqual(backend.plan['fixture_protocol'],'reference-backpressure-event-v1')

    def test_second_written_burst_window_is_observed_without_changing_load(self):
        folder = RUN/'window';folder.mkdir()
        class Window(h.Load):
            @property
            def directory(self):return folder
            def check(self):pass
        class Process:
            def poll(self):return None
        load = Window(SimpleNamespace(plan=PLAN));load.process = Process()
        (folder/'pressure_bursts.jsonl').write_text('{}\n',encoding='utf-8')
        rows = [dict(phase=phase,endpoint='app',encoding='base64',text=h.pressure.specification()['burst_base64'])
                for _ in range(2) for phase in ('pressure-tx-attempt','pressure-tx-written')]
        (folder/'serial.jsonl').write_text(''.join(json.dumps(row)+'\n' for row in rows),encoding='utf-8')
        observation = load.wait_for_capture_window()
        self.assertEqual(observation['written_bursts'],2)
        self.assertFalse(observation['workload_delayed'])
        self.assertFalse(observation['wire_drained_proven'])
        with (folder/'serial.jsonl').open('a',encoding='utf-8') as stream:stream.write(json.dumps(rows[0])+'\n')
        with self.assertRaises(ValueError):load.wait_for_capture_window()

    def test_single_capture_transport_and_partial_response_preserve_raw_bytes(self):
        text = Target(PLAN['event']).execute()
        class Connection:
            def __init__(self,raw):self.raw=raw;self.request=None
            def getpeername(self):return ('127.0.0.1',12345)
            def settimeout(self,value):pass
            def sendall(self,value):self.request=value
            def recv(self,size):
                part,self.raw=self.raw[:size],self.raw[size:]
                return part
        for label,raw,passed in (('complete',text.encode()+b'\x1a',True),('partial',text[:100].encode(),False)):
            folder = RUN/('transport-'+label);folder.mkdir()
            backend = SimpleNamespace(plan=PLAN,run=folder,pins={},capture_attempted=False,capture_restored=False)
            connection = Connection(raw);reader = h.Reader(connection,backend)
            reader.prepare()
            if passed:
                value,_,_=reader.capture()
                self.assertTrue(backend.capture_restored)
                self.assertFalse(value['hardware_verified'])
            else:
                with self.assertRaises(ValueError):reader.capture()
            self.assertEqual((folder/'capture-response.bin').read_bytes(),raw)
            self.assertEqual(connection.request,c.command(PLAN['event']).encode()+b'\x1a')
            with self.assertRaises(ValueError):reader.capture()

    def test_emergency_cleanup_only_removes_owned_comparator_and_restores_state(self):
        pc = PLAN['event']['trigger']['breakpoint_pc']
        comparator = (pc & 0x1ffffffc) | 1 | (0x80000000 if pc & 2 else 0x40000000)
        target = Target(PLAN['event'],freeze=0x1800,halted=True,comparator=comparator)
        target.fpb |= 1
        target.tcl.createcommand('shutdown',lambda:'')
        folder = RUN/'cleanup';folder.mkdir()
        (folder/'observer.stdout.log').write_text('BACKPRESSURE_FREEZE_ORIGINAL=00000000\n'
            'BACKPRESSURE_FPB_ORIGINAL=00000260\n',encoding='ascii')
        class Cleanup(h.Backend):
            def invoke(self,name,arguments,timeout):
                self.asserted_command = (name,arguments,timeout)
                script = (self.run/'failure-cleanup.tcl').read_text(encoding='ascii')
                target.tcl.eval(script[script.index('set expected'):])
                return '\n'.join(target.echoes),''
        backend = Cleanup(SimpleNamespace(probe='0483:374b:02290191523200213638414B',
            openocd=Path('not-executed'),openocd_scripts=Path('not-executed')),folder)
        backend.plan = PLAN
        backend.emergency_cleanup()
        self.assertEqual((target.freeze,target.fpb,target.halted,target.comparators),(0,0x260,False,[0]*6))
        self.assertEqual(backend.board_state,'event-failed-cleaned-resumed-no-acceptance')

    def test_emergency_cleanup_already_running_and_unowned_freeze(self):
        pc = PLAN['event']['trigger']['breakpoint_pc']
        comparator = (pc & 0x1ffffffc) | 1 | (0x80000000 if pc & 2 else 0x40000000)
        for label,freeze,accepted in (('running',0x1800,True),('foreign-freeze',1,False)):
            target = Target(PLAN['event'],freeze=freeze,halted=False,comparator=comparator)
            target.fpb |= 1
            target.tcl.createcommand('shutdown',lambda:'')
            folder = RUN/('cleanup-'+label);folder.mkdir()
            (folder/'observer.stderr.log').write_text('BACKPRESSURE_FREEZE_ORIGINAL=00000000\n'
                'BACKPRESSURE_FPB_ORIGINAL=00000260\n',encoding='ascii')
            class Cleanup(h.Backend):
                def invoke(self,name,arguments,timeout):
                    script = (self.run/'failure-cleanup.tcl').read_text(encoding='ascii')
                    target.tcl.eval(script[script.index('set expected'):])
                    return '\n'.join(target.echoes),''
            backend = Cleanup(SimpleNamespace(probe='0483:374b:02290191523200213638414B',
                openocd=Path('not-executed'),openocd_scripts=Path('not-executed')),folder)
            backend.plan = PLAN
            if accepted:
                backend.emergency_cleanup()
                self.assertEqual((target.freeze,target.fpb,target.comparators),(0,0x260,[0]*6))
                self.assertFalse(any(call[0]=='resume' for call in target.calls))
                self.assertEqual(backend.board_state,'event-failed-cleaned-resumed-no-acceptance')
            else:
                with self.assertRaises(tkinter.TclError):backend.emergency_cleanup()
                self.assertFalse(any(call[0] in ('write','resume','bp') for call in target.calls))

    def test_wait_timeout_leaves_running_cpu_without_redundant_resume(self):
        target = Target(PLAN['event'],failure='wait')
        text = target.execute()
        self.assertIn('BACKPRESSURE_STATUS=failed',text)
        self.assertIn('BACKPRESSURE_CLEANUP=restored-resumed',text)
        self.assertFalse(any(call[0]=='resume' for call in target.calls))
        with self.assertRaises(ValueError):c.parse(text,PLAN['event'])

    def test_formal_entry_invalid_combinations_fail_before_tools_or_devices(self):
        command = [str(ARGS.powershell),'-NoProfile','-ExecutionPolicy','Bypass','-File',
            str(ROOT/'scripts/test/run_mpu_hil.ps1'),'-BuildMeta',str(ARGS.build_meta),
            '-Port','COM6','-Probe','0483:374b:02290191523200213638414B','-ConfirmF411','-MotionDisconnected',
            '-ReferenceBackpressureObservation']
        valid_evidence = ['-ResourceBudgetEvidence',str(ARGS.resource_budget),'-ResourceEvidence',str(ARGS.resource_evidence)]
        cases = [[],['-ResourceBudgetEvidence',str(ARGS.resource_budget)],valid_evidence,
                 *[valid_evidence+[flag] for flag in ('-ReferenceResourceObservation','-TimingCalibration',
                    '-StartupProbe','-ContextProbe','-UartDeadlineProbe','-AppIsolationProbe','-ReferenceFaultProbe')]]
        for index,args in enumerate(cases):
            process = subprocess.run(command+args,capture_output=True,timeout=15,
                                     creationflags=subprocess.CREATE_NO_WINDOW)
            with self.subTest(index=index):
                self.assertNotEqual(process.returncode,0)
                self.assertIn(b'ReferenceBackpressureObservation',process.stdout+process.stderr)
            (RUN/('entry-%d.stdout.log'%index)).write_bytes(process.stdout)
            (RUN/('entry-%d.stderr.log'%index)).write_bytes(process.stderr)

    def test_explicit_debug_stimulus_preflight_keeps_profile_guard(self):
        folder = RUN/'explicit-debug-preflight';folder.mkdir()
        args = SimpleNamespace(**vars(ARGS),port='COM6',probe='0483:374b:02290191523200213638414B',
                               probe_rs=Path(shutil.which('probe-rs')),debug_backpressure_stimulus=True)
        if PLAN['profile'] == 'release':
            with self.assertRaisesRegex(ValueError, 'ordinary Debug receipt'):h.prepare(args)
        else:
            capacity = c.prerequisite.rx_capacity((ARGS.build_meta.parent/'CortexOS.elf').read_bytes())
            self.assertEqual(capacity['capacity_bytes'],256)
            with self.assertRaisesRegex(ValueError, 'lossless burst exceeds native RX capacity'):h.prepare(args)

    def test_debug_stimulus_flag_without_resource_mode_is_refused_before_tools(self):
        command = [str(ARGS.powershell),'-NoProfile','-ExecutionPolicy','Bypass','-File',
            str(ROOT/'scripts/test/run_mpu_hil.ps1'),'-BuildMeta',str(ARGS.build_meta),
            '-Port','COM6','-Probe','0483:374b:02290191523200213638414B','-DebugBackpressureStimulus']
        process = subprocess.run(command,capture_output=True,timeout=15,creationflags=subprocess.CREATE_NO_WINDOW)
        self.assertNotEqual(process.returncode,0)
        self.assertIn(b'DebugBackpressureStimulus requires ReferenceBackpressureObservation',process.stdout+process.stderr)


class DebugTests(unittest.TestCase):
    def test_native_debug_identity_trigger_and_original_bounds(self):
        self.assertEqual(DEBUG_PLAN['profile'],'debug')
        sites = {'569F04B67AEA644C69D243136AFD3BBD3F4CB1D55368B69D747BF1F978DB5D3C':0x08023056,
                 'CBEACBC1E6C980FAF5F6D6A500CA3BB375B575C223E8F53F52CBFF09DEF58666':0x08022db0,
                 '41B5901CAFD5737F60537A56B09491F10274E5478DBA034E71F692F9B17B59D2':0x08022dbc,
                 '3273134A6A8E839521DD8AE4449D94A9A0CBA4853F1822AB6800E0DBCCE0DD65':0x08022dbc,
                 'D9A7E8AF1ECE61F555891CB754C600B34269CC034A1D4AFD7A6D58B6311599C9':0x08022dbc,
                 'B50F1EC84D423393E7B044D9832380C8B8B16FB82F412CBDB35BDC7C7E088FD7':0x08022df0,
                 '86B32458DFAA5D0CB92004072D02A98FFA2A967C9B8419EA81506F3403F5FF4B':0x08022df0,
                 '033EAEDDF78CF0F3C78C6DF137E6C45EB022CC506D11FE338B8A02A3F46AF880':0x08023288,
                 '65E128416E2E74D0697BE29AE1B7B70B2E80F800780752A8F202A6A41C94DC15':0x08023294,
                 '886BE69858186D6D15AA348EF1134C1007B808591D04A7585B0FC200364A1906':0x080232cc}
        self.assertEqual(DEBUG_PLAN['event']['trigger']['breakpoint_pc'],sites[DEBUG_PLAN['firmware_sha256']])
        self.assertEqual(DEBUG_PLAN['msp_static_bound'],7848 if DEBUG_PLAN['firmware_sha256'].startswith('569F04B6') else 7824)
        self.assertEqual(DEBUG_PLAN['tx_psp_static_bound'],1688)
        self.assertEqual(DEBUG_PLAN['firmware_sha256'],json.loads(ARGS.debug_build_meta.read_text(encoding='utf-8-sig'))['firmware_sha256'])

    def test_actual_debug_tcl_and_native_layout(self):
        target = Target(DEBUG_PLAN['event'])
        text = target.execute()
        value,_,_ = c.parse(text,DEBUG_PLAN['event'])
        self.assertEqual(value['profile'],'debug')
        self.assertEqual(value['tx_psp_watermark_bytes'],192)
        self.assertFalse(value['hardware_verified'])
        self.assertEqual((target.freeze,target.fpb,target.halted,target.comparators),(0,0x260,False,[0]*6))
        (RUN/'simulated-debug-success.txt').write_text(text,encoding='ascii')

    def test_debug_capture_failure_still_restores_without_retry(self):
        for failure in ('bp','wait','snapshot'):
            target = Target(DEBUG_PLAN['event'],failure=failure)
            text = target.execute()
            with self.subTest(failure=failure),self.assertRaises(ValueError):c.parse(text,DEBUG_PLAN['event'])
            self.assertEqual((target.freeze,target.comparators,target.halted),(0,[0]*6,False))

    def test_cross_profile_evidence_and_release_trigger_are_refused(self):
        args = SimpleNamespace(**vars(ARGS))
        args.build_meta = ARGS.debug_build_meta
        with self.assertRaises(ValueError):h.prepare(args)
        args.build_meta,args.resource_evidence = ARGS.build_meta,ARGS.debug_resource_evidence
        with self.assertRaises(ValueError):h.prepare(args)
        text = Target(DEBUG_PLAN['event']).execute()
        with self.assertRaises(ValueError):c.parse(text,PLAN['event'])

    def test_actual_debug_backend_preflight_has_no_device_access(self):
        folder = RUN/'debug-backend-preflight';folder.mkdir()
        args = SimpleNamespace(**vars(ARGS),port='COM6',probe='0483:374b:02290191523200213638414B',
                               probe_rs=Path(shutil.which('probe-rs')))
        args.build_meta,args.resource_evidence = ARGS.debug_build_meta,ARGS.debug_resource_evidence
        backend = h.Backend(args,folder)
        backend.preflight()
        self.assertFalse(backend.hardware_access)
        self.assertEqual(backend.plan['event']['profile'],'debug')


def main():
    global PLAN, ARGS, RUN, DEBUG_PLAN
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta','resource-budget','resource-evidence','powershell','openocd','openocd-scripts'):
        parser.add_argument('--'+name,type=Path,required=True)
    parser.add_argument('--debug-build-meta',type=Path)
    parser.add_argument('--debug-resource-evidence',type=Path)
    parser.add_argument('--output-dir',type=Path)
    ARGS = parser.parse_args()
    RUN = ROOT/'runs/reference-backpressure-hil-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    if ARGS.output_dir is not None: RUN=ARGS.output_dir.resolve()
    RUN.mkdir(parents=True)
    sources = ('scripts/lib/reference_backpressure.py','scripts/lib/reference_backpressure_event.py',
        'scripts/lib/reference_backpressure_capture.py','scripts/lib/reference_backpressure_hil.py',
        'scripts/test/run_reference_backpressure_tests.py','scripts/test/run_reference_backpressure_hil_tests.py',
        'scripts/test/run_mpu_hil.ps1',
        *('runs/mpu-reference-backpressure-hil/20261101-052944-45ef93/'+name for name in
          ('result.json','plan.json','capture-response.bin')))
    hashes = {}
    for name in sources:
        path = ROOT/name;target = RUN/'source'/name
        target.parent.mkdir(parents=True,exist_ok=True);shutil.copyfile(path,target)
        hashes[name] = h.common.image.sha(path.read_bytes())
    try:
        PLAN = h.prepare(ARGS)
        h.common.write_json(RUN/'plan.json',PLAN)
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(Tests)
        if ARGS.debug_build_meta or ARGS.debug_resource_evidence:
            h.require(ARGS.debug_build_meta is not None and ARGS.debug_resource_evidence is not None,
                      'both explicit Debug inputs required')
            args = SimpleNamespace(**vars(ARGS))
            args.build_meta,args.resource_evidence = ARGS.debug_build_meta,ARGS.debug_resource_evidence
            DEBUG_PLAN = h.prepare(args)
            h.common.write_json(RUN/'debug-plan.json',DEBUG_PLAN)
            suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(DebugTests))
        with (RUN/'stdout.log').open('x',encoding='utf-8') as output:
            result = unittest.TextTestRunner(stream=output,verbosity=2).run(suite)
        summary = dict(passed=result.wasSuccessful(),tests=result.testsRun,failures=len(result.failures),errors=len(result.errors))
    except Exception as error:
        import traceback
        (RUN/'preflight.stderr.log').write_text(traceback.format_exc(),encoding='utf-8')
        summary = dict(passed=False,error=str(error))
    summary.update(inputs=hashes,hardware_access=False,full_resource_accepted=False,complete_goal=False)
    h.common.write_json(RUN/'result.json',summary)
    print(json.dumps(summary,indent=2));print('Artifacts:',RUN)
    return int(not summary['passed'])


if __name__ == '__main__':raise SystemExit(main())
