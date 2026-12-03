"""Actual F411 policy ELFs and transcript/observation refusal controls, no devices."""
import argparse
from copy import deepcopy
from datetime import datetime
import io
import json
from pathlib import Path
import sys
import unittest
from uuid import uuid4

sys.dont_write_bytecode=True
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
sys.path.insert(0,str(ROOT/'scripts/test'))
import context_policy as policy
import context_probe as observe
import context_probe_image as image
import timing_hil as common
import run_context_probe_tests as fp


def transcript():
    raw=[2,0x43584950,1,18,2,1,3,(1<<28)|(1<<26),0]
    originals=[0,0,0,0,0x10,0xF0,0xF0,0xFA050000]+[7<<16]*3+[1<<9]*3+[0,64,64,32,0,64]
    changes=[32,32,32,32,0x30,0xD0,0xD0,0xFA050100,6<<16,5<<16,3<<16,0,0x201,0x202,1<<16,0,320,96,32,320]
    for i,(at,error,before,changed) in enumerate(zip(policy.ADDRESSES,policy.REASONS,originals,changes)):
        raw += [i,at,before,changed,error,before]
    return raw


def snapshot(plan):
    legacy=deepcopy(plan);legacy['inspection']['variant']=1
    value=fp.snapshot(legacy)
    value['proof'][3]=4
    value['policy']=transcript()
    value.update(nvic_enable=[64,64,0],nvic_active=[0,0,0],core_priorities=[0,0x10000000,0xF0F00000],
                 demcr=[0],ccr=[0x200],irq6_priority=[0x200000],irq38_priority=[0])
    return value


class Tests(unittest.TestCase):
    plans=[]
    def test_actual_debug_release_policy_object_is_bound_and_read_as_one_fixed_span(self):
        self.assertEqual(len(self.plans),2)
        for plan in self.plans:
            self.assertEqual(plan['fixture_protocol'],'f411-irq-policy-v1')
            obj=plan['inspection']['runtime']['policy']
            self.assertEqual(obj['bytes'],516)
            self.assertEqual(obj['symbol'],'CONTEXT_POLICY_RESULT')
            value=observe.decode(fp.wire(snapshot(plan),plan),plan)
            result=observe.validate(value,plan)
            self.assertTrue(result['interrupt_policy']['debug_monitor_enable_verified'])
            self.assertFalse(result['interrupt_policy']['actual_nested_irq_verified'])
            request=observe.command(plan)
            self.assertIn(f"read_memory 0x{obj['address']:08x} 32 129",request)

    def test_every_transcript_word_rejects_a_changed_stimulus_reason_or_restore(self):
        raw=transcript();policy.validate(raw)
        for i in range(len(raw)):
            bad=list(raw);bad[i]^=1
            with self.subTest(word=i),self.assertRaises(ValueError):policy.validate(bad)
        for malformed in (raw[:-1],raw+[0],tuple(raw),[True]+raw[1:]):
            with self.assertRaises(ValueError):policy.validate(malformed)

    def test_debug_monitor_cannot_be_declared_supported_without_real_mutation(self):
        bad=transcript()
        bad[9+14*6+3]=0
        with self.assertRaises(ValueError):policy.validate(bad)
        bad=transcript();bad[9+14*6+4]=1
        with self.assertRaises(ValueError):policy.validate(bad)
        bad=transcript();bad[9+14*6+5]=1<<16
        with self.assertRaises(ValueError):policy.validate(bad)

    def test_policy_case_keeps_full_fp_and_real_core_stop_requirements(self):
        for plan in self.plans:
            good=snapshot(plan)
            for name in ('policy','proof','record','tick','trace'):
                bad=deepcopy(good);bad[name][0]^=1
                with self.subTest(field=name),self.assertRaises(ValueError):observe.validate(bad,plan)
            for name,at,bit in (('nvic_enable',2,1),('nvic_active',0,1),('core_priorities',0,0x20),
                                ('demcr',0,1<<16),('ccr',0,1<<9),('irq6_priority',0,1<<21),('irq38_priority',0,1<<20)):
                bad=deepcopy(good);bad[name][at]^=bit
                with self.subTest(field=name),self.assertRaises(ValueError):observe.validate(bad,plan)
            for role in range(2):
                bad=deepcopy(good)
                bad['state'+str(role)][34]^=1
                bad['proof'][1+48+role*66+34]^=1
                with self.assertRaises(ValueError):observe.validate(bad,plan)
            timer=fp.Time();reader=fp.Reader([fp.wire(good,plan)]*3,timer)
            result=observe.collect(reader,plan,lambda row:None,timer.clock,timer.sleep)
            self.assertGreaterEqual(result['conservative_pc_span_ns'],10_000_000_000)

    def test_transcript_progress_or_missing_stimulus_stops_without_retry(self):
        for plan in self.plans:
            good=snapshot(plan);bad=deepcopy(good);bad['policy'][9+19*6+4]=1
            timer=fp.Time();reader=fp.Reader([fp.wire(good,plan),fp.wire(bad,plan)],timer)
            with self.assertRaises(ValueError):observe.collect(reader,plan,lambda row:None,timer.clock,timer.sleep)
            self.assertTrue(reader.failed);self.assertEqual(len(reader.calls),2)
            legacy=deepcopy(plan);legacy['inspection']['variant']=1
            raw=fp.serial(legacy).replace(b'variant=1',b'variant=4')
            self.assertTrue(observe.validate_serial(raw,plan)['serial_verified'])
            with self.assertRaises(ValueError):observe.validate_serial(raw.replace(b'variant=4',b'variant=1'),plan)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--build-matrix',type=Path,required=True)
    args=parser.parse_args()
    run=ROOT/'runs/context-policy-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    inputs,error={},None
    try:
        rows=json.loads(args.build_matrix.read_text(encoding='utf-8-sig'))
        selected=[r for r in rows if r['mode']=='context-probe' and r['context_case']=='irq-policy']
        assert {r['profile'] for r in selected}=={'debug','release'} and len(selected)==2
        for row in selected:
            meta=ROOT/'runs/build'/row['directory']/'build_meta.json'
            plan=image.prepare(meta,ROOT);assert plan['firmware_sha256']==row['elf']
            Tests.plans.append(plan);inputs.update(plan['inputs'])
        stream=io.StringIO()
        result=unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        (run/'tests.log').write_text(stream.getvalue(),encoding='utf-8');print(stream.getvalue())
        assert result.wasSuccessful()
        for p in (Path(__file__),ROOT/'scripts/lib/context_policy.py',args.build_matrix,Path(fp.__file__)):
            inputs[p.resolve().relative_to(ROOT).as_posix()]=image.sha(p.read_bytes())
    except Exception as failure:error=repr(failure)
    finally:
        common.write_json(run/'result.json',dict(status='passed' if error is None else 'failed',error=error,
            actual_elfs=len(Tests.plans),unit_tests=5,inputs=inputs,hardware_access=False,physical_policy_accepted=False,complete_goal=False))
        print(json.dumps(dict(error=error,actual_elfs=len(Tests.plans))));print('Artifacts:',run)
    return 1 if error else 0


if __name__=='__main__':raise SystemExit(main())
