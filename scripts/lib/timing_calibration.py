"""Bounded read-only clock observation. This does not authorize hardware access."""
from fractions import Fraction
import re
import time

MASK = (1 << 32) - 1
SAMPLES = 17
PERIOD_NS = 500_000_000
TOTAL_NS = 15_000_000_000
READ_NS = 50_000_000
HOST_RESOLUTION_NS = 1_000
MIN_SPAN_NS = 7_000_000_000
TOLERANCE_PPM = 20_000


class Refusal(ValueError):
    pass


def require(condition, message):
    if not condition:
        raise Refusal(message)


def uint(value, bits=32):
    require(type(value) is int and 0 <= value < 1 << bits, "invalid unsigned integer")
    return value


def spans(addresses):
    require(set(addresses) == {"boot", "epoch", "source"}, "unknown observation symbol")
    for key, size in (("boot", 64), ("epoch", 12), ("source", 4)):
        address = uint(addresses[key])
        require(address % 4 == 0 and 0x20000000 <= address <= 0x20010000 - size,
                "observation symbol outside kernel RAM")
    intervals = sorted((addresses[k], addresses[k] + n)
                       for k, n in (("boot", 64), ("epoch", 12), ("source", 4)))
    require(all(a[1] <= b[0] for a, b in zip(intervals, intervals[1:])), "overlapping symbols")
    return (
        ("boot", addresses["boot"], 16), ("epoch", addresses["epoch"], 3),
        ("source", addresses["source"], 1),
        ("rcc", 0x40023800, 3), ("dckcfgr", 0x4002388C, 1),
        ("reset", 0x40023820, 1), ("enable", 0x40023840, 1),
        ("sleep_enable", 0x40023860, 1), ("timer_control", 0x40000000, 4),
        ("ccer", 0x40000020, 1), ("timer", 0x40000024, 3),
        ("dwt", 0xE0001000, 2), ("demcr", 0xE000EDFC, 1),
        ("freeze", 0xE0042008, 1), ("mpu_type", 0xE000ED90, 1),
        ("dhcsr", 0xE000EDF0, 1), ("epoch_after", addresses["epoch"], 1),
    )


def wire_spans(addresses):
    merged = []
    for _, address, count in spans(addresses):
        if merged and merged[-1][0] + 4 * merged[-1][1] == address:
            previous, size = merged[-1]
            merged[-1] = previous, size + count
        else:
            merged.append((address, count))
    return tuple(merged)


def read_command(addresses):
    # Preserve every word and its order; only immediately adjacent spans merge.
    return "concat " + " ".join(f"[read_memory 0x{a:08x} 32 {n}]" for a, n in wire_spans(addresses))


def parse_values(raw):
    require(type(raw) is bytes and len(raw) <= 16384, "oversize or non-byte Tcl reply")
    try:
        tokens = raw.decode("ascii").split()
    except UnicodeError as error:
        raise Refusal("non-ASCII Tcl reply") from error
    require(all(re.fullmatch(r"(?:0[xX][0-9a-fA-F]+|[0-9]+)", t) for t in tokens),
            "Tcl error or nonnumeric reply")
    words = [uint(int(t, 16 if t.lower().startswith("0x") else 10)) for t in tokens]
    return words


def parse_words(raw, addresses):
    words = parse_values(raw)
    require(len(words) == sum(n for _, _, n in spans(addresses)), "incomplete or extra read words")
    result, offset = {}, 0
    for label, _, count in spans(addresses):
        result[label] = words[offset:offset + count]
        offset += count
    return result


