"""Bounded natural hardware rollover and explicit MCU-reset challenge, not calibration."""
from fractions import Fraction
import time

import timing_calibration as c
import timing_endpoints as e

TOTAL_NS = 4_500_000_000_000
MAX_SAMPLES = 512
HIGH = 0xFF000000
LOW = 0x01000000


class ResetChallengeReader(c.ReadOnlyTcl):
    def reset_target(self):
        return self._exchange("reset run")


def point(audit):
    return {"before_ns": audit["before_ns"], "after_ns": audit["after_ns"],
            "value": audit["words"]["timer"][0]}


def extended(audit):
    coarse = audit["words"]["epoch"][1]
    raw = audit["words"]["timer"][0]
    step = ((raw >> 20) - (coarse & 4095)) & 4095
    c.require(step <= 1 and coarse + step <= c.MASK, "invalid live coarse projection")
    return ((coarse + step) << 20) | (raw & ((1 << 20) - 1))


def pair(first, last):
    c.require(first["after_ns"] <= last["before_ns"], "boundary observations out of order")
    c.require(first["words"]["boot"] == last["words"]["boot"], "boot changed across boundary")
    low, high = e.rate_interval(point(first), point(last))
    c.require(low <= 1_020_000 and high >= 980_000, "boundary counter rate stopped/reset/incompatible")
    old, new = first["words"]["epoch"][1], last["words"]["epoch"][1]
    c.require(new >= old, "production epoch anchor moved backward")
    c.require(extended(last) > extended(first), "extended clock did not advance")
    return low, high


def evaluate(audits):
    c.require(type(audits) is list and 5 <= len(audits) <= MAX_SAMPLES, "incomplete natural-wrap samples")
    for audit in audits:
        e.validate_audit(audit)
        extended(audit)
    c.require(audits[-1]["after_ns"] - audits[0]["before_ns"] <= TOTAL_NS, "natural-wrap total deadline")
    crossings, cpu_crossings = [], 0
    for index, (first, last) in enumerate(zip(audits, audits[1:]), 1):
        pair(first, last)
        old, new = first["words"]["timer"][0], last["words"]["timer"][0]
        if new < old:
            c.require(old >= HIGH and new <= LOW, "counter decreased away from natural rollover")
            crossings.append(index)
        cpu_crossings += int(last["words"]["dwt"][1] < first["words"]["dwt"][1])
    c.require(len(crossings) == 1 and len(audits) - crossings[0] >= 4,
              "one natural rollover and four post-rollover samples required")
    index = crossings[0]
    c.require(audits[index - 1]["words"]["epoch"][1] <= 4095
              and audits[-1]["words"]["epoch"][1] >= 4096, "production anchor did not extend across full timer rollover")
    delta = extended(audits[-1]) - extended(audits[0])
    lo_ns = audits[-1]["before_ns"] - audits[0]["after_ns"]
    hi_ns = audits[-1]["after_ns"] - audits[0]["before_ns"]
    c.require(0 < lo_ns <= hi_ns, "invalid extended endpoint brackets")
    lower = Fraction(max(0, delta - 1) * 1_000_000_000, hi_ns)
    upper = Fraction((delta + 1) * 1_000_000_000, lo_ns)
    c.require(lower <= 1_020_000 and upper >= 980_000, "extended elapsed time incompatible with host interval")
    ratio = lambda value: {"numerator": value.numerator, "denominator": value.denominator}
    return {"protocol": "natural-wrap-v1", "status": "production-checkpoint-natural-rollover-observed",
            "samples": len(audits), "rollover_index": index, "post_rollover_samples": len(audits) - index,
            "first_extended": extended(audits[0]), "last_extended": extended(audits[-1]),
            "observed_raw_cyccnt_decreases": cpu_crossings,
            "relative_pc_rate_lower": ratio(lower), "relative_pc_rate_upper": ratio(upper),
            "counter_rate_accepted": False, "natural_wrap_verified": True,
            "reset_absence_proven": False, "physical_calibration_verified": False,
            "timing_performance_accepted": False, "complete_goal": False}


