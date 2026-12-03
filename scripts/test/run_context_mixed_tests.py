"""Actual mixed-context ELF and snapshot refusal checks, without devices."""
import argparse
from copy import deepcopy
from datetime import datetime
import io
import json
from pathlib import Path
import sys
import unittest
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts/lib'))
sys.path.insert(0, str(ROOT / 'scripts/test'))
import context_probe_image as image
import context_probe as observe
import run_context_probe_tests as fixtures
import timing_hil as common
from elftools.elf.elffile import ELFFile


def patched(data, address, raw):
    elf = ELFFile(io.BytesIO(data))
    sections = [s for s in elf.iter_sections() if s['sh_type'] != 'SHT_NOBITS'
                and s['sh_addr'] <= address and address + len(raw) <= s['sh_addr'] + s['sh_size']]
    assert len(sections) == 1
    offset = sections[0]['sh_offset'] + address - sections[0]['sh_addr']
    result = bytearray(data)
    result[offset:offset+len(raw)] = raw
    return bytes(result)


class Tests(unittest.TestCase):
    plans, images = [], []
    bank_refusals = 0
    counter_refusals = 0
    image_refusals = 0

    def test_actual_two_profile_descriptor_and_fixed_reads(self):
        self.assertEqual({p['profile'] for p in self.plans}, {'debug', 'release'})
        for plan in self.plans:
            self.assertEqual(plan['fixture_protocol'], 'f411-fp-context-mixed-v2')
            sizes = {name: words for name, _, words in observe.spans(plan)}
            self.assertEqual((sizes['mixed'], sizes['mixed_stack']), (53, 512))
            result = observe.validate(fixtures.snapshot(plan), plan)['trusted_mixed']
            self.assertEqual((result['initial_control'], result['restored_control'], result['raw_saves'], result['raw_restores']), (2,6,64,64))

    def test_all_eight_gpr_and_thirty_three_fp_words_are_independently_checked(self):
        for plan in self.plans:
            for index in range(12,53):
                bad = fixtures.snapshot(plan)
                bad['mixed'][index] ^= 1
                with self.subTest(profile=plan['profile'], index=index), self.assertRaises(ValueError):
                    observe.validate(bad, plan)
                type(self).bank_refusals += 1

    def test_no_progress_bad_permissions_frame_types_and_missing_objects_refused(self):
        for plan in self.plans:
            for index in range(12):
                bad = fixtures.snapshot(plan)
                bad['mixed'][index] = 0 if index in (9,10) else bad['mixed'][index] ^ 1
                with self.subTest(profile=plan['profile'], index=index), self.assertRaises(ValueError):
                    observe.validate(bad, plan)
                type(self).counter_refusals += 1
            for name in ('mixed', 'mixed_stack'):
                bad = fixtures.snapshot(plan)
                del bad[name]
                with self.assertRaises(ValueError): observe.validate(bad, plan)
            bad = fixtures.snapshot(plan)
            bad['proof'][13] = 4
            with self.assertRaises(ValueError): observe.validate(bad, plan)
            bad = fixtures.snapshot(plan)
            bad['trace'][0] = 3
            with self.assertRaises(ValueError): observe.validate(bad, plan)

    def test_mixed_metadata_and_admission_cannot_use_legacy_protocol(self):
        for plan in self.plans:
            self.assertTrue(observe.validate_serial(fixtures.serial(plan), plan)['serial_verified'])
            with self.assertRaises(ValueError): observe.validate_serial(fixtures.serial(plan).replace(b' trusted=1', b''), plan)
            bad = deepcopy(plan)
            bad['fixture_protocol'] = 'f411-fp-context-v1'
            with self.assertRaises(ValueError): observe.validate(fixtures.snapshot(plan), bad)
            for field, value in (('pid',3),('rounds',63),('state_bytes',208),('stack_bytes',4096)):
                bad = deepcopy(plan)
                bad['inspection']['trusted_mixed'][field] = value
                with self.assertRaises(ValueError): observe.validate(fixtures.snapshot(plan), bad)

    def test_register_or_stack_progress_between_snapshots_stops_immediately(self):
        for plan in self.plans:
            for name, at in (('mixed',12), ('mixed_stack',0)):
                original = fixtures.snapshot(plan)
                changed = deepcopy(original)
                changed[name][at] ^= 1
                timer = fixtures.Time()
                reader = fixtures.Reader([fixtures.wire(original,plan), fixtures.wire(changed,plan)],timer)
                with self.assertRaises(ValueError): observe.collect(reader,plan,lambda row:None,timer.clock,timer.sleep)
                self.assertTrue(reader.failed)
                self.assertEqual(len(reader.calls),2)

    def test_actual_descriptor_banks_and_raw_frame_binding_mutations_refused(self):
        for data, plan in self.images:
            elf = ELFFile(io.BytesIO(data))
            symbols = list(elf.get_section_by_name('.symtab').iter_symbols())
            address = lambda name: next(s['st_value'] & ~1 for s in symbols if s.name == name)
            edits = [(plan['inspection']['descriptor_address'] + 26*4, b'\0'*4),
                     (plan['inspection']['descriptor_address'] + 26*4, (0x20018000).to_bytes(4,'little')),
                     (address('__mixed_gpr_bank')+28, b'\0'*4),
                     (address('__mixed_fp_bank')+128, b'\0'*4)]
            for at, raw in edits:
                with self.subTest(profile=plan['profile'], address=at), self.assertRaises(ValueError):
                    image.audit(patched(data,at,raw),1)
                type(self).image_refusals += 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--build-matrix',type=Path,required=True)
    args = parser.parse_args()
    folder = ROOT / 'runs/context-mixed-tests' / (datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    folder.mkdir(parents=True)
    inputs, error, tested = {}, None, None
    try:
        rows = json.loads(args.build_matrix.read_text(encoding='utf-8-sig'))
        for row in (r for r in rows if r['context_case'] == 'fp-context'):
            path = ROOT / 'runs/build' / row['directory'] / 'build_meta.json'
            plan = image.prepare(path,ROOT)
            assert plan['firmware_sha256'] == row['elf']
            Tests.plans.append(plan)
            Tests.images.append(((path.parent/'CortexOS.elf').read_bytes(),plan))
            inputs.update(plan['inputs'])
        assert len(Tests.plans) == 2
        output = io.StringIO()
        tested = unittest.TextTestRunner(stream=output,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        (folder/'tests.log').write_text(output.getvalue(),encoding='utf-8')
        assert tested.wasSuccessful(), output.getvalue()
        for path in (Path(__file__),args.build_matrix,Path(fixtures.__file__)):
            inputs[path.resolve().relative_to(ROOT).as_posix()] = image.sha(path.read_bytes())
    except Exception as failure:
        error = repr(failure)
    common.write_json(folder/'result.json',dict(status='passed' if error is None else 'failed',error=error,
        unit_tests=tested.testsRun if tested else 0,actual_elfs=len(Tests.plans),bank_refusals=Tests.bank_refusals,
        counter_refusals=Tests.counter_refusals,image_refusals=Tests.image_refusals,inputs=inputs,
        hardware_access=False,complete_goal=False))
    print(json.dumps(dict(error=error,tests=tested.testsRun if tested else 0,bank_refusals=Tests.bank_refusals,
                         counter_refusals=Tests.counter_refusals,image_refusals=Tests.image_refusals)))
    print('Artifacts:',folder)
    return int(error is not None)


if __name__ == '__main__': raise SystemExit(main())
