"""Offline actual-ELF tests for the ordinary backpressure trigger prerequisite."""
import argparse
from datetime import datetime
import hashlib
import io
import json
from pathlib import Path
import shutil
import struct
import sys
import traceback
import unittest
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
from elftools.elf.elffile import ELFFile
import reference_backpressure as r
import reference_backpressure_event as event

READ = lambda path:json.loads(path.read_text(encoding='utf-8-sig'))
SHA = lambda path:hashlib.sha256(path.read_bytes()).hexdigest().upper()
PLANS = {}
IMAGES = {}
MUTATIONS = []
EVENT_PLANS = {}
EVENT_REFUSALS = []
ARTIFACTS = None
CURRENT_IMAGES = {'3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92',
                  '569F04B67AEA644C69D243136AFD3BBD3F4CB1D55368B69D747BF1F978DB5D3C'}


def fixture(plan, tick=0xfffffffe, padding=False):
    """Independent fixed ARM fixture, never device data or acceptance evidence."""
    memory = {row['name']: bytearray(row['bytes']) for row in plan['spans']}
    def put(name, offset, value, width=4):
        memory[name][offset:offset+width] = value.to_bytes(width, 'little')
    for pid in range(8):
        put('waits', 4+28*pid, 2)
        put('uart', 4+28*pid, 4)
        put('tasks', 4+132*pid+8, 2)
    put('waits', 0, 0xffffffff)
    put('uart', 0, 0xffffffff)
    # Pending Option niches overlap the deadline/Action/privilege discriminants.
    struct.pack_into('<7I', memory['waits'], 88, 1, (tick+20)&0xffffffff, 1, 5, 3, 100, 0x2001df81)
    shift = 4 if plan['elf_sha256'] in CURRENT_IMAGES else 0
    struct.pack_into('<5I', memory['waits'], 232+shift, 100, 99, 0, 0, 0)
    put('waits', 228+shift, 100)
    if shift: put('waits',228,1<<3)
    struct.pack_into('<2I', memory['uart'], 88, 3, 128)
    struct.pack_into('<2I', memory['uart'], 108, 3, 100)
    task = 400
    struct.pack_into('<3I', memory['tasks'], task, 3, 0x2001dfb0, 1)
    struct.pack_into('<5I', memory['tasks'], task+12, 0x2001d000, 4096, 0x2001d800, 2048, 0)
    put('tasks', task+42, 2, 1)
    struct.pack_into('<2I', memory['tasks'], task+100, 0x2001d820, 0x2001e000)
    put('current', 0, 3)
    put('ticks', 0, tick)
    put('tx', 1028, 100)
    put('tx', 1032, 100)
    put('tx', 1036, 1, 1)
    memory['tx_stack'][:] = struct.pack('<512I', *([0xa5a5f00d]*512))
    memory['tx_stack'][:32] = b'\0'*32
    memory['tx_stack'][-192:] = b'\0'*192
    struct.pack_into('<8I', memory['tx_stack'], 1920, 0x43580110, 0xc0010301, 0x2001dfc0, 12,
                     0, 0x08000001, plan['svc_returns'][0], 0x1000000+(512 if padding else 0))
    struct.pack_into('<3I', memory['tx_stack'], 1984, 128, 1, 20)
    put('paint_cookie', 0, 0x4d535031)
    memory['msp'][:] = struct.pack('<2048I', *([0xa55ab007]*2048))
    memory['msp'][-1024:] = b'\0'*1024
    registers = dict(pc=plan['trigger']['breakpoint_pc'], msp=0x2001fc00, psp=0x2001df80,
        control=1, xpsr=0x100000b, basepri=0x10, primask=0, faultmask=0, icsr=1<<28, cfsr=0, hfsr=0)
    return {name: bytes(raw) for name, raw in memory.items()}, registers


def overwrite(memory, name, offset, value, width=4):
    changed = dict(memory)
    raw = bytearray(memory[name])
    raw[offset:offset+width] = value.to_bytes(width, 'little')
    changed[name] = bytes(raw)
    return changed


def mutate(raw,address,replacement):
    elf = ELFFile(io.BytesIO(raw))
    rows = [s for s in elf.iter_segments() if s['p_type'] == 'PT_LOAD'
        and s['p_paddr'] <= address and address+len(replacement) <= s['p_paddr']+s['p_filesz']]
    assert len(rows) == 1
    row = rows[0];offset = row['p_offset']+address-row['p_paddr']
    changed = bytearray(raw);changed[offset:offset+len(replacement)] = replacement
    return bytes(changed)