class ReadOnlyTcl:
    """Caller-owned connected loopback socket; no attach, reset, halt or writes."""
    def __init__(self, connection):
        require(connection.getpeername()[0] in ("127.0.0.1", "::1"), "Tcl endpoint must be loopback")
        self.connection = connection
        self.failed = False
        self.last_raw = b""

    def _exchange(self, command):
        require(not self.failed, "failed transport cannot be retried")
        request = command.encode("ascii") + b"\x1a"
        self.last_raw = b""
        deadline = time.monotonic() + 1.0
        try:
            self.connection.settimeout(1.0)
            self.connection.sendall(request)
            while True:
                remaining = deadline - time.monotonic()
                require(remaining > 0, "Tcl reply deadline")
                self.connection.settimeout(remaining)
                data = self.connection.recv(4096)
                require(bool(data), "Tcl connection closed")
                self.last_raw += data
                require(len(self.last_raw) <= 16385, "Tcl reply limit")
                if b"\x1a" in self.last_raw:
                    require(self.last_raw.endswith(b"\x1a") and self.last_raw.count(b"\x1a") == 1,
                            "unexpected Tcl framing")
                    return self.last_raw[:-1]
        except (OSError, ValueError):
            self.failed = True
            raise

    def read(self, addresses):
        try:
            return parse_words(self._exchange(read_command(addresses)), addresses)
        except (OSError, ValueError):
            self.failed = True
            raise

    def read_counter(self):
        try:
            values = parse_values(self._exchange("read_memory 0x40000024 32 1"))
            require(len(values) == 1, "exactly one counter word required")
            return values[0]
        except (OSError, ValueError):
            self.failed = True
            raise

    def diagnostic_read(self, addresses, label):
        requests = {name: (command, count) for name, command, count in diagnostic_requests(addresses)}
        require(label in requests, "unknown diagnostic read selector")
        command, count = requests[label]
        try:
            values = parse_values(self._exchange(command))
            require(len(values) == count, "incomplete or extra diagnostic words")
            if label == "transport":
                require(values == [1], "invalid transport baseline")
            return values
        except (OSError, ValueError):
            self.failed = True
            raise


def diagnostic_requests(addresses):
    groups = spans(addresses)
    return (("transport", "expr 1", 1), ("counter", "read_memory 0x40000024 32 1", 1),
            ("boot-block", f"read_memory 0x{addresses['boot']:08x} 32 16", 16),
            ("full", read_command(addresses), sum(n for _, _, n in groups)),
            *(("span-" + name, f"read_memory 0x{address:08x} 32 {count}", count)
              for name, address, count in groups))


def profile_reads(reader, addresses, emit):
    """Fixed diagnostic only: no image attestation, configuration or rate acceptance."""
    requests = diagnostic_requests(addresses)
    metadata = host_clock()
    emit({"event": "host-clock", **metadata})
    quantum, start = metadata["resolution_ns"], time.perf_counter_ns()
    durations = {label: [] for label, _, _ in requests}
    for round_index in range(3):
        for label, _, _ in requests:
            before = time.perf_counter_ns()
            require(before - start + 1_000_000_000 <= 10_000_000_000,
                    "diagnostic budget cannot fit another bounded RPC")
            try:
                values = reader.diagnostic_read(addresses, label)
            except (OSError, ValueError) as error:
                emit({"event": "diagnostic-error", "round": round_index, "label": label,
                      "before_ns": before, "after_ns": time.perf_counter_ns(), "error": str(error),
                      "raw_hex": getattr(reader, "last_raw", b"").hex()})
                raise
            after = time.perf_counter_ns()
            lower, upper = max(0, before - quantum), after + quantum
            emit({"event": "diagnostic-read", "round": round_index, "label": label,
                  "raw_before_ns": before, "raw_after_ns": after, "before_ns": lower,
                  "after_ns": upper, "values": values, "raw_hex": getattr(reader, "last_raw", b"").hex()})
            require(after >= before and upper - max(0, start - quantum) <= 10_000_000_000,
                    "diagnostic clock reversal or total deadline")
            durations[label].append(upper - lower)
    return {"status": "read-latency-diagnostic-only", "rpc_count": 63, "durations_ns": durations,
            "runtime_image_attested": False, "configuration_accepted": False,
            "counter_rate_accepted": False, "physical_calibration_verified": False,
            "timing_performance_accepted": False, "full_resource_accepted": False, "complete_goal": False}


def validate_sample(sample):
    begin, end, words = sample["before_ns"], sample["after_ns"], sample["words"]
    uint(begin, 64)
    uint(end, 64)
    require(0 <= end - begin <= READ_NS, "read uncertainty exceeds frozen 50 ms")
    validate_words(words)


