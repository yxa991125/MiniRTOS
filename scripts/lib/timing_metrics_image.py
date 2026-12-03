"""Fixed reference metric ABI binding; no target pointers or device operations."""
import io
import json
from pathlib import Path
import struct

from elftools.elf.elffile import ELFFile
from elftools.common.exceptions import ELFError
import timing_calibration as c
import timing_calibration_image as image
import timing_svc_envelope as envelope
import timing_lse_irq as lse_irq

SIZES = {"svc": 2424, "mask": 672, "ready": 880, "window": 32}
LSE_SIZES = {**SIZES, "ready": 712}
LSE_ABI = 'reference-metrics-lse-irq-v1'
READY_ROLE_ORDER = 'f411-arena-v1'
READY_ROLES = ('command', 'health', 'rx', 'tx')
READY_ARENAS = (0x20018000, 0x2001a000, 0x2001c000, 0x2001d000)
LEGACY_READY_ROLES = ('command', 'rx', 'tx', 'health')
SYMBOLS = {name: "CORTEXOS_TIMING_" + name.upper() for name in SIZES}
STATE = ["cortexos_timing_runtime", "timing_state"]
SCHEMAS = {
    "Histogram": (72, {"bins": ("array", 16, "u32"), "maximum": "u32", "exceeded": "u32"}),
    "Sample": (12, {"wall_delta_us": "u32", "cycles": "u32", "upper_us": "u32"}),
    "Faults": (8, {"flags": "u32", "rejected_samples": "u32"}),
    "SvcClass": (80, {"histogram": "Histogram", "rejected": "u32", "blocked": "u32"}),
    "Witness": (16, {"sample": "Sample", "operation": "u32"}),
    "SvcBank": (2424, {"classes": ("array", 30, "SvcClass"), "largest": "Witness", "faults": "Faults"}),
    "MaskEpoch": (16, {"micros": "u64", "cycles": "u32", "active": "bool", "publishing": "bool"}),
    "MaskBank": (112, {"histogram": "Histogram", "largest": "Sample", "faults": "Faults", "epoch": "MaskEpoch"}),
    "Epoch": (24, {"queue_since": "u64", "response_since": "u64", "generation": "u32", "flags": "u32"}),
    "TaskTiming": (168, {"epoch": "Epoch", "selected": "Histogram", "responded": "Histogram"}),
    "Totals": (32, {name: "u32" for name in ("published", "selected", "responses_started", "responses_completed",
                                             "coalesced", "cancelled_queued", "cancelled_response", "overdue")}),
    "ReadyBank": (880, {"tasks": ("array", 5, "TaskTiming"), "totals": "Totals", "faults": "Faults"}),
    "WindowStorage<7>": (32, {**{name: "AtomicU32" for name in ("svc_lo", "svc_hi", "svc_cycles", "end_lo", "end_hi")},
                               "phase": "AtomicU8", "invalid": "AtomicU8", "owners": ("array", 7, "AtomicU8")}),
    "WindowStorageWithSvcCost<7>": (32, {**{name: "AtomicU32" for name in ("svc_lo", "svc_hi", "svc_cycles", "end_lo", "end_hi")},
                               "phase": "AtomicU8", "invalid": "AtomicU8", "owners": ("array", 7, "AtomicU8"),
                               "svc_observed_cycles": "AtomicU16"}),
    "AtomicU32": (4, {"v": "Cell:u32"}), "AtomicU8": (1, {"v": "Cell:u8"}), "AtomicU16": (2, {"v": "Cell:u16"}),
}
SCHEMAS['WindowStorageWithPublication<7>'] = (32, {
    **SCHEMAS['WindowStorageWithSvcCost<7>'][1], 'svc_published_cycles_64': 'AtomicU8'})


def namespace(die):
    names, parent = [], die.get_parent()
    while parent:
        if parent.tag == "DW_TAG_namespace" and "DW_AT_name" in parent.attributes:
            names.append(parent.attributes["DW_AT_name"].value.decode())
        parent = parent.get_parent()
    return list(reversed(names))