class Tests(unittest.TestCase):
    def test_fixture_rx_capacity_is_bound_separately_from_tx_ring(self):
        for profile, data in IMAGES.items():
            capacity = r.rx_capacity(data)
            self.assertEqual(capacity['capacity_bytes'],256)
            self.assertEqual(capacity['storage_bytes'],524)
            self.assertLess(capacity['capacity_bytes'],512)
            self.assertNotEqual(capacity['address'],EVENT_PLANS[profile]['owners']['tx']['address'])

    def test_event_layouts_match_independent_native_fixture(self):
        for plan in EVENT_PLANS.values():
            layout = plan['layout']
            self.assertEqual((layout['waits']['offset'], layout['uart']['offset'], layout['tasks']['offset']), (4,4,4))
            self.assertEqual([layout[key]['none'] for key in ('waits','uart','tasks')], [2,4,2])
            self.assertEqual(layout['waits']['fields']['context'], (24,4))
            self.assertEqual(layout['uart']['fields']['sequence'], (24,4))
            self.assertEqual(layout['tasks']['fields']['state'], (42,1))
            self.assertEqual(layout['tasks']['fields']['stack_start'], (100,4))
            self.assertEqual(layout['tx'], dict(head=(1028,4),tail=(1032,4),full=(1036,1)))
            self.assertEqual(sum(row['bytes'] for row in plan['spans']),12916 if plan['elf_sha256'] in CURRENT_IMAGES else 12912)
            self.assertNotIn('copies',{row['name'] for row in plan['spans']})

    def test_consistent_basic_event_linear_wrap_and_alignment_are_decoded(self):
        for plan in EVENT_PLANS.values():
            for tick in (100,0xfffffffe):
                for padding in (False,True):
                    memory,registers = fixture(plan,tick,padding)
                    result = event.decode(plan,memory,memory,registers)
                    self.assertEqual(result['remaining_ticks'],20)
                    self.assertEqual(result['tx_occupied_bytes'],1024)
                    self.assertEqual(result['tx_psp_watermark_bytes'],192)
                    self.assertEqual(result['msp_watermark_bytes'],1024)
                    self.assertEqual(result['context_frame'],0x2001df80)
                    self.assertTrue(result['tcb_sp_is_previous_switch'])
                    for key in ('hardware_verified','halt_ownership_verified','full_resource_accepted',
                                'runtime_margin_accepted','timing_performance_accepted','complete_goal'):
                        self.assertIs(result[key],False)

    def test_event_register_context_corruptions_are_refused(self):
        cases = dict(pc=0x08000000,msp=0x2001dff8,psp=0x2001df88,control=5,
                     xpsr=0x1000000,basepri=0,primask=1,faultmask=1,icsr=0,cfsr=1,hfsr=1)
        for profile,plan in EVENT_PLANS.items():
            memory,registers = fixture(plan)
            for name,value in cases.items():
                with self.subTest(profile=profile,register=name),self.assertRaises(ValueError):
                    event.decode(plan,memory,memory,{**registers,name:value})
                EVENT_REFUSALS.append(dict(profile=profile,kind='register',field=name))
            for bad in ({k:v for k,v in registers.items() if k!='pc'},
                        {**registers,'unknown':0},{**registers,'primask':False},
                        {**registers,'basepri':0x20},{**registers,'xpsr':0x1000036},
                        {**registers,'control':3}):
                with self.assertRaises(ValueError):event.decode(plan,memory,memory,bad)

    def test_event_identity_deadline_niches_and_task_corruptions_are_refused(self):
        cases = [('current-pid','current',0,2,4),('missing-wait','waits',88,2,4),
            ('deadline-invalid-tag','waits',88,3,4),('deadline-forever','waits',88,0,4),
            ('deadline-reached','waits',92,0xfffffffe,4),('deadline-too-far','waits',92,19,4),
            ('object','waits',96,2,4),('kind','waits',100,4,1),('wait-pid','waits',104,2,4),
            ('ticket-sequence','waits',108,99,4),('future-ticket','waits',228,99,4),
            ('completion-count','waits',236,98,4),('context-unversioned','waits',112,0x2001df80,4),
            ('context-guard','waits',112,0x2001d801,4),('context-align','waits',112,0x2001df85,4),
            ('missing-uart','uart',88,4,4),('invalid-uart-tag','uart',88,5,4),
            ('wrong-action','uart',88,1,4),('zero-space','uart',92,0,4),('large-space','uart',92,513,4),
            ('uart-pid','uart',108,2,4),('uart-sequence','uart',112,101,4),
            ('missing-task','tasks',408,2,4),('trusted-task','tasks',408,0,4),
            ('running-task','tasks',442,1,1),('task-timeout','tasks',452,1,1),
            ('ready-link','tasks',472,1,1),('timeout-link','tasks',492,1,1),
            ('task-pid','tasks',400,2,4),('old-sp-invalid','tasks',404,0x20000000,4),
            ('domain-arena','tasks',412,0x2001c000,4),('domain-size','tasks',416,8192,4),
            ('domain-stack','tasks',420,0x2001d000,4),('domain-fpu','tasks',428,16,4),
            ('task-stack','tasks',500,0x2001d000,4),('tcb-includes-guard','tasks',500,0x2001d800,4),
            ('wait-borrow','waits',0,0,4),
            ('uart-borrow','uart',0,0,4),('tasks-borrow','tasks',0,0xffffffff,4),
            ('tx-borrow','tx',0,0xffffffff,4),('guard-bytes','tx_stack',0,1,4),
            ('msp-cookie','paint_cookie',0,0,4)]
        for profile,plan in EVENT_PLANS.items():
            memory,registers = fixture(plan)
            for label,name,offset,value,width in cases:
                if plan['elf_sha256'] in CURRENT_IMAGES and label in ('future-ticket','completion-count'): offset += 4
                changed = overwrite(memory,name,offset,value,width)
                with self.subTest(profile=profile,case=label),self.assertRaises(ValueError):
                    event.decode(plan,changed,changed,registers)
                EVENT_REFUSALS.append(dict(profile=profile,kind='memory',case=label))

    def test_saved_frame_and_complete_request_range_corruptions_are_refused(self):
        cases = [('op',1920,0x4358010e),('handle',1924,0xc0010302),
            ('request-kernel',1928,0x20000000),('request-overflow',1928,0xfffffffc),
            ('request-tail',1928,0x2001dffc),('request-unaligned',1928,0x2001dfc1),
            ('request-length',1932,16),('pc',1944,0x08000000),('xpsr-thumb',1948,0),
            ('xpsr-handler',1948,0x100000b),('space',1984,127),('wait-mode',1988,2),('wait-ticks',1992,21)]
        for profile,plan in EVENT_PLANS.items():
            memory,registers = fixture(plan)
            for label,offset,value in cases:
                changed = overwrite(memory,'tx_stack',offset,value)
                with self.subTest(profile=profile,case=label),self.assertRaises(ValueError):
                    event.decode(plan,changed,changed,registers)
                EVENT_REFUSALS.append(dict(profile=profile,kind='saved-frame',case=label))

    def test_ring_full_and_exact_space_boundary_are_distinguished(self):
        for plan in EVENT_PLANS.values():
            memory,registers = fixture(plan)
            for head,tail,full,passed in ((897,0,0,True),(896,0,0,False),(0,0,0,False),
                (100,0,1,False),(1024,0,0,False),(0,1024,0,False),(0,0,2,False),(0,127,0,True)):
                changed = overwrite(overwrite(overwrite(memory,'tx',1028,head),'tx',1032,tail),'tx',1036,full,1)
                if passed:
                    self.assertGreater(event.decode(plan,changed,changed,registers)['tx_occupied_bytes'],896)
                else:
                    with self.assertRaises(ValueError):event.decode(plan,changed,changed,registers)

    def test_frame_at_stack_end_requires_room_for_actual_alignment_padding(self):
        for plan in EVENT_PLANS.values():
            memory,registers = fixture(plan)
            changed = overwrite(memory,'waits',112,0x2001dfe1)
            raw = bytearray(changed['tx_stack'])
            raw[2016:2048] = memory['tx_stack'][1920:1952]
            changed['tx_stack'] = bytes(raw)
            registers = {**registers,'psp':0x2001dfe0}
            self.assertTrue(event.decode(plan,changed,changed,registers)['snapshot_fields_consistent'])
            changed = overwrite(changed,'tx_stack',2044,0x1000200)
            with self.assertRaises(ValueError):event.decode(plan,changed,changed,registers)

    def test_incomplete_differing_extra_snapshot_objects_and_boolean_words_are_refused(self):
        for plan in EVENT_PLANS.values():
            memory,registers = fixture(plan)
            for name in memory:
                changed = dict(memory);changed[name] = changed[name][:-1]
                with self.subTest(name=name),self.assertRaises(ValueError):event.decode(plan,changed,changed,registers)
                changed = overwrite(memory,name,0,memory[name][0]^1,1)
                with self.assertRaises(ValueError):event.decode(plan,memory,changed,registers)
            with self.assertRaises(ValueError):event.decode(plan,{**memory,'extra':b''},memory,registers)
            with self.assertRaises(ValueError):event.decode(plan,memory,memory,{**registers,'pc':True})

    def test_actual_two_profiles_have_exact_post_block_return_sites(self):
        sites = {
            '3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92': 0x0800c3a4,
            '569F04B67AEA644C69D243136AFD3BBD3F4CB1D55368B69D747BF1F978DB5D3C': 0x08023056,
            'F1AB9BACFC02716D7F25278DB64E5B4A1C49D91B5075DFA017F924898AB9CA83': 0x0800c104,
            'CBEACBC1E6C980FAF5F6D6A500CA3BB375B575C223E8F53F52CBFF09DEF58666': 0x08022db0,
            '9214A18D20A5069E4D4A4BF1D5D8727FED56736F0692D580C7A581B6EB282D0C': 0x0800c11c,
            '41B5901CAFD5737F60537A56B09491F10274E5478DBA034E71F692F9B17B59D2': 0x08022dbc,
            '8E78F24B6DD50A364EF85612B00BDCCB38CEA5D209FAFF3D2832BC958FDDA106': 0x0800c11c,
            '3273134A6A8E839521DD8AE4449D94A9A0CBA4853F1822AB6800E0DBCCE0DD65': 0x08022dbc,
            'D9A7E8AF1ECE61F555891CB754C600B34269CC034A1D4AFD7A6D58B6311599C9': 0x08022dbc,
            'CFFDF5D4F34302DEDF7373BED67253716CC53C1620BFFE857D023615B2B4B2B2': 0x0800c0fc,
            'B50F1EC84D423393E7B044D9832380C8B8B16FB82F412CBDB35BDC7C7E088FD7': 0x08022df0,
            '86B32458DFAA5D0CB92004072D02A98FFA2A967C9B8419EA81506F3403F5FF4B': 0x08022df0,
            '43E00BF47343C68BD7D28A03CD3D5F05D4FCEF720B29F7790AE436EFF36E4159': 0x0800c0fc,
            'B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69': 0x0800c0fc,
            'D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303': 0x0800c0fc,
            '033EAEDDF78CF0F3C78C6DF137E6C45EB022CC506D11FE338B8A02A3F46AF880': 0x08023288,
            '65E128416E2E74D0697BE29AE1B7B70B2E80F800780752A8F202A6A41C94DC15': 0x08023294,
            'DB745BF0D112CF386859E16C932BF43227C6C7AA7583916B72AB95ECD0FF9349': 0x0800c13e,
            '886BE69858186D6D15AA348EF1134C1007B808591D04A7585B0FC200364A1906': 0x080232cc,
            '43BA35DEE6C6FFFE0B84FE9F4CD1FB884373D89A6B37A2835BA0F80D0758B2E6': 0x0800c13e,
        }
        for profile,plan in PLANS.items():
            address = sites[plan['elf_sha256']]
            with self.subTest(profile=profile):
                self.assertEqual(plan['trigger']['breakpoint_pc'],address)
                self.assertEqual(plan['trigger']['call_pc']+4,address)
                self.assertEqual(plan['protocol'],'reference-backpressure-preflight-v1')

    def test_offline_preflight_never_authorizes_hardware_or_runtime_claims(self):
        for plan in PLANS.values():
            for name in ('hardware_access','hardware_entry_ready','live_wait_verified','coherent_snapshot_verified',
                'full_resource_accepted','runtime_margin_accepted','timing_performance_accepted','complete_goal'):
                self.assertIs(plan[name],False)

    def test_actual_native_option_layouts_are_described_not_guessed_active(self):
        for plan in PLANS.values():
            for shape in plan['option_layouts'].values():
                self.assertEqual(shape['bytes'],28)
                self.assertEqual({v['name'] for v in shape['variants']},{'None','Some'})
                self.assertIn(shape['discriminant_bytes'],(1,4))
                self.assertNotIn('runtime_value',shape)

    def test_fixed_native_spans_are_bounded_disjoint_and_include_msp(self):
        for plan in PLANS.values():
            r.validate_spans(plan['spans'])
            self.assertEqual(sum(s['bytes'] for s in plan['spans']),13908 if plan['elf_sha256'] in CURRENT_IMAGES else 13904)
            self.assertIn(dict(name='msp',address=0x2001e000,bytes=8192),plan['spans'])
            self.assertEqual(plan['owners']['copies']['bytes'],4100)

    def test_other_image_bytes_do_not_inherit_candidate_authorization(self):
        for raw in IMAGES.values():
            with self.assertRaises(ValueError):r.geometry(raw+b'\0')
        with self.assertRaises(ValueError):r.geometry(b'not an ELF')

    def test_in_memory_call_and_pending_copy_corruptions_are_refused(self):
        for profile,raw in IMAGES.items():
            site = PLANS[profile]['trigger']
            cases = [('missing-block-call',site['call_pc'],b'\x00\xbf\x00\xbf')]
            branch = bytearray.fromhex(site['call_bytes']);branch[0] ^= 1
            cases.append(('different-branch-target',site['call_pc'],bytes(branch)))
            first = site['prefix'][0]
            cases.append(('missing-pending-prefix',first['pc'],b'\x00\xbf'*(len(bytes.fromhex(first['bytes']))//2)))
            last = site['prefix'][-1]
            original = bytearray.fromhex(last['bytes']);original[-1] ^= 1
            cases.append(('changed-pending-copy-operand',last['pc'],bytes(original)))
            for name,address,replacement in cases:
                with self.subTest(profile=profile,case=name):
                    changed = mutate(raw,address,replacement)
                    with self.assertRaises(ValueError):r.trigger(ELFFile(io.BytesIO(changed)),profile,site['call_pc'])
                    MUTATIONS.append(dict(profile=profile,case=name,address=address,replacement=replacement.hex()))

    def test_wrong_candidate_call_pc_does_not_inherit_prefix_authorization(self):
        for profile,raw in IMAGES.items():
            site = PLANS[profile]['trigger']
            with self.subTest(profile=profile),self.assertRaises(ValueError):
                r.trigger(ELFFile(io.BytesIO(raw)),profile,site['call_pc']+4)

    def test_historical_image_geometry_remains_readable_without_current_source_claim(self):
        budget_path = ROOT/'runs/mpu-normal-resource-acceptance/20261101-v1/budget-immutable.json'
        budget = READ(budget_path)
        expected = {'F1AB9BACFC02716D7F25278DB64E5B4A1C49D91B5075DFA017F924898AB9CA83':0x0800c104,
                    'CBEACBC1E6C980FAF5F6D6A500CA3BB375B575C223E8F53F52CBFF09DEF58666':0x08022db0}
        for digest,pc in expected.items():
            names = [name for name,h in budget['inputs'].items() if name.endswith('/CortexOS.elf') and h.upper() == digest]
            self.assertTrue(names)
            raw = (ROOT/names[0]).read_bytes()
            self.assertEqual(hashlib.sha256(raw).hexdigest().upper(),digest)
            self.assertEqual(r.geometry(raw)['trigger']['breakpoint_pc'],pc)

    def test_invalid_span_ranges_and_unbounded_capture_are_refused(self):
        samples = [[],[dict(name='a',address=0x1ffffffc,bytes=4)],
            [dict(name='a',address=0x2001fffc,bytes=8)],
            [dict(name='a',address=0x20000001,bytes=4)],
            [dict(name='a',address=0x20000000,bytes=3)],
            [dict(name='a',address=0x20000000,bytes=0)],
            [dict(name='a',address=0x20000000,bytes=16388)],
            [dict(name='a',address=0x20000000,bytes=8),dict(name='b',address=0x20000004,bytes=4)],
            [dict(name='a',address=0x20000000,bytes=4),dict(name='a',address=0x20000008,bytes=4)],
            [dict(name='a',address=True,bytes=4)],
            [dict(name='a',address=0x20000000,bytes=4,write=True)]]
        for index,sample in enumerate(samples):
            with self.subTest(index=index),self.assertRaises(ValueError):r.validate_spans(sample)


class TxPauseTests(unittest.TestCase):
    def setUp(self):
        import reference_backpressure_capture as capture
        from run_reference_backpressure_hil_tests import Target
        self.capture = capture
        self.plan = EVENT_PLANS['debug']
        if self.plan['elf_sha256'] not in capture.TX_PAUSE_IMAGES:
            self.skipTest('TX availability injection is restricted to explicitly bound Debug images')
        self.folder = ARTIFACTS/self._testMethodName
        self.folder.mkdir()
        self.gate = dict(path=str(self.folder/'debug-tx-pause.armed'), token='0123456789abcdef0123456789abcdef')

        class PausedTarget(Target):
            def __init__(self, *args, irq=(0x80000041, 0x140), **kwargs):
                super().__init__(*args, **kwargs)
                self.irq = list(irq)
                self.pause_written = False

            def read(self, address, width, count):
                if int(address, 0) in (0xe000e100, 0xe000e104):
                    offset = (int(address, 0)-0xe000e100)//4
                    self.assert_shape(width, '2' if count == '1' else count)
                    if offset+int(count) > 2:
                        raise ValueError('unexpected IRQ register shape')
                    if offset == 0:
                        self.calls.append(('irq-read', *self.irq))
                        if self.pause_written and not self.irq[0] & 0x40:
                            self.inject('irq-readback')
                    return tuple(self.irq[offset:offset+int(count)])
                return super().read(address, width, count)

            def assert_shape(self, width, count):
                if (width, count) != ('32', '2'):
                    raise ValueError('unexpected IRQ register shape')

            def write(self, address, value):
                address, value = int(address, 0), int(value, 0)
                if address in (0xe000e180, 0xe000e100):
                    if value != 0x40:
                        raise ValueError('unowned IRQ write')
                    self.calls.append(('irq-write', address, value))
                    if address == 0xe000e180:
                        fields = Path(self.gate['path']).with_suffix('.owned').read_text(encoding='ascii').strip().split('|')
                        if fields != ['debug-tx-pause-v1', self.gate['token'], '80000041', '00000140', '00000260']:
                            raise ValueError('ownership must be persisted before the IRQ write')
                        self.inject('irq-write-before')
                        self.irq[0] &= ~0x40
                        self.pause_written = True
                        self.inject('irq-write-after')
                    else:
                        self.inject('irq-restore')
                        self.irq[0] |= 0x40
                    return ''
                return super().write(hex(address), hex(value))

            def wait(self, milliseconds):
                if self.irq != [0x80000001, 0x140]:
                    raise ValueError('TX service not paused independently of RX')
                if Path(self.gate['path']).read_text().strip() != 'debug-tx-pause-v1|'+self.gate['token']:
                    raise ValueError('owned pause gate not published')
                return super().wait(milliseconds)

            def resume(self):
                self.calls.append(('irq-before-resume', *self.irq))
                return super().resume()

        self.Target = PausedTarget

    def execute(self, target, gate=None):
        target.gate = gate or self.gate
        script = self.capture.command(self.plan, target.gate, pause_tx=True)
        text = target.tcl.eval(script)
        with (Path(target.gate['path']).parent/'simulated-transcript.txt').open('x', encoding='ascii') as stream:
            stream.write(text)
        return text

    def test_tx_pause_success_preserves_rx_and_restores_before_resume(self):
        target = self.Target(self.plan)
        text = self.execute(target)
        result, _, _ = self.capture.parse(text, self.plan, self.gate, pause_tx=True)
        self.assertEqual(result['tx_availability']['enable_banks_restored'], [0x80000041, 0x140])
        self.assertFalse(result['tx_availability']['hardware_verified'])
        self.assertFalse(result['tx_availability']['performance_sample'])
        self.assertEqual(target.irq, [0x80000041, 0x140])
        self.assertIn(('irq-before-resume', 0x80000041, 0x140), target.calls)
        self.assertEqual([c for c in target.calls if c[0] == 'irq-write'],
                         [('irq-write', 0xe000e180, 0x40), ('irq-write', 0xe000e100, 0x40)])
        self.assertEqual((target.freeze, target.halted, target.comparators), (0, False, [0]*6))
        with self.assertRaises(ValueError):self.capture.parse(text, self.plan, self.gate)

    def test_tx_pause_partial_failures_restore_only_owned_enable_bit(self):
        for failure in ('irq-write-before', 'irq-write-after', 'irq-readback', 'wait', 'snapshot'):
            folder = self.folder/failure
            folder.mkdir()
            gate = dict(self.gate, path=str(folder/'debug-tx-pause.armed'))
            target = self.Target(self.plan, failure=failure)
            text = self.execute(target, gate)
            self.assertTrue(target.failed)
            self.assertEqual(target.irq, [0x80000041, 0x140])
            self.assertEqual((target.freeze, target.halted, target.comparators), (0, False, [0]*6))
            self.assertIn('BACKPRESSURE_CLEANUP=restored-resumed', text)
            self.assertIn('BACKPRESSURE_STATUS=failed', text)
            with self.assertRaises(ValueError):self.capture.parse(text, self.plan, gate, pause_tx=True)

    def test_tx_pause_restore_failure_is_never_accepted(self):
        target = self.Target(self.plan, failure='irq-restore')
        text = self.execute(target)
        self.assertIn('BACKPRESSURE_CLEANUP=unverified', text)
        self.assertNotIn('BACKPRESSURE_IRQ_RESTORED=', text)
        self.assertTrue(target.halted)
        self.assertFalse(any(c[0] == 'resume' for c in target.calls))
        with self.assertRaises(ValueError):self.capture.parse(text, self.plan, self.gate, pause_tx=True)

    def test_tx_pause_refuses_disabled_original_irq_without_writing_it(self):
        for index, irq in enumerate(((0x80000001, 0x140), (0x80000041, 0x100))):
            folder = self.folder/str(index)
            folder.mkdir()
            gate = dict(self.gate, path=str(folder/'debug-tx-pause.armed'))
            target = self.Target(self.plan, irq=irq)
            text = self.execute(target, gate)
            self.assertEqual(target.irq, list(irq))
            self.assertFalse(any(c[0] == 'irq-write' for c in target.calls))
            self.assertFalse(Path(gate['path']).exists())
            with self.assertRaises(ValueError):self.capture.parse(text, self.plan, gate, pause_tx=True)

    def test_tx_pause_does_not_claim_preexisting_debug_state(self):
        for index, kwargs in enumerate((dict(freeze=0x1800), dict(halted=True), dict(comparator=0x48001235))):
            folder = self.folder/str(index)
            folder.mkdir()
            target = self.Target(self.plan, **kwargs)
            text = self.execute(target, dict(self.gate, path=str(folder/'debug-tx-pause.armed')))
            self.assertFalse(any(c[0] in ('irq-write', 'write', 'bp', 'resume') for c in target.calls))
            self.assertIn('BACKPRESSURE_CLEANUP=unverified', text)

    def test_tx_pause_gate_collision_preserves_file_and_restores_irq(self):
        Path(self.gate['path']).write_text('foreign', encoding='ascii')
        target = self.Target(self.plan)
        text = self.execute(target)
        self.assertEqual(Path(self.gate['path']).read_text(), 'foreign')
        self.assertEqual(target.irq, [0x80000041, 0x140])
        self.assertIn('BACKPRESSURE_CLEANUP=restored-resumed', text)
        with self.assertRaises(ValueError):self.capture.parse(text, self.plan, self.gate, pause_tx=True)

    def test_tx_pause_ownership_collision_never_changes_irq(self):
        receipt = Path(self.gate['path']).with_suffix('.owned')
        receipt.write_text('foreign', encoding='ascii')
        target = self.Target(self.plan)
        text = self.execute(target)
        self.assertEqual(receipt.read_text(), 'foreign')
        self.assertFalse(any(c[0] == 'irq-write' for c in target.calls))
        self.assertFalse(Path(self.gate['path']).exists())
        with self.assertRaises(ValueError):self.capture.parse(text, self.plan, self.gate, pause_tx=True)

    def test_tx_pause_requires_explicit_current_debug_and_distinct_gate(self):
        for plan, gate, mode in ((self.plan, None, True), (EVENT_PLANS['release'], self.gate, True),
                                  (self.plan, self.gate, 1),
                                  (self.plan, dict(self.gate, path=str(self.folder/'debug-backpressure.armed')), True)):
            with self.assertRaises(ValueError):self.capture.command(plan, gate, pause_tx=mode)
        for mode in (1, 'true'):
            with self.assertRaises(ValueError):self.capture.parse('', self.plan, self.gate, pause_tx=mode)

    def test_pause_allowlist_rejects_unknown_images_and_profile_substitution(self):
        import copy
        plans = [dict(self.plan, elf_sha256='0'*64), dict(self.plan, profile='release')]
        for digest in self.capture.TX_PAUSE_IMAGES:
            plans.append(dict(self.plan, elf_sha256=digest, profile='release'))
        for plan in plans:
            with self.assertRaises(ValueError):self.capture.command(plan, self.gate, pause_tx=True)
            with self.assertRaises(ValueError):self.capture.parse('', plan, self.gate, pause_tx=True)
        wrong_pc = copy.deepcopy(self.plan)
        wrong_pc['trigger']['breakpoint_pc'] += 4
        with self.assertRaises(ValueError):self.capture.command(wrong_pc, self.gate, pause_tx=True)

    def test_soak_pause_allowlist_matches_capture_without_executing_soak(self):
        import re
        source = (ROOT/'scripts/test/soak_default_app.ps1').read_text(encoding='utf-8-sig')
        start = source.index('if ($DebugTxPause -and (')
        stop = source.index("throw 'APP_PRESSURE_CONFIG: DebugTxPause", start)
        gate = source[start:stop]
        self.assertIn(".profile -cne 'debug'", gate)
        self.assertIn('.firmware_sha256 -cnotin @(', gate)
        self.assertEqual(set(re.findall("'([0-9A-F]{64})'", gate)), self.capture.TX_PAUSE_IMAGES)

    def test_current_image_external_cleanup_restores_only_owned_state(self):
        from types import SimpleNamespace
        import reference_backpressure_hil as h
        from run_reference_tx_pause_tests import Target
        for name, token, allowed in (('owned', self.gate['token'], True), ('foreign', '0'*32, False)):
            folder = self.folder/name
            folder.mkdir()
            target = Target(self.plan, freeze=0x1800, halted=True)
            pc = self.plan['trigger']['breakpoint_pc']
            target.comparators[0] = (pc & 0x1ffffffc) | 1 | (0x80000000 if pc & 2 else 0x40000000)
            target.fpb |= 1
            target.tcl.createcommand('shutdown', lambda: '')

            class Backend(h.Backend):
                def invoke(self, name, arguments, timeout):
                    script = (self.run/'failure-cleanup.tcl').read_text(encoding='ascii')
                    target.tcl.eval(script[script.index('set expected'):])
                    return '\n'.join(target.echoes), ''

            args = SimpleNamespace(debug_tx_pause=True, probe='0483:374b:02290191523200213638414B',
                                   openocd='not-executed', openocd_scripts='not-opened')
            backend = Backend(args, folder)
            backend.plan = dict(event=self.plan, debug_tx_pause=True)
            backend.arm_gate = dict(self.gate, path=str(folder/'debug-tx-pause.armed'))
            Path(backend.arm_gate['path']).with_suffix('.owned').write_text(
                'debug-tx-pause-v1|%s|80000041|00000140|00000260\n' % token, encoding='ascii')
            if allowed:
                backend.emergency_cleanup()
                self.assertEqual(target.irq, [0x80000041, 0x140])
                self.assertEqual((target.freeze, target.comparators, target.halted), (0, [0]*6, False))
                self.assertEqual(backend.board_state, 'event-failed-cleaned-resumed-no-acceptance')
            else:
                with self.assertRaises(ValueError):backend.emergency_cleanup()
                self.assertFalse(target.calls)

    def test_external_cleanup_rejects_image_and_profile_substitution_before_transport(self):
        from types import SimpleNamespace
        import reference_backpressure_hil as h
        for index, plan in enumerate((dict(self.plan, elf_sha256='0'*64), dict(self.plan, profile='release'))):
            folder = self.folder/str(index)
            folder.mkdir()

            class Backend(h.Backend):
                def invoke(self, *args):
                    raise AssertionError('invalid cleanup must not reach a transport')

            backend = Backend(SimpleNamespace(debug_tx_pause=True), folder)
            backend.plan = dict(event=plan, debug_tx_pause=True)
            with self.assertRaises(ValueError):backend.emergency_cleanup()

    def test_tx_pause_enable_readback_transcript_corruptions_are_refused(self):
        target = self.Target(self.plan)
        text = self.execute(target)
        markers = [line for line in text.splitlines() if line.startswith('BACKPRESSURE_IRQ_')]
        for line in markers:
            for changed in (text.replace(line+'\n', ''), text+line+'\n',
                            text.replace(line, line.split('=')[0]+'=0 0'),
                            text.replace(line, line.split('=')[0]+'=64')):
                with self.assertRaises(ValueError):self.capture.parse(changed, self.plan, self.gate, pause_tx=True)
        changed = text.replace(markers[-1]+'\n', '')
        changed = changed.replace('BACKPRESSURE_HIT=', markers[-1]+'\nBACKPRESSURE_HIT=')
        with self.assertRaises(ValueError):self.capture.parse(changed, self.plan, self.gate, pause_tx=True)

    def test_preserved_nonzero_guard_is_compared_to_two_read_baseline(self):
        target = self.Target(self.plan)
        memory = bytearray(target.memory['tx_stack'])
        memory[:32] = struct.pack('<8I', *([0x47554152]*8))
        target.memory['tx_stack'] = bytes(memory)
        text = self.execute(target)
        result, _, _ = self.capture.parse(text, self.plan, self.gate, pause_tx=True)
        self.assertEqual(result['guard_observation']['reference_hex'], memory[:32].hex())
        self.assertTrue(result['guard_observation']['preserved_during_capture'])
        self.assertFalse(result['guard_observation']['initialization_verified'])
        self.assertFalse(result['guard_observation']['hardware_verified'])

    def test_guard_change_after_baseline_is_refused_even_when_halted_reads_agree(self):
        target = self.Target(self.plan)
        original = target.wait
        def wait(milliseconds):
            value = original(milliseconds)
            target.memory['tx_stack'] = b'\x01'+target.memory['tx_stack'][1:]
            return value
        target.tcl.createcommand('wait_halt', wait)
        text = self.execute(target)
        self.assertIn('BACKPRESSURE_STATUS=ok', text)
        self.assertIn('BACKPRESSURE_CLEANUP=restored-resumed', text)
        with self.assertRaisesRegex(ValueError, 'pre-capture baseline'):
            self.capture.parse(text, self.plan, self.gate, pause_tx=True)

    def test_guard_baseline_missing_duplicate_changed_or_reordered_is_refused(self):
        target = self.Target(self.plan)
        text = self.execute(target)
        markers = [line for line in text.splitlines() if line.startswith('BACKPRESSURE_GUARD_')]
        self.assertEqual(len(markers), 2)
        changed = text.replace(markers[0]+'\n', '').replace('BACKPRESSURE_HIT=', markers[0]+'\nBACKPRESSURE_HIT=')
        cases = [changed]
        for marker in markers:
            cases += [text.replace(marker+'\n', ''), text+marker+'\n',
                      text.replace(marker, marker.split('=')[0]+'=1 0 0 0 0 0 0 0'),
                      text.replace(marker, marker.split('=')[0]+'=0')]
        for changed in cases:
            with self.assertRaises(ValueError):self.capture.parse(changed, self.plan, self.gate, pause_tx=True)


class GatedTests(unittest.TestCase):
    def setUp(self):
        import reference_backpressure_capture as capture
        from run_reference_backpressure_hil_tests import Target
        self.capture, self.Target = capture, Target
        self.plan = EVENT_PLANS['debug']
        self.folder = ARTIFACTS/self._testMethodName
        self.folder.mkdir()
        self.gate = dict(path=str(self.folder/'debug-backpressure.armed'), token='0123456789abcdef0123456789abcdef')

    def test_gate_is_created_only_after_comparator_before_fixed_wait(self):
        target = self.Target(self.plan)
        original = target.wait
        def wait(milliseconds):
            self.assertEqual(Path(self.gate['path']).read_text().strip(), 'debug-unknown-pressure-v1|'+self.gate['token'])
            self.assertEqual(sum(v != 0 for v in target.comparators), 1)
            self.assertEqual(milliseconds, '10000')
            return original(milliseconds)
        target.tcl.createcommand('wait_halt', wait)
        script = self.capture.command(self.plan, self.gate)
        text = target.tcl.eval(script)
        value, _, _ = self.capture.parse(text, self.plan, self.gate)
        self.assertEqual(value['profile'], 'debug')
        self.assertEqual((target.freeze, target.halted, target.comparators), (0, False, [0]*6))
        with self.assertRaises(ValueError):self.capture.parse(text, self.plan)
        for bad in (text.replace(self.gate['token'], 'f'*32), text.replace('BACKPRESSURE_STIMULUS_ARMED=', 'BAD_GATE=')):
            with self.assertRaises(ValueError):self.capture.parse(bad, self.plan, self.gate)
        (self.folder/'simulated-capture.txt').write_text(text)

    def test_gate_refuses_preexisting_artifact_without_overwrite(self):
        path = Path(self.gate['path']);path.write_text('foreign')
        target = self.Target(self.plan)
        text = target.tcl.eval(self.capture.command(self.plan, self.gate))
        self.assertEqual(path.read_text(), 'foreign')
        self.assertIn('BACKPRESSURE_STATUS=failed', text)
        self.assertEqual((target.freeze, target.halted, target.comparators), (0, False, [0]*6))
        with self.assertRaises(ValueError):self.capture.parse(text, self.plan, self.gate)

    def test_gate_failures_restore_owned_debug_state_without_retry(self):
        for label in ('bp', 'wait', 'snapshot'):
            folder = self.folder/label;folder.mkdir()
            gate = dict(path=str(folder/'debug-backpressure.armed'), token=self.gate['token'])
            target = self.Target(self.plan, failure=label)
            text = target.tcl.eval(self.capture.command(self.plan, gate))
            expected_gate = label != 'bp' and not (label == 'snapshot' and event.preserves_guard(self.plan))
            self.assertEqual(Path(gate['path']).exists(), expected_gate)
            self.assertEqual((target.freeze, target.halted, target.comparators), (0, False, [0]*6))
            with self.assertRaises(ValueError):self.capture.parse(text, self.plan, gate)

    def test_invalid_gate_path_token_or_fields_refused_offline(self):
        for gate in (dict(self.gate, token='bad'), dict(self.gate, extra=True),
                     dict(self.gate, path=str(ROOT/'debug-backpressure.armed')),
                     dict(self.gate, path=str(self.folder/'wrong-name')),
                     dict(self.gate, path=str(self.folder/'{unsafe}'/'debug-backpressure.armed'))):
            with self.subTest(gate=gate), self.assertRaises(ValueError):self.capture.command(self.plan, gate)

    def test_gated_load_command_is_explicit_and_preserves_frozen_defaults(self):
        from types import SimpleNamespace
        import reference_backpressure_hil as h
        args = SimpleNamespace(powershell='not-executed',port='not-opened',probe='not-connected',build_meta=Path('not-read'))
        backend = SimpleNamespace(args=args,run=self.folder,plan=dict(debug_backpressure_stimulus=True),arm_gate=self.gate)
        command = h.Load(backend).command()
        spec = h.Load(backend).specification()['debug_subphase']
        self.assertEqual((spec['commands'], spec['input_bytes'], spec['expected_reply_bytes']), (256, 512, 3328))
        self.assertEqual((spec['reply_deadline_ms'], spec['breakpoint_deadline_ms']), (3000, 10000))
        self.assertIn('-DebugBackpressureStimulus', command)
        self.assertEqual(command[command.index('-DebugBackpressureToken')+1], self.gate['token'])
        for key, value in (('-DurationSec','60'),('-Baud','115200'),('-RetryLimit','0'),('-PauseMs','100')):
            self.assertEqual(command[command.index(key)+1], value)
        backend.plan['debug_backpressure_stimulus'] = False
        self.assertNotIn('-DebugBackpressureStimulus', h.Load(backend).command())
        self.assertNotIn('debug_subphase', h.Load(backend).specification())

    def test_stimulus_raw_accounting_and_phase_boundaries_are_checked(self):
        from types import SimpleNamespace
        import base64
        import reference_backpressure_hil as h
        payload = base64.b64encode(b'?\n'*256).decode()
        receipt = dict(protocol='debug-unknown-pressure-v1',commands=256,bytes_written=512,expected_error_replies=256,
            gate_token=self.gate['token'],retries=0,gate_wait_start_ms=1,gate_seen_ms=5,start_ms=5,completed_ms=100,
            deadline_ms=3005,input_base64=payload)
        summary = dict(debug_backpressure_stimulus_requested=True,stimulus_commands_sent=256,stimulus_commands_passed=256,
            expected_stimulus_error_lines=256,commands_sent=8,commands_sent_including_stimulus=264)
        meta = dict(debug_backpressure_stimulus_requested=True)
        rows = [dict(phase='debug-backpressure-tx-'+phase,text=payload,encoding='base64',endpoint='app')
                for phase in ('attempt','written')]
        rows += [dict(phase='rx-line',text='ERR unknown\r') for _ in range(256)]
        rows += [dict(phase='pressure-tx-attempt',text='not-interpreted-in-this-check')]
        Path(self.gate['path']).write_text('debug-unknown-pressure-v1|'+self.gate['token'])
        folder = self.folder
        class Load(h.Load):
            @property
            def directory(self):return folder
        load = Load(SimpleNamespace(arm_gate=self.gate))
        def write(data, journal):
            (folder/'debug-backpressure-stimulus.json').write_text(json.dumps(data))
            (folder/'serial.jsonl').write_text(''.join(json.dumps(r)+'\n' for r in journal))
        write(receipt, rows)
        accepted = load.validate_stimulus(summary, meta)
        self.assertEqual(accepted['total_commands'], 264)
        self.assertFalse(accepted['performance_sample'])
        for bad in (dict(receipt,completed_ms=3005),dict(receipt,gate_token='f'*32),dict(receipt,expected_error_replies=255)):
            write(bad, rows)
            with self.assertRaises(ValueError):load.validate_stimulus(summary, meta)
        for journal in (rows[:-2]+rows[-1:], rows[:2]+[rows[-1]]+rows[2:-1], rows+[dict(phase='rx-line',text='ERR unknown')], rows[:1]+rows):
            write(receipt, journal)
            with self.assertRaises(ValueError):load.validate_stimulus(summary, meta)


def main():
    global ARTIFACTS
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--build-meta',type=Path,action='append',required=True)
    parser.add_argument('--output-dir',type=Path)
    args = parser.parse_args()
    run = ROOT/'runs/reference-backpressure-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    if args.output_dir is not None: run=args.output_dir.resolve()
    run.mkdir(parents=True)
    ARTIFACTS = run
    inputs = {}
    for name in ('scripts/lib/reference_backpressure.py','scripts/lib/reference_backpressure_event.py','scripts/test/run_reference_backpressure_tests.py',
        'scripts/lib/reference_resources.py','scripts/lib/app_isolation_image.py','scripts/lib/app_isolation_observation.py',
        'scripts/lib/timing_calibration.py','scripts/lib/timing_calibration_image.py',
        'scripts/lib/reference_backpressure_capture.py','scripts/lib/reference_backpressure_hil.py',
        'scripts/test/run_reference_backpressure_hil_tests.py','scripts/test/run_reference_tx_pause_tests.py',
        'scripts/test/soak_default_app.ps1'):
        source = ROOT/name;target = run/'source'/name
        target.parent.mkdir(parents=True,exist_ok=True);shutil.copyfile(source,target)
        inputs[name] = SHA(source)
    try:
        for meta_path in args.build_meta:
            meta_path = meta_path.resolve();meta = READ(meta_path)
            assert meta['status'] == 'passed' and meta['mode'] == 'protected-reference' and meta['profile'] in ('debug','release')
            assert meta['profile'] not in PLANS
            for row in READ(meta_path.parent/'source_hashes.json'):assert SHA(ROOT/row['path']) == row['sha256']
            data = (meta_path.parent/'CortexOS.elf').read_bytes()
            assert SHA(meta_path.parent/'CortexOS.elf') == meta['firmware_sha256']
            IMAGES[meta['profile']] = data
            PLANS[meta['profile']] = r.geometry(data)
            EVENT_PLANS[meta['profile']] = event.geometry(data)
            for path in (meta_path,meta_path.parent/'source_hashes.json',meta_path.parent/'CortexOS.elf'):
                inputs[path.relative_to(ROOT).as_posix()] = SHA(path)
        assert set(PLANS) == {'debug','release'}
    except Exception as error:
        with (run/'preflight.stderr.log').open('x',encoding='utf-8') as stream:stream.write(traceback.format_exc())
        with (run/'result.json').open('x',encoding='utf-8') as stream:
            json.dump(dict(passed=False,tests=0,preflight_error=repr(error),inputs=inputs,hardware_access=False,
                hardware_entry_ready=False,full_resource_accepted=False,complete_goal=False),stream,indent=2)
        print(json.dumps(dict(passed=False,preflight_error=repr(error),artifacts=str(run))))
        return 1
    with (run/'plans.json').open('x',encoding='utf-8') as stream:json.dump(PLANS,stream,indent=2)
    with (run/'event-plans.json').open('x',encoding='utf-8') as stream:json.dump(EVENT_PLANS,stream,indent=2)
    with (run/'stdout.log').open('x',encoding='utf-8') as stream:
        suite = unittest.TestSuite([unittest.defaultTestLoader.loadTestsFromTestCase(Tests),
                                   unittest.defaultTestLoader.loadTestsFromTestCase(GatedTests),
                                   unittest.defaultTestLoader.loadTestsFromTestCase(TxPauseTests)])
        result = unittest.TextTestRunner(stream=stream,verbosity=2).run(suite)
    for name,digest in inputs.items():
        assert SHA(ROOT/name) == digest, 'input changed during offline tests: '+name
    with (run/'result.json').open('x',encoding='utf-8') as stream:
        json.dump(dict(passed=result.wasSuccessful(),tests=result.testsRun,failures=len(result.failures),errors=len(result.errors),
            skipped=len(result.skipped),instruction_mutations=MUTATIONS,event_refusals=EVENT_REFUSALS,inputs=inputs,hardware_access=False,hardware_entry_ready=False,
            full_resource_accepted=False,complete_goal=False),stream,indent=2)
    print(json.dumps(dict(passed=result.wasSuccessful(),tests=result.testsRun,artifacts=str(run))))
    return int(not result.wasSuccessful())


if __name__ == '__main__':raise SystemExit(main())