def validate_words(words, *, halted=False):
    require(type(halted) is bool, "explicit target execution state required")
    sizes = {name: n for name, _, n in spans({"boot": 0x20000000, "epoch": 0x20000040,
                                           "source": 0x2000004C})}
    require(set(words) == set(sizes), "unknown or missing read group")
    for name, size in sizes.items():
        require(type(words[name]) is list and len(words[name]) == size, "wrong read group size")
        for value in words[name]:
            uint(value)
    boot = words["boot"]
    require(boot[0] == 2, "clock startup not successful")
    require(words["epoch"][0] == words["epoch_after"][0] == 1, "runtime clock not active")
    require(words["source"] == [0x40000024], "unexpected runtime counter source")
    cr, pll, cfgr = words["rcc"]
    require([cfgr, words["dckcfgr"][0], pll, cr] == boot[3:7], "clock changed since boot")
    require(cr & 0x03000003 == 0x03000003 and pll & (1 << 22) == 0
            and cfgr & 0xFF == 10 and words["dckcfgr"][0] & (1 << 24) == 0,
            "unsupported clock source, AHB or TIMPRE")
    m, n, p = pll & 63, (pll >> 6) & 511, (((pll >> 16) & 3) + 1) * 2
    require(2 <= m <= 63 and 50 <= n <= 432 and 1_000_000 * m <= 16_000_000 <= 2_000_000 * m,
            "unsupported PLL input")
    numerator = 16_000_000 * n
    require(100_000_000 * m <= numerator <= 432_000_000 * m
            and numerator % (m * p) == 0, "unsupported PLL VCO or fractional output")
    cpu = numerator // (m * p)
    divbits = (cfgr >> 10) & 7
    div = 1 if divbits <= 3 else 1 << (divbits - 3)
    timer_hz = cpu // div * (1 if div == 1 else 2)
    require(cpu == boot[1] == 84_000_000 and cpu // div <= 50_000_000
            and timer_hz == boot[2] and timer_hz % 1_000_000 == 0,
            "unsupported CPU/APB/timer frequency")
    cnt, psc, arr = words["timer"]
    require(psc == boot[9] == timer_hz // 1_000_000 - 1 and arr == boot[10] == MASK,
            "timer divisor or reload changed")
    require(words["timer_control"] == [1, 0, 0, 0] and boot[11:13] == [1, 0]
            and words["ccer"] == [0] and words["reset"][0] & 1 == 0
            and words["enable"][0] & 1 and words["sleep_enable"][0] & 1,
            "timer running/sleep/trigger/IRQ/DMA configuration")
    require(boot[13] != 0 and boot[14] != 0, "missing startup counter progress")
    require(words["dwt"][0] & 1 and words["dwt"][0] & (1 << 25) == 0
            and words["demcr"][0] & (1 << 24), "DWT counter disabled or missing")
    require(boot[7] & 1 and boot[8] & (1 << 24), "invalid DWT boot configuration")
    require(words["freeze"][0] & 0x1801 == 0 and boot[15] & 0x1801 == 0,
            "timer/watchdog debug freeze enabled")
    require((words["mpu_type"][0] >> 8) & 255 == 8, "eight-region hardware MPU required")
    require(bool(words["dhcsr"][0] & (1 << 17)) == halted,
            "target not halted" if halted else "target halted")
    if halted:
        require(words["dhcsr"][0] & ((1 << 19) | (1 << 25)) == 0,
                "halted readout observed lockup or reset")
    require((cnt - words["epoch"][2]) & MASK < 1 << 20, "runtime epoch stale")


def rate_interval(first, last, counter):
    """Counter endpoints lie somewhere in their complete host request intervals."""
    lo_ns = last["before_ns"] - first["after_ns"]
    hi_ns = last["after_ns"] - first["before_ns"]
    require(0 < lo_ns <= hi_ns < 40_000_000_000, "overlap, reverse time or wrap ambiguity")
    delta = (last["words"][counter][0 if counter == "timer" else 1]
             - first["words"][counter][0 if counter == "timer" else 1]) & MASK
    require(delta != 0, "counter stopped")
    # One tick of phase quantization at each difference, never a host midpoint.
    return Fraction(max(0, delta - 1) * 1_000_000_000, hi_ns), Fraction((delta + 1) * 1_000_000_000, lo_ns)


def validate_pair(first, last):
    require(first["words"]["boot"] == last["words"]["boot"], "boot record changed")
    low, high = rate_interval(first, last, "timer")
    require(low <= 1_020_000 and high >= 980_000, "inconsistent interval, stop or reset")


