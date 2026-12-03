"""Frozen reference timing banks. Readout integrity is not performance acceptance."""
from copy import deepcopy
import struct
import time

import timing_calibration as c
import timing_metrics_image as image
import timing_svc_envelope as envelope
import timing_lse_irq as lse_irq

PROTOCOL = "reference-metrics-v1"
ROLES = list(image.READY_ROLES)
MASK_ROLES = ["idle", "svc", "systick", "pendsv", "completion", "capture-unobserved"]
BUDGET_FAULT = 1 << 31


def decode(data, layout):
    c.require(type(data) is bytes and len(data) == layout["bytes"], "metric payload/type length")
    kind = layout["kind"]
    if kind in ("u8", "u16", "u32", "u64", "bool"):
        value = int.from_bytes(data, "little")
        if kind == "bool":
            c.require(value in (0, 1), "invalid metric bool encoding")
            return bool(value)
        return value
    if kind == "array":
        size = layout["item"]["bytes"]
        c.require(size * layout["count"] == len(data), "metric array length")
        return [decode(data[i * size:(i + 1) * size], layout["item"]) for i in range(layout["count"])]
    c.require(kind == "struct", "unknown metric type")
    return {name: decode(data[row["offset"]:row["offset"] + row["type"]["bytes"]], row["type"])
            for name, row in layout["fields"].items()}


def unbank(value):
    return value["__0"]["value"]


def atomic(value):
    return value["v"]["value"]


def window(data, plan):
    values = decode(data, plan["metrics"]["window"]["layout"])
    values = {k: [atomic(v) for v in row] if k == "owners" else atomic(row) for k, row in values.items()}
    c.require(values["phase"] <= 4 and values["invalid"] in (0, 1), "invalid window encoding")
    if "svc_observed_cycles" in values:
        c.require(values["svc_observed_cycles"] != 65535, "SVC cost observation saturated")
    if "svc_published_cycles_64" in values:
        c.require(values["svc_published_cycles_64"] != 255, "SVC publication observation saturated")
    c.require(values["invalid"] == 0, "timing window marked invalid")
    if values["phase"] == 4:
        c.require(not any(values["owners"]), "frozen window still has owners")
    return values


def bin_range(index):
    return [0, 1] if index == 0 else [1 << index, (1 << (index + 1)) - 1 if index < 15 else c.MASK]


def histogram(raw, budget):
    bins, maximum, exceeded = raw["bins"], raw["maximum"], raw["exceeded"]
    count = sum(bins)
    c.require(exceeded <= count, "histogram exceeded/count mismatch")
    if count == 0:
        c.require(maximum == 0 and exceeded == 0, "nonempty metadata on empty histogram")
    else:
        c.require(maximum > 0, "processing/response sample cannot be zero")
        highest = max(i for i, n in enumerate(bins) if n)
        low, high = bin_range(highest)
        c.require(low <= maximum <= high, "histogram maximum outside highest occupied bin")
        c.require((maximum > budget) == (exceeded > 0), "histogram budget/max mismatch")
        definitely_over = sum(n for i, n in enumerate(bins) if bin_range(i)[0] > budget)
        possibly_over = sum(n for i, n in enumerate(bins) if bin_range(i)[1] > budget)
        c.require(definitely_over <= exceeded <= possibly_over, "histogram budget/bin mismatch")
    percentiles = {}
    for percentile in (50, 95, 99, 100):
        rank, cumulative = (count * percentile + 99) // 100, 0
        percentiles[str(percentile)] = None
        for i, n in enumerate(bins):
            cumulative += n
            if count and cumulative >= rank:
                percentiles[str(percentile)] = bin_range(i)
                break
    return {**raw, "count": count, "budget_us": budget, "percentile_bin_ranges_us": percentiles}


