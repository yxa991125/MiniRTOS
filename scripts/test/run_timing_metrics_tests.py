"""Offline actual-ELF binding and synthetic frozen-readout tests; no device I/O."""
import argparse
from copy import deepcopy
from datetime import datetime, timezone
import hashlib
import io
import json
from pathlib import Path
import struct
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/lib"))
import timing_metrics as m
import timing_metrics_image as image
import timing_hil as h
import timing_metrics_load_cases as load_cases
import timing_metrics_error_cases as error_cases
import timing_metrics_pressure_cases as pressure_cases
from elftools.elf.elffile import ELFFile
from run_timing_calibration_tests import Connection, Clock, sample as clock_sample


def zero(layout):
    if layout["kind"] == "struct":
        return {k: zero(v["type"]) for k, v in layout["fields"].items()}
    if layout["kind"] == "array":
        return [zero(layout["item"]) for _ in range(layout["count"])]
    return 0


def encode(value, layout):
    data = bytearray(layout["bytes"])
    if layout["kind"] == "struct":
        for key, row in layout["fields"].items():
            raw = encode(value[key], row["type"])
            data[row["offset"]:row["offset"] + len(raw)] = raw
    elif layout["kind"] == "array":
        size = layout["item"]["bytes"]
        for i, item in enumerate(value):
            data[i * size:(i + 1) * size] = encode(item, layout["item"])
    else:
        data[:] = int(value).to_bytes(len(data), "little")
    return bytes(data)


def hist(value, count=1, budget=100):
    bins = [0] * 16
    bins[min(15, max(1, value).bit_length() - 1)] = count
    return {"bins": bins, "maximum": value, "exceeded": count if value > budget else 0}


def witness(value):
    return {"wall_delta_us": value - 1, "cycles": value * 84, "upper_us": value}


def fixture(plan):
    raw = {k: zero(v["layout"]) for k, v in plan["metrics"].items()}
    svc, ready = m.unbank(raw["svc"]), m.unbank(raw["ready"])
    svc["classes"][1].update(histogram=hist(10, 4), blocked=1)
    svc["largest"].update(sample=witness(10), operation=1)
    for mask in raw["mask"][:5]:
        m.unbank(mask).update(histogram=hist(10), largest=witness(10))
    for task in ready["tasks"][:4]:
        task["epoch"].update(generation=1, flags=1, queue_since=100, response_since=100)
        task.update(selected=hist(25, budget=20_000), responded=hist(30, budget=20_000))
    ready["totals"].update(published=4, selected=4, responses_started=4, responses_completed=4)
    raw["window"]["phase"]["v"]["value"] = 4
    raw["window"]["end_lo"]["v"]["value"] = 120_000_000
    if "svc_observed_cycles" in raw["window"]:
        raw["window"]["svc_observed_cycles"]["v"]["value"] = 1000
    if "svc_published_cycles_64" in raw["window"]:
        raw["window"]["svc_published_cycles_64"]["v"]["value"] = 16
    if 'svc_envelope' in plan and 'handler_cycles' in m.unbank(raw['mask'][1]):
        m.unbank(raw['mask'][1])['handler_cycles']=(1100<<16)|1200
    return raw


def pack(plan, raw):
    return {k: encode(v, plan["metrics"][k]["layout"]) for k, v in raw.items()}


class Reader:
    last_raw = b"synthetic-read-not-hardware"

    def __init__(self, plan, clock, mutate=None, failure=None, waiting=0, delay=1_000_000):
        self.plan, self.clock = plan, clock
        self.payloads = pack(plan, fixture(plan))
        self.mutate, self.failure, self.waiting, self.delay = mutate, failure, waiting, delay
        self.calls, self.audit_count, self.window_count = [], 0, 0

    def get(self, key, value):
        self.calls.append(key)
        self.clock.now += self.delay
        if len(self.calls) == self.failure:
            raise OSError("injected partial transport failure")
        return self.mutate(len(self.calls), key, value) if self.mutate else value

    def read(self, addresses):
        self.audit_count += 1
        return self.get("clock", clock_sample(self.audit_count)["words"])

    def read_metric(self, key):
        data = self.payloads[key]
        if key == "window":
            self.window_count += 1
            if self.window_count <= self.waiting:
                raw = fixture(self.plan)
                raw["window"]["phase"]["v"]["value"] = 2
                data = pack(self.plan, raw)["window"]
        return self.get(key, data)


