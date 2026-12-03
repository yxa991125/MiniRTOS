"""Offline tests only; never invoke CubeProgrammer or access the board."""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]/'lib'))
import timing_sleep_read_vendor as v

A = dict(boot=0x20001000, epoch=0x20001100, source=0x20001200)


def transcript():
    rows = ['STM32CubeProgrammer v2.23.0']
    for address, count in v.spans(A):
        rows.append(f'0x{address:08X} : '+' '.join(f'{i:08X}' for i in range(count)))
    return '\n'.join(rows).encode('ascii')


class VendorTests(unittest.TestCase):
    def test_complete(self):
        self.assertEqual(len(v.parse(transcript(), A).split()), sum(n for _, n in v.spans(A)))

    def test_byte_sizes_and_no_mutating_commands(self):
        args = v.command(v.TOOL, '0483:374b:'+v.SERIAL, A)
        self.assertIn('mode=HOTPLUG', args)
        self.assertNotIn('shared', args)
        self.assertEqual(args.count('-r32'), len(v.spans(A)))
        self.assertEqual(args[args.index('0x08000000')+1], '64')
        self.assertFalse(set(args) & {'-halt', '-rst', '-w32', '-w', '-ob', '-run', '-e'})

    def test_wrong_probe(self):
        with self.assertRaises(ValueError): v.command(v.TOOL, '0483:374b:other', A)

    def test_missing(self):
        with self.assertRaises(ValueError): v.parse(b'\n'.join(transcript().splitlines()[:-1]), A)

    def test_extra(self):
        with self.assertRaises(ValueError): v.parse(transcript()+b'\n0xE000EDF0 : 00000000', A)

    def test_reordered(self):
        lines = transcript().splitlines()
        lines[1], lines[2] = lines[2], lines[1]
        with self.assertRaises(ValueError): v.parse(b'\n'.join(lines), A)

    def test_tool_error(self):
        with self.assertRaises(ValueError): v.parse(transcript()+b'\nError: read failed', A)

    def test_wrong_version(self):
        with self.assertRaises(ValueError): v.parse(transcript().replace(b'2.23.0', b'2.20.0'), A)

    def test_partial_word(self):
        with self.assertRaises(ValueError): v.parse(transcript().replace(b'00000000', b'0000', 1), A)

    def test_multiline_rows(self):
        rows = ['STM32CubeProgrammer v2.23.0']
        for address, count in v.spans(A):
            for i in range(count): rows.append(f'{address+4*i:08X}: 0x{i:08x}')
        self.assertEqual(v.parse('\n'.join(rows).encode(), A), v.parse(transcript(), A))


if __name__ == '__main__':
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(VendorTests)
    result = unittest.TextTestRunner(stream=sys.stdout).run(suite)
    raise SystemExit(0 if result.wasSuccessful() else 1)