def sample(raw, maximum):
    if maximum == 0:
        c.require(not any(raw.values()), "nonzero witness for empty bank")
    else:
        c.require(raw["wall_delta_us"] <= 1_000_000 and raw["cycles"] > 0, "invalid processing witness")
        upper = max(raw["wall_delta_us"] + 1, (raw["cycles"] + 83) // 84)
        c.require(raw["upper_us"] == upper == maximum, "processing witness/maximum mismatch")
    return raw


def faults(raw, over_budget):
    c.require(raw["rejected_samples"] == 0 and raw["flags"] & ~BUDGET_FAULT == 0,
              "timing accounting fault or rejected sample")
    c.require(bool(raw["flags"] & BUDGET_FAULT) == over_budget, "budget flag/accounting mismatch")


def evaluate(plan, payloads):
    image.regions(plan)
    roles = image.ready_roles(plan)
    expected_protocol = image.protocol(plan)
    c.require(plan.get('metrics_protocol', expected_protocol) == expected_protocol, 'wrong metric protocol')
    expected=set(image.SIZES)|({'span'} if 'svc_envelope' in plan else set())
    if 'svc_envelope_witness' in plan:
        expected.add('span_witness')
    if 'svc_deferred' in plan:
        expected.add('svc_deferred')
    if 'lse_irq_reference' in plan:
        expected.add('lse')
    c.require(set(payloads) == expected, "missing/unknown metric payload")
    raw_window = window(payloads["window"], plan)
    c.require(raw_window["phase"] == 4, "metrics are not frozen")
    svc = unbank(decode(payloads["svc"], plan["metrics"]["svc"]["layout"]))
    masks = [unbank(row) for row in decode(payloads["mask"], plan["metrics"]["mask"]["layout"])]
    ready = unbank(decode(payloads["ready"], plan["metrics"]["ready"]["layout"]))
    classes = []
    for operation, row in enumerate(svc["classes"]):
        hist = histogram(row["histogram"], 100)
        c.require(row["rejected"] + row["blocked"] <= hist["count"], "SVC outcomes/count mismatch")
        if operation == 0:
            c.require(row["rejected"] == hist["count"] and row["blocked"] == 0, "unknown SVC must be rejected")
        classes.append({"operation": operation, **row, "histogram": hist,
                        "returned": hist["count"] - row["rejected"] - row["blocked"]})
    largest = svc["largest"]
    maximum = max(row["histogram"]["maximum"] for row in classes)
    sample(largest["sample"], maximum)
    c.require(maximum != 0 or largest["operation"] == 0, "empty SVC witness operation")
    c.require(largest["operation"] < 30 and classes[largest["operation"]]["histogram"]["maximum"] == maximum,
              "SVC largest witness operation mismatch")
    faults(svc["faults"], maximum > 100)
    mask_results = []
    for role, row in zip(MASK_ROLES, masks):
        hist = histogram(row["histogram"], 100)
        c.require(not row["epoch"]["active"] and not row["epoch"]["publishing"], "mask publication not drained")
        sample(row["largest"], hist["maximum"])
        faults(row["faults"], hist["maximum"] > 100)
        if role == "capture-unobserved":
            c.require(hist["count"] == 0 and not any(row["epoch"].values()), "unexpected capture observer state")
        mask_results.append({"role": role, **row, "histogram": hist})
    tasks = []
    for index, row in enumerate(ready["tasks"]):
        selected, responded = histogram(row["selected"], 20_000), histogram(row["responded"], 20_000)
        if index < 4:
            c.require(row["epoch"]["generation"] == 1 and row["epoch"]["flags"] == 1,
                      "reference task generation or pending epoch mismatch")
            c.require(responded["count"] <= selected["count"], "task responses exceed selections")
            tasks.append({"role": roles[index], **row, "selected": selected, "responded": responded})
        else:
            c.require(not any(row["epoch"].values()) and selected["count"] == responded["count"] == 0,
                      "unused Sender timing slot is not empty")
    totals = ready["totals"]
    c.require(totals["cancelled_queued"] == totals["cancelled_response"] == 0, "cancelled reference timing epoch")
    c.require(totals["published"] == totals["selected"] == sum(t["selected"]["count"] for t in tasks)
              and totals["responses_started"] == totals["responses_completed"] == sum(t["responded"]["count"] for t in tasks)
              and totals["published"] == totals["responses_started"] + totals["coalesced"], "ready totals not conserved")
    c.require(totals["overdue"] <= totals["responses_started"], "overdue count exceeds response epochs")
    ready_over = bool(totals["overdue"] or any(t[k]["exceeded"] for t in tasks for k in ("selected", "responded")))
    faults(ready["faults"], ready_over)
    cost_observation = None
    if "svc_observed_cycles" in raw_window:
        cycles = raw_window["svc_observed_cycles"]
        count = sum(row["histogram"]["count"] for row in classes)
        c.require(bool(count) == bool(cycles), "SVC cost observation/count mismatch")
        c.require(not count or cycles >= largest["sample"]["cycles"], "SVC cost missed original cycle witness")
        cost_observation = {"observed": bool(count), "maximum_cycles": cycles if count else None,
                            "nominal_counter_span_us": (cycles + 83) // 84 if count else None,
                            "unmeasured_prefix_and_postlude_accounted": False,
                            "physical_calibration_verified": False, "full_processing_cost_verified": False}
    published_observation = None
    if 'svc_published_cycles_64' in raw_window:
        units = raw_window['svc_published_cycles_64']
        c.require(cost_observation is not None and bool(units) == cost_observation['observed'],
                  'SVC publication observation/count mismatch')
        c.require(not units or units * 64 >= cost_observation['maximum_cycles'],
                  'SVC publication missed inner observation')
        published_observation = dict(observed=bool(units), maximum_upper_cycles=units*64 if units else None,
            quantum_cycles=64, rounding='up', nominal_counter_span_us=(units*64+83)//84 if units else None,
            original_cost_publisher_included=True, own_publisher_and_exception_return_included=False,
            physical_calibration_verified=False, full_processing_cost_verified=False)
    over = maximum > 100 or any(m["histogram"]["exceeded"] for m in mask_results) or ready_over
    if cost_observation and cost_observation["observed"]:
        over |= cost_observation["nominal_counter_span_us"] > 100
    if published_observation and published_observation['observed']:
        over |= published_observation['nominal_counter_span_us'] > 100
    missing = {"svc_operations": [t["operation"] for t in classes if not t["histogram"]["count"]],
               "mask_contexts": [t["role"] for t in mask_results[:-1] if not t["histogram"]["count"]],
               "ready_roles": [t["role"] for t in tasks if not t["selected"]["count"] or not t["responded"]["count"]]}
    result = {"status": "frozen-metrics-readout-only", "protocol": expected_protocol, "window": raw_window,
            "svc": {"classes": classes, "largest": largest, "faults": svc["faults"]},
            "mask": mask_results, "ready": {"tasks": tasks, "totals": totals, "faults": ready["faults"]},
            "unobserved": missing, "nominal_budgets_within": not over, "metrics_readout_verified": True,
            "workload_coverage_accepted": False, "physical_calibration_verified": False,
            "counter_rate_accepted": False, "reset_absence_proven": False, "runtime_margin_accepted": False,
            "timing_performance_accepted": False, "complete_goal": False}
    if 'ready_role_order' in plan:
        result['ready'].update(role_order=plan['ready_role_order'], arena_starts=list(plan['ready_arena_starts']))
    if 'lse_irq_reference' in plan:
        result['lse_irq_reference'] = lse_irq.evaluate(payloads['lse'], plan['lse_irq_reference'])
    if cost_observation is not None:
        result["svc_cost_observation"] = cost_observation
    if published_observation is not None:
        result['svc_publication_observation'] = published_observation
    if 'svc_envelope' in plan:
        result['svc_envelope_observation']=envelope.evaluate(payloads['span'],
            sum(r['returned']+r['rejected'] for r in classes))
    if 'svc_envelope_witness' in plan:
        result['svc_envelope_witness'] = envelope.evaluate_witness(payloads['span_witness'],
            int.from_bytes(payloads['span'], 'little'), protocol=plan['svc_envelope_witness']['protocol'])
    if 'svc_deferred' in plan:
        result['svc_deferred_observation'] = envelope.evaluate_deferred(payloads['svc_deferred'],
            int.from_bytes(payloads['span'], 'little'))
    handler_fields=['handler_cycles' in row for row in mask_results]
    c.require(not any(handler_fields) or all(handler_fields),'inconsistent handler counter layout')
    if all(handler_fields):
        c.require(all(row['handler_cycles']==0 for row in mask_results if row['role']!='svc'),
                  'handler counter written by another context')
        word=next(row['handler_cycles'] for row in mask_results if row['role']=='svc')
        if 'svc_envelope' in plan:
            observed=handler_observation(word,
                sum(row['returned']+row['rejected'] for row in classes),sum(row['blocked'] for row in classes))
            c.require(not observed['observed'] or cost_observation is not None
                      and observed['maximum_cycles']>=cost_observation['maximum_cycles'],
                      'handler span misses retained inner observation')
            result['svc_handler_observation']=observed
        else:
            c.require(word==0,'handler counter without explicit envelope configuration')
    return result


def handler_observation(word,immediate_count,wait_count):
    word=c.uint(word)
    immediate_count=c.uint(immediate_count,64);wait_count=c.uint(wait_count,64)
    immediate,wait=word&0xffff,word>>16
    c.require(immediate!=65535 and wait!=65535,'handler observation saturated')
    c.require(bool(immediate_count)==bool(immediate) and bool(wait_count)==bool(wait),
              'handler observation/count mismatch')
    maximum=max(immediate,wait)
    return dict(observed=bool(immediate_count or wait_count),immediate_samples=immediate_count,
        wait_registration_samples=wait_count,immediate_maximum_cycles=immediate or None,
        wait_registration_maximum_cycles=wait or None,maximum_cycles=maximum or None,
        nominal_counter_span_us=(maximum+83)//84 if maximum else None,
        scope='handler-software',exception_entry_and_return_included=False,
        own_publication_and_final_postlude_included=False,thread_resume_wait_included=False,
        physical_calibration_verified=False,full_processing_cost_verified=False)


class MetricsReader(c.ReadOnlyTcl):
    def __init__(self, connection, plan):
        super().__init__(connection)
        image.regions(plan)
        self.regions = {k: (v["address"], v["bytes"]) for k, v in deepcopy(plan["metrics"]).items()}
        if 'svc_envelope' in plan:
            span=plan['svc_envelope']
            self.regions['span']=(span['address'],span['bytes'])
        if 'svc_envelope_witness' in plan:
            row = plan['svc_envelope_witness']
            self.regions['span_witness'] = (row['address'], row['bytes'])
        if 'svc_deferred' in plan:
            row = plan['svc_deferred']
            self.regions['svc_deferred'] = (row['address'], row['bytes'])
        if 'lse_irq_reference' in plan:
            row = plan['lse_irq_reference']
            self.regions['lse'] = (row['address'], row['bytes'])
        self.last_chunks = []

    def read_metric(self, label):
        try:
            c.require(not self.failed, "failed transport cannot be retried")
            c.require(label in self.regions, "unknown metric read selector")
            address, size = self.regions[label]
            words = []
            self.last_chunks = []
            # Bound each transfer like Flash readback, without crossing a 1 KiB
            # access-port boundary. These are disjoint reads, never retries.
            while len(words) < size // 4:
                current = address + 4 * len(words)
                count = min(64, (1024 - current % 1024) // 4, size // 4 - len(words))
                chunk = {"address": current, "words": count, "raw_hex": ""}
                self.last_chunks.append(chunk)
                try:
                    raw = self._exchange(f"read_memory 0x{current:08x} 32 {count}")
                finally:
                    chunk["raw_hex"] = self.last_raw.hex()
                values = c.parse_values(raw)
                c.require(len(values) == count, "incomplete or extra metric words")
                words.extend(values)
            return struct.pack("<" + "I" * len(words), *words)
        except (OSError, ValueError):
            self.failed = True
            raise


def clock_signature(words):
    keys = ("boot", "source", "rcc", "dckcfgr", "reset", "enable", "sleep_enable", "timer_control",
            "ccer", "demcr", "freeze", "mpu_type")
    return {**{k: words[k] for k in keys}, "timer_configuration": words["timer"][1:], "dwt_control": words["dwt"][0]}


def invalid_window_snapshot(reader, plan, failed_header, emit, *, now=time.perf_counter_ns):
    """One bounded raw snapshot after failure, never an accepted metric result."""
    image.regions(plan)
    c.require('svc_envelope' in plan, 'invalid-window snapshot requires envelope candidate')
    header = decode(failed_header, plan['metrics']['window']['layout'])
    c.require(atomic(header['phase']) == 4 and atomic(header['invalid']) == 1
              and not any(atomic(v) for v in header['owners']),
              'invalid-window snapshot requires frozen invalid header without owners')
    start = last = now()
    payloads = {}
    witness_labels = ('span_witness',) if 'svc_envelope_witness' in plan else ()
    deferred_labels = ('svc_deferred',) if 'svc_deferred' in plan else ()
    labels = ('window', 'span') + witness_labels + deferred_labels + ('svc', 'mask', 'ready') + deferred_labels + witness_labels + ('span', 'window')
    for name in labels:
        before = now()
        c.require(last <= before and before - start <= c.TOTAL_NS, 'invalid-window snapshot deadline/clock')
        try:
            data = reader.read_metric(name)
        except (OSError, ValueError) as error:
            emit(dict(event='invalid-window-read-error', label=name, before_ns=before, after_ns=now(),
                      raw_hex=getattr(reader, 'last_raw', b'').hex(),
                      chunks=getattr(reader, 'last_chunks', []), error=str(error)))
            raise
        last = now()
        emit(dict(event='invalid-window-read', label=name, before_ns=before, after_ns=last,
                  payload_hex=data.hex(), raw_hex=getattr(reader, 'last_raw', b'').hex(),
                  chunks=getattr(reader, 'last_chunks', [])))
        c.require(before <= last and last - start <= c.TOTAL_NS, 'invalid-window snapshot deadline/clock')
        if name == 'window':
            c.require(data == failed_header, 'failed header changed before/during diagnostic')
        if name in ('span', 'span_witness', 'svc_deferred') and name in payloads:
            c.require(data == payloads[name], 'failed envelope or witness changed during diagnostic')
        payloads[name] = data
    decoded = {name: decode(data, plan['metrics'][name]['layout'])
               for name, data in payloads.items() if name not in ('span', 'span_witness', 'svc_deferred')}
    return dict(status='frozen-invalid-raw-diagnostic', firmware_sha256=plan['firmware_sha256'],
                payload_hex={name: data.hex() for name, data in payloads.items()},
                decoded=decoded, span_word=int.from_bytes(payloads['span'], 'little'),
                snapshot_before_ns=start, snapshot_after_ns=last, header_and_span_stable=True,
                metrics_readout_verified=False, physical_calibration_verified=False,
                timing_performance_accepted=False, measurement_retry=False)


def collect(reader, plan, emit, *, now=time.perf_counter_ns, sleep=time.sleep, load=None,
            frozen_snapshot=None):
    c.require(plan["metrics_protocol"] == image.protocol(plan), "wrong metric protocol")
    image.regions(plan)
    metadata = c.host_clock()
    quantum = metadata["resolution_ns"]
    emit({"event": "metrics-host-clock", **metadata})
    start = now()
    last_after = start

    def read(label, audit=False):
        nonlocal last_after
        if load is not None:
            load.check()
        before = now()
        c.require(before >= last_after, "host clock reversed between metric reads")
        try:
            value = reader.read(plan["addresses"]) if audit else reader.read_metric(label)
        except (OSError, ValueError) as error:
            emit({"event": "metrics-read-error", "label": label, "before_ns": before, "after_ns": now(),
                  "raw_hex": getattr(reader, "last_raw", b"").hex(), "error": str(error),
                  "chunks": [] if audit else getattr(reader, "last_chunks", [])})
            raise
        after = now()
        lower, upper = max(0, before - quantum), after + quantum
        emit({"event": "metrics-clock-audit" if audit else "metrics-read", "label": label,
              "raw_before_ns": before, "raw_after_ns": after, "before_ns": lower, "after_ns": upper,
              "raw_hex": getattr(reader, "last_raw", b"").hex(),
              "chunks": [] if audit else getattr(reader, "last_chunks", []),
              "words": value if audit else None, "payload_hex": None if audit else value.hex()})
        c.require(after >= before, "host clock reversed during metric read")
        last_after = after
        if audit:
            c.require(upper - lower <= 100_000_000, "metric clock audit exceeds 100 ms")
            c.validate_words(value)
        return value

    initial = read("initial-clock", True)
    frozen = None
    frozen_lse = None
    load_started = False
    for _ in range(525):
        c.require(now() - start <= 131_000_000_000, "metric freeze deadline")
        candidate = read("window")
        c.require(now() - start <= 131_000_000_000, "metric freeze deadline")
        try:
            observed = window(candidate, plan)
        except c.Refusal as error:
            if 'svc_envelope' in plan:
                error.invalid_window_payload = candidate
            raise
        if load is not None and not load_started:
            c.require(observed["phase"] < 3, "capture ended before requested load started")
            if observed["phase"] == 2:
                load.start(observed, initial)
                load_started = True
                emit({"event": "metrics-load-started", "host_ns": now()})
        if load is not None and load.observe_window(observed):
            emit({"event": "metrics-load-completed-during-capture", "host_ns": now()})
        if observed["phase"] == 4:
            if frozen_snapshot is not None and plan.get('lse_irq_reference', {}).get('protocol') != lse_irq.PROTOCOL_V2:
                c.require(load is None or load_started, "requested metric load never started")
                if load is not None:
                    load.finish()
                return frozen_snapshot(reader, plan, emit, candidate, initial)
            reference = read('lse') if 'lse_irq_reference' in plan else None
            if reference is not None:
                c.require(now() - start <= 131_000_000_000, 'metric freeze deadline')
            publication = lse_irq.publication(reference, plan['lse_irq_reference']) if reference is not None else 2
            c.require(publication != 0, 'LSE reference never started before freeze')
            if publication == 2:
                c.require(load is None or load_started, "requested metric load never started")
                if load is not None:
                    load.finish()
                if frozen_snapshot is not None:
                    return frozen_snapshot(reader, plan, emit, candidate, initial)
                frozen, frozen_lse = candidate, reference
                break
        sleep(0.25)
    c.require(frozen is not None, "metric window did not freeze")
    c.require(load is None or load_started, "requested metric load never started")
    snapshot_start = now()
    before = read("snapshot-clock-before", True)
    span_before=read('span') if 'svc_envelope' in plan else None
    witness_before = read('span_witness') if 'svc_envelope_witness' in plan else None
    deferred_before = read('svc_deferred') if 'svc_deferred' in plan else None
    payloads = {name: read(name) for name in ("svc", "mask", "ready")}
    if 'svc_envelope' in plan:
        payloads['span']=read('span')
    if 'svc_envelope_witness' in plan:
        payloads['span_witness'] = read('span_witness')
        c.require(payloads['span_witness'] == witness_before, 'frozen envelope witness changed during readout')
    if 'svc_deferred' in plan:
        payloads['svc_deferred'] = read('svc_deferred')
        c.require(payloads['svc_deferred'] == deferred_before, 'frozen deferred record changed during readout')
    if frozen_lse is not None:
        payloads['lse'] = read('lse')
        c.require(payloads['lse'] == frozen_lse, 'frozen LSE reference changed during readout')
    payloads["window"] = read("window")
    after = read("snapshot-clock-after", True)
    snapshot_end = now()
    c.require(snapshot_start <= snapshot_end and snapshot_end - snapshot_start + 2 * quantum <= c.TOTAL_NS,
              "metric snapshot deadline")
    c.require(frozen == payloads["window"], "frozen metric header changed during readout")
    if 'svc_envelope' in plan:
        c.require(span_before==payloads['span'],'frozen envelope changed during readout')
    c.require(clock_signature(initial) == clock_signature(before) == clock_signature(after), "metric clock configuration changed")
    result = evaluate(plan, payloads)
    result.update(snapshot_before_ns=snapshot_start, snapshot_after_ns=snapshot_end,
                  firmware_sha256=plan["firmware_sha256"], profile=plan["profile"])
    emit({"event": "metrics-evaluated", "nominal_budgets_within": result["nominal_budgets_within"],
          "metrics_readout_verified": True, "timing_performance_accepted": False})
    return result
