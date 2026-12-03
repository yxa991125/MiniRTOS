"""Actual-ELF and synthetic transport tests for SPAN; never opens a device."""
import argparse
from copy import deepcopy
from datetime import datetime
import hashlib
import io
import json
from pathlib import Path
import struct
import sys
import unittest
from unittest import mock
from types import SimpleNamespace
from uuid import uuid4

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import timing_metrics as m
import timing_metrics_image as image
import timing_svc_envelope as span
import run_timing_metrics_tests as retained
import timing_hil as hil
from elftools.elf.elffile import ELFFile

def payloads(plan,value=8300):
    result=retained.pack(plan,retained.fixture(plan))
    result['span']=struct.pack('<I',value)
    return result

class Reader(retained.Reader):
    def __init__(self,plan,clock,**kwargs):
        super().__init__(plan,clock,**kwargs)
        self.payloads['span']=struct.pack('<I',8300)

class Tests(unittest.TestCase):
    def test_actual_binding_has_four_byte_word_without_altering_old_banks(self):
        self.assertEqual(self.plan['svc_envelope']['bytes'],4)
        self.assertEqual(set(self.plan['metrics']),set(image.SIZES))
        self.assertEqual(self.plan['sampling']['measurement_bytes'],4012)
        self.assertFalse(self.plan['hardware_access'])

    def test_result_keeps_original_statistics_and_new_bound_separate(self):
        result=m.evaluate(self.plan,payloads(self.plan))
        extra=result['svc_envelope_observation']
        self.assertEqual(extra['maximum_upper_cycles'],8300)
        self.assertTrue(extra['target_exception_enter_handler_return_included'])
        self.assertTrue(extra['marker_boundary_and_thread_cost_included'])
        self.assertFalse(extra['overhead_subtracted'])
        self.assertFalse(result['timing_performance_accepted'])
        self.assertFalse(extra['physical_calibration_verified'])
        self.assertEqual(result['svc']['classes'][1]['histogram']['maximum'],10)

    def test_pending_invalid_and_reserved_bits_refused(self):
        for bit in range(24,32):
            with self.subTest(bit=bit),self.assertRaises(m.c.Refusal):
                m.evaluate(self.plan,payloads(self.plan,8300|(1<<bit)))

    def test_zero_maximum_refused_if_nonblocking_samples_exist(self):
        with self.assertRaises(m.c.Refusal):m.evaluate(self.plan,payloads(self.plan,0))

    def test_empty_maximum_is_not_claimed_as_a_sample(self):
        result=span.evaluate(bytes(4),0)
        self.assertFalse(result['observed'])
        self.assertIsNone(result['maximum_upper_cycles'])
        self.assertIsNone(result['nominal_envelope_within_100_us'])

    def test_cutoff_can_leave_envelope_sample_without_old_svc_sample(self):
        self.assertEqual(span.evaluate(struct.pack('<I',8400),0)['maximum_upper_cycles'],8400)

    def test_nominal_overrun_is_retained_without_reinterpreting_old_budget(self):
        result=m.evaluate(self.plan,payloads(self.plan,8401))
        self.assertTrue(result['nominal_budgets_within'])
        self.assertFalse(result['svc_envelope_observation']['nominal_envelope_within_100_us'])
        self.assertFalse(result['timing_performance_accepted'])
        self.assertEqual(span.evaluate(struct.pack('<I',span.MAXIMUM),1)['maximum_upper_cycles'],span.MAXIMUM)

    def test_missing_extra_and_bad_length_payloads_refused(self):
        good=payloads(self.plan)
        for data in (b'',b'\x01',bytes(8),bytearray(4)):
            with self.subTest(data=data),self.assertRaises(m.c.Refusal):
                m.evaluate(self.plan,{**good,'span':data})
        with self.assertRaises(m.c.Refusal):m.evaluate(self.plan,{k:v for k,v in good.items() if k!='span'})
        with self.assertRaises(m.c.Refusal):m.evaluate(self.plan,{**good,'other':bytes(4)})

    def test_legacy_mode_stays_four_banks_and_refuses_span_payload(self):
        self.assertNotIn('svc_envelope',self.legacy_plan)
        old=retained.pack(self.legacy_plan,retained.fixture(self.legacy_plan))
        self.assertTrue(m.evaluate(self.legacy_plan,old)['metrics_readout_verified'])
        with self.assertRaises(m.c.Refusal):m.evaluate(self.legacy_plan,{**old,'span':bytes(4)})

    def test_build_flag_and_symbol_must_agree(self):
        for enabled in (False,0,1,None,'true'):
            with self.subTest(enabled=enabled),self.assertRaises(m.c.Refusal):span.bind(self.data,self.plan,enabled)
        with self.assertRaises(m.c.Refusal):span.bind(self.legacy_data,self.legacy_plan,True)
        self.assertIsNone(span.bind(self.legacy_data,self.legacy_plan,False))

    def test_descriptor_addresses_and_fixed_contract_refused(self):
        for address in (0,True,0x20010000,0xffffffff,self.plan['svc_envelope']['address']+1):
            plan=deepcopy(self.plan);plan['svc_envelope']['address']=address
            with self.subTest(address=address),self.assertRaises(m.c.Refusal):image.regions(plan)
        for field,value in [('bytes',8),('protocol','other'),('symbol','CORTEXOS_TIMING_SVC'),('layout',{'kind':'u64','bytes':8})]:
            plan=deepcopy(self.plan);plan['svc_envelope'][field]=value
            with self.subTest(field=field),self.assertRaises(m.c.Refusal):image.regions(plan)

    def test_overlap_with_every_existing_bank_or_clock_object_refused(self):
        for row in list(self.plan['metrics'].values())+list(self.plan['symbols'].values()):
            plan=deepcopy(self.plan);plan['svc_envelope']['address']=row['address']
            with self.subTest(address=row['address']),self.assertRaises(m.c.Refusal):image.regions(plan)

    def test_malformed_elf_is_refused(self):
        for data in (b'',b'not ELF',self.data[:64]):
            with self.assertRaises(m.c.Refusal):span.bind(data,self.plan,True)

    def symbol_change(self,key,value):
        elf=ELFFile(io.BytesIO(self.data));table=elf.get_section_by_name('.symtab')
        index=next(i for i,s in enumerate(table.iter_symbols()) if s.name==span.SYMBOL)
        offsets={'size':(8,4),'address':(4,4),'info':(12,1),'section':(14,2),'name':(0,4)}
        offset,width=offsets[key];data=bytearray(self.data)
        at=table['sh_offset']+index*table['sh_entsize']+offset
        data[at:at+width]=value.to_bytes(width,'little')
        return bytes(data)

    def test_symbol_type_size_and_arena_address_refused(self):
        for key,value in [('size',8),('address',0x20018000),('info',0x12)]:
            with self.subTest(key=key),self.assertRaises(m.c.Refusal):span.bind(self.symbol_change(key,value),self.plan,True)

    def test_readonly_section_refused(self):
        elf=ELFFile(io.BytesIO(self.data))
        index=next(i for i,s in enumerate(elf.iter_sections()) if s.name=='.rodata')
        with self.assertRaises(m.c.Refusal):span.bind(self.symbol_change('section',index),self.plan,True)

    def test_duplicate_symbol_refused(self):
        elf=ELFFile(io.BytesIO(self.data));table=elf.get_section_by_name('.symtab')
        symbol=next(s for s in table.iter_symbols() if s.name==span.SYMBOL)
        other=next(i for i,s in enumerate(table.iter_symbols()) if s.name=='CORTEXOS_TIMING_SOURCE')
        data=bytearray(self.data);at=table['sh_offset']+other*table['sh_entsize']
        data[at:at+4]=symbol['st_name'].to_bytes(4,'little')
        with self.assertRaises(m.c.Refusal):span.bind(bytes(data),self.plan,True)

    def test_actual_dwarf_size_offset_and_scalar_encoding_refused(self):
        elf=ELFFile(io.BytesIO(self.data));dwarf=elf.get_dwarf_info();row=self.plan['svc_envelope']
        envelope=dwarf.get_DIE_from_refaddr(row['type_dies'][2])
        member=next(d for d in envelope.iter_children() if d.tag=='DW_TAG_member')
        word=dwarf.get_DIE_from_refaddr(row['type_dies'][3])
        mutations=[(envelope.attributes['DW_AT_byte_size'],8),
                   (member.attributes['DW_AT_data_member_location'],1),(word.attributes['DW_AT_encoding'],5)]
        for attr,value in mutations:
            width={'DW_FORM_data1':1,'DW_FORM_data2':2,'DW_FORM_data4':4}[attr.form]
            data=bytearray(self.data);at=elf.get_section_by_name('.debug_info')['sh_offset']+attr.offset
            self.assertEqual(int.from_bytes(data[at:at+width],'little'),attr.value)
            data[at:at+width]=value.to_bytes(width,'little')
            with self.subTest(offset=attr.offset),self.assertRaises(m.c.Refusal):span.bind(bytes(data),self.plan,True)

    def test_read_only_transport_uses_one_fixed_span_word(self):
        connection=retained.Connection([b'8300\x1a'])
        reader=m.MetricsReader(connection,self.plan)
        self.assertEqual(reader.read_metric('span'),struct.pack('<I',8300))
        self.assertEqual(connection.sent,[('read_memory 0x%08x 32 1\x1a'%self.plan['svc_envelope']['address']).encode('ascii')])

    def test_partial_span_read_stops_transport_without_retry(self):
        connection=retained.Connection([b'\x1a'])
        reader=m.MetricsReader(connection,self.plan)
        with self.assertRaises(m.c.Refusal):reader.read_metric('span')
        with self.assertRaises(m.c.Refusal):reader.read_metric('span')
        self.assertEqual(len(connection.sent),1)

    def collect(self,reader,clock,events):return m.collect(reader,self.plan,events.append,now=clock.read,sleep=clock.sleep)

    def test_frozen_span_read_twice_inside_existing_clock_bracket(self):
        clock=retained.Clock();reader=Reader(self.plan,clock);events=[]
        result=self.collect(reader,clock,events)
        self.assertEqual(reader.calls,['clock','window','clock','span','svc','mask','ready','span','window','clock'])
        self.assertEqual(result['svc_envelope_observation']['maximum_upper_cycles'],8300)
        self.assertEqual(len([e for e in events if e['event']=='metrics-read' and e['label']=='span']),2)

    def test_changed_frozen_span_refused(self):
        clock=retained.Clock();counts={'span':0}
        def change(n,key,value):
            if key=='span':
                counts['span']+=1
                if counts['span']==2:return struct.pack('<I',8301)
            return value
        with self.assertRaises(m.c.Refusal):self.collect(Reader(self.plan,clock,mutate=change),clock,[])

    def test_span_transport_failure_preserves_error_event(self):
        clock=retained.Clock();events=[]
        with self.assertRaises(OSError):self.collect(Reader(self.plan,clock,failure=4),clock,events)
        self.assertEqual(events[-1]['event'],'metrics-read-error')
        self.assertEqual(events[-1]['label'],'span')

    def failed_reader(self,clock,**kwargs):
        reader=Reader(self.plan,clock,**kwargs)
        raw=retained.fixture(self.plan)
        raw['window']['invalid']['v']['value']=1
        reader.payloads['window']=retained.pack(self.plan,raw)['window']
        reader.payloads['span']=struct.pack('<I',8300|(1<<31))
        return reader

    def test_failure_header_is_carried_without_changing_failure_or_reading_banks(self):
        clock=retained.Clock();reader=self.failed_reader(clock)
        with self.assertRaisesRegex(m.c.Refusal,'timing window marked invalid') as caught:
            self.collect(reader,clock,[])
        self.assertEqual(caught.exception.invalid_window_payload,reader.payloads['window'])
        self.assertEqual(reader.calls,['clock','window'])

    def test_frozen_invalid_snapshot_preserves_all_raw_banks_but_never_passes(self):
        clock=retained.Clock();reader=self.failed_reader(clock);events=[]
        result=m.invalid_window_snapshot(reader,self.plan,reader.payloads['window'],events.append,now=clock.read)
        self.assertEqual(reader.calls,['window','span','svc','mask','ready','span','window'])
        self.assertEqual(result['span_word'],8300|(1<<31))
        self.assertEqual(set(result['payload_hex']),{'window','span','svc','mask','ready'})
        self.assertTrue(result['header_and_span_stable'])
        self.assertFalse(result['timing_performance_accepted'])
        self.assertFalse(result['metrics_readout_verified'])
        self.assertFalse(result['measurement_retry'])
        self.assertEqual(len(events),7)

    def test_diagnostic_refuses_valid_or_active_or_owned_header_before_io(self):
        for field,value in [('phase',2),('invalid',0),('owners',1)]:
            clock=retained.Clock();reader=self.failed_reader(clock)
            raw=retained.fixture(self.plan);raw['window']['invalid']['v']['value']=1
            if field=='owners':raw['window'][field][0]['v']['value']=value
            else:raw['window'][field]['v']['value']=value
            data=retained.pack(self.plan,raw)['window']
            with self.subTest(field=field),self.assertRaises(m.c.Refusal):
                m.invalid_window_snapshot(reader,self.plan,data,lambda e:None,now=clock.read)
            self.assertEqual(reader.calls,[])

    def test_diagnostic_changed_header_or_span_stops_without_retry(self):
        for change_at in (1,6,7):
            clock=retained.Clock()
            def change(n,key,value):
                return bytes([value[0]^1])+value[1:] if n==change_at else value
            reader=self.failed_reader(clock,mutate=change)
            with self.subTest(change_at=change_at),self.assertRaises(m.c.Refusal):
                m.invalid_window_snapshot(reader,self.plan,reader.payloads['window'],lambda e:None,now=clock.read)
            self.assertEqual(len(reader.calls),change_at)

    def test_diagnostic_transport_failure_stops_and_retains_partial_event(self):
        clock=retained.Clock();reader=self.failed_reader(clock,failure=3);events=[]
        with self.assertRaises(OSError):
            m.invalid_window_snapshot(reader,self.plan,reader.payloads['window'],events.append,now=clock.read)
        self.assertEqual(reader.calls,['window','span','svc'])
        self.assertEqual(events[-1]['event'],'invalid-window-read-error')
        self.assertEqual(events[-1]['label'],'svc')

    def test_diagnostic_keeps_existing_snapshot_deadline(self):
        clock=retained.Clock();reader=self.failed_reader(clock,delay=3_000_000_001)
        with self.assertRaisesRegex(m.c.Refusal,'deadline'):
            m.invalid_window_snapshot(reader,self.plan,reader.payloads['window'],lambda e:None,now=clock.read)
        self.assertEqual(len(reader.calls),5)

    def test_backend_stops_worker_before_failed_window_diagnostic(self):
        error=m.c.Refusal('timing window marked invalid');error.invalid_window_payload=b'header'
        calls=[];load=SimpleNamespace(failure=None,close=lambda:calls.append('close'))
        backend=SimpleNamespace(args=SimpleNamespace(metrics_load='normal'),plan=self.plan,
            save_invalid_window=lambda *args:calls.append('diagnostic'))
        with mock.patch.object(hil.metrics_load,'NormalLoad',return_value=load),\
             mock.patch.object(hil.metrics,'collect',side_effect=error):
            with self.assertRaises(m.c.Refusal) as caught:hil.MetricsBackend.capture(backend,object(),lambda e:None,False)
        self.assertIs(caught.exception,error)
        self.assertEqual(calls,['close','diagnostic','close'])
        self.assertEqual(load.failure,'timing window marked invalid')

    def test_unverified_worker_cleanup_prevents_diagnostic(self):
        error=m.c.Refusal('timing window marked invalid');error.invalid_window_payload=b'header'
        load=SimpleNamespace(failure=None,close=mock.Mock(side_effect=OSError('cleanup unverified')))
        backend=SimpleNamespace(args=SimpleNamespace(metrics_load='normal'),plan=self.plan,save_invalid_window=mock.Mock())
        with mock.patch.object(hil.metrics_load,'NormalLoad',return_value=load),\
             mock.patch.object(hil.metrics,'collect',side_effect=error):
            with self.assertRaisesRegex(OSError,'cleanup unverified'):
                hil.MetricsBackend.capture(backend,object(),lambda e:None,False)
        backend.save_invalid_window.assert_not_called()