def type_layout(die, spec, schemas=None):
    schemas = SCHEMAS if schemas is None else schemas
    if isinstance(spec, tuple):
        _, count, element = spec
        c.require(die.tag == "DW_TAG_array_type", "metric array type")
        dims = [d for d in die.iter_children() if d.tag == "DW_TAG_subrange_type"]
        c.require(len(dims) == 1 and "DW_AT_count" in dims[0].attributes
                  and "DW_AT_lower_bound" in dims[0].attributes
                  and dims[0].attributes["DW_AT_count"].value == count
                  and dims[0].attributes["DW_AT_lower_bound"].value == 0, "metric array count/lower bound")
        item = type_layout(die.get_DIE_from_attribute("DW_AT_type"), element, schemas)
        return {"kind": "array", "bytes": item["bytes"] * count, "count": count, "item": item, "die": die.offset}
    name = die.attributes["DW_AT_name"].value.decode()
    if spec in ("u8", "u16", "u32", "u64", "bool"):
        size = {"u8": 1, "u16": 2, "u32": 4, "u64": 8, "bool": 1}[spec]
        c.require(die.tag == "DW_TAG_base_type" and name == spec and die.attributes["DW_AT_byte_size"].value == size
                  and die.attributes["DW_AT_encoding"].value == (2 if spec == "bool" else 7), "metric scalar type")
        return {"kind": spec, "bytes": size, "die": die.offset}
    c.require(die.tag == "DW_TAG_structure_type", "metric structure type")
    if spec.startswith(("Bank:", "Cell:")):
        wrapper, leaf = spec.split(":")
        qualified = leaf if leaf in ("u8", "u16", "u32") else "cortexos_timing_runtime::timing_state::" + leaf
        expected_name = ("Bank" if wrapper == "Bank" else "UnsafeCell") + "<" + qualified + ">"
        expected_ns = ["cortexos_timing_runtime", "engine"] if wrapper == "Bank" else ["core", "cell"]
        fields = {"__0": "Cell:" + leaf} if wrapper == "Bank" else {"value": leaf}
        size = {"u8": 1, "u16": 2, "u32": 4}.get(leaf, schemas.get(leaf, (None,))[0])
    else:
        size, fields = schemas[spec]
        if spec == 'MaskBank' and any(m.tag == 'DW_TAG_member' and m.attributes['DW_AT_name'].value == b'handler_cycles'
                                      for m in die.iter_children()):
            fields = {**fields, 'handler_cycles': 'u32'}
        expected_name = "WindowStorage<7>" if spec in ("WindowStorageWithSvcCost<7>", "WindowStorageWithPublication<7>") else spec
        expected_ns = (["core", "sync", "atomic"] if spec.startswith("Atomic") else
                       ["cortexos_timing_runtime", "timing_window"] if spec.startswith("WindowStorage") else STATE)
    c.require(name == expected_name and namespace(die) == expected_ns
              and die.attributes["DW_AT_byte_size"].value == size, "metric structure identity/size")
    members = [m for m in die.iter_children() if m.tag == "DW_TAG_member"]
    c.require(len(members) == len(fields) and {m.attributes["DW_AT_name"].value.decode() for m in members} == set(fields),
              "metric structure fields")
    result, ranges = {}, []
    for member in members:
        key = member.attributes["DW_AT_name"].value.decode()
        offset = member.attributes["DW_AT_data_member_location"].value
        c.require(type(offset) is int and not any(k in member.attributes for k in ("DW_AT_bit_offset", "DW_AT_data_bit_offset", "DW_AT_bit_size")),
                  "metric field must have a constant byte offset")
        field = type_layout(member.get_DIE_from_attribute("DW_AT_type"), fields[key], schemas)
        c.require(0 <= offset and offset + field["bytes"] <= size, "metric field range")
        if spec.startswith(("Bank:", "Cell:", "Atomic")):
            c.require(offset == 0 and field["bytes"] == size, "metric wrapper offset/size")
        result[key] = {"offset": offset, "type": field}
        ranges.append((offset, offset + field["bytes"]))
    ranges.sort()
    c.require(all(a[1] <= b[0] for a, b in zip(ranges, ranges[1:])), "overlapping metric fields")
    return {"kind": "struct", "name": name, "bytes": size, "fields": result, "die": die.offset}


