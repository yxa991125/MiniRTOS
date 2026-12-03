"""Offline fixed-image counter/NTP contract tests. No network or device operations."""
import argparse
from copy import deepcopy
from datetime import datetime, timezone
from fractions import Fraction
import hashlib
import io
import json
from pathlib import Path
import struct
import sys
import unittest
from unittest.mock import patch
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'scripts/lib'))
import timing_network_reference as n
import timing_metrics_image as image
from run_timing_calibration_tests import sample


def fixture(base=5_000_000):
    def audit(ns, count):
        record = sample()
        record.update(raw_before_ns=ns, raw_after_ns=ns+1_000_000,
            before_ns=ns-100, after_ns=ns+1_000_100, host_resolution_ns=100)
        record['words']['timer'][0] = count & n.c.MASK
        record['words']['epoch'] = [1, count >> 20, (count-900) & n.c.MASK]
        return record

    def exchange(index):
        stamp = (0xEEA1D500 + 60*index) << 32
        request, reply = bytearray(48), bytearray(48)
        request[0], reply[0:4] = 0x23, bytes([0x24, 1, 13, 227])
        struct.pack_into('!Q', request, 40, stamp)
        struct.pack_into('!iI', reply, 4, 16, 32)
        reply[12:16] = b'NIST'
        struct.pack_into('!QQQQ', reply, 16, stamp-(30<<32), stamp, stamp+100, stamp+(1<<29))
        start = 10_002_000_000 + index*60_000_000_000
        return dict(send_ns=start, receive_ns=start+248_000_000, request=bytes(request), reply=bytes(reply),
                    peer=['2610:20:6f97:97::4', 123, 0, 0])

    return [audit(10_000_000_000, base), exchange(0), audit(10_251_000_000, base+300_000),
            audit(70_000_000_000, base+60_000_000), exchange(1),
            audit(70_251_000_000, base+60_300_000)]


