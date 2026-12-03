"""Generated fixtures test parsers, never supply physical measurements."""
import struct
import unittest
from queue_cost_report import condition, decode, qemu_report, correlate_stages, FIELDS


def bank(index=4, variant='control'):
    c = condition(index)
    w = [0] * 275
    w[:11] = [index, 3, 8, 8 if c['due'] else 0, 0, 123, 1, 2, 3, 4, 5]
    for i in range(8):
        r = dict(c, sequence=i+1, pid=1, slot=8, tag=0x51430000 | (i+1),
                 pumps=3, start_switches=10, end_switches=12 if c['outcome'] == 2 else 10,
                 envelope_cycles=1000+i, envelope_ticks=2 if c['outcome'] == 2 else 0,
                 handler_cycles=900, envelope_flags=0x100 | c['outcome'],
                 q_valid=127 if variant == 'fine' else 0)
        q = [((0xfffffffd + j * 4) & 0xffffffff) for j in range(7)] if variant == 'fine' else [0]*7
        w[11+32*i:43+32*i] = [r[k] for k in FIELDS] + q + [1]
        w[267+i] = c['returned']
    return bytearray(struct.pack('<275I', *w))


def transcript(index=4):
    c = condition(index)
    lines = [f'QUEUE_COST_START case={index} samples=8 mpu=true trace_hook=false target_timing=false']
    keys = ('case sequence payload wait_kind wait_ticks occupied receivers senders due expired '
            'pumps status outcome returned phase valid').split()
    for i in range(8):
        row = dict(c, sequence=i+1, pumps=3)
        lines.append('QUEUE_COST_CALL ' + ' '.join(f'{k}={row[k]}' for k in keys))
    lines.append(f'QUEUE_COST_RESULT case={index} samples=8 roles=5 real_waits=true deferred={8 if c["due"] else 0} source=test-io target_timing=false valid=true')
    lines.append('PASS MPU case=queue-cost functional=true')
    return '\n'.join(lines)


class Tests(unittest.TestCase):
    def test_matrix_is_finite_distinct_and_reachable(self):
        rows = [condition(i) for i in range(32)]
        self.assertEqual(len({tuple((k,v) for k,v in r.items() if k != 'case') for r in rows}), 32)
        self.assertEqual(sum(r['due'] > 0 for r in rows), 6)
        self.assertEqual(sum(r['outcome'] == 2 for r in rows), 4)
        for i in [-1, 32, True, 2**32-1]:
            with self.assertRaises(ValueError): condition(i)

    def test_all_conditions_and_variants(self):
        for i in range(32):
            for v in ['coarse', 'fine', 'control']:
                r = decode(bank(i, v), v)
                self.assertEqual(len(r['records']), 8)
                self.assertFalse(r['acceptance'])
                self.assertFalse(r['fixed_probe_cost_subtracted'])
                if v == 'fine': self.assertEqual(r['records'][0]['q_cycles'], [4]*6)
            self.assertTrue(qemu_report(transcript(i), i)['functional_passed'])

    def test_missing_duplicate_forged_progress_and_wrong_state(self):
        t = transcript()
        for changed in [t.replace('sequence=4', 'sequence=3'), t.replace('payload=130', 'payload=131'),
                        t.replace('QUEUE_COST_RESULT', 'IGNORED_RESULT'),
                        t + '\n' + t.splitlines()[0], t + '\n' + t.splitlines()[2],
                        t.replace('due=0', 'due=1'), t.replace('expired=0', 'expired=1'),
                        t.replace('status=0', 'status=15'), t+'\nFAIL unknown']:
            with self.subTest(changed=changed), self.assertRaises(ValueError): qemu_report(changed, 4)

    def test_binary_refuses_state_and_pairing_corruption(self):
        for word, value in [(1,1),(2,7),(3,1),(4,1),(6,2),(11,2),(11+5,131),
                            (11+14,1),(11+16,4),(11+18,9),(11+19,0),(11+22,0),
                            (11+23,127),(11+31,0),(267,1)]:
            raw = bank(); struct.pack_into('<I', raw, word*4, value)
            with self.subTest(word=word), self.assertRaises(ValueError): decode(raw, 'control')

    def test_fine_points_and_variant_must_match(self):
        with self.assertRaises(ValueError): decode(bank(4, 'fine'), 'control')
        with self.assertRaises(ValueError): decode(bank(4, 'control'), 'fine')
        raw = bank(4, 'fine'); struct.pack_into('<I', raw, (11+23)*4, 0x8000007f)
        with self.assertRaises(ValueError): decode(raw, 'fine')
        raw = bank(4, 'fine'); struct.pack_into('<I', raw, (11+25)*4, 0xfffffff0)
        with self.assertRaises(ValueError): decode(raw, 'fine')

    def test_off_cpu_is_separate_not_subtracted(self):
        r = decode(bank(31), 'control')['records'][0]
        self.assertEqual(r['classification'], 'blocked-and-resumed')
        self.assertEqual(r['envelope_cycles'], 1000)

    def test_same_call_stage_correlation_and_q_residual(self):
        raw = bank(4, 'fine')
        w = [0] * 248
        w[:4] = [0, 6, 8, 0]
        stamps = [100,110,120,130,140,150,800,810,820,830,840,850,860,870]
        for i in range(8):
            w[4+30*i:20+30*i] = [i+1,6,0x20018000,130,1,0,0,0x200,0x3fff,16,0,0,0,0,3,0]
            w[20+30*i:34+30*i] = stamps
            for j in range(7): struct.pack_into('<I', raw, (11+32*i+24+j)*4, 200+j*10)
        w[-4:] = [1,2,30,41]
        stages = struct.pack('<248I', *w)
        result = correlate_stages(decode(raw, 'fine'), stages)
        self.assertEqual(result['records'][0]['service_cycles'], 650)
        self.assertEqual(result['records'][0]['q_sum_cycles'], 60)
        self.assertEqual(result['records'][0]['service_outside_q_cycles'], 590)
        changed = bytearray(stages); struct.pack_into('<I', changed, (4+3)*4, 131)
        with self.assertRaises(ValueError): correlate_stages(decode(raw, 'fine'), changed)
        struct.pack_into('<I', raw, (11+24)*4, 149)
        with self.assertRaises(ValueError): correlate_stages(decode(raw, 'fine'), stages)
        raw = bank(); struct.pack_into('<I', raw, (11+18)*4, 11)
        r = decode(raw, 'control')['records'][0]
        self.assertEqual(r['classification'], 'nonblocking-switched')
        self.assertEqual(r['envelope_cycles'], 1000)


if __name__ == '__main__': unittest.main()