def sizes(plan):
    abi = plan.get('metric_abi')
    c.require(abi is None or abi == LSE_ABI, 'unknown metric ABI')
    return LSE_SIZES if abi == LSE_ABI else SIZES


def protocol(plan):
    sizes(plan)
    return LSE_ABI if plan.get('metric_abi') == LSE_ABI else 'reference-metrics-v1'


def ready_roles(plan):
    if 'ready_role_order' not in plan:
        c.require('ready_arena_starts' not in plan, 'ready arenas require an explicit role-order version')
        return list(LEGACY_READY_ROLES)
    c.require(plan['ready_role_order'] == READY_ROLE_ORDER
              and type(plan.get('metric_roles')) is list and plan['metric_roles'] == list(READY_ROLES)
              and type(plan.get('ready_arena_starts')) is list and plan['ready_arena_starts'] == list(READY_ARENAS)
              and all(type(at) is int for at in plan['ready_arena_starts']),
              'ready role/arena order mismatch')
    return list(READY_ROLES)


def regions(plan):
    ready_roles(plan)
    expected = sizes(plan)
    c.require(set(plan["metrics"]) == set(expected), "unknown/missing metric symbol")
    spans = []
    for name, size in expected.items():
        row = plan["metrics"][name]
        at = c.uint(row["address"])
        c.require(row["bytes"] == size and at % 4 == 0 and 0x20000000 <= at <= 0x20010000 - size,
                  "metric region outside kernel RAM or wrong size")
        spans.append((at, at + size))
    if plan.get('metric_abi') == LSE_ABI:
        c.require('lse_irq_reference' in plan, 'missing explicit LSE record binding')
        spans.append(lse_irq.region(plan['lse_irq_reference']))
        c.require(set(plan.get('symbols', {})) == {'boot', 'epoch', 'source'}, 'LSE clock record bindings required')
        clock_spans = c.spans({k: v['address'] for k, v in plan['symbols'].items()})
        c.require(all(end <= a or at >= a + 4 * words for at, end in spans for _, a, words in clock_spans),
                  'LSE metric/clock record overlap')
    else:
        c.require('lse_irq_reference' not in plan, 'LSE record with legacy metric ABI')
    if 'svc_envelope' in plan:
        envelope.regions(plan)
        row = plan['svc_envelope']
        spans.append((row['address'], row['address'] + row['bytes']))
    if 'svc_envelope_witness' in plan:
        spans.append(envelope.witness_regions(plan))
    if 'svc_deferred' in plan:
        spans.append(envelope.deferred_regions(plan))
    spans.sort()
    c.require(all(a[1] <= b[0] for a, b in zip(spans, spans[1:])), "overlapping metric regions")