class HandlerTests(unittest.TestCase):
    def test_empty_is_not_an_observed_span(self):
        row=m.handler_observation(0,0,0)
        self.assertFalse(row['observed']);self.assertIsNone(row['maximum_cycles'])

    def test_immediate_and_registration_are_decoded_independently(self):
        row=m.handler_observation((900<<16)|800,17,3)
        self.assertEqual((row['immediate_maximum_cycles'],row['wait_registration_maximum_cycles']),(800,900))
        self.assertEqual((row['immediate_samples'],row['wait_registration_samples']),(17,3))
        self.assertFalse(row['thread_resume_wait_included'])
        self.assertFalse(row['full_processing_cost_verified'])
        self.assertFalse(row['exception_entry_and_return_included'])

    def test_immediate_only(self):
        self.assertEqual(m.handler_observation(65534,1,0)['maximum_cycles'],65534)

    def test_registration_only(self):
        self.assertEqual(m.handler_observation(65534<<16,0,1)['maximum_cycles'],65534)

    def test_missing_immediate_with_samples(self):
        with self.assertRaises(m.c.Refusal):m.handler_observation(0,1,0)

    def test_missing_registration_with_samples(self):
        with self.assertRaises(m.c.Refusal):m.handler_observation(0,0,1)

    def test_immediate_without_samples(self):
        with self.assertRaises(m.c.Refusal):m.handler_observation(1,0,0)

    def test_registration_without_samples(self):
        with self.assertRaises(m.c.Refusal):m.handler_observation(1<<16,0,0)

    def test_each_capacity_sentinel_is_rejected(self):
        for word in (65535,65535<<16,0xffffffff):
            with self.assertRaises(m.c.Refusal):m.handler_observation(word,1,1)

    def test_non_word_encodings_are_rejected(self):
        for word in (-1,1<<32,True,'800'):
            with self.assertRaises(m.c.Refusal):m.handler_observation(word,1,0)

    def test_wide_histogram_count_does_not_wrap(self):
        self.assertEqual(m.handler_observation(1,1<<36,0)['immediate_samples'],1<<36)

    def test_invalid_histogram_count_encodings_are_rejected(self):
        for count in (-1,1<<64,True,'1'):
            with self.assertRaises(m.c.Refusal):m.handler_observation(1,count,0)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    group=parser.add_mutually_exclusive_group(required=True)
    group.add_argument('--budget-evidence',type=Path)
    group.add_argument('--handler-only',action='store_true')
    args=parser.parse_args()
    run=ROOT/'runs/timing-svc-envelope-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S')+'-'+uuid4().hex[:6])
    run.mkdir(parents=True)
    evidence=json.loads(args.budget_evidence.read_text(encoding='utf-8')) if args.budget_evidence else None
    suite=unittest.TestSuite();files={Path(__file__),Path(m.__file__),Path(image.__file__),Path(span.__file__),Path(retained.__file__)}
    suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(HandlerTests))
    if args.budget_evidence:files.add(args.budget_evidence.resolve())
    plans=[]
    for profile in (() if args.handler_only else ('debug','release')):
        selected=next(p for p in evidence['profiles'] if p['profile']==profile and p['svc_envelope'])
        legacy=next(p for p in evidence['profiles'] if p['profile']==profile and not p['svc_envelope'])
        meta=ROOT/selected['build_meta'];old_meta=ROOT/legacy['build_meta']
        plan=image.prepare(meta,ROOT,args.budget_evidence);old=image.prepare(old_meta,ROOT,args.budget_evidence)
        cls=type('Envelope_'+profile,(Tests,),dict(plan=plan,legacy_plan=old,
            data=(meta.parent/'CortexOS.elf').read_bytes(),legacy_data=(old_meta.parent/'CortexOS.elf').read_bytes()))
        suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(cls));plans.append(plan)
        for p in (plan,old):files.update(ROOT/name for name in p['inputs'])
    output=io.StringIO();tests=unittest.TextTestRunner(stream=output,verbosity=2).run(suite)
    (run/'tests.log').write_text(output.getvalue(),encoding='utf-8');print(output.getvalue())
    sources={}
    for path in sorted(files):
        data=path.read_bytes();name=path.relative_to(ROOT).as_posix();sources[name]=hashlib.sha256(data).hexdigest().upper()
        target=run/'inputs'/name;target.parent.mkdir(parents=True,exist_ok=True);target.write_bytes(data)
    result=dict(passed=tests.wasSuccessful(),tests=tests.testsRun,failures=len(tests.failures),errors=len(tests.errors),
        sources=sources,handler_only=args.handler_only,hardware_access=False,qemu_executions=0,physical_timing_accepted=False)
    (run/'result.json').write_text(json.dumps(result,indent=2),encoding='utf-8')
    print('Artifacts:',run)
    return 0 if tests.wasSuccessful() else 1

if __name__=='__main__':raise SystemExit(main())
