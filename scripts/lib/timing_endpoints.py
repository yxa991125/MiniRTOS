"""Explicit endpoint-v2 protocol; legacy full-v1 acceptance is never inferred."""
from fractions import Fraction
import time

import timing_calibration as c

PROTOCOL = "endpoint-v2"
POINT_NS = 10_000_000
AUDIT_NS = 100_000_000
CYCLE_NS = 250_000_000
MAX_BRACKET_TICKS = 255_001


def validate_stamp(record, bound):
    for name in ("before_ns", "after_ns", "raw_before_ns", "raw_after_ns", "host_resolution_ns"):
        c.uint(record[name], 64)
    q = record["host_resolution_ns"]
    c.require(q <= c.HOST_RESOLUTION_NS, "endpoint host resolution exceeds 1 us")
    a, b = record["raw_before_ns"], record["raw_after_ns"]
    c.require(b >= a and record["before_ns"] == max(0, a - q)
              and record["after_ns"] == b + q, "invalid outward endpoint bracket")
    c.require(record["after_ns"] - record["before_ns"] <= bound, "endpoint-v2 stage duration exceeded")


def validate_audit(record):
    validate_stamp(record, AUDIT_NS)
    c.validate_words(record["words"])


def validate_point(record):
    validate_stamp(record, POINT_NS)
    c.uint(record["value"])


def validate_cycle(cycle):
    a, p, b = (cycle[name] for name in ("before", "point", "after"))
    validate_audit(a)
    validate_point(p)
    validate_audit(b)
    c.require(a["raw_after_ns"] <= p["raw_before_ns"]
              and p["raw_after_ns"] <= b["raw_before_ns"], "endpoint-v2 stage order")
    c.require(b["after_ns"] - a["before_ns"] <= CYCLE_NS, "endpoint-v2 cycle deadline")
    c.require(a["words"]["boot"] == b["words"]["boot"], "boot changed across endpoint")
    lo = (p["value"] - a["words"]["timer"][0]) & c.MASK
    hi = (b["words"]["timer"][0] - p["value"]) & c.MASK
    c.require(lo + hi <= MAX_BRACKET_TICKS, "counter outside audit bracket")


def rate_interval(first, last):
    lo_ns = last["before_ns"] - first["after_ns"]
    hi_ns = last["after_ns"] - first["before_ns"]
    c.require(0 < lo_ns <= hi_ns < 40_000_000_000, "overlapping or ambiguous endpoint intervals")
    delta = (last["value"] - first["value"]) & c.MASK
    c.require(delta != 0, "endpoint counter stopped")
    return (Fraction(max(0, delta - 1) * 1_000_000_000, hi_ns),
            Fraction((delta + 1) * 1_000_000_000, lo_ns))


def validate_pair(first, last):
    c.require(first["after"]["raw_after_ns"] <= last["before"]["raw_before_ns"],
              "endpoint cycles out of order")
    c.require(first["before"]["words"]["boot"] == last["before"]["words"]["boot"],
              "boot record changed between cycles")
    low, high = rate_interval(first["point"], last["point"])
    c.require(low <= 1_020_000 and high >= 980_000, "endpoint rate inconsistent, stopped or reset")


def evaluate(cycles):
    c.require(type(cycles) is list and len(cycles) == c.SAMPLES, "exactly 17 endpoint cycles required")
    for cycle in cycles:
        validate_cycle(cycle)
    for a, b in zip(cycles, cycles[1:]):
        validate_pair(a, b)
    first, last = cycles[0]["point"], cycles[-1]["point"]
    c.require(last["before_ns"] - first["after_ns"] >= c.MIN_SPAN_NS, "endpoint span too short")
    c.require(cycles[-1]["after"]["after_ns"] - cycles[0]["before"]["before_ns"] <= c.TOTAL_NS,
              "endpoint total deadline")
    low, high = rate_interval(first, last)
    c.require(980_000 <= low <= high <= 1_020_000, "endpoint rate outside 2 percent or inconclusive")
    audits = [cycle[side] for cycle in cycles for side in ("before", "after")]
    ratio = lambda value: {"numerator": value.numerator, "denominator": value.denominator}
    return {"protocol": PROTOCOL, "status": "bounded-counter-rate-observed-endpoint-v2",
            "timer_hz_lower": ratio(low), "timer_hz_upper": ratio(high), "samples": len(cycles),
            "audit_records": len(audits), "rpc_count": 3 * len(cycles),
            "max_endpoint_width_ns": max(v["point"]["after_ns"] - v["point"]["before_ns"] for v in cycles),
            "max_audit_width_ns": max(v["after_ns"] - v["before_ns"] for v in audits),
            "sleep_status_observations": sum(bool(v["words"]["dhcsr"][0] & (1 << 18)) for v in audits),
            "dwt_raw_values": [v["words"]["dwt"][1] for v in audits],
            "full_v1_accepted": False, "physical_calibration_verified": False,
            "wfi_crossing_verified": False, "wrap_rejection_verified": False,
            "reset_absence_proven": False, "timing_performance_accepted": False,
            "full_resource_accepted": False, "complete_goal": False}


def collect(reader, addresses, emit, clock_ns=None, sleep=time.sleep, clock_resolution_ns=0):
    c.spans(addresses)
    if clock_ns is None:
        metadata = c.host_clock()
        clock_ns, clock_resolution_ns = time.perf_counter_ns, metadata["resolution_ns"]
        emit({"event": "host-clock", "protocol": PROTOCOL, **metadata})
    c.uint(clock_resolution_ns, 64)
    c.require(clock_resolution_ns <= c.HOST_RESOLUTION_NS, "endpoint host resolution exceeds 1 us")
    start, cycles = clock_ns(), []
    start_lower = max(0, start - clock_resolution_ns)

    def read_stage(index, stage):
        before = clock_ns()
        c.require(before - start_lower + 1_000_000_000 <= c.TOTAL_NS,
                  "endpoint budget cannot fit another bounded RPC")
        try:
            data = {"value": reader.read_counter()} if stage == "point" else {"words": reader.read(addresses)}
        except (OSError, ValueError) as error:
            emit({"event": "endpoint-read-error", "index": index, "stage": stage,
                  "raw_before_ns": before, "raw_after_ns": clock_ns(), "error": str(error),
                  "raw_hex": getattr(reader, "last_raw", b"").hex()})
            raise
        after = clock_ns()
        record = {"raw_before_ns": before, "raw_after_ns": after,
                  "before_ns": max(0, before - clock_resolution_ns),
                  "after_ns": after + clock_resolution_ns, "host_resolution_ns": clock_resolution_ns, **data}
        emit({"event": "endpoint-read", "index": index, "stage": stage, **record,
              "raw_hex": getattr(reader, "last_raw", b"").hex()})
        c.require(record["after_ns"] - start_lower <= c.TOTAL_NS, "endpoint collection deadline")
        if stage == "point":
            validate_point(record)
        else:
            validate_audit(record)
        return record

    for index in range(c.SAMPLES):
        cycle = {stage: read_stage(index, stage) for stage in ("before", "point", "after")}
        validate_cycle(cycle)
        if cycles:
            validate_pair(cycles[-1], cycle)
        emit({"event": "endpoint-cycle", "index": index, **cycle})
        cycles.append(cycle)
        if index + 1 != c.SAMPLES:
            remaining = start + (index + 1) * c.PERIOD_NS - clock_ns()
            if remaining > 0:
                sleep(remaining / 1_000_000_000)
    return evaluate(cycles)