def metric_layout(data, *, lse_reference=False):
    try:
        c.require(type(lse_reference) is bool, 'explicit LSE selection must be boolean')
        clock = image.image_layout(data, 13)
        elf = ELFFile(io.BytesIO(data))
        c.require(bool(elf.get_section_by_name('.symtab').get_symbol_by_name(lse_irq.SYMBOL)) == lse_reference,
                  'LSE symbol/explicit metric selection mismatch')
        expected = LSE_SIZES if lse_reference else SIZES
        schemas = {**SCHEMAS}
        if lse_reference:
            schemas['ReadyBank'] = (712, {**SCHEMAS['ReadyBank'][1], 'tasks': ('array', 4, 'TaskTiming')})
        variables = [d for cu in elf.get_dwarf_info().iter_CUs() for d in cu.iter_DIEs()
                     if d.tag == "DW_TAG_variable" and "DW_AT_name" in d.attributes]
        result = {}
        for name, size in expected.items():
            symbol_name = SYMBOLS[name]
            matches = elf.get_section_by_name(".symtab").get_symbol_by_name(symbol_name)
            c.require(matches is not None and len(matches) == 1, "unique metric symbol required")
            symbol = matches[0]
            c.require(symbol["st_info"]["type"] == "STT_OBJECT" and symbol["st_size"] == size
                      and isinstance(symbol["st_shndx"], int), "metric symbol size/type")
            section = elf.get_section(symbol["st_shndx"])
            at = symbol["st_value"]
            c.require(section["sh_flags"] & 7 == 3 and section["sh_addr"] <= at
                      and at + size <= section["sh_addr"] + section["sh_size"], "metric symbol section")
            ds = [d for d in variables if d.attributes["DW_AT_name"].value.decode() == symbol_name
                  and "DW_AT_location" in d.attributes
                  and bytes(d.attributes["DW_AT_location"].value) == b"\x03" + struct.pack("<I", at)]
            c.require(len(ds) == 1, "metric DWARF variable/address ambiguity")
            spec = {"svc": "Bank:SvcBank", "mask": ("array", 6, "Bank:MaskBank"),
                    "ready": "Bank:ReadyBank", "window": "WindowStorage<7>"}[name]
            variable_type = ds[0].get_DIE_from_attribute("DW_AT_type")
            if name == "window" and any(d.tag == "DW_TAG_member" and d.attributes["DW_AT_name"].value == b"svc_observed_cycles"
                                        for d in variable_type.iter_children()):
                spec = "WindowStorageWithSvcCost<7>"
            if name == "window" and any(d.tag == "DW_TAG_member" and d.attributes["DW_AT_name"].value == b"svc_published_cycles_64"
                                        for d in variable_type.iter_children()):
                spec = "WindowStorageWithPublication<7>"
            layout = type_layout(variable_type, spec, schemas)
            if spec in ("WindowStorageWithSvcCost<7>", "WindowStorageWithPublication<7>"):
                c.require(layout["fields"]["svc_observed_cycles"]["offset"] == 30
                          and layout["fields"]["invalid"]["offset"] == 21
                          and layout["fields"]["owners"]["offset"] == 22, "SVC cost assembly offsets differ")
            if spec == "WindowStorageWithPublication<7>":
                c.require(layout["fields"]["svc_published_cycles_64"]["offset"] == 29, "SVC publication assembly offset differs")
            c.require(layout["bytes"] == size, "metric variable/type size mismatch")
            result[name] = {"symbol": symbol_name, "address": at, "bytes": size,
                            "variable_die": ds[0].offset, "layout": layout}
        plan = {"metrics": result}
        if lse_reference:
            plan.update(metric_abi=LSE_ABI, lse_irq_reference=lse_irq.bind(data), symbols=clock['symbols'])
        regions(plan)
        clock_spans = [(v["address"], v["address"] + v["bytes"]) for v in clock["symbols"].values()]
        if lse_reference:
            clock_spans.append(lse_irq.region(plan['lse_irq_reference']))
        c.require(all(end <= a or at >= b for at, end in ((v["address"], v["address"] + v["bytes"]) for v in result.values())
                      for a, b in clock_spans), "metric and clock records overlap")
        return result
    except c.Refusal:
        raise
    except (ELFError, KeyError, IndexError, StopIteration, TypeError, ValueError, struct.error) as error:
        raise c.Refusal("invalid metric ELF/DWARF layout") from error


