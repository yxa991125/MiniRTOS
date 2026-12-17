"""Synthetic UART records, not board measurements."""
import unittest

from mpu_audit import audit, decode, effective


def capture(board='f411', tasks=5):
    if board == 'f411':
        starts = [0x20018000, 0x2001c000, 0x2001d000, 0x2001a000, 0x20010000]
        sizes = [8192, 4096, 4096, 8192, 4096]
        flash = 0x06080025
    else:
        starts = [0x20005000, 0x20006000, 0x20007000, 0x20008000, 0x20009000][-tasks:]
        sizes = [4096] * tasks
        flash = 0x06080023
    lines = ['boot ok']
    for pid in range(1, tasks + 1):
        base, size = starts[pid - 1], sizes[pid - 1]
        guard = base + size // 2
        arena = 0x13080019 if size == 8192 else 0x13080017
        regions = [(0x08000000, flash), (base, arena), (guard, 0x10000009)] + [(0, 0)] * 5
        for n, (rbar, rasr) in enumerate(regions):
            lines.append(f'mpu_audit: pid={pid} arena={base:#x}:{size:#x} guard={guard:#x}:0x20 '
                         f'ctrl=0x5 rnr={n} rbar={rbar | n:#x} rasr={rasr:#x}')
    return '\r\n'.join(lines) + '\r\n'


class AuditTests(unittest.TestCase):
    def test_four_and_five_on_both_boards(self):
        for board in ('f411', 'f303'):
            for count in (4, 5):
                with self.subTest(board=board, count=count):
                    maps = audit(capture(board, count), board, count)
                    self.assertEqual(len(maps), count)
                    for spans in maps.values():
                        self.assertEqual([s[2] for s in spans], ['r-x', 'rw-', '---', 'rw-'])
                        self.assertEqual(spans[2][1] - spans[2][0], 32)

    def test_reject_invalid_hardware(self):
        log = capture()
        for name, old, new in [
            ('extra writable', 'rnr=7 rbar=0x7 rasr=0x0', 'rnr=7 rbar=0x40000007 rasr=0x13080017'),
            ('guard disabled', 'rasr=0x10000009', 'rasr=0x10000008'),
            ('guard moved', 'rbar=0x20019002', 'rbar=0x20019022'),
            ('arena overlap', 'rbar=0x2001d001', 'rbar=0x2001c001'),
            ('arena SRD hole', 'rasr=0x13080019', 'rasr=0x13080119'),
            ('PRIVDEFENA cleared', 'ctrl=0x5', 'ctrl=0x1'),
            ('ENABLE cleared', 'ctrl=0x5', 'ctrl=0x4'),
            ('wrong AP', 'rasr=0x13080019', 'rasr=0x12080019'),
            ('executable RAM', 'rasr=0x13080019', 'rasr=0x3080019'),
            ('short flash', 'rasr=0x6080025', 'rasr=0x6080023'),
            ('writable flash', 'rasr=0x6080025', 'rasr=0x3080025'),
            ('bad declaration', 'guard=0x20019000', 'guard=0x20019020'),
            ('bad number', 'rnr=3', 'rnr=8'),
        ]:
            with self.subTest(name=name):
                self.assertIn(old, log)
                with self.assertRaises(ValueError):
                    audit(log.replace(old, new, 1), 'f411', 5)

    def test_reject_incomplete_malformed_or_mixed_boot(self):
        log = capture()
        for bad in ('', capture(tasks=4), log + log, log + 'mpu_audit: pid=2',
                    log.rsplit('mpu_audit:', 1)[0], capture('f303')):
            with self.assertRaises(ValueError):
                audit(bad, 'f411', 5)

    def test_srd_falls_through_to_lower_priority_independent_of_read_order(self):
        ram = decode(1, 0x20000011, 0x13080017)
        overlay = decode(4, 0x20000014, 0x1208020f)
        self.assertEqual(effective([overlay, ram]), [
            (0x20000000, 0x20000020, 'r--'), (0x20000020, 0x20000040, 'rw-'),
            (0x20000040, 0x20000100, 'r--'), (0x20000100, 0x20001000, 'rw-'),
        ])


if __name__ == '__main__':
    unittest.main()