def collect(reader, addresses, emit, mode, clock_ns=None, sleep=time.sleep, resolution_ns=0):
    c.require(mode in ("reset", "natural-wrap"), "unknown timing boundary mode")
    if clock_ns is None:
        metadata = c.host_clock()
        resolution_ns, clock_ns = metadata["resolution_ns"], time.perf_counter_ns
        emit({"event": "host-clock", "boundary": mode, **metadata})
    c.require(type(resolution_ns) is int and 0 <= resolution_ns <= c.HOST_RESOLUTION_NS,
              "boundary host resolution exceeds limit")
    start = clock_ns()
    limit = TOTAL_NS if mode == "natural-wrap" else 10_000_000_000

    def read(index):
        before = clock_ns()
        c.require(0 <= before - start <= limit - 1_000_000_000, "boundary budget cannot fit another RPC")
        try:
            words = reader.read(addresses)
        except (OSError, ValueError) as error:
            emit({"event": "boundary-read-error", "index": index, "error": str(error),
                  "raw_hex": getattr(reader, "last_raw", b"").hex()})
            raise
        after = clock_ns()
        audit = {"before_ns": max(0, before - resolution_ns), "after_ns": after + resolution_ns,
                 "raw_before_ns": before, "raw_after_ns": after, "host_resolution_ns": resolution_ns,
                 "words": words}
        emit({"event": "boundary-read", "index": index, **audit,
              "raw_hex": getattr(reader, "last_raw", b"").hex()})
        e.validate_audit(audit)
        c.require(audit["after_ns"] - start <= limit, "boundary total deadline")
        extended(audit)
        return audit

    if mode == "reset":
        c.require(isinstance(reader, ResetChallengeReader), "reset challenge requires its explicit transport")
        sleep(2)
        first = read(0)
        try:
            raw = reader.reset_target()
            emit({"event": "controlled-reset", "command": "reset run", "raw_hex": raw.hex()})
            c.require(not any(word in raw.lower() for word in (b"error", b"invalid command", b"failed")),
                      "controlled reset command reported an error")
        except (OSError, ValueError) as error:
            emit({"event": "controlled-reset-error", "error": str(error),
                  "raw_hex": getattr(reader, "last_raw", b"").hex()})
            raise
        sleep(0.1)
        last = read(1)
        a, b = first["words"]["timer"][0], last["words"]["timer"][0]
        c.require(b < a < HIGH, "controlled reset did not produce an unambiguous backward counter")
        try:
            pair(first, last)
        except c.Refusal as error:
            return {"protocol": "controlled-reset-v1", "status": "controlled-cross-reset-interval-rejected",
                    "before_counter": a, "after_counter": b, "rejection_reason": str(error),
                    "reset_boundary_verified": True, "reset_absence_proven": False,
                    "physical_calibration_verified": False, "timing_performance_accepted": False, "complete_goal": False}
        raise c.Refusal("cross-reset interval was incorrectly accepted")

    audits, crossing = [], None
    for index in range(MAX_SAMPLES):
        audit = read(index)
        if audits:
            pair(audits[-1], audit)
            old, new = audits[-1]["words"]["timer"][0], audit["words"]["timer"][0]
            if new < old:
                c.require(old >= HIGH and new <= LOW and crossing is None, "unexpected counter reset/multiple rollovers")
                crossing = index
        audits.append(audit)
        emit({"event": "boundary-progress", "index": index, "elapsed_ns": clock_ns() - start,
              "raw_counter": audit["words"]["timer"][0], "coarse": audit["words"]["epoch"][1],
              "natural_rollover_seen": crossing is not None})
        if crossing is not None and len(audits) - crossing >= 4:
            return evaluate(audits)
        delay = 0.5 if crossing is not None or audit["words"]["timer"][0] >= HIGH else 10
        c.require(clock_ns() - start + int(delay * 1_000_000_000) + 1_000_000_000 <= limit,
                  "natural-wrap deadline before required successor")
        sleep(delay)
    raise c.Refusal("natural-wrap sample capacity exhausted")
