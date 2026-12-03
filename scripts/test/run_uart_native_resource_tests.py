"""Offline exact-image native UART resource registry and receipt refusals."""
import argparse
import ast
from copy import deepcopy
from datetime import datetime
import hashlib
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import uart_deadline_probe_hil as hil

read = lambda p:json.loads(Path(p).read_text(encoding='utf-8-sig'))
sha = lambda p:hashlib.sha256(Path(p).read_bytes()).hexdigest().upper()


class Tests(unittest.TestCase):
    rows,output,legacy_source = None,None,None

    def test_all_twelve_actual_images_and_exact_receipts_are_admitted_without_transport(self):
        self.assertEqual(len(self.rows),12)
        self.assertEqual(set(r['case'] for r in self.rows),set(hil.image.CASES))
        self.assertEqual(set(hil.NATIVE_RESOURCES),set(r['elf_sha256'] for r in self.rows))
        with patch.object(hil.common.Backend,'identify',side_effect=AssertionError('Device access forbidden')):
            for row in self.rows:
                with self.subTest(case=row['case']):
                    plan = hil.image.prepare(ROOT/row['meta'],ROOT)
                    self.assertEqual(plan['firmware_sha256'],row['elf_sha256'])
                    self.assertEqual(plan['inspection']['case'],row['case'])
                    resource = ROOT/row['resource']
                    self.assertEqual(sha(resource),row['resource_sha256'])
                    inputs = hil.resource_inputs(resource,plan)
                    self.assertEqual(inputs[resource.relative_to(ROOT).as_posix()],row['resource_sha256'])
                    budget = read(resource)
                    self.assertEqual(hil.NATIVE_RESOURCES[row['elf_sha256']],(
                        row['resource_sha256'],budget['conditional_lifecycle_msp_bytes'],row['case'],
                        budget['actor_basic_psp_bytes'],budget['idle_basic_psp_bytes'],budget['blocker_basic_psp_bytes']))

    def test_legacy_registry_and_its_tuple_schema_are_unchanged(self):
        tree = ast.parse(self.legacy_source.read_text(encoding='utf-8-sig'))
        selected = [n for n in tree.body if isinstance(n,ast.Assign) and len(n.targets) == 1
                    and isinstance(n.targets[0],ast.Name) and n.targets[0].id in ('BUDGET_SHA','ELF_SHA','RESOURCES')]
        self.assertEqual([n.targets[0].id for n in selected],['BUDGET_SHA','ELF_SHA','RESOURCES'])
        allowed = (ast.Assign,ast.Name,ast.Store,ast.Load,ast.Constant,ast.Dict,ast.Tuple,ast.List)
        self.assertTrue(all(isinstance(n,allowed) for statement in selected for n in ast.walk(statement)))
        namespace = {'__builtins__':{}}
        exec(compile(ast.Module(body=selected,type_ignores=[]),str(self.legacy_source)+':constant-registry-only','exec'),namespace)
        self.assertEqual(hil.RESOURCES,namespace['RESOURCES'])
        self.assertTrue(all(len(row) == 4 for row in hil.RESOURCES.values()))
        self.assertFalse(set(hil.RESOURCES)&set(hil.NATIVE_RESOURCES))

    def test_wrong_case_profile_identity_and_changed_bytes_are_refused(self):
        for row in self.rows:
            plan = hil.image.prepare(ROOT/row['meta'],ROOT)
            resource = ROOT/row['resource']
            other = next(case for case in hil.image.CASES if case != row['case'])
            for kind in ('case','profile','identity'):
                bad = deepcopy(plan)
                if kind == 'case':
                    bad['inspection']['case'] = other
                elif kind == 'profile':
                    bad['profile'] = 'debug'
                else:
                    bad['firmware_sha256'] = '0'*64
                with self.subTest(case=row['case'],kind=kind),self.assertRaises(ValueError):
                    hil.resource_inputs(resource,bad)
            with tempfile.TemporaryDirectory(dir=self.output) as name:
                bad = Path(name)/'changed.json'
                bad.write_bytes(resource.read_bytes()+b' ')
                with self.assertRaises(ValueError):
                    hil.resource_inputs(bad,plan)

    def test_reviewed_hash_does_not_replace_semantic_bound_and_source_checks(self):
        row = self.rows[0]
        plan = hil.image.prepare(ROOT/row['meta'],ROOT)
        original = read(ROOT/row['resource'])
        mutations = [('status','failed'),('supported_static_msp_verified',1),
            ('conditional_lifecycle_msp_bytes',original['conditional_lifecycle_msp_bytes']-1),
            ('capacity_bytes',16384),('actor_basic_psp_bytes',original['actor_basic_psp_bytes']-1),
            ('idle_basic_psp_bytes',160),('blocker_basic_psp_bytes',original['blocker_basic_psp_bytes']-1),
            ('profile','debug'),('case','other'),('elf_sha256','0'*64)]
        with tempfile.TemporaryDirectory(dir=self.output) as name:
            folder = Path(name)
            for index,(field,value) in enumerate(mutations):
                budget = deepcopy(original)
                budget[field] = value
                candidate = folder/('bad-'+str(index)+'.json')
                candidate.write_text(json.dumps(budget),encoding='utf-8')
                registry = tuple([sha(candidate),*hil.NATIVE_RESOURCES[row['elf_sha256']][1:]])
                with self.subTest(field=field),patch.dict(hil.NATIVE_RESOURCES,{row['elf_sha256']:registry}),self.assertRaises(ValueError):
                    hil.resource_inputs(candidate,plan)
            stale = folder/'stale.bin'
            stale.write_bytes(b'old')
            for label,inputs in (('stale',{stale.relative_to(ROOT).as_posix():'0'*64}),
                                 ('outside',{'../CortexOS-resource-refusal-sentinel':'0'*64})):
                budget = deepcopy(original)
                budget['inputs'].update(inputs)
                candidate = folder/(label+'.json')
                candidate.write_text(json.dumps(budget),encoding='utf-8')
                registry = tuple([sha(candidate),*hil.NATIVE_RESOURCES[row['elf_sha256']][1:]])
                with self.subTest(source=label),patch.dict(hil.NATIVE_RESOURCES,{row['elf_sha256']:registry}),self.assertRaises(ValueError):
                    hil.resource_inputs(candidate,plan)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--matrix-evidence',type=Path,required=True)
    p.add_argument('--legacy-gate-source',type=Path,required=True)
    args = p.parse_args()
    output = ROOT/'runs/uart-native-resource-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    output.mkdir(parents=True)
    error,success,count = None,False,0
    pins = {q.resolve().relative_to(ROOT).as_posix():sha(q) for q in
            (Path(__file__),args.matrix_evidence,args.legacy_gate_source,Path(hil.__file__))}
    try:
        evidence = read(args.matrix_evidence)
        if evidence['status'] != 'twelve-current-release-resource-receipts-ready':
            raise ValueError('complete current native resource matrix required')
        Tests.rows,Tests.output,Tests.legacy_source = evidence['cases'],output,args.legacy_gate_source
        for row in Tests.rows:
            for key in ('meta','resource'):
                pins[row[key]] = sha(ROOT/row[key])
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(Tests)
        count = suite.countTestCases()
        with (output/'unittest.log').open('x',encoding='utf-8') as stream:
            result = unittest.TextTestRunner(stream=stream,verbosity=2).run(suite)
        success = result.wasSuccessful()
    except Exception as failure:
        error = repr(failure)
    finally:
        for name,digest in pins.items():
            if sha(ROOT/name) != digest:
                success,error = False,'Input changed: '+name
        with (output/'result.json').open('x',encoding='utf-8') as stream:
            json.dump(dict(status='passed' if success and error is None else 'failed',error=error,
                tests=count,inputs=pins,hardware_access=False,physical_verified=False,complete_goal=False),stream,indent=2)
        print('Artifacts:',output,flush=True)
    return int(not (success and error is None))


if __name__ == '__main__':
    raise SystemExit(main())
