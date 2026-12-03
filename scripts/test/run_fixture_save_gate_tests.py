"""Offline construction checks for native MPU fixtures and retained ContextProbe."""
import argparse
from datetime import datetime
import io
import json
from pathlib import Path
import sys
import unittest
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import app_isolation_image as app
import context_save_gate as gate
import startup_probe_image as startup
import uart_deadline_probe_image as uart
import timing_hil as common
from timing_calibration_image import sha
from elftools.elf.elffile import ELFFile


def inspect(data,family,variant):
    if family=='startup': return startup.audit(data,variant)
    if family=='uart': return uart.audit(data,variant)
    return app.audit(data,variant,reference=family=='reference')


def identity(data):
    return list(__import__('struct').unpack('<8I',ELFFile(io.BytesIO(data)).get_section_by_name('.cortexos.identity').data()))


class Tests(unittest.TestCase):
    rows,baseline = [],None

    def test_actual_four_families_both_profiles_bind_production_gate(self):
        self.assertEqual({(r['family'],r['profile']) for r in self.rows},
            {(f,p) for f in ('startup','uart','reference','legacy') for p in ('debug','release')})
        self.assertEqual(len(self.rows),8)
        for r in self.rows:
            data = (ROOT/'runs/build'/r['directory']/'CortexOS.elf').read_bytes()
            result = inspect(data,r['family'],identity(data)[5])
            self.assertEqual(json.loads(json.dumps(result)),r['inspection'])
            actual = result['save_gate']
            self.assertTrue(actual['production_pre_save_gate'])
            self.assertLess(actual['gate_call'],actual['save_start'])
            self.assertEqual(actual['scratch_bytes'],56)

    def test_old_real_elfs_without_define_are_refused_not_silently_compatible(self):
        for r in self.baseline['old_images']:
            data = (ROOT/r['elf']).read_bytes()
            self.assertEqual(sha(data),r['sha256'])
            with self.subTest(family=r['family']),self.assertRaisesRegex(ValueError,'gate|validate_outgoing'):
                inspect(data,r['family'],identity(data)[5])

    def test_compiled_mask_call_classification_and_rebase_mutations_are_refused(self):
        from capstone import Cs,CS_ARCH_ARM,CS_MODE_THUMB,CS_MODE_MCLASS
        for r in self.rows:
            data = (ROOT/'runs/build'/r['directory']/'CortexOS.elf').read_bytes()
            elf = ELFFile(io.BytesIO(data))
            symbol = next(s for s in elf.get_section_by_name('.symtab').iter_symbols() if s.name=='PendSV')
            start = symbol['st_value']&~1
            code = list(Cs(CS_ARCH_ARM,CS_MODE_THUMB|CS_MODE_MCLASS).disasm(app.bytes_at(elf,start,symbol['st_size'],execute=True),start))
            for index in (9,11,12,19):
                i = code[index];raw = bytearray(data)
                segments = [s for s in elf.iter_segments() if s['p_type']=='PT_LOAD' and s['p_paddr']<=i.address<s['p_paddr']+s['p_filesz']]
                self.assertEqual(len(segments),1)
                at = segments[0]['p_offset']+i.address-segments[0]['p_paddr']
                raw[at:at+i.size] = b'\x00\xbf'*(i.size//2)
                with self.subTest(family=r['family'],index=index),self.assertRaises(ValueError):
                    gate.audit(bytes(raw),fault_entry='__cortexos_memory_fault')
            with self.assertRaises(ValueError): gate.audit(data,fault_entry='HardFault')
            with self.assertRaises(ValueError): gate.audit(data)

    def test_retained_context_default_binding_is_unchanged_without_repeating_hardware(self):
        prior = ROOT/'runs/mpu-native-boundary/20261103-v1'
        for r in json.loads((prior/'physical-v2-result.json').read_text(encoding='utf-8-sig'))['samples']:
            folder = ROOT/r['directory']
            plan = json.loads((folder/'plan.json').read_text(encoding='utf-8-sig'))
            data = (folder/'CortexOS.elf').read_bytes()
            self.assertEqual(sha(data),r['firmware_sha256'])
            self.assertEqual(gate.audit(data),plan['inspection']['save_gate'])
            with self.assertRaises(ValueError): gate.audit(data,fault_entry='__cortexos_memory_fault')

    def test_ordinary_candidate_inputs_are_unchanged_and_none_consume_fixture_builds(self):
        prior = ROOT/'runs/mpu-native-boundary/20261103-v1'
        forbidden = {'tests/fixtures/'+f+'/build.rs' for f in ('app_isolation_probe','startup_probe','uart_deadline_probe')}
        for r in json.loads((prior/'compiled-paths.json').read_text(encoding='utf-8-sig'))['ordinary_and_timing']:
            path = ROOT/r['path']
            self.assertEqual(path.read_bytes(),(ROOT/r['previous_path']).read_bytes())
            for source in json.loads((path.parent/'source_hashes.json').read_text(encoding='utf-8-sig')):
                name = source['path'].replace('\\','/')
                self.assertNotIn(name,forbidden)
                self.assertEqual(sha((ROOT/name).read_bytes()),source['sha256'],name)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--build-matrix',type=Path,required=True)
    parser.add_argument('--baseline',type=Path,required=True)
    args = parser.parse_args()
    run = ROOT/'runs/fixture-save-gate-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    inputs,error,result = {},None,None
    try:
        Tests.rows = json.loads(args.build_matrix.read_text(encoding='utf-8-sig'))
        Tests.baseline = json.loads(args.baseline.read_text(encoding='utf-8-sig'))
        for row in Tests.rows:
            folder = ROOT/'runs/build'/row['directory']
            for name in ('build_meta.json','CortexOS.elf','source_hashes.json'):
                path = folder/name;inputs[path.relative_to(ROOT).as_posix()] = sha(path.read_bytes())
        for row in Tests.baseline['old_images']: inputs[row['elf']]=row['sha256']
        for path in (Path(__file__),args.build_matrix.resolve(),args.baseline.resolve()):
            inputs[path.relative_to(ROOT).as_posix()] = sha(path.read_bytes())
        for name in ('scripts/lib/context_save_gate.py','scripts/lib/app_isolation_image.py',
                     'scripts/lib/startup_probe_image.py','scripts/lib/uart_deadline_probe_image.py'):
            inputs[name] = sha((ROOT/name).read_bytes())
        stream = io.StringIO()
        result = unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        (run/'tests.log').write_text(stream.getvalue(),encoding='utf-8');print(stream.getvalue())
        assert result.wasSuccessful()
    except Exception as failure: error = repr(failure)
    common.write_json(run/'result.json',dict(status='passed' if error is None else 'failed',error=error,
        unit_tests=result.testsRun if result else 0,inputs=inputs,hardware_access=False,complete_goal=False))
    print('Artifacts:',run)
    return int(error is not None)


if __name__=='__main__': raise SystemExit(main())