def evaluate(samples):
    require(type(samples) is list and len(samples) == SAMPLES, "exactly 17 observations required")
    for sample in samples:
        validate_sample(sample)
        require(sample["words"]["boot"] == samples[0]["words"]["boot"], "boot record changed")
    nominal_lo = Fraction(1_000_000 * (1_000_000 - TOLERANCE_PPM), 1_000_000)
    nominal_hi = Fraction(1_000_000 * (1_000_000 + TOLERANCE_PPM), 1_000_000)
    for first, last in zip(samples, samples[1:]):
        validate_pair(first, last)
    first, last = samples[0], samples[-1]
    require(last["before_ns"] - first["after_ns"] >= MIN_SPAN_NS, "observation span too short")
    require(last["after_ns"] - first["before_ns"] <= TOTAL_NS, "total observation deadline")
    low, high = rate_interval(first, last, "timer")
    require(nominal_lo <= low <= high <= nominal_hi, "rate outside 2 percent or uncertainty inconclusive")
    ratio = lambda x: {"numerator": x.numerator, "denominator": x.denominator}
    return {"status": "bounded-counter-rate-observed", "timer_hz_lower": ratio(low),
            "timer_hz_upper": ratio(high), "samples": len(samples),
            "sleep_status_observations": sum(bool(s["words"]["dhcsr"][0] & (1 << 18)) for s in samples),
            "dwt_raw_values": [s["words"]["dwt"][1] for s in samples],
            "wfi_crossing_verified": False, "wrap_rejection_verified": False,
            "reset_absence_proven": False, "timing_performance_accepted": False,
            "full_resource_accepted": False, "complete_goal": False}


def host_clock():
    info = time.get_clock_info("perf_counter")
    require(info.monotonic and not info.adjustable, "host interval clock must be monotonic and nonadjustable")
    resolution = Fraction(str(info.resolution)) * 1_000_000_000
    quantum = -(-resolution.numerator // resolution.denominator)
    require(0 < quantum <= HOST_RESOLUTION_NS, "host interval clock resolution exceeds 1 us")
    return {"implementation": info.implementation, "monotonic": info.monotonic,
            "adjustable": info.adjustable, "resolution_seconds": str(info.resolution),
            "resolution_ns": quantum, "accuracy_calibrated": False}


def collect(reader, addresses, emit, clock_ns=None, sleep=time.sleep, clock_resolution_ns=0):
    """No retries. Emit raw observations before deciding whether they are usable."""
    spans(addresses)
    if clock_ns is None:
        metadata = host_clock()
        clock_ns, clock_resolution_ns = time.perf_counter_ns, metadata["resolution_ns"]
        emit({"event": "host-clock", **metadata})
    uint(clock_resolution_ns, 64)
    require(clock_resolution_ns <= HOST_RESOLUTION_NS, "host interval clock resolution exceeds 1 us")
    start, samples = clock_ns(), []
    start_lower = max(0, start - clock_resolution_ns)
    for index in range(SAMPLES):
        before = clock_ns()
        require(before - start_lower <= TOTAL_NS, "collection deadline")
        try:
            words = reader.read(addresses)
        except (OSError, ValueError) as error:
            emit({"event": "read-error", "index": index, "before_ns": before,
                  "after_ns": clock_ns(), "error": str(error),
                  "raw_hex": getattr(reader, "last_raw", b"").hex()})
            raise
        after = clock_ns()
        # Expand both endpoints; nanosecond units do not imply nanosecond resolution.
        sample = {"before_ns": max(0, before - clock_resolution_ns),
                  "after_ns": after + clock_resolution_ns, "words": words,
                  "raw_before_ns": before, "raw_after_ns": after,
                  "host_resolution_ns": clock_resolution_ns}
        emit({"event": "sample", "index": index, **sample,
              "raw_hex": getattr(reader, "last_raw", b"").hex()})
        require(after >= before, "host interval clock reversed")
        validate_sample(sample)
        require(sample["after_ns"] - start_lower <= TOTAL_NS, "collection deadline")
        if samples:
            validate_pair(samples[-1], sample)
        samples.append(sample)
        if index + 1 != SAMPLES:
            remaining = start + (index + 1) * PERIOD_NS - clock_ns()
            if remaining > 0:
                sleep(remaining / 1_000_000_000)
    return evaluate(samples)