class Tests(unittest.TestCase):
    def setUp(self):
        self.raw = fixture(self.plan)

    def evaluate(self):
        return m.evaluate(self.plan, pack(self.plan, self.raw))

    def refused(self):
        with self.assertRaises(m.c.Refusal):
            self.evaluate()

    def collect(self, reader, clock, events):
        return m.collect(reader, self.plan, events.append, now=clock.read, sleep=clock.sleep)

    def test_actual_role13_layout_and_budget(self):
        self.assertEqual(set(self.plan["metrics"]), set(image.SIZES))
        evidence = json.loads(self.tools.budget_evidence.read_text(encoding="utf-8-sig"))
        self.assertGreater(len(evidence["inputs"]), 0)
        self.assertEqual(self.plan["resource_evidence"]["verified_inputs"], len(evidence["inputs"]))
        self.assertEqual(sum(v["bytes"] for v in self.plan["metrics"].values()), 4008)
        self.assertFalse(self.plan["resource_evidence"]["margin_accepted"])
        self.assertEqual(self.plan["metrics"]["mask"]["layout"]["count"], 6)

    def test_synthetic_readout_not_performance_or_coverage_acceptance(self):
        result = self.evaluate()
        self.assertTrue(result["metrics_readout_verified"])
        self.assertTrue(result["nominal_budgets_within"])
        for key in ("workload_coverage_accepted", "physical_calibration_verified", "counter_rate_accepted",
                    "reset_absence_proven", "runtime_margin_accepted", "timing_performance_accepted", "complete_goal"):
            self.assertIs(result[key], False)
        self.assertTrue(result["unobserved"]["svc_operations"])
        self.assertEqual(result["svc"]["classes"][1]["returned"], 3)

    def test_empty_banks_are_reported_as_missing_coverage_not_success(self):
        self.raw["svc"] = zero(self.plan["metrics"]["svc"]["layout"])
        if "svc_observed_cycles" in self.raw["window"]:
            self.raw["window"]["svc_observed_cycles"]["v"]["value"] = 0
        if "svc_published_cycles_64" in self.raw["window"]:
            self.raw["window"]["svc_published_cycles_64"]["v"]["value"] = 0
        self.raw["mask"] = zero(self.plan["metrics"]["mask"]["layout"])
        ready = m.unbank(self.raw["ready"])
        for task in ready["tasks"][:4]:
            task.update(selected=hist(1, 0), responded=hist(1, 0))
            task["selected"]["maximum"] = task["responded"]["maximum"] = 0
        ready["totals"] = {k: 0 for k in ready["totals"]}
        result = self.evaluate()
        self.assertEqual(result["unobserved"]["ready_roles"], m.ROLES)
        self.assertFalse(result["workload_coverage_accepted"])
        m.unbank(self.raw["svc"])["largest"]["operation"] = 1
        self.refused()

    def test_only_idle_missing_is_not_hidden_by_other_in_budget_samples(self):
        svc = m.unbank(self.raw["svc"])
        for operation, row in enumerate(svc["classes"]):
            row.update(histogram=hist(10), blocked=0, rejected=int(operation == 0))
        # All other classes and all four runnable roles have valid samples.
        self.raw["mask"][0] = zero(self.plan["metrics"]["mask"]["layout"]["item"])
        result = self.evaluate()
        self.assertTrue(result["nominal_budgets_within"])
        self.assertEqual(result["unobserved"], {"svc_operations": [], "mask_contexts": ["idle"], "ready_roles": []})
        self.assertFalse(result["workload_coverage_accepted"])
        self.assertFalse(result["timing_performance_accepted"])
        m.unbank(self.raw["mask"][0]).update(histogram=hist(10), largest=witness(10))
        control = self.evaluate()
        self.assertEqual(control["unobserved"], {"svc_operations": [], "mask_contexts": [], "ready_roles": []})
        self.assertFalse(control["timing_performance_accepted"])

    def test_payload_set_and_lengths(self):
        baseline = pack(self.plan, self.raw)
        for key in image.SIZES:
            for delta in (-4, 4):
                data = dict(baseline)
                data[key] = data[key][:delta] if delta < 0 else data[key] + bytes(delta)
                with self.subTest(key=key, delta=delta), self.assertRaises(m.c.Refusal):
                    m.evaluate(self.plan, data)
        for data in ({k: v for k, v in baseline.items() if k != "svc"}, {**baseline, "other": b""}):
            with self.assertRaises(m.c.Refusal):
                m.evaluate(self.plan, data)

    def test_frozen_phase_invalid_and_all_owners(self):
        for phase in (0, 1, 2, 3, 5, 255):
            with self.subTest(phase=phase):
                self.raw["window"]["phase"]["v"]["value"] = phase
                self.refused()
        self.raw = fixture(self.plan)
        for invalid in (1, 2, 255):
            self.raw["window"]["invalid"]["v"]["value"] = invalid
            self.refused()
        for i in range(7):
            self.raw = fixture(self.plan)
            self.raw["window"]["owners"][i]["v"]["value"] = 1
            with self.subTest(owner=i): self.refused()

    def test_mask_boolean_and_drain_state(self):
        for key in ("active", "publishing"):
            for value in (1, 2, 255):
                self.raw = fixture(self.plan)
                m.unbank(self.raw["mask"][0])["epoch"][key] = value
                with self.subTest(key=key, value=value): self.refused()

    def test_all_accounting_fault_flags_rejected_except_nominal_budget(self):
        for bit in range(31):
            for bank in ("svc", "ready", "mask"):
                self.raw = fixture(self.plan)
                row = self.raw[bank][0] if bank == "mask" else self.raw[bank]
                m.unbank(row)["faults"]["flags"] = 1 << bit
                with self.subTest(bit=bit, bank=bank): self.refused()

    def test_rejected_samples_cannot_be_hidden(self):
        for bank in ("svc", "ready", "mask"):
            self.raw = fixture(self.plan)
            row = self.raw[bank][0] if bank == "mask" else self.raw[bank]
            m.unbank(row)["faults"]["rejected_samples"] = 1
            with self.subTest(bank=bank): self.refused()

    def test_svc_overrun_retained_as_nominal_failure_not_corruption(self):
        svc = m.unbank(self.raw["svc"])
        svc["classes"][1]["histogram"] = hist(101, 4)
        svc["largest"]["sample"] = witness(101)
        svc["faults"]["flags"] = m.BUDGET_FAULT
        if "svc_observed_cycles" in self.raw["window"]:
            self.raw["window"]["svc_observed_cycles"]["v"]["value"] = 101*84+100
        if "svc_published_cycles_64" in self.raw["window"]:
            self.raw["window"]["svc_published_cycles_64"]["v"]["value"] = (101*84+100+63)//64
        result = self.evaluate()
        self.assertTrue(result["metrics_readout_verified"])
        self.assertFalse(result["nominal_budgets_within"])
        self.assertEqual(result["svc"]["classes"][1]["histogram"]["exceeded"], 4)

    def test_extra_svc_observation_is_explicit_not_a_complete_time_bound(self):
        result=self.evaluate()
        if "svc_observed_cycles" not in self.raw["window"]:
            self.assertNotIn("svc_cost_observation",result)
            return
        observed=result["svc_cost_observation"]
        self.assertEqual(observed["maximum_cycles"],1000)
        self.assertFalse(observed["full_processing_cost_verified"])
        self.assertFalse(observed["physical_calibration_verified"])
        self.raw["window"]["svc_observed_cycles"]["v"]["value"]=10000
        if "svc_published_cycles_64" in self.raw["window"]:
            self.raw["window"]["svc_published_cycles_64"]["v"]["value"] = (10000+63)//64
        result=self.evaluate()
        self.assertFalse(result["nominal_budgets_within"])
        self.assertEqual(result["svc"]["classes"][1]["histogram"]["maximum"],10)

    def test_extra_svc_missing_saturated_or_smaller_witness_refused(self):
        if "svc_observed_cycles" not in self.raw["window"]:
            self.assertNotIn("svc_observed_cycles",self.evaluate()["window"])
            return
        for cycles in (0,65535,839):
            self.raw=fixture(self.plan)
            self.raw["window"]["svc_observed_cycles"]["v"]["value"]=cycles
            with self.subTest(cycles=cycles):self.refused()

    def test_mask_and_response_overruns_retained(self):
        for mode in ("mask", "selected", "responded", "overdue"):
            self.raw = fixture(self.plan)
            if mode == "mask":
                row = m.unbank(self.raw["mask"][4])
                row.update(histogram=hist(101), largest=witness(101))
            else:
                row = m.unbank(self.raw["ready"])
                if mode == "overdue": row["totals"]["overdue"] = 1
                else: row["tasks"][0][mode] = hist(20_001, budget=20_000)
            row["faults"]["flags"] = m.BUDGET_FAULT
            with self.subTest(mode=mode):
                self.assertFalse(self.evaluate()["nominal_budgets_within"])

    def test_budget_bit_must_match_samples(self):
        for bank in ("svc", "ready", "mask"):
            self.raw = fixture(self.plan)
            row = self.raw[bank][0] if bank == "mask" else self.raw[bank]
            m.unbank(row)["faults"]["flags"] = m.BUDGET_FAULT
            self.refused()

    def test_svc_outcome_conservation_and_unknown_class(self):
        svc = m.unbank(self.raw["svc"])
        svc["classes"][1]["blocked"] = 5
        self.refused()
        self.raw = fixture(self.plan)
        svc = m.unbank(self.raw["svc"])
        svc["classes"][0].update(histogram=hist(5), blocked=1)
        self.refused()
        svc["classes"][0].update(blocked=0, rejected=1)
        self.assertTrue(self.evaluate()["metrics_readout_verified"])

    def test_processing_witness_fields_and_operation(self):
        for key, value in (("wall_delta_us", 1_000_001), ("cycles", 0), ("cycles", 10000), ("upper_us", 11)):
            self.raw = fixture(self.plan)
            m.unbank(self.raw["svc"])["largest"]["sample"][key] = value
            with self.subTest(key=key, value=value): self.refused()
        for operation in (2, 30, 0xFFFFFFFF):
            self.raw = fixture(self.plan)
            m.unbank(self.raw["svc"])["largest"]["operation"] = operation
            self.refused()

    def test_histogram_metadata_and_highest_bin(self):
        for key, value in (("maximum", 0), ("maximum", 32), ("exceeded", 5), ("exceeded", 1)):
            self.raw = fixture(self.plan)
            m.unbank(self.raw["svc"])["classes"][1]["histogram"][key] = value
            with self.subTest(key=key, value=value): self.refused()
        self.raw = fixture(self.plan)
        m.unbank(self.raw["svc"])["classes"][2]["histogram"]["maximum"] = 1
        self.refused()

    def test_histogram_overrun_count_bound_by_bin_ranges(self):
        row = hist(256, count=3)
        row["exceeded"] = 1
        with self.assertRaises(m.c.Refusal): m.histogram(row, 100)

    def test_percentiles_are_bin_ranges_with_wide_counts(self):
        row = {"bins": [0] * 16, "maximum": 32768, "exceeded": 0xFFFFFFFF}
        row["bins"][0], row["bins"][15] = 0xFFFFFFFF, 0xFFFFFFFF
        result = m.histogram(row, 100)
        self.assertEqual(result["count"], 2 * 0xFFFFFFFF)
        self.assertEqual(result["percentile_bin_ranges_us"]["50"], [0, 1])
        self.assertEqual(result["percentile_bin_ranges_us"]["99"], [32768, 0xFFFFFFFF])
        self.assertIsNone(m.histogram({"bins": [0] * 16, "maximum": 0, "exceeded": 0}, 100)["percentile_bin_ranges_us"]["99"])

    def test_capture_slot_cannot_acquire_samples_or_epoch(self):
        for mode in ("sample", "epoch"):
            self.raw = fixture(self.plan)
            row = m.unbank(self.raw["mask"][5])
            if mode == "sample": row.update(histogram=hist(10), largest=witness(10))
            else: row["epoch"]["micros"] = 1
            self.refused()

    def test_ready_generation_flags_and_unused_slot(self):
        for key, value in (("generation", 0), ("generation", 2), ("flags", 0), ("flags", 3), ("flags", 5), ("flags", 9), ("flags", 17)):
            self.raw = fixture(self.plan)
            m.unbank(self.raw["ready"])["tasks"][0]["epoch"][key] = value
            with self.subTest(key=key, value=value): self.refused()
        for key in ("generation", "flags", "queue_since", "response_since"):
            self.raw = fixture(self.plan)
            m.unbank(self.raw["ready"])["tasks"][4]["epoch"][key] = 1
            self.refused()

    def test_every_ready_total_conserved_or_bounded(self):
        for key in m.unbank(self.raw["ready"])["totals"]:
            self.raw = fixture(self.plan)
            totals = m.unbank(self.raw["ready"])["totals"]
            totals[key] += 1 if key != "overdue" else 5
            with self.subTest(key=key): self.refused()

    def test_coalesced_selection_is_not_rejected_as_duplicate(self):
        row = m.unbank(self.raw["ready"])
        row["tasks"][0]["selected"] = hist(25, 2, budget=20_000)
        row["totals"].update(published=5, selected=5, coalesced=1)
        self.assertTrue(self.evaluate()["metrics_readout_verified"])

    def test_region_size_alignment_overlap_and_unknown(self):
        for mode in ("size", "unaligned", "outside", "overlap", "missing", "extra"):
            plan = deepcopy(self.plan)
            if mode == "size": plan["metrics"]["svc"]["bytes"] += 4
            if mode == "unaligned": plan["metrics"]["svc"]["address"] += 1
            if mode == "outside": plan["metrics"]["svc"]["address"] = 0x20010000 - 4
            if mode == "overlap": plan["metrics"]["svc"]["address"] = plan["metrics"]["ready"]["address"]
            if mode == "missing": del plan["metrics"]["svc"]
            if mode == "extra": plan["metrics"]["evil"] = plan["metrics"]["svc"]
            connection = Connection([])
            with self.subTest(mode=mode), self.assertRaises(m.c.Refusal): m.MetricsReader(connection, plan)
            self.assertEqual(connection.sent, [])

    def test_read_requests_are_fixed_bound_spans_and_plan_mutation_cannot_redirect(self):
        plan = deepcopy(self.plan)
        for key, size in image.SIZES.items():
            address = plan["metrics"][key]["address"]
            requests, replies, payload, offset = [], [], [], 0
            while offset < size:
                at = address + offset
                end = min(address + size, at + 256, (at // 1024 + 1) * 1024)
                count = (end - at) // 4
                values = list(range(offset // 4, offset // 4 + count))
                requests.append(f"read_memory 0x{at:08x} 32 {count}".encode() + b"\x1a")
                replies.append(" ".join(hex(v) for v in values).encode() + b"\x1a")
                payload.extend(values)
                offset += count * 4
            connection = Connection(replies.copy())
            reader = m.MetricsReader(connection, plan)
            plan["metrics"][key]["address"] = 0
            self.assertEqual(reader.read_metric(key), struct.pack("<" + "I" * len(payload), *payload))
            self.assertEqual(connection.sent, requests)
            self.assertEqual([bytes.fromhex(row["raw_hex"]) for row in reader.last_chunks], replies)
            self.assertEqual(sum(row["words"] for row in reader.last_chunks), size // 4)
            for row in reader.last_chunks:
                self.assertTrue(0 < row["words"] <= 64)
                self.assertEqual(row["address"] // 1024, (row["address"] + row["words"] * 4 - 1) // 1024)
            plan = deepcopy(self.plan)

    def test_middle_chunk_failure_retains_trace_and_stops_without_retry(self):
        address = self.plan["metrics"]["svc"]["address"]
        count = min(64, (1024 - address % 1024) // 4)
        first = b" ".join([b"0"] * count) + b"\x1a"
        for bad in (b"error\x1a", b"0\x1a", b"\xff\x1a", b"0"):
            connection = Connection([first, bad])
            reader = m.MetricsReader(connection, self.plan)
            with self.subTest(bad=bad), self.assertRaises(m.c.Refusal): reader.read_metric("svc")
            self.assertEqual(len(connection.sent), 2)
            self.assertEqual(len(reader.last_chunks), 2)
            self.assertEqual(reader.last_chunks[0]["raw_hex"], first.hex())
            self.assertEqual(reader.last_chunks[1]["raw_hex"], bad.hex())
            self.assertEqual(reader.last_chunks[1]["address"], address + count * 4)
            with self.assertRaises(m.c.Refusal): reader.read_metric("mask")
            self.assertEqual(len(connection.sent), 2)

    def test_collector_retains_chunk_evidence_on_success_and_failure(self):
        trace = [{"address": self.plan["metrics"]["svc"]["address"], "words": 64, "raw_hex": "test-trace"}]
        for failure in (None, 4):
            clock, events = Clock(), []
            reader = Reader(self.plan, clock, failure=failure)
            reader.last_chunks = trace
            if failure is None:
                self.assertTrue(self.collect(reader, clock, events)["metrics_readout_verified"])
                svc = next(e for e in events if e.get("label") == "svc")
                self.assertEqual(svc["chunks"], trace)
                self.assertTrue(all(e["chunks"] == [] for e in events if e["event"] == "metrics-clock-audit"))
            else:
                with self.assertRaises(OSError): self.collect(reader, clock, events)
                self.assertEqual(events[-1]["event"], "metrics-read-error")
                self.assertEqual(events[-1]["label"], "svc")
                self.assertEqual(events[-1]["chunks"], trace)

    def test_bad_reply_or_selector_latches_transport_without_retry(self):
        for reply in (b"0\x1a", b"error\x1a", b"\xff\x1a", b"0", b"0\x1aextra", b"9" * 16386):
            connection = Connection([reply])
            reader = m.MetricsReader(connection, self.plan)
            with self.subTest(reply=reply[:20]), self.assertRaises(m.c.Refusal): reader.read_metric("svc")
            sent = len(connection.sent)
            with self.assertRaises(m.c.Refusal): reader.read_metric("svc")
            self.assertEqual(len(connection.sent), sent)
        connection = Connection([])
        reader = m.MetricsReader(connection, self.plan)
        with self.assertRaises(m.c.Refusal): reader.read_metric("svc; halt")
        self.assertEqual(connection.sent, [])

    def test_nonloopback_reader_refused(self):
        with self.assertRaises(m.c.Refusal): m.MetricsReader(Connection([], host="192.0.2.1"), self.plan)

    def test_collector_waits_for_freeze_and_records_every_read(self):
        clock, events = Clock(), []
        reader = Reader(self.plan, clock, waiting=2)
        result = self.collect(reader, clock, events)
        self.assertTrue(result["metrics_readout_verified"])
        self.assertEqual(reader.calls, ["clock", "window", "window", "window", "clock", "svc", "mask", "ready", "window", "clock"])
        self.assertEqual(len(events), len(reader.calls) + 2)
        self.assertEqual(events[0]["event"], "metrics-host-clock")
        self.assertTrue(all("raw_hex" in event for event in events[1:-1]))

    def test_collector_freeze_timeout_does_not_retry_capture(self):
        clock, events = Clock(), []
        reader = Reader(self.plan, clock, waiting=1000)
        with self.assertRaisesRegex(m.c.Refusal, "deadline|did not freeze"): self.collect(reader, clock, events)
        self.assertNotIn("svc", reader.calls)
        self.assertLessEqual(len(reader.calls), 526)

    def test_collector_failure_stops_at_first_sample_with_raw_error(self):
        for at in range(1, 9):
            clock, events = Clock(), []
            reader = Reader(self.plan, clock, failure=at)
            with self.subTest(at=at), self.assertRaises(OSError): self.collect(reader, clock, events)
            self.assertEqual(len(reader.calls), at)
            self.assertEqual(events[-1]["event"], "metrics-read-error")
            self.assertTrue(events[-1]["raw_hex"])

    def test_collector_refuses_changed_header_or_clock(self):
        for mode in ("header", "clock"):
            def mutate(index, key, value):
                if mode == "header" and index == 7:
                    row = fixture(self.plan)
                    row["window"]["end_lo"]["v"]["value"] += 1
                    return pack(self.plan, row)["window"]
                if mode == "clock" and index == 8:
                    value["enable"][0] |= 2
                return value
            clock, events = Clock(), []
            reader = Reader(self.plan, clock, mutate=mutate)
            with self.subTest(mode=mode), self.assertRaises(m.c.Refusal): self.collect(reader, clock, events)
            self.assertEqual(len(reader.calls), 8)

    def test_collector_clock_audit_deadline(self):
        clock, events = Clock(), []
        reader = Reader(self.plan, clock, delay=100_000_001)
        with self.assertRaisesRegex(m.c.Refusal, "100 ms"): self.collect(reader, clock, events)
        self.assertEqual(reader.calls, ["clock"])
        self.assertEqual(events[1]["event"], "metrics-clock-audit")

    def test_collector_snapshot_deadline_and_host_reversal(self):
        for mode in ("snapshot", "reversal"):
            clock, events = Clock(), []
            def mutate(index, key, value):
                if index == 4:
                    clock.now += 16_000_000_000 if mode == "snapshot" else -2_000_000
                return value
            reader = Reader(self.plan, clock, mutate=mutate)
            with self.subTest(mode=mode), self.assertRaises(m.c.Refusal): self.collect(reader, clock, events)
            self.assertTrue(any(event.get("label") == "svc" for event in events))

    def test_collector_overrun_is_returned_and_not_lost(self):
        clock, events = Clock(), []
        reader = Reader(self.plan, clock)
        row = m.unbank(self.raw["mask"][0])
        row.update(histogram=hist(101), largest=witness(101))
        row["faults"]["flags"] = m.BUDGET_FAULT
        reader.payloads = pack(self.plan, self.raw)
        self.assertFalse(self.collect(reader, clock, events)["nominal_budgets_within"])
        self.assertFalse(events[-1]["nominal_budgets_within"])

    def test_metrics_hil_selection_rejected_before_any_device_stage(self):
        cases = [dict(metrics=True), dict(budget_evidence="x"),
                 *[dict(metrics=True, budget_evidence="x", **row) for row in
                   (dict(clock_fixture=True), dict(read_latency_diagnostic=True), dict(boundary="reset"),
                    dict(boundary="natural-wrap"), dict(timing_protocol="endpoint-v2"))]]
        for values in cases:
            with tempfile.TemporaryDirectory() as directory:
                backend = h.MetricsBackend(SimpleNamespace(**values), Path(directory))
                with self.subTest(values=values), self.assertRaises(m.c.Refusal): backend.preflight()
                self.assertFalse(backend.hardware_access)
                self.assertEqual(list(Path(directory).iterdir()), [])

    def test_metrics_hil_inherits_formal_hardware_stages(self):
        for key in ("identify", "flash", "readback", "reset", "invoke", "preflight"):
            self.assertIs(getattr(h.MetricsBackend, key), getattr(h.Backend, key))
        backend = h.MetricsBackend(SimpleNamespace(), Path("unused"))
        backend.plan = self.plan
        with patch.object(h.metrics, "collect", return_value={"nominal_budgets_within": False}) as collect:
            filename, result = backend.capture("reader", "emit", False)
            self.assertEqual(filename, "frozen-metrics.json")
            self.assertFalse(result["nominal_budgets_within"])
            collect.assert_called_once_with("reader", self.plan, "emit")
        with self.assertRaises(m.c.Refusal): backend.capture(None, None, True)

    def test_metrics_hil_main_preserves_overrun_and_never_accepts_counter_rate(self):
        for state in ("within", "overrun", "failure"):
            with tempfile.TemporaryDirectory() as directory:
                argv = ["timing_hil.py", "--build-meta", "unused", "--openocd", "unused", "--openocd-scripts", "unused",
                        "--probe-rs", "unused", "--powershell", "unused", "--probe", "unused", "--port", "unused",
                        "--confirmed-f411", "--motion-disconnected", "--metrics", "--budget-evidence", "unused"]
                observation = {"nominal_budgets_within": state == "within", "metrics_readout_verified": True}
                with patch.object(h, "ROOT", Path(directory)), patch.object(sys, "argv", argv), patch("sys.stdout", io.StringIO()), \
                     patch.object(h, "sequence", side_effect=m.c.Refusal("injected") if state == "failure" else None,
                                  return_value=observation):
                    code = h.main()
                result = json.loads(next(Path(directory).glob("runs/mpu-timing-metrics-hil/*/result.json")).read_text())
                self.assertEqual(code, 0 if state == "within" else 1)
                for key in ("counter_rate_accepted", "full_v1_accepted", "timing_performance_accepted", "workload_coverage_accepted"):
                    self.assertFalse(result[key])
                self.assertEqual(result["status"], {"within": "frozen-metrics-readout-only", "overrun": "nominal-budget-exceeded", "failure": "failed"}[state])

    def test_metrics_powershell_mutual_exclusion_before_tool_or_device_access(self):
        base = [str(self.tools.powershell), "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File",
                str(ROOT / "scripts/test/run_mpu_hil.ps1"), "-BuildMeta", "unused", "-Probe", "unused", "-Port", "unused",
                "-ConfirmF411", "-MotionDisconnected"]
        cases = [(["-TimingMetrics"], "required together"), (["-TimingBudgetEvidence", "unused"], "required together")]
        for flag in ("-TimingCalibration", "-TimingProbe", "-TimingReadDiagnostic", "-AppIsolationProbe", "-ReferenceReadDiagnostic"):
            cases.append((["-TimingMetrics", "-TimingBudgetEvidence", "unused", flag], "cannot be combined"))
        cases.append((["-TimingMetrics", "-TimingBudgetEvidence", "unused", "-TimingProtocol", "endpoint-v2"], "cannot be combined"))
        for flags, message in cases:
            process = h.subprocess.run(base + flags, capture_output=True, timeout=20, creationflags=h.subprocess.CREATE_NO_WINDOW)
            with self.subTest(flags=flags):
                self.assertNotEqual(process.returncode, 0)
                self.assertIn(message.encode(), process.stderr)

    def test_real_formal_preflight_pins_metrics_and_existing_stages_without_hardware(self):
        with tempfile.TemporaryDirectory() as directory:
            backend = h.MetricsBackend(self.tools, Path(directory))
            backend.preflight()
            self.assertFalse(backend.hardware_access)
            self.assertEqual(backend.board_state, "untouched")
            self.assertEqual(backend.plan["timing_protocol"], m.PROTOCOL)
            self.assertEqual(backend.plan["sampling"]["measurement_bytes"], 4008)
            for path in (Path(m.__file__), Path(image.__file__), self.tools.budget_evidence):
                self.assertIn(str(path.resolve()), backend.pins)
            self.assertEqual(image.image.sha(backend.elf.read_bytes()), self.plan["firmware_sha256"])

    def test_budget_evidence_wrong_candidate_missing_inputs_or_drift_rejected(self):
        baseline = json.loads(self.tools.budget_evidence.read_text(encoding="utf-8-sig"))
        for mode in ("candidate", "missing", "drift", "msp", "psp"):
            evidence = deepcopy(baseline)
            row = next(row for row in evidence["profiles"] if row["profile"] == self.plan["profile"])
            if mode == "candidate": row["elf_sha256"] = "0" * 64
            if mode == "missing": evidence["inputs"] = {}
            if mode == "drift": evidence["inputs"]["src/task/timing_state.rs"] = "0" * 64
            if mode == "msp": row["lifecycle_msp_bytes"] = 8193
            if mode == "psp": row["basic_psp"]["command"]["bound_difference_bytes"] = 65
            with tempfile.TemporaryDirectory(dir=ROOT / "runs") as directory:
                path = Path(directory) / "budget.json"
                path.write_text(json.dumps(evidence), encoding="utf-8")
                source_plan = deepcopy(self.plan)
                source_plan["inputs"].pop(self.plan["resource_evidence"]["path"])
                with patch.object(image.image, "prepare", return_value=source_plan), self.subTest(mode=mode), self.assertRaises(m.c.Refusal):
                    image.prepare(self.tools.build_meta, ROOT, path)

    def test_native_symbol_size_type_address_and_missing_name_rejected(self):
        elf = ELFFile(io.BytesIO(self.data))
        table = elf.get_section_by_name(".symtab")
        index, symbol = next((i, s) for i, s in enumerate(table.iter_symbols()) if s.name == image.SYMBOLS["mask"])
        offset = table["sh_offset"] + index * table["sh_entsize"]
        for field, value in ((8, 784), (4, symbol["st_value"] + 4), (0, 0)):
            data = bytearray(self.data)
            struct.pack_into("<I", data, offset + field, value)
            with self.subTest(field=field), self.assertRaises(m.c.Refusal): image.metric_layout(bytes(data))
        data = bytearray(self.data)
        data[offset + 12] = (data[offset + 12] & 0xF0) | 2
        with self.assertRaises(m.c.Refusal): image.metric_layout(bytes(data))

    def test_native_dwarf_array_count_and_structure_size_rejected(self):
        elf = ELFFile(io.BytesIO(self.data))
        dwarf = elf.get_dwarf_info()
        mask_type = self.plan["metrics"]["mask"]["layout"]
        array_die = dwarf.get_DIE_from_refaddr(mask_type["die"])
        dimension = next(d for d in array_die.iter_children() if d.tag == "DW_TAG_subrange_type")
        bank = dwarf.get_DIE_from_refaddr(mask_type["item"]["die"])
        for die, key, value in ((dimension, "DW_AT_count", 7), (bank, "DW_AT_byte_size", 111)):
            attr = die.attributes[key]
            self.assertIn(attr.form, ("DW_FORM_data1", "DW_FORM_data2", "DW_FORM_data4"))
            width = {"DW_FORM_data1": 1, "DW_FORM_data2": 2, "DW_FORM_data4": 4}[attr.form]
            data = bytearray(self.data)
            section = elf.get_section_by_name(".debug_info")
            at = section["sh_offset"] + attr.offset
            self.assertEqual(int.from_bytes(data[at:at + width], "little"), attr.value)
            data[at:at + width] = value.to_bytes(width, "little")
            with self.subTest(key=key), self.assertRaises(m.c.Refusal): image.metric_layout(bytes(data))

    def test_bad_elf_and_nonreference_identity_rejected(self):
        for data in (b"", b"not an ELF", self.legacy_data):
            with self.assertRaises(m.c.Refusal): image.metric_layout(data)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build-meta", type=Path, action="append", required=True)
    parser.add_argument("--budget-evidence", type=Path, required=True)
    parser.add_argument("--legacy-meta", type=Path, required=True)
    for name in ("openocd", "openocd-scripts", "probe-rs", "powershell"):
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    run = ROOT / "runs/timing-metrics-tests" / (datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid4().hex[:6])
    run.mkdir(parents=True)
    result = {"status": "incomplete", "started_utc": datetime.now(timezone.utc).isoformat(),
              "hardware_access": False, "qemu_executions": 0, "timing_performance_accepted": False}
    sources, code = {}, 1
    try:
        legacy_data = (args.legacy_meta.resolve().parent / "CortexOS.elf").read_bytes()
        files = [Path(__file__), Path(m.__file__), Path(image.__file__), Path(h.__file__), Path(h.clock.__file__),
                 Path(h.image.__file__), Path(h.endpoints.__file__), Path(h.boundary.__file__), Path(h.probe_fixture.__file__),
                 Path(load_cases.__file__), *[ROOT / name for name in h.metrics_load.SOURCES],
                 Path(error_cases.__file__), *[ROOT / name for name in h.metrics_load.errors.SOURCES],
                 Path(pressure_cases.__file__), *[ROOT / name for name in h.metrics_load.pressure.SOURCES],
                 ROOT / "scripts/test/run_timing_calibration_tests.py", ROOT / "scripts/test/run_mpu_hil.ps1",
                 args.legacy_meta.resolve(), args.legacy_meta.resolve().parent / "CortexOS.elf"]
        suite, plans = unittest.TestSuite(), []
        for meta in args.build_meta:
            plan = image.prepare(meta, ROOT, args.budget_evidence)
            plans.append(plan)
            data = (meta.resolve().parent / "CortexOS.elf").read_bytes()
            tools = SimpleNamespace(**{**vars(args), "build_meta": meta.resolve(), "budget_evidence": args.budget_evidence.resolve(),
                                       "metrics": True, "probe": "0483:374b:02290191523200213638414B", "port": "COM6"})
            cls = type("Tests_" + plan["profile"], (Tests,), {"plan": plan, "data": data, "legacy_data": legacy_data, "tools": tools})
            suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(cls))
            load_cls = type("LoadTests_" + plan["profile"], (load_cases.Tests,),
                            {"plan": plan, "tools": tools, "root": ROOT, "artifacts": run})
            suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(load_cls))
            error_cls = type("ErrorTests_" + plan["profile"], (error_cases.Tests,),
                             {"plan": plan, "tools": tools, "root": ROOT, "artifacts": run})
            suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(error_cls))
            pressure_cls = type("PressureTests_" + plan["profile"], (pressure_cases.Tests,),
                                {"plan": plan, "tools": tools, "root": ROOT, "artifacts": run})
            suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(pressure_cls))
            files.extend(ROOT / name for name in plan["inputs"])
            with (run / (plan["profile"] + "-plan.json")).open("x", encoding="utf-8") as stream:
                json.dump(plan, stream, indent=2)
        for path in set(p.resolve() for p in files):
            data = path.read_bytes()
            relative = path.relative_to(ROOT).as_posix()
            sources[relative] = hashlib.sha256(data).hexdigest().upper()
            target = run / "inputs" / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
        output = io.StringIO()
        tests = unittest.TextTestRunner(stream=output, verbosity=2).run(suite)
        (run / "tests.log").write_text(output.getvalue(), encoding="utf-8")
        print(output.getvalue(), end="")
        result.update(status="passed" if tests.wasSuccessful() else "failed", tests=tests.testsRun,
                      failures=len(tests.failures), errors=len(tests.errors), profiles=[p["profile"] for p in plans])
        code = 0 if tests.wasSuccessful() else 1
    except Exception as error:
        result.update(status="preflight-failed", error=str(error))
    finally:
        result.update(sources=sources, finished_utc=datetime.now(timezone.utc).isoformat())
        result["external_tools"] = {str(p.resolve()): h.image.sha(p.read_bytes()) for p in (args.openocd, args.probe_rs, args.powershell) if p.is_file()}
        result["openocd_config"] = {name: h.image.sha((args.openocd_scripts / name).read_bytes()) for name in h.CONFIG_HASHES if (args.openocd_scripts / name).is_file()}
        (run / "result.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        print(json.dumps({k: v for k, v in result.items() if k != "sources"}, indent=2))
        print("Artifacts: " + str(run))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
