"""Host-only wire/parser tests; synthetic numbers are not measurements."""
import struct
import unittest
from svc_stage_report import decode


def bank(**changes):
    w = [0] * 248
    w[:4] = [0, 1, 1, 0]
    w[4:20] = [1, 1, 0x20010000, 0, 0, 0, 0, 0, (1 << 14)-1, 16, 0, 0, 0, 0, 0, 0]
    w[20:34] = [0xfffffff0 + i for i in range(14)]
    w[-4:] = [2, 4, 10, 20]
    for index,value in changes.items():
        w[int(index)] = value
    return struct.pack('<248I', *w)


class Tests(unittest.TestCase):
    def test_correlated_record(self):
        r = decode(bank())
        self.assertFalse(r['acceptance'])
        self.assertIsNone(r['P8'])
        self.assertEqual(r['largest_observed_call']['cycles']['handler_observed'], 13)

    def test_rejections(self):
        for change in ({'0':1}, {'3':1}, {'2':0}, {'2':9}, {'4':2}, {'5':5},
                       {'12':0}, {'12':0x80003fff}, {'20':123}, {'21':0xffffffef},
                       {'244':0}, {'246':0}, {'11':1}, {'10':1}, {'8':4},
                       {'9':1}, {'11':0x500}, {'11':1, '10':1, '12':0x3fef}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                decode(bank(**change))

    def test_wrap(self):
        data = bytearray(bank())
        for i in range(14):
            struct.pack_into('<I', data, (20+i)*4, (0xfffffffa + 3*i) & 0xffffffff)
        self.assertEqual(decode(data)['records'][0]['cycles']['handler_observed'], 39)

    def test_original_statistics_window_is_correlated(self):
        self.assertEqual(decode(bank(**{'11':0x200}))['records'][0]['timing_phase'], 2)

    def test_missing_rejected_request_is_explicit(self):
        data = bank(**{'10':1, '11':1, '12':((1 << 14)-1) & ~((1 << 4)|(1 << 5))})
        self.assertIsNone(decode(data)['records'][0]['cycles']['service'])


if __name__ == '__main__':
    unittest.main()
