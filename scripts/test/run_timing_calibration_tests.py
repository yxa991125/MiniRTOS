"""Offline protocol/arithmetic tests. Never connects to a board or opens a socket."""
import argparse
import copy
import hashlib
import io
import json
from pathlib import Path
import sys
import struct
import unittest
from unittest import mock
from types import SimpleNamespace
from datetime import datetime, timezone
from fractions import Fraction
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/lib"))
import timing_calibration as c
import timing_endpoints as e

ADDRESSES = {"boot": 0x20000100, "epoch": 0x20000200, "source": 0x2000020C}
IMAGE_DATA = None
IMAGE_PLAN = None


def sample(index=0, raw_start=3_000_000, rate=1_000_000, width=1_000_000):
    cnt = (raw_start + index * rate // 2) & c.MASK
    cr, pll, cfgr = 0x03000003, 8 | (84 << 6), 0x100A
    return {"before_ns": index * c.PERIOD_NS, "after_ns": index * c.PERIOD_NS + width,
            "words": {"boot": [2, 84_000_000, 84_000_000, cfgr, 0, pll, cr,
                               1, 1 << 24, 83, c.MASK, 1, 0, 10, 840, 0],
                      "epoch": [1, cnt >> 20, (cnt - 1000) & c.MASK],
                      "source": [0x40000024], "rcc": [cr, pll, cfgr], "dckcfgr": [0],
                      "reset": [0], "enable": [1], "sleep_enable": [1],
                      "timer_control": [1, 0, 0, 0], "ccer": [0], "timer": [cnt, 83, c.MASK],
                      "dwt": [1, (index * 42_000_000) & c.MASK], "demcr": [1 << 24],
                      "freeze": [0], "mpu_type": [8 << 8], "dhcsr": [0], "epoch_after": [1]}}


def replies(words):
    return " ".join(str(x) for name, _, _ in c.spans(ADDRESSES) for x in words[name]).encode("ascii")


class Connection:
    def __init__(self, chunks, host="127.0.0.1"):
        self.chunks, self.host, self.sent, self.timeouts = list(chunks), host, [], []

    def getpeername(self):
        return self.host, 6666

    def settimeout(self, value):
        self.timeouts.append(value)

    def sendall(self, data):
        self.sent.append(data)

    def recv(self, count):
        value = self.chunks.pop(0) if self.chunks else b""
        if isinstance(value, Exception):
            raise value
        return value


class Clock:
    def __init__(self):
        self.now = 0

    def read(self):
        return self.now

    def sleep(self, seconds):
        self.now += round(seconds * 1_000_000_000)


class Reader:
    last_raw = b"raw-observation"

    def __init__(self, clock, fail_at=None, delay=1_000_000, mutate=None):
        self.clock, self.fail_at, self.delay, self.mutate, self.calls = clock, fail_at, delay, mutate, 0

    def read(self, addresses):
        index = self.calls
        self.calls += 1
        self.clock.now += self.delay
        if index == self.fail_at:
            raise OSError("transport failed")
        words = sample(index)["words"]
        if self.mutate:
            self.mutate(index, words)
        return words


class CalibrationTests(unittest.TestCase):
    def test_wire_merging_preserves_exact_ordered_address_multiset(self):
        for addresses in (ADDRESSES, {"boot": 0x20000100, "epoch": 0x20000140, "source": 0x2000014C}):
            logical = [a + 4 * i for _, a, n in c.spans(addresses) for i in range(n)]
            wire = [a + 4 * i for a, n in c.wire_spans(addresses) for i in range(n)]
            self.assertEqual(wire, logical)
            self.assertEqual(len(wire), 42)
            self.assertEqual(wire.count(addresses["epoch"]), 2)

    def test_timer_merge_never_reads_gap_or_drops_existing_words(self):
        wire = c.wire_spans(ADDRESSES)
        self.assertIn((0x40000020, 4), wire)
        self.assertNotIn((0x40000020, 1), wire)
        self.assertNotIn((0x40000024, 3), wire)
        addresses = {a + 4 * i for a, n in wire for i in range(n)}
        self.assertFalse(addresses & {0x40000010, 0x40000014, 0x40000018, 0x4000001C})

    def test_diagnostic_requests_have_fixed_count_and_only_existing_target_words(self):
        requests = c.diagnostic_requests(ADDRESSES)
        self.assertEqual(len(requests), 21)
        self.assertEqual(requests[0], ("transport", "expr 1", 1))
        self.assertEqual(sum(n for name, _, n in requests if name != "transport"), 101)
        allowed = {a + 4 * i for _, a, n in c.spans(ADDRESSES) for i in range(n)}
        import re
        for _, command, _ in requests[1:]:
            for address, count in re.findall(r"read_memory (0x[0-9a-f]+) 32 (\d+)", command):
                self.assertTrue({int(address, 16) + i * 4 for i in range(int(count))} <= allowed)
            self.assertNotRegex(command, r"halt|reset|mww|resume|write|[;\n]")

    def test_diagnostic_reads_fixed_numeric_replies(self):
        for label, command, count in c.diagnostic_requests(ADDRESSES):
            values = [1] if label == "transport" else list(range(count))
            connection = Connection([(" ".join(map(str, values))).encode() + b"\x1a"])
            reader = c.ReadOnlyTcl(connection)
            self.assertEqual(reader.diagnostic_read(ADDRESSES, label), values)
            self.assertEqual(connection.sent, [command.encode() + b"\x1a"])

    def test_diagnostic_unknown_selector_rejected_without_sending(self):
        connection = Connection([])
        with self.assertRaises(c.Refusal):
            c.ReadOnlyTcl(connection).diagnostic_read(ADDRESSES, "counter; reset")
        self.assertEqual(connection.sent, [])

    def test_diagnostic_invalid_baseline_or_word_count_is_sticky(self):
        for label, raw in (("transport", b"0\x1a"), ("counter", b"1 2\x1a"),
                           ("boot-block", b"Error\x1a")):
            connection = Connection([raw])
            reader = c.ReadOnlyTcl(connection)
            with self.subTest(label=label), self.assertRaises(c.Refusal):
                reader.diagnostic_read(ADDRESSES, label)
            with self.assertRaises(c.Refusal):
                reader.read(ADDRESSES)
            self.assertEqual(len(connection.sent), 1)

    def diagnostic_profile(self, delay=1_000_000, fail_at=None):
        clock, events = Clock(), []
        clock.now = 1_000_000
        class DiagnosticReader:
            last_raw, calls = b"diagnostic-test-only", 0
            def diagnostic_read(self, addresses, label):
                index = self.calls
                self.calls += 1
                clock.now += delay
                if index == fail_at:
                    raise OSError("injected diagnostic failure")
                return [1] * next(n for name, _, n in c.diagnostic_requests(addresses) if name == label)
        return clock, events, DiagnosticReader()

    def test_diagnostic_profile_exact_63_requests_preserves_raw_and_never_accepts_rate(self):
        clock, events, reader = self.diagnostic_profile()
        with mock.patch.object(c.time, "perf_counter_ns", side_effect=clock.read):
            result = c.profile_reads(reader, ADDRESSES, events.append)
        self.assertEqual(reader.calls, 63)
        self.assertEqual(len(events), 64)
        self.assertEqual(events[1]["raw_hex"], reader.last_raw.hex())
        self.assertEqual([e["label"] for e in events[1:22]], [n for n, _, _ in c.diagnostic_requests(ADDRESSES)])
        self.assertEqual({len(v) for v in result["durations_ns"].values()}, {3})
        for key in ("counter_rate_accepted", "runtime_image_attested", "configuration_accepted",
                    "physical_calibration_verified", "timing_performance_accepted", "complete_goal"):
            self.assertIs(result[key], False)

    def test_diagnostic_failure_retains_raw_and_stops_without_retry(self):
        clock, events, reader = self.diagnostic_profile(fail_at=2)
        with mock.patch.object(c.time, "perf_counter_ns", side_effect=clock.read), self.assertRaises(OSError):
            c.profile_reads(reader, ADDRESSES, events.append)
        self.assertEqual(reader.calls, 3)
        self.assertEqual(events[-1]["event"], "diagnostic-error")
        self.assertEqual(events[-1]["raw_hex"], reader.last_raw.hex())

    def test_diagnostic_budget_stops_before_another_rpc(self):
        clock, events, reader = self.diagnostic_profile(delay=900_000_000)
        with mock.patch.object(c.time, "perf_counter_ns", side_effect=clock.read), self.assertRaises(c.Refusal):
            c.profile_reads(reader, ADDRESSES, events.append)
        self.assertEqual(reader.calls, 11)

    def test_host_clock_records_qpc_resolution_not_nanosecond_units(self):
        info = SimpleNamespace(monotonic=True, adjustable=False, resolution=1e-7,
                               implementation="QueryPerformanceCounter()")
        with mock.patch.object(c.time, "get_clock_info", return_value=info):
            metadata = c.host_clock()
        self.assertEqual(metadata["resolution_ns"], 100)
        self.assertFalse(metadata["accuracy_calibrated"])

    def test_coarse_adjustable_or_nonmonotonic_host_clock_rejected(self):
        for monotonic, adjustable, resolution in ((True, False, .015625),
                                                  (False, False, 1e-7), (True, True, 1e-7)):
            info = SimpleNamespace(monotonic=monotonic, adjustable=adjustable,
                                   resolution=resolution, implementation="test")
            with self.subTest(info=info), mock.patch.object(c.time, "get_clock_info", return_value=info):
                with self.assertRaises(c.Refusal):
                    c.host_clock()

    def test_host_resolution_rounds_outward(self):
        info = SimpleNamespace(monotonic=True, adjustable=False, resolution=1.001e-7,
                               implementation="test")
        with mock.patch.object(c.time, "get_clock_info", return_value=info):
            self.assertEqual(c.host_clock()["resolution_ns"], 101)

    def test_collector_expands_host_brackets_and_retains_raw_times(self):
        clock, events = Clock(), []
        clock.now = 1_000_000
        c.collect(Reader(clock), ADDRESSES, events.append, clock.read, clock.sleep, 100)
        self.assertEqual(events[0]["before_ns"], events[0]["raw_before_ns"] - 100)
        self.assertEqual(events[0]["after_ns"], events[0]["raw_after_ns"] + 100)
        self.assertEqual(events[0]["host_resolution_ns"], 100)

    def test_host_padding_cannot_turn_boundary_read_green(self):
        clock, events = Clock(), []
        clock.now = 1_000_000
        reader = Reader(clock, delay=c.READ_NS - 100)
        with self.assertRaises(c.Refusal):
            c.collect(reader, ADDRESSES, events.append, clock.read, clock.sleep, 100)
        self.assertEqual(reader.calls, 1)
        self.assertGreater(events[0]["after_ns"] - events[0]["before_ns"], c.READ_NS)

    def test_default_collector_uses_reviewed_perf_clock_and_emits_metadata(self):
        clock, events = Clock(), []
        info = SimpleNamespace(monotonic=True, adjustable=False, resolution=1e-7,
                               implementation="QueryPerformanceCounter()")
        with mock.patch.object(c.time, "get_clock_info", return_value=info), \
             mock.patch.object(c.time, "perf_counter_ns", side_effect=clock.read), \
             mock.patch.object(c.time, "monotonic_ns", side_effect=AssertionError("coarse clock used")):
            c.collect(Reader(clock), ADDRESSES, events.append, sleep=clock.sleep)
        self.assertEqual(events[0]["event"], "host-clock")
        self.assertEqual(events[0]["resolution_ns"], 100)
        self.assertEqual(len(events), 18)

    def reject_sample(self, label, index, value):
        s = sample()
        s["words"][label][index] = value
        with self.assertRaises(c.Refusal):
            c.validate_sample(s)

    def test_exact_rational_interval_not_midpoint(self):
        lo, hi = c.rate_interval(sample(0), sample(16), "timer")
        self.assertEqual(lo, Fraction(7_999_999 * 1_000_000_000, 8_001_000_000))
        self.assertEqual(hi, Fraction(8_000_001 * 1_000_000_000, 7_999_000_000))

    def test_nominal_observation_does_not_claim_full_acceptance(self):
        r = c.evaluate([sample(i) for i in range(17)])
        self.assertEqual(r["status"], "bounded-counter-rate-observed")
        for key in ("wfi_crossing_verified", "wrap_rejection_verified", "reset_absence_proven",
                    "timing_performance_accepted", "full_resource_accepted", "complete_goal"):
            self.assertIs(r[key], False)

    def test_real_counter_wrap_arithmetic_does_not_fake_rejection_test(self):
        r = c.evaluate([sample(i, c.MASK - 1_000_000) for i in range(17)])
        self.assertFalse(r["wrap_rejection_verified"])

    def test_fast_timer_rejected(self):
        with self.assertRaises(c.Refusal):
            c.evaluate([sample(i, rate=1_030_000) for i in range(17)])

    def test_slow_timer_rejected(self):
        with self.assertRaises(c.Refusal):
            c.evaluate([sample(i, rate=970_000) for i in range(17)])

    def test_nominal_in_range_midpoint_but_wide_interval_rejected(self):
        values = [sample(i, rate=1_019_999) for i in range(17)]
        with self.assertRaises(c.Refusal):
            c.evaluate(values)

    def test_counter_stopped_rejected(self):
        with self.assertRaises(c.Refusal):
            c.evaluate([sample(i, rate=0) for i in range(17)])

    def test_counter_reset_rejected(self):
        values = [sample(i) for i in range(17)]
        values[9]["words"]["timer"][0] = 100
        values[9]["words"]["epoch"][2] = 0
        with self.assertRaises(c.Refusal):
            c.evaluate(values)

    def test_overlapping_host_intervals_rejected(self):
        with self.assertRaises(c.Refusal):
            c.rate_interval(sample(), sample(), "timer")

    def test_long_interval_wrap_ambiguity_rejected(self):
        last = sample(16)
        last["before_ns"] = 40_000_000_000
        last["after_ns"] = 40_001_000_000
        with self.assertRaises(c.Refusal):
            c.rate_interval(sample(), last, "timer")

    def test_wrong_sample_count_rejected(self):
        for count in (0, 1, 16, 18):
            with self.subTest(count=count), self.assertRaises(c.Refusal):
                c.evaluate([sample(i) for i in range(count)])

    def test_overslow_read_rejected(self):
        with self.assertRaises(c.Refusal):
            c.validate_sample(sample(width=c.READ_NS + 1))

    def test_reversed_host_time_rejected(self):
        s = sample()
        s["before_ns"] = 2_000_000
        with self.assertRaises(c.Refusal):
            c.validate_sample(s)

    def test_sleep_status_is_only_an_observation(self):
        values = [sample(i) for i in range(17)]
        values[4]["words"]["dhcsr"][0] = 1 << 18
        r = c.evaluate(values)
        self.assertEqual(r["sleep_status_observations"], 1)
        self.assertFalse(r["wfi_crossing_verified"])

    def test_pll_zero_rejected_without_divide_by_zero(self):
        s = sample()
        s["words"]["rcc"][1] = s["words"]["boot"][5] = 0
        with self.assertRaises(c.Refusal):
            c.validate_sample(s)

    def test_changed_boot_record_rejected(self):
        values = [sample(i) for i in range(17)]
        values[3]["words"]["boot"][13] += 1
        with self.assertRaises(c.Refusal):
            c.evaluate(values)

    def test_bad_hardware_states_rejected(self):
        cases = [("boot", 0, 1), ("epoch", 0, 2), ("epoch_after", 0, 2),
                 ("source", 0, 0x40000028), ("rcc", 0, 0), ("rcc", 2, 0),
                 ("dckcfgr", 0, 1 << 24), ("reset", 0, 1), ("enable", 0, 0),
                 ("sleep_enable", 0, 0), ("timer_control", 0, 0),
                 ("timer_control", 1, 1), ("timer_control", 2, 1),
                 ("timer_control", 3, 0x100), ("ccer", 0, 1),
                 ("timer", 1, 84), ("timer", 2, 0xFFFF),
                 ("dwt", 0, 0), ("dwt", 0, (1 << 25) | 1), ("demcr", 0, 0),
                 ("freeze", 0, 1), ("freeze", 0, 1 << 11), ("freeze", 0, 1 << 12),
                 ("mpu_type", 0, 0), ("dhcsr", 0, 1 << 17),
                 ("epoch", 2, 0), ("boot", 13, 0), ("boot", 14, 0)]
        for name, index, value in cases:
            with self.subTest(group=name, index=index, value=value):
                self.reject_sample(name, index, value)

    def test_invalid_word_types_ranges_and_shapes(self):
        for value in (True, -1, 1 << 32, "2", 2.0):
            with self.subTest(value=value):
                self.reject_sample("boot", 0, value)
        for kind in ("missing", "extra", "short", "tuple"):
            s = sample()
            if kind == "missing":
                del s["words"]["boot"]
            elif kind == "extra":
                s["words"]["other"] = [0]
            elif kind == "short":
                s["words"]["boot"].pop()
            else:
                s["words"]["boot"] = tuple(s["words"]["boot"])
            with self.subTest(kind=kind), self.assertRaises(c.Refusal):
                c.validate_sample(s)

    def test_symbol_ranges_overlap_and_tcl_injection_rejected(self):
        for addresses in ({**ADDRESSES, "boot": "0; halt"}, {**ADDRESSES, "boot": True},
                          {**ADDRESSES, "boot": 0x2000FFE0}, {**ADDRESSES, "epoch": ADDRESSES["boot"]},
                          {**ADDRESSES, "source": 0x2000020D}, {**ADDRESSES, "extra": 0}):
            with self.subTest(addresses=addresses), self.assertRaises(c.Refusal):
                c.read_command(addresses)

    def test_read_command_has_only_frozen_numeric_read_spans(self):
        command = c.read_command(ADDRESSES)
        self.assertEqual(command.count("read_memory"), len(c.wire_spans(ADDRESSES)))
        for bad in ("halt", "reset", "mww", "resume", "write", "get_reg", ";", "\n"):
            self.assertNotIn(bad, command)

    def test_reply_roundtrip_and_hex(self):
        expected = sample()["words"]
        self.assertEqual(c.parse_words(replies(expected), ADDRESSES), expected)
        raw = " ".join(hex(x) for name, _, _ in c.spans(ADDRESSES) for x in expected[name]).encode()
        self.assertEqual(c.parse_words(raw, ADDRESSES), expected)

    def test_corrupt_reply_refused(self):
        good = replies(sample()["words"])
        for raw in (good + b" 1", good.rsplit(b" ", 1)[0], b"Error: read failed", b"-1",
                    b"4294967296", b"\xff", b"1" * 16385, b"{1 2}"):
            with self.subTest(raw=raw[:20]), self.assertRaises(c.Refusal):
                c.parse_words(raw, ADDRESSES)

    def test_fragmented_tcl_reply_and_fixed_timeout(self):
        good = replies(sample()["words"]) + b"\x1a"
        connection = Connection([good[:7], good[7:-1], good[-1:]])
        reader = c.ReadOnlyTcl(connection)
        self.assertEqual(reader.read(ADDRESSES), sample()["words"])
        self.assertEqual(connection.sent, [c.read_command(ADDRESSES).encode() + b"\x1a"])
        self.assertTrue(all(0 < t <= 1 for t in connection.timeouts))

    def test_remote_socket_refused(self):
        with self.assertRaises(c.Refusal):
            c.ReadOnlyTcl(Connection([], "192.0.2.1"))

    def test_transport_failure_is_sticky_no_replay(self):
        for chunks in ([b"123", b""], [TimeoutError("timeout")], [b"1\x1a\x1a"],
                       [b"1\x1aextra"], [b"Error\x1a"], [b"1" * 16386]):
            connection = Connection(chunks)
            reader = c.ReadOnlyTcl(connection)
            with self.subTest(chunks=str(chunks)[:25]):
                with self.assertRaises((c.Refusal, OSError)):
                    reader.read(ADDRESSES)
                self.assertTrue(reader.failed)
                with self.assertRaises(c.Refusal):
                    reader.read(ADDRESSES)
                self.assertEqual(len(connection.sent), 1)

    def test_collector_exact_count_and_raw_evidence(self):
        clock, events = Clock(), []
        reader = Reader(clock)
        r = c.collect(reader, ADDRESSES, events.append, clock.read, clock.sleep)
        self.assertEqual(reader.calls, 17)
        self.assertEqual(len(events), 17)
        self.assertEqual(events[0]["raw_hex"], Reader.last_raw.hex())
        self.assertEqual(r["status"], "bounded-counter-rate-observed")

    def test_collector_transport_failure_retains_raw_then_stops(self):
        clock, events = Clock(), []
        reader = Reader(clock, fail_at=3)
        with self.assertRaises(OSError):
            c.collect(reader, ADDRESSES, events.append, clock.read, clock.sleep)
        self.assertEqual(reader.calls, 4)
        self.assertEqual(events[-1]["event"], "read-error")
        self.assertEqual(events[-1]["raw_hex"], Reader.last_raw.hex())

    def test_collector_bad_configuration_stops_immediately(self):
        def mutate(index, words):
            if index == 2:
                words["freeze"][0] = 1
        clock, events = Clock(), []
        reader = Reader(clock, mutate=mutate)
        with self.assertRaises(c.Refusal):
            c.collect(reader, ADDRESSES, events.append, clock.read, clock.sleep)
        self.assertEqual(reader.calls, 3)
        self.assertEqual(len(events), 3)

    def test_collector_counter_stop_stops_before_next_read(self):
        def mutate(index, words):
            if index == 1:
                words["timer"][0] = 3_000_000
                words["epoch"][2] = 2_999_000
        clock, events = Clock(), []
        reader = Reader(clock, mutate=mutate)
        with self.assertRaises(c.Refusal):
            c.collect(reader, ADDRESSES, events.append, clock.read, clock.sleep)
        self.assertEqual(reader.calls, 2)

    def test_collector_overslow_read_retained_and_not_retried(self):
        clock, events = Clock(), []
        reader = Reader(clock, delay=c.READ_NS + 1)
        with self.assertRaises(c.Refusal):
            c.collect(reader, ADDRESSES, events.append, clock.read, clock.sleep)
        self.assertEqual(reader.calls, 1)
        self.assertEqual(len(events), 1)


def endpoint_stamp(start, width, **payload):
    return {"raw_before_ns": start, "raw_after_ns": start + width,
            "before_ns": start, "after_ns": start + width, "host_resolution_ns": 0, **payload}


def endpoint_cycle(index=0, rate=1_000_000, raw_start=3_000_000, period=c.PERIOD_NS):
    start = 1_000_000_000 + index * period
    count = raw_start + index * period * rate // 1_000_000_000
    a, b = sample()["words"], sample()["words"]
    for words, offset in ((a, 30_000), (b, 94_000)):
        words["timer"][0] = (count + offset) & c.MASK
        words["epoch"][2] = (words["timer"][0] - 1000) & c.MASK
    return {"before": endpoint_stamp(start, 60_000_000, words=a),
            "point": endpoint_stamp(start + 61_000_000, 2_000_000, value=(count + 62_000) & c.MASK),
            "after": endpoint_stamp(start + 64_000_000, 60_000_000, words=b)}


class EndpointReader:
    last_raw = b"endpoint-model-only"

    def __init__(self, clock, fail_at=None, audit_delay=60_000_000, point_delay=2_000_000):
        self.clock, self.fail_at = clock, fail_at
        self.audit_delay, self.point_delay, self.calls = audit_delay, point_delay, []

    def advance(self, label, delay):
        index = len(self.calls)
        self.calls.append(label)
        self.clock.now += delay
        if index == self.fail_at:
            raise OSError("injected endpoint failure")
        return (self.clock.now // 1000) & c.MASK

    def read(self, addresses):
        count = self.advance("audit", self.audit_delay)
        words = sample()["words"]
        words["timer"][0], words["epoch"][2] = count, (count - 1000) & c.MASK
        return words

    def read_counter(self):
        return self.advance("point", self.point_delay)


class EndpointTests(unittest.TestCase):
    def test_v2_accepts_bounded_audits_but_never_claims_legacy_v1(self):
        cycles = [endpoint_cycle(i) for i in range(17)]
        with self.assertRaises(c.Refusal):
            c.validate_sample(cycles[0]["before"])
        result = e.evaluate(cycles)
        self.assertEqual(result["protocol"], "endpoint-v2")
        self.assertEqual(result["rpc_count"], 51)
        self.assertEqual(result["audit_records"], 34)
        for name in ("full_v1_accepted", "physical_calibration_verified", "wfi_crossing_verified",
                     "wrap_rejection_verified", "reset_absence_proven", "timing_performance_accepted",
                     "full_resource_accepted", "complete_goal"):
            self.assertIs(result[name], False)

    def test_rate_uses_only_complete_point_brackets_with_exact_fractions(self):
        low, high = e.rate_interval(endpoint_cycle(0)["point"], endpoint_cycle(16)["point"])
        self.assertEqual(low, Fraction(7_999_999 * 1_000_000_000, 8_002_000_000))
        self.assertEqual(high, Fraction(8_000_001 * 1_000_000_000, 7_998_000_000))

    def test_audit_delay_is_not_subtracted_from_or_added_to_point_interval(self):
        cycles = [endpoint_cycle(i) for i in range(17)]
        expected = e.evaluate(cycles)
        for cycle in cycles:
            for key in ("raw_before_ns", "before_ns"):
                cycle["before"][key] -= 20_000_000
            for key in ("raw_after_ns", "after_ns"):
                cycle["after"][key] += 20_000_000
        actual = e.evaluate(cycles)
        self.assertEqual(actual["timer_hz_lower"], expected["timer_hz_lower"])
        self.assertEqual(actual["timer_hz_upper"], expected["timer_hz_upper"])

    def test_every_original_rejected_word_mutation_is_rejected_on_both_audits(self):
        rejected = 0
        for side in ("before", "after"):
            baseline = endpoint_cycle()
            for group, values in baseline[side]["words"].items():
                for index, original in enumerate(values):
                    for value in (0, c.MASK, original ^ 1):
                        cycle = copy.deepcopy(baseline)
                        cycle[side]["words"][group][index] = value
                        try:
                            c.validate_words(cycle[side]["words"])
                        except c.Refusal:
                            rejected += 1
                            with self.subTest(side=side, group=group, index=index, value=value), self.assertRaises(c.Refusal):
                                e.validate_cycle(cycle)
        self.assertGreater(rejected, 100)

    def test_audit_and_point_have_separate_fixed_duration_limits(self):
        for stage, bound in (("before", e.AUDIT_NS), ("point", e.POINT_NS), ("after", e.AUDIT_NS)):
            cycle = endpoint_cycle()
            for key in ("after_ns", "raw_after_ns"):
                cycle[stage][key] = cycle[stage]["raw_before_ns"] + bound + 1
            with self.subTest(stage=stage), self.assertRaises(c.Refusal):
                e.validate_cycle(cycle)

    def test_cycle_order_and_total_stage_window_rejected(self):
        for shift in (-5_000_000, 150_000_000):
            cycle = endpoint_cycle()
            for name in ("raw_before_ns", "raw_after_ns", "before_ns", "after_ns"):
                cycle["after"][name] += shift
            with self.subTest(shift=shift), self.assertRaises(c.Refusal):
                e.validate_cycle(cycle)

    def test_raw_stage_order_allows_outward_quantization_overlap(self):
        cycle = endpoint_cycle()
        p, a, b = cycle["point"], cycle["before"], cycle["after"]
        p["raw_before_ns"], p["raw_after_ns"] = a["raw_after_ns"], a["raw_after_ns"] + 2_000_000
        b["raw_before_ns"], b["raw_after_ns"] = p["raw_after_ns"], p["raw_after_ns"] + 60_000_000
        for record in cycle.values():
            record["host_resolution_ns"] = 100
            record["before_ns"], record["after_ns"] = record["raw_before_ns"] - 100, record["raw_after_ns"] + 100
        e.validate_cycle(cycle)

    def test_narrowed_or_coarse_host_bracket_and_invalid_counter_rejected(self):
        for name, value in (("after_ns", 1), ("host_resolution_ns", 15625000), ("value", True)):
            point = endpoint_cycle()["point"]
            point[name] = value
            with self.subTest(name=name), self.assertRaises(c.Refusal):
                e.validate_point(point)

    def test_counter_outside_audit_bracket_rejected_and_wrap_not_overclaimed(self):
        cycle = endpoint_cycle()
        cycle["point"]["value"] += e.MAX_BRACKET_TICKS
        with self.assertRaises(c.Refusal):
            e.validate_cycle(cycle)
        result = e.evaluate([endpoint_cycle(i, raw_start=c.MASK - 5000) for i in range(17)])
        self.assertFalse(result["wrap_rejection_verified"])

    def test_boot_changes_across_point_and_between_cycles_rejected(self):
        cycle = endpoint_cycle()
        cycle["after"]["words"]["boot"][13] += 1
        with self.assertRaises(c.Refusal):
            e.validate_cycle(cycle)
        cycles = [endpoint_cycle(i) for i in range(17)]
        for side in ("before", "after"):
            cycles[8][side]["words"]["boot"][13] += 1
        with self.assertRaises(c.Refusal):
            e.evaluate(cycles)

    def test_fast_slow_stopped_and_inconclusive_endpoint_rates_rejected(self):
        for rate in (1_030_000, 970_000, 0, 1_019_999):
            with self.subTest(rate=rate), self.assertRaises(c.Refusal):
                e.evaluate([endpoint_cycle(i, rate=rate) for i in range(17)])

    def test_reset_and_total_window_rejected(self):
        cycles = [endpoint_cycle(i) for i in range(17)]
        cycles[9] = endpoint_cycle(9, raw_start=100)
        with self.assertRaises(c.Refusal):
            e.evaluate(cycles)
        with self.assertRaises(c.Refusal):
            e.evaluate([endpoint_cycle(i, period=1_000_000_000) for i in range(17)])

    def test_fixed_counter_transport_cannot_read_extra_words_or_retry(self):
        good = Connection([b"0x123\x1a"])
        self.assertEqual(c.ReadOnlyTcl(good).read_counter(), 0x123)
        self.assertEqual(good.sent, [b"read_memory 0x40000024 32 1\x1a"])
        for raw in (b"", b"1 2\x1a", b"Error\x1a"):
            reader = c.ReadOnlyTcl(Connection([raw]))
            with self.subTest(raw=raw), self.assertRaises((OSError, c.Refusal)):
                reader.read_counter()
            self.assertTrue(reader.failed)

    def test_collector_51_calls_17_cycles_and_all_raw_audits_retained(self):
        clock, events = Clock(), []
        clock.now = 1_000_000_000
        reader = EndpointReader(clock)
        result = e.collect(reader, ADDRESSES, events.append, clock.read, clock.sleep)
        self.assertEqual(reader.calls, ["audit", "point", "audit"] * 17)
        self.assertEqual(len([v for v in events if v["event"] == "endpoint-read"]), 51)
        self.assertEqual(len([v for v in events if v["event"] == "endpoint-cycle"]), 17)
        self.assertEqual(events[0]["raw_hex"], reader.last_raw.hex())
        self.assertEqual(result["samples"], 17)

    def test_collector_each_stage_failure_preserves_raw_and_never_retries(self):
        for index in range(3):
            clock, events = Clock(), []
            reader = EndpointReader(clock, fail_at=index)
            with self.subTest(index=index), self.assertRaises(OSError):
                e.collect(reader, ADDRESSES, events.append, clock.read, clock.sleep)
            self.assertEqual(len(reader.calls), index + 1)
            self.assertEqual(events[-1]["event"], "endpoint-read-error")
            self.assertEqual(events[-1]["raw_hex"], reader.last_raw.hex())

    def test_collector_slow_audit_or_point_stops_before_later_stage(self):
        for audit, point, calls in ((e.AUDIT_NS + 1, 2_000_000, 1),
                                    (60_000_000, e.POINT_NS + 1, 2)):
            clock, events = Clock(), []
            reader = EndpointReader(clock, audit_delay=audit, point_delay=point)
            with self.subTest(audit=audit, point=point), self.assertRaises(c.Refusal):
                e.collect(reader, ADDRESSES, events.append, clock.read, clock.sleep)
            self.assertEqual(len(reader.calls), calls)
            self.assertEqual(events[-1]["event"], "endpoint-read")


class ImageTests(unittest.TestCase):
    def test_actual_image_symbols_bound_to_dwarf_and_private_kernel_memory(self):
        self.assertEqual(set(IMAGE_PLAN["addresses"]), {"boot", "epoch", "source"})
        role = {"protected-app-timing": 8, "protected-reference-timing": 13}[IMAGE_PLAN["mode"]]
        self.assertEqual(IMAGE_PLAN["identity_words"], [0x43584944, 1, 32, 1, role, 0, 7, 0])
        self.assertFalse(IMAGE_PLAN["hardware_authorized"])
        self.assertFalse(IMAGE_PLAN["runtime_image_attested"])
        self.assertFalse(IMAGE_PLAN["physical_calibration_verified"])
        c.spans(IMAGE_PLAN["addresses"])
        self.assertEqual(len(c.spans(IMAGE_PLAN["addresses"])), 17)
        self.assertEqual(len(c.wire_spans(IMAGE_PLAN["addresses"])), 16)
        self.assertEqual(sum(n for _, n in c.wire_spans(IMAGE_PLAN["addresses"])), 42)

    def test_actual_role_is_required_and_other_measurement_role_is_rejected(self):
        import timing_calibration_image as image
        role = IMAGE_PLAN["identity_words"][4]
        layout = image.image_layout(IMAGE_DATA, role)
        self.assertEqual(layout["identity_words"], IMAGE_PLAN["identity_words"])
        for other in (13 if role == 8 else 8, 7, 11, 12, 14, True):
            with self.subTest(role=other), self.assertRaises(c.Refusal):
                image.image_layout(IMAGE_DATA, other)

    def test_wrong_architecture_and_endianness_rejected(self):
        import timing_calibration_image as image
        for offset, value in ((18, 3), (5, 2)):
            data = bytearray(IMAGE_DATA)
            data[offset] = value
            with self.subTest(offset=offset), self.assertRaises(Exception):
                image.image_layout(bytes(data), IMAGE_PLAN["identity_words"][4])

    def test_numeric_role_board_variant_flags_rejected(self):
        import timing_calibration_image as image
        from elftools.elf.elffile import ELFFile
        elf = ELFFile(io.BytesIO(IMAGE_DATA))
        offset = elf.get_section_by_name(".cortexos.identity")["sh_offset"]
        for index, value in ((0, 0), (1, 2), (2, 31), (3, 2), (4, 7), (5, 1), (6, 3), (7, 1)):
            data = bytearray(IMAGE_DATA)
            struct.pack_into("<I", data, offset + index * 4, value)
            with self.subTest(index=index), self.assertRaises(c.Refusal):
                image.image_layout(bytes(data), IMAGE_PLAN["identity_words"][4])

    def test_symbol_size_and_address_changes_rejected(self):
        import timing_calibration_image as image
        from elftools.elf.elffile import ELFFile
        elf = ELFFile(io.BytesIO(IMAGE_DATA))
        table = elf.get_section_by_name(".symtab")
        index = next(i for i, s in enumerate(table.iter_symbols()) if s.name == "CORTEXOS_TIMING_CLOCK")
        offset = table["sh_offset"] + index * table["sh_entsize"]
        for field, value in ((4, 0x20010000), (8, 60)):
            data = bytearray(IMAGE_DATA)
            struct.pack_into("<I", data, offset + field, value)
            with self.subTest(field=field), self.assertRaises(c.Refusal):
                image.image_layout(bytes(data), IMAGE_PLAN["identity_words"][4])

    def test_dwarf_field_order_change_rejected(self):
        import timing_calibration_image as image
        from elftools.elf.elffile import ELFFile
        elf = ELFFile(io.BytesIO(IMAGE_DATA))
        dwarf = elf.get_dwarf_info()
        die_offset = IMAGE_PLAN["symbols"]["epoch"]["type_die"]
        die = next(d for cu in dwarf.iter_CUs() for d in cu.iter_DIEs() if d.offset == die_offset)
        field = next(d for d in die.iter_children() if d.tag == "DW_TAG_member"
                     and d.attributes["DW_AT_name"].value == b"last")
        attribute = field.attributes["DW_AT_data_member_location"]
        self.assertEqual(attribute.form, "DW_FORM_data1")
        data = bytearray(IMAGE_DATA)
        offset = elf.get_section_by_name(".debug_info")["sh_offset"] + attribute.offset
        self.assertEqual(data[offset], 8)
        data[offset] = 4
        with self.assertRaises(c.Refusal):
            image.image_layout(bytes(data), IMAGE_PLAN["identity_words"][4])


def main():
    global IMAGE_DATA, IMAGE_PLAN
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build-meta", type=Path)
    args = parser.parse_args()
    run = ROOT / "runs/timing-calibration-tests" / (datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid4().hex[:6])
    run.mkdir(parents=True)
    sources = {}
    files = [Path(__file__).resolve(), Path(c.__file__).resolve(), Path(e.__file__).resolve()]
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(CalibrationTests)
    suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(EndpointTests))
    if args.build_meta:
        import timing_calibration_image as image
        files.append(Path(image.__file__).resolve())
        try:
            IMAGE_PLAN = image.prepare(args.build_meta, ROOT)
            IMAGE_DATA = (args.build_meta.resolve().parent / "CortexOS.elf").read_bytes()
            files.extend(ROOT / name for name in IMAGE_PLAN["inputs"])
            suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(ImageTests))
        except Exception as error:
            receipt = {"status": "preflight-failed", "error": str(error), "tests": 0,
                       "hardware_access": False, "physical_calibration_verified": False,
                       "sources": {p.relative_to(ROOT).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest().upper()
                                   for p in files}}
            (run / "result.json").write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
            print(json.dumps(receipt, indent=2))
            print(f"Artifacts: {run}")
            return 1
    for path in files:
        name = path.relative_to(ROOT).as_posix()
        data = path.read_bytes()
        sources[name] = hashlib.sha256(data).hexdigest().upper()
        snapshot = run / "inputs" / name
        snapshot.parent.mkdir(parents=True, exist_ok=True)
        snapshot.write_bytes(data)
    output = io.StringIO()
    started = datetime.now(timezone.utc).isoformat()
    result = unittest.TextTestRunner(stream=output, verbosity=2).run(suite)
    log = output.getvalue()
    (run / "tests.log").write_text(log, encoding="utf-8")
    receipt = {"started_utc": started, "finished_utc": datetime.now(timezone.utc).isoformat(),
               "tests": result.testsRun, "failures": len(result.failures), "errors": len(result.errors),
               "status": "passed" if result.wasSuccessful() else "failed", "sources": sources,
               "hardware_access": False, "physical_calibration_verified": False,
               "rust_tests": 0, "qemu_executions": 0}
    (run / "result.json").write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
    print(log, end="")
    print(f"Artifacts: {run}")
    return 0 if result.wasSuccessful() else 1


if __name__ == "__main__":
    raise SystemExit(main())