def prepare(meta_path, root, budget_path, *, lse_reference=False, retained_serial_sources=False):
    root, budget_path = Path(root).resolve(), Path(budget_path).resolve()
    budget_path.relative_to(root)
    meta = json.loads(Path(meta_path).resolve().read_text(encoding='utf-8-sig'))
    c.require(type(lse_reference) is bool and type(meta.get('lse_reference', False)) is bool
              and meta.get('lse_reference', False) == lse_reference, 'explicit LSE receipt selection mismatch')
    plan = image.prepare(meta_path, root, retained_serial_sources=True) if retained_serial_sources else image.prepare(meta_path, root)
    c.require(plan["mode"] == "protected-reference-timing", "metrics require explicit reference timing image")
    evidence_bytes = budget_path.read_bytes()
    evidence = json.loads(evidence_bytes.decode("utf-8-sig"))
    c.require(evidence["status"] == "current-counter-supported-static-budget-prerequisite-delivered"
              and evidence["firmware_changed"] is False and evidence["supported_bound_difference_gate_bytes"] == 64,
              "matching supported static budget evidence required")
    rows = [p for p in evidence["profiles"] if p["profile"] == plan["profile"]
            and p["elf_sha256"].upper() == plan["firmware_sha256"]]
    c.require(len(rows) == 1 and rows[0]["lifecycle_msp_bytes"] <= rows[0]["msp_capacity_bytes"] == 8192
              and rows[0]["max_stage_bound_difference_bytes"] <= 64
              and set(rows[0]["basic_psp"]) == {"idle", "command", "rx", "tx", "health"}, "budget candidate/scope mismatch")
    c.require(isinstance(evidence["inputs"], dict) and evidence["inputs"], "empty budget evidence input manifest")
    for name, digest in plan["inputs"].items():
        c.require(evidence["inputs"].get(name, "").upper() == digest.upper(), "budget evidence missing candidate input: " + name)
    for row in rows[0]["basic_psp"].values():
        c.require(row["bound"] < row["usable"] and row["bound_difference_bytes"] <= 64, "PSP budget prerequisite")
    if lse_reference:
        c.require(rows[0].get('lse_reference') is True and rows[0].get('ready_slots') == 4
                  and rows[0].get('reference_record_bytes') == 60 and meta.get('svc_envelope') is True,
                  'LSE resource scope mismatch')
    for name, digest in evidence["inputs"].items():
        path = image.retained_sources.resolve(root, name, retained_serial_sources)
        path.relative_to(root)
        c.require(image.sha(path.read_bytes()) == digest.upper(), "budget evidence input changed: " + name)
    plan["inputs"][budget_path.relative_to(root).as_posix()] = image.sha(evidence_bytes)
    plan["metrics"] = metric_layout((Path(meta_path).resolve().parent / "CortexOS.elf").read_bytes(), lse_reference=lse_reference)
    if lse_reference:
        plan.update(metric_abi=LSE_ABI, lse_irq_reference=lse_irq.bind((Path(meta_path).resolve().parent / 'CortexOS.elf').read_bytes()))
    span=envelope.bind((Path(meta_path).resolve().parent/'CortexOS.elf').read_bytes(),plan,meta.get('svc_envelope',False))
    if span is not None:
        plan['svc_envelope']=span
    witness = envelope.bind_witness((Path(meta_path).resolve().parent/'CortexOS.elf').read_bytes(), plan)
    if witness is not None:
        c.require(rows[0].get('svc_envelope_witness') is True and rows[0].get('witness_bytes') == witness['bytes'],
                  'witness resource scope mismatch')
        plan['svc_envelope_witness'] = witness
    deferred = envelope.bind_deferred((Path(meta_path).resolve().parent/'CortexOS.elf').read_bytes(), plan)
    if deferred is not None:
        c.require(rows[0].get('svc_deferred') is True and rows[0].get('deferred_bytes') == envelope.DEFERRED_SIZE,
                  'deferred resource scope mismatch')
        plan['svc_deferred'] = deferred
    plan["resource_evidence"] = {"path": budget_path.relative_to(root).as_posix(), "sha256": image.sha(evidence_bytes),
                                  "verified_inputs": len(evidence["inputs"]), "margin_accepted": False}
    plan.update(ready_role_order=READY_ROLE_ORDER, metric_roles=list(READY_ROLES), ready_arena_starts=list(READY_ARENAS))
    plan["mask_roles"] = ["idle", "svc", "systick", "pendsv", "completion", "capture-unobserved"]
    plan["metrics_protocol"] = protocol(plan)
    plan["sampling"] = {"capture_span_us": 120_000_000, "freeze_timeout_seconds": 131,
                        "window_poll_seconds": 0.25, "snapshot_max_ns": c.TOTAL_NS,
                        "clock_audit_max_ns": 100_000_000, "measurement_bytes": sum(sizes(plan).values())}
    if lse_reference:
        plan['sampling']['measurement_bytes'] += lse_irq.SIZE
    if span is not None:
        plan['sampling']['measurement_bytes']+=4
    if witness is not None:
        plan['sampling']['measurement_bytes'] += witness['bytes']
    if deferred is not None:
        plan['sampling']['measurement_bytes'] += envelope.DEFERRED_SIZE
    plan.update(metrics_readout_verified=False, workload_coverage_accepted=False, reset_absence_proven=False,
                runtime_margin_accepted=False, timing_performance_accepted=False)
    return plan