class Tests(unittest.TestCase):
    def evaluate(self, events=None, plan=None):
        return n.evaluate(self.plan if plan is None else plan, fixture() if events is None else events)

    def test_exact_interval_includes_all_brackets_and_phase_quantization(self):
        result = self.evaluate()
        epsilon = Fraction(2)*(Fraction(1,8192)+Fraction(1,2048)+Fraction(1,536870912))
        low = Fraction(59_699_999)/(60+epsilon)
        high = Fraction(60_300_001)/(60-epsilon)
        self.assertEqual(result['timer_hz_lower'], n.rational(low))
        self.assertEqual(result['timer_hz_upper'], n.rational(high))
        self.assertEqual(result['core_hz_lower'], n.rational(low*84))
        self.assertLess(low, 1_000_000)
        self.assertGreater(high, 1_000_000)
        self.assertFalse(result['host_scale_used_as_SI'])
        self.assertTrue(result['average_frequency_only'])
        for key in ('within_window_drift_verified','physical_calibration_verified',
                    'reference_error_independently_verified','timing_performance_accepted','complete_goal'):
            self.assertIs(result[key], False)

    def test_real_two_packet_pilot_decodes_without_requerying(self):
        folder = ROOT/'runs/mpu-network-clock-feasibility/20261114-v1'
        previous = json.loads((folder/'qpc-pilot.json').read_text(encoding='utf-8'))
        for index, row in enumerate(previous['samples']):
            value = n.decode_packet((folder/f'packet-{index}.request.bin').read_bytes(),
                                    (folder/f'packet-{index}.reply.bin').read_bytes())
            self.assertEqual(value['transmit'], Fraction(row['decoded']['transmit_ticks'], 1<<32))
            self.assertEqual(value['distance'], Fraction(**{
                'numerator': row['decoded']['advertised_distance_seconds']['numerator'],
                'denominator': row['decoded']['advertised_distance_seconds']['denominator']}))

    def test_production_projection_handles_synthetic_timer_wrap(self):
        events = fixture((1<<32)-10_000_000)
        result = self.evaluate(events)
        self.assertGreater(result['projected_counts'][-1], 1<<32)
        self.assertEqual(result['timer_hz_lower'], self.evaluate()['timer_hz_lower'])

    def test_counter_stalled_inside_either_network_exchange_refused(self):
        for first, last in ((0, 2), (3, 5)):
            events = fixture()
            for group in ('timer', 'epoch'):
                events[last]['words'][group] = deepcopy(events[first]['words'][group])
            with self.subTest(marker=first), self.assertRaises(ValueError):
                self.evaluate(events)

    def test_fabricated_full_wrap_anchor_jump_is_rejected(self):
        events = fixture()
        for index in (3, 5):
            events[index]['words']['epoch'][1] += 4096
        with self.assertRaises(ValueError):
            self.evaluate(events)

    def test_counter_reset_stale_epoch_and_stop_rejected(self):
        baseline = fixture()
        for label, mutation in (
            ('counter-backward', lambda e: e.__setitem__(3, deepcopy(e[0]))),
            ('anchor-backward', lambda e: e[3]['words']['epoch'].__setitem__(1, 0)),
            ('stale-last', lambda e: e[2]['words']['epoch'].__setitem__(2, 0)),
            ('inactive', lambda e: e[2]['words']['epoch'].__setitem__(0, 2)),
            ('stopped', lambda e: [e[i]['words'].__setitem__('timer_control', [0,0,0,0]) for i in (0,2,3,5)]),
            ('boot-changed', lambda e: e[3]['words']['boot'].__setitem__(13, 11)),
            ('halted', lambda e: e[3]['words']['dhcsr'].__setitem__(0, 1<<17)),
            ('prescaler', lambda e: e[3]['words']['timer'].__setitem__(1, 84)),
        ):
            with self.subTest(label=label), self.assertRaises(ValueError):
                changed = deepcopy(baseline)
                mutation(changed)
                self.evaluate(changed)

    def test_every_original_clock_group_corruption_remains_rejected(self):
        for group, values in fixture()[0]['words'].items():
            if group in ('dwt', 'timer'):
                continue
            changed = fixture()
            changed[0]['words'][group] = values[:-1]
            with self.subTest(group=group), self.assertRaises(ValueError):
                self.evaluate(changed)

    def test_order_deadline_schema_and_endpoint_controls(self):
        for label, mutation in (
            ('missing', lambda e: e.pop()),
            ('duplicate', lambda e: e.append(deepcopy(e[0]))),
            ('swapped', lambda e: e.__setitem__(slice(0,2), e[0:2][::-1])),
            ('missing-audit-field', lambda e: e[0].pop('raw_before_ns')),
            ('missing-exchange-field', lambda e: e[1].pop('request')),
            ('read-overlaps-send', lambda e: e[1].__setitem__('send_ns', e[0]['after_ns']-1)),
            ('receive-after-read', lambda e: e[1].__setitem__('receive_ns', e[2]['before_ns']+1)),
            ('network-over-budget', lambda e: e[1].__setitem__('receive_ns', e[1]['send_ns']+n.NETWORK_NS+1)),
            ('audit-over-budget', lambda e: e[0].update(raw_after_ns=10_100_000_000, after_ns=10_100_000_100)),
            ('too-close', lambda e: e[4].__setitem__('send_ns', e[1]['send_ns']+n.SEPARATION_NS-1)),
            ('wrong-server', lambda e: e[1]['peer'].__setitem__(0, '::1')),
            ('bool-port', lambda e: e[1]['peer'].__setitem__(1, True)),
            ('float-clock', lambda e: e[1].__setitem__('send_ns', float(e[1]['send_ns']))),
        ):
            changed = fixture()
            mutation(changed)
            with self.subTest(label=label), self.assertRaises((ValueError, TypeError)):
                self.evaluate(changed)

    def test_reference_reply_refusals(self):
        original = fixture()[1]
        for label, offset, raw in (
            ('unsynchronized',0,b'\xe4'), ('client-mode',0,b'\x23'), ('old-version',0,b'\x14'),
            ('kiss-of-death',1,b'\0'), ('not-primary',1,b'\x02'),
            ('wrong-origin',24,bytes(8)), ('future-reference',16,b'\xff'*8),
            ('reverse-server-time',32,b'\xff'*8), ('negative-root-delay',4,b'\xff'*4),
            ('wide-dispersion',8,struct.pack('!I',65537)), ('bad-precision',3,b'\xbf'),
        ):
            reply = bytearray(original['reply'])
            reply[offset:offset+len(raw)] = raw
            with self.subTest(label=label), self.assertRaises(ValueError):
                n.decode_packet(original['request'], bytes(reply))
        for size in (0,47,49):
            with self.subTest(size=size), self.assertRaises(ValueError):
                n.decode_packet(original['request'], bytes(size))

    def test_candidate_and_profile_cannot_be_substituted(self):
        for field, value in (('profile','debug'), ('firmware_sha256','0'*64), ('metrics_protocol','endpoint-v2')):
            plan = deepcopy(self.plan)
            plan[field] = value
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.evaluate(plan=plan)

    def test_duplicate_reference_and_server_time_jump_refused(self):
        for kind in ('duplicate', 'forward-jump', 'backward', 'total-budget'):
            events = fixture()
            if kind == 'duplicate':
                events[4].update(request=events[1]['request'], reply=events[1]['reply'])
            elif kind in ('forward-jump', 'backward'):
                raw = bytearray(events[4]['reply'])
                change = (1000 if kind == 'forward-jump' else -120) << 32
                for offset in (16,32,40):
                    struct.pack_into('!Q', raw, offset, struct.unpack_from('!Q', raw, offset)[0]+change)
                events[4]['reply'] = bytes(raw)
            else:
                for field in ('before_ns','after_ns','raw_before_ns','raw_after_ns'):
                    events[5][field] += 80_000_000_000
            with self.subTest(kind=kind), self.assertRaises(ValueError):
                self.evaluate(events)

    def collection(self, *, fail_at=None, bad_phase=False):
        class Clock:
            value = 10_000_000_000
            def now(self):
                self.value += 1000
                return self.value
            def sleep(self, seconds): self.value += round(seconds*1_000_000_000)
        clock = Clock()
        class Reader:
            last_raw = b'synthetic-only'
            calls, clocks = 0, 0
            def step(self):
                self.calls += 1
                clock.value += 1_000_000
                if self.calls == fail_at:
                    self.last_raw = b'partial read'
                    raise OSError('synthetic transport failure')
            def read(self, addresses):
                self.step()
                values = fixture()[[0,2,3,5][self.clocks]]['words']
                self.clocks += 1
                return values
            def read_metric(self, name):
                assert name == 'window'
                self.step()
                raw = bytearray(32)
                struct.pack_into('<I', raw, 12, 120_000_000)
                raw[20] = 3 if bad_phase else 2
                return bytes(raw)
        class Client:
            def __init__(self): self.calls = []
            def exchange(self, index, emit, now):
                self.calls.append(index)
                value = fixture()[1 if index == 0 else 4]
                value['send_ns'] = now()
                clock.value += 248_000_000
                value['receive_ns'] = now()
                emit(dict(event='synthetic-reference', index=index))
                return value
        return clock, Reader(), Client()

    def test_collector_preserves_four_audits_two_exchanges_and_capture(self):
        clock, reader, client = self.collection()
        events, checks = [], []
        result = n.collect(reader, self.plan, events.append, client, lambda: checks.append(True),
                           now=clock.now, sleep=clock.sleep)
        self.assertEqual(reader.calls, 8)
        self.assertEqual(client.calls, [0,1])
        self.assertEqual(len(checks), 6)
        self.assertEqual(len(result['events']), 6)
        self.assertEqual(len(result['capture_headers']), 4)
        self.assertEqual(sum(e['event'] == 'network-reference-clock-audit' for e in events), 4)
        self.assertFalse(result['physical_calibration_verified'])

    def test_every_target_read_failure_stops_without_retry(self):
        for index in range(1,9):
            clock, reader, client = self.collection(fail_at=index)
            events = []
            with self.subTest(index=index), self.assertRaises(OSError):
                n.collect(reader, self.plan, events.append, client, lambda: None, now=clock.now, sleep=clock.sleep)
            self.assertEqual(reader.calls, index)
            self.assertEqual(events[-1]['event'], 'network-reference-read-error')
            self.assertEqual(events[-1]['raw_hex'], b'partial read'.hex())
            self.assertEqual(len(client.calls), 0 if index < 3 else 1 if index < 7 else 2)

    def test_bad_capture_and_changed_input_stop_before_network(self):
        for kind in ('phase','input'):
            clock, reader, client = self.collection(bad_phase=kind == 'phase')
            def check():
                if kind == 'input': raise ValueError('changed executable input')
            with self.subTest(kind=kind), self.assertRaises(ValueError):
                n.collect(reader, self.plan, lambda e: None, client, check, now=clock.now, sleep=clock.sleep)
            self.assertEqual(client.calls, [])
            self.assertEqual(reader.calls, 1 if kind == 'phase' else 0)

    def test_deadline_overshoot_does_not_start_a_second_marker(self):
        clock, reader, client = self.collection()
        def oversleep(seconds): clock.value += 2*n.TOTAL_NS
        with self.assertRaisesRegex(ValueError, 'total deadline'):
            n.collect(reader, self.plan, lambda e: None, client, lambda: None, now=clock.now, sleep=oversleep)
        self.assertEqual(client.calls, [0])
        self.assertEqual(reader.calls, 4)

    def test_client_retains_raw_reply_and_refuses_retry_after_bad_packet(self):
        class UDP:
            def __init__(self, reply): self.reply, self.sent, self.closed = reply, [], False
            def __enter__(self): return self
            def __exit__(self, *args): self.closed = True
            def connect(self, peer): self.peer = peer
            def settimeout(self, value): self.timeout = value
            def send(self, data): self.sent.append(data); return len(data)
            def recv(self, count): return self.reply
            def getpeername(self): return tuple(n.PEER)
        epoch_ns = (0xEEA1D500-2_208_988_800)*1_000_000_000
        for good in (True,False):
            raw = bytearray(fixture()[1]['reply'])
            if not good: raw[0] = 0x23
            udp, client, events = UDP(bytes(raw)), n.Client(), []
            clock = iter((10_000_000_000,10_248_000_000,10_249_000_000))
            with patch.object(n.socket,'socket',return_value=udp) as factory, patch.object(n.time,'time_ns',return_value=epoch_ns):
                if good:
                    result = client.exchange(0, events.append, lambda: next(clock))
                    self.assertEqual(result['request'], fixture()[1]['request'])
                else:
                    with self.assertRaises(ValueError): client.exchange(0,events.append,lambda:next(clock))
                with self.assertRaises(ValueError): client.exchange(0,events.append,lambda:next(clock))
                self.assertEqual(factory.call_count, 1)
            self.assertTrue(udp.closed)
            self.assertEqual(udp.timeout, 3)
            self.assertEqual(len(udp.sent), 1)
            self.assertEqual(next(e for e in events if e['event'] == 'network-reference-reply')['reply_hex'], raw.hex())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--build-meta', type=Path, required=True)
    parser.add_argument('--budget-evidence', type=Path, required=True)
    args = parser.parse_args()
    run = ROOT/'runs/timing-network-reference-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    result = dict(status='incomplete', network_access=False, hardware_access=False,
                  physical_calibration_verified=False, timing_performance_accepted=False)
    code = 1
    try:
        plan = image.prepare(args.build_meta, ROOT, args.budget_evidence)
        files = {Path(__file__).resolve(), *[Path(module.__file__).resolve() for module in
            (n, n.boundary, n.c, n.endpoints, n.metrics, image, image.image)],
            ROOT/'scripts/test/run_timing_calibration_tests.py', args.budget_evidence.resolve()}
        files.update(ROOT/name for name in plan['inputs'])
        native = ROOT/'runs/mpu-network-clock-feasibility/20261114-v1'
        files.update(native/name for name in ('qpc-pilot.json','packet-0.request.bin','packet-0.reply.bin',
                                             'packet-1.request.bin','packet-1.reply.bin'))
        sources = {}
        for path in sorted(files):
            data = path.read_bytes()
            name = path.relative_to(ROOT).as_posix()
            sources[name] = hashlib.sha256(data).hexdigest().upper()
            dest = run/'inputs'/name
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(data)
        cls = type('CurrentReleaseTests', (Tests,), dict(plan=plan))
        log = io.StringIO()
        outcome = unittest.TextTestRunner(stream=log, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(cls))
        (run/'tests.log').write_text(log.getvalue(), encoding='utf-8')
        print(log.getvalue(), end='')
        result.update(status='passed' if outcome.wasSuccessful() else 'failed', tests=outcome.testsRun,
            failures=len(outcome.failures), errors=len(outcome.errors), sources=sources,
            firmware_sha256=plan['firmware_sha256'])
        code = 0 if outcome.wasSuccessful() else 1
    except Exception as error:
        result.update(status='preflight-failed', error=str(error))
    (run/'result.json').write_text(json.dumps(result, indent=2), encoding='utf-8')
    print('Artifacts:', run)
    return code


if __name__ == '__main__':
    raise SystemExit(main())
