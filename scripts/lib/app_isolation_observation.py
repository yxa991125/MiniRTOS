"""Offline plans and fail-closed observations for five-role isolation HIL.

No device discovery, process launch, flashing or implicit hardware authorization.
"""
import io
import json
from pathlib import Path
import re
import time

from elftools.dwarf.dwarf_expr import DWARFExprParser
from elftools.elf.elffile import ELFFile

import app_isolation_image as image
from timing_calibration import parse_values, require, uint
from timing_calibration_image import sha

PROTOCOL = "app-isolation-observation-v2"
TRACE_FIELDS = ("task_creates", "context_switches", "task_sleeps", "task_blocks",
                "task_unblocks", "task_deletes", "timeout_expirations",
                "priority_updates", "pendsv_requests")
LIVE = (("mpu_type", 0xE000ED90, 2), ("dhcsr", 0xE000EDF0, 1),
        ("icsr", 0xE000ED04, 1), ("cfsr", 0xE000ED28, 2),
        ("fault_address", 0xE000ED34, 2),
        ("debug_cr", 0xE0042004, 2), ("optcr", 0x40023C14, 1),
        ("rcc_csr", 0x40023874, 1))
PERIOD_NS = 5_500_000_000
MIN_SPAN_NS = 10_000_000_000
READ_NS = 1_000_000_000
TOTAL_NS = 16_000_000_000


def location_piece(operations, object_size, offset, size):
    """Resolve only constant-address DWARF, including scalar-replaced statics."""
    require(type(object_size) is int and 0 <= offset < offset + size <= object_size,
            "requested field outside DWARF object")
    pieces, cursor, address = [], 0, None
    for operation in operations:
        name, args = operation.op_name, operation.args
        if name == "DW_OP_addr":
            require(address is None and len(args) == 1, "ambiguous DWARF address")
            address = uint(args[0])
        elif name == "DW_OP_plus_uconst":
            require(address is not None and len(args) == 1, "DWARF offset without address")
            address = uint(address + args[0])
        elif name == "DW_OP_piece":
            require(len(args) == 1 and type(args[0]) is int and args[0] > 0,
                    "invalid DWARF piece")
            pieces.append((cursor, args[0], address))
            cursor += args[0]
            address = None
        else:
            raise ValueError("unsupported DWARF location: " + name)
    if pieces:
        require(address is None and cursor <= object_size, "incomplete/oversize DWARF pieces")
    else:
        require(address is not None, "missing DWARF address")
        pieces.append((0, object_size, address))
    matches = [at + offset - start for start, count, at in pieces
               if at is not None and start <= offset and offset + size <= start + count]
    require(len(matches) == 1, "field missing or split across DWARF pieces")
    return uint(matches[0])


def field_type(die, fields):
    for name in fields:
        children = [c for c in die.iter_children() if c.tag == "DW_TAG_member"
                    and c.attributes.get("DW_AT_name") and c.attributes["DW_AT_name"].value == name.encode()]
        require(len(children) == 1, "missing/ambiguous field type")
        die = children[0].get_DIE_from_attribute("DW_AT_type")
    return die


def runtime_layout(data, *, watchdog=False):
    elf = ELFFile(io.BytesIO(data))
    require(elf.elfclass == 32 and elf.little_endian and elf["e_machine"] == "EM_ARM"
            and elf["e_type"] == "ET_EXEC" and elf.has_dwarf_info(), "ARM executable DWARF required")
    table = elf.get_section_by_name(".symtab")
    require(table is not None, "symbol table required")
    dwarf = elf.get_dwarf_info()
    variables = [d for cu in dwarf.iter_CUs() for d in cu.iter_DIEs()
                 if d.tag == "DW_TAG_variable" and "DW_AT_location" in d.attributes
                 and "DW_AT_name" in d.attributes and "DW_AT_linkage_name" in d.attributes]
    parser, result = DWARFExprParser(dwarf.structs), {}
    specs = (("record", "RECORD", (), 76), ("trace", "TRACE_COUNTERS", (), 36),
             ("tick", "TICKS", (), 4), ("feeds", "WATCHDOG_FEEDS", (), 4),
             ("enabled", "WATCHDOG_ENABLED", (), 1),
             ("reset_reason", "RESET_REASON", ("inner", "value", "value", "value"), 1))
    for label, name, fields, size in specs:
        ds = [d for d in variables if d.attributes["DW_AT_name"].value == name.encode()]
        require(len(ds) == 1, "unique runtime variable required: " + name)
        variable = ds[0]
        die = variable.get_DIE_from_attribute("DW_AT_type")
        offset, actual_size = image.typed_field(die, fields)
        require(actual_size == size, "runtime field size mismatch: " + name)
        operations = parser.parse_expr(variable.attributes["DW_AT_location"].value)
        at = location_piece(operations, image.type_bytes(die), offset, size)
        linkage = variable.attributes["DW_AT_linkage_name"].value.decode()
        symbols = [s for s in table.iter_symbols() if (s.name == linkage or s.name.startswith(linkage + "."))
                   and s["st_value"] <= at and at + size <= s["st_value"] + s["st_size"]]
        require(len(symbols) == 1, "runtime symbol/address ambiguity: " + name)
        symbol = symbols[0]
        require(symbol["st_info"]["type"] == "STT_OBJECT" and isinstance(symbol["st_shndx"], int),
                "runtime symbol type/section")
        section = elf.get_section(symbol["st_shndx"])
        require(section["sh_flags"] & 7 == 3 and section["sh_addr"] <= at
                and at + size <= section["sh_addr"] + section["sh_size"]
                and 0x20000000 <= at <= 0x20010000 - size and (size == 1 or at % 4 == 0),
                "runtime field outside writable non-executable kernel RAM")
        result[label] = {"address": at, "bytes": size, "symbol": symbol.name,
                         "variable_die": variable.offset, "type_die": die.offset, "field_offset": offset}
        if label == "record":
            require(image.typed_field(die, ("status",)) == (0, 4)
                    and image.typed_field(die, ("words",)) == (4, 72), "fault Store layout mismatch")
        elif label == "trace":
            members = {c.attributes["DW_AT_name"].value.decode() for c in die.iter_children()
                       if c.tag == "DW_TAG_member"}
            require(members == set(TRACE_FIELDS), "unexpected trace fields")
            offsets = {n: image.typed_field(die, (n,)) for n in TRACE_FIELDS}
            require(set(offsets.values()) == {(i * 4, 4) for i in range(9)}, "trace field overlap/size")
            result[label]["indices"] = {n: v[0] // 4 for n, v in offsets.items()}
        elif label == "reset_reason":
            reason_type = field_type(die, fields)
            require(reason_type.tag == "DW_TAG_enumeration_type", "reset reason must be an enum")
            enums = {c.attributes["DW_AT_name"].value.decode(): c.attributes["DW_AT_const_value"].value
                     for c in reason_type.iter_children() if c.tag == "DW_TAG_enumerator"}
            require(set(enums) == {"Unknown", "PowerOn", "PinReset", "Software", "IndependentWatchdog",
                                   "WindowWatchdog", "Brownout", "LowPower"}
                    and len(set(enums.values())) == 8 and all(type(v) is int and 0 <= v <= 255 for v in enums.values()),
                    "reset reason discriminants missing/ambiguous")
            result[label]["software_value"] = enums["Software"]
            if watchdog:
                result[label]["iwdg_value"] = enums["IndependentWatchdog"]
    spans = sorted((v["address"], v["address"] + v["bytes"]) for v in result.values())
    require(all(end <= start for (_, end), (start, _) in zip(spans, spans[1:])), "runtime objects overlap")
    return result


def expected_sources(root):
    names = {"Cargo.toml", "Cargo.lock", "build.rs", ".cargo/config.toml",
             "scripts/config/board_profiles.json", "scripts/lib/board_profiles.ps1",
             "scripts/build/build_board.ps1", "scripts/lib/mpu_layout_report.ps1",
             "scripts/lib/stack_audit.py", "scripts/lib/stack_audit_requirements.txt",
             "scripts/lib/firmware_identity.ps1"}
    for directory in ("src", "tests/fixtures/app_isolation_probe"):
        names.update(p.relative_to(root).as_posix() for p in (root / directory).rglob("*") if p.is_file())
    names.update(p.relative_to(root).as_posix() for p in (root / "memory").iterdir() if p.is_file())
    return names


def prepare(meta_path, root, *, reference=False):
    root, path = Path(root).resolve(), Path(meta_path).resolve()
    path.relative_to(root)
    raw = path.read_bytes()
    meta = json.loads(raw.decode("utf-8-sig"))
    require(meta["status"] == "passed" and type(meta["exit_code"]) is int and meta["exit_code"] == 0
            and meta["runnable"] is True and meta["flash_allowed"] is True, "passed runnable receipt required")
    require((meta["board"], meta["feature"], meta["chip"], meta["target"], meta["mode"], meta["profile"])
            == ("f411-nucleo", "board-f411-nucleo", "STM32F411RETx", "thumbv7em-none-eabihf", "reference-fault-probe" if reference else "app-isolation-probe", "release")
            and meta["mpu_case"] is None and meta["timing_case"] is None and meta["timing_stage"] is None
            and meta["timing_verified"] is False, "dedicated F411 role10 release receipt required")
    variant = image.variant_for(meta['app_actor'],meta['fault_case'],meta.get('watchdog_policy') if reference else None,reference=reference)
    folder = path.parent
    require(Path(meta["output_dir"]).resolve() == folder
            and Path(meta["snapshot"]).resolve() == folder / "CortexOS.elf", "receipt must own archived ELF")
    manifest = folder / "source_hashes.json"
    source_bytes = manifest.read_bytes()
    sources = json.loads(source_bytes.decode("utf-8-sig"))
    require(type(sources) is list and bool(sources), "nonempty source manifest required")
    inputs = {path.relative_to(root).as_posix(): sha(raw), manifest.relative_to(root).as_posix(): sha(source_bytes)}
    seen = set()
    for row in sources:
        name = row["path"]
        require(type(name) is str and name and not Path(name).is_absolute()
                and ".." not in Path(name).parts, "invalid source path")
        source = (root / name).resolve()
        normalized = source.relative_to(root).as_posix()
        require(normalized.casefold() not in seen, "duplicate source path")
        digest = sha(source.read_bytes())
        require(digest == row["sha256"].upper(), "source drift: " + name)
        seen.add(normalized.casefold())
        inputs[normalized] = digest
    require(seen == {p.casefold() for p in expected_sources(root)}, "incomplete/unexpected formal source manifest")
    elf_path = folder / "CortexOS.elf"
    data = elf_path.read_bytes()
    require(sha(data) == meta["firmware_sha256"].upper(), "firmware hash mismatch")
    inputs[elf_path.relative_to(root).as_posix()] = sha(data)
    inspection = image.audit(data, variant, reference=reference)
    runtime = runtime_layout(data, watchdog=reference)
    if 'boundary_state' in inspection:
        runtime['boundary']=inspection['boundary_state']
        spans=sorted((v['address'],v['address']+v['bytes']) for v in runtime.values())
        require(all(end<=start for (_,end),(start,_) in zip(spans,spans[1:])), 'boundary/runtime objects overlap')
    for name in ("scripts/lib/context_save_gate.py", "scripts/lib/app_isolation_observation.py", "scripts/lib/app_isolation_image.py",
                 "scripts/lib/timing_calibration.py", "scripts/lib/timing_calibration_image.py"):
        inputs[name] = sha((root / name).read_bytes())
    result = {"schema": 1, "status": "offline-isolation-observation-plan", "fixture_protocol": PROTOCOL,
            "firmware_sha256": sha(data), "inputs": inputs, "inspection": inspection, "runtime": runtime,
            "sampling": {"samples": 3, "settle_ns": 1_000_000_000, "period_ns": PERIOD_NS,
                         "max_read_ns": READ_NS, "total_ns": TOTAL_NS, "min_span_ns": MIN_SPAN_NS},
            "hardware_access": False, "hardware_authorized": False, "isolation_verified": False,
            "stable_halt_verified": False, "complete_goal": False}
    if reference:
        result["reference"] = True
        result["fixture_protocol"] = "reference-fault-observation-v1"
    return result


def read_spans(runtime):
    result = []
    for label in ("record", "trace", "tick", "feeds", "enabled", "reset_reason"):
        value = runtime[label]
        address, size = uint(value["address"]), value["bytes"]
        require(size == {"record": 76, "trace": 36, "tick": 4, "feeds": 4,
                         "enabled": 1, "reset_reason": 1}[label]
                and 0x20000000 <= address <= 0x20010000 - size and (size == 1 or address % 4 == 0),
                "read span outside bound kernel RAM")
        result.append((label, address, 8 if size == 1 else 32, 1 if size == 1 else size // 4))
    if 'boundary' in runtime:
        value=runtime['boundary'];at=uint(value['address'])
        require(value['bytes']==32 and 0x20000000<=at<=0x20010000-32 and at%4==0,'invalid boundary state span')
        result += [('boundary',at,32,8),('uart_clock',0x40023840,32,1)]
    return result + [(name, at, 32, count) for name, at, count in LIVE]


def command(runtime):
    return "list " + " ".join(f"{{*}}[read_memory 0x{at + i * (bits // 8):08x} {bits} 1]"
                              for _, at, bits, count in read_spans(runtime) for i in range(count))


def decode(raw, runtime):
    values, result, offset = parse_values(raw), {}, 0
    spans = read_spans(runtime)
    require(len(values) == sum(n for _, _, _, n in spans), "incomplete/extra isolation snapshot")
    for label, _, bits, count in spans:
        result[label] = values[offset:offset + count]
        require(all(v < 1 << bits for v in result[label]), "byte read returned non-byte")
        offset += count
    return result


def validate_shape(snapshot, runtime):
    require(set(snapshot) == {n for n, _, _, _ in read_spans(runtime)}, "snapshot fields mismatch")
    for label, _, bits, count in read_spans(runtime):
        require(type(snapshot[label]) is list and len(snapshot[label]) == count
                and all(type(v) is int and 0 <= v < 1 << bits for v in snapshot[label]), "snapshot field shape: " + label)


def validate(snapshot, plan):
    runtime, spec = plan["runtime"], plan["inspection"]
    validate_shape(snapshot, runtime)
    require(not plan.get("reference") or spec["watchdog_policy"] == "disabled", "stable stop requires disabled watchdog")
    w = snapshot["record"]
    actor = image.ACTORS.index(spec["actor"])
    arena, arena_size, stack, stack_size = spec["rows"][actor][:4]
    exception = spec.get('exception',4)
    flags = spec.get('valid_flags',19 if spec['fault_address'] is None else 23)
    require(w[:7] == [2, 0x4358464C, 1, flags, exception, spec["cfsr"], 0],
            "incomplete/wrong first-fault status/exception/validity")
    trusted_handler=spec.get('trusted_handler',False)
    frame_ok = (0x2001E000<w[8]<=0x20020000-32) if trusted_handler else ((w[8] == spec['frame_sp']) if spec.get('fault_case') == 'guard-stack' and plan.get('reference') else stack + 32 <= w[8] <= stack + stack_size - 32)
    require(w[7] == spec.get('exc_return',0xFFFFFFFD) and w[8] % 8 == 0 and frame_ok,
            "invalid basic PSP exception frame")
    require(w[9] & ~7 == 0, "unexpected reserved Handler CONTROL bits")
    require(not trusted_handler or w[9]==0, 'trusted bootstrap must precede task CONTROL installation')
    require(w[10:14] == ([actor+1,0,0,0] if spec.get('domain_known') is False else [actor + 1, arena, arena_size, 0]), "fault task/domain/permissions mismatch")
    require(w[14:17] == [spec["fault_address"] or 0, 0, spec["fault_pc"] or 0], "fault address/PC mismatch")
    require(0x2001E000 < w[17] <= 0x20020000 and w[17] % 8 == 0 and w[18] == (0 if trusted_handler else w[8]), "invalid fault MSP/PSP")
    if 'boundary' in runtime:
        case=image.REFERENCE_CASES.index(spec['fault_case']);held=int(case in (8,9))
        require(snapshot['boundary']==[0x424E4431,case,0xF0,11,held,1,held,1], 'fault publication/held borrow/diagnostic return proof missing')
        require(bool(snapshot['uart_clock'][0] & (1<<17)) is (not spec['console_disabled']), 'diagnostic UART clock state mismatch')
    require(snapshot["mpu_type"] == [8 << 8, 5], "MPU capability/control changed")
    require(snapshot["dhcsr"][0] & ((1 << 19) | (1 << 18) | (1 << 17) | 2) == 0
            and snapshot["icsr"][0] & 0x1FF == exception, "halted/locked/sleeping core or wrong fault handler")
    cfsr, hfsr = snapshot["cfsr"]
    mmfar, bfar = snapshot["fault_address"]
    require(cfsr == spec["cfsr"] and hfsr == 0 and (spec["fault_address"] is None or mmfar == spec["fault_address"]),
            "live fault registers mismatch")
    # MMFAR/BFAR without their validity bits are retained raw, not used as addresses.
    if spec.get('fault_case') == 'stale-addresses':
        require(plan.get('reference') and mmfar != 0 and bfar != 0, 'nonzero invalid-address stimulus missing')
    require(snapshot["debug_cr"] == [0, 0] and snapshot["optcr"][0] & (1 << 5), "debug/freeze or hardware IWDG option")
    require(snapshot["rcc_csr"][0] & ((1 << 29) | (1 << 30)) == 0, "watchdog reset flags observed")
    require(snapshot["enabled"] == [0] and snapshot["feeds"] == [0]
            and snapshot["reset_reason"] == [runtime["reset_reason"]["software_value"]], "watchdog enabled/fed/reset or wrong reset epoch")
    indices = runtime["trace"]["indices"]
    require(set(indices) == set(TRACE_FIELDS) and set(indices.values()) == set(range(9)), "trace indices mismatch")
    require(snapshot["trace"][indices["task_creates"]] == (4 if plan.get("reference") else 5) and snapshot["trace"][indices["task_deletes"]] == 0,
            "five APP task-create events missing or a task deleted")
    return {"actor": spec["actor"], "fault_case": spec["fault_case"], "pid": actor + 1,
            "cfsr": cfsr, "pc": w[16], "fault_address": spec["fault_address"]}


def collect(reader, plan, emit, clock_ns=time.perf_counter_ns, sleep=time.sleep, resolution_ns=1):
    require(type(resolution_ns) is int and 0 < resolution_ns <= 1_000_000, "unknown/coarse monotonic clock resolution")
    request, start, first, first_after, records = command(plan["runtime"]), clock_ns(), None, None, []
    result = None
    base, previous_after = None, start
    for index in range(3):
        try:
            if index == 0:
                sleep(1)
                base = clock_ns()
                require(base >= start, "monotonic clock went backwards during settle")
            due = base + index * PERIOD_NS
            now = clock_ns()
            require(now >= previous_after, "monotonic clock went backwards between samples")
            if now < due:
                sleep((due - now) / 1_000_000_000)
            before = clock_ns()
            require(before >= due and before >= previous_after and 0 <= before - start <= TOTAL_NS,
                    "observation start budget/sequence exceeded")
            raw = reader._exchange(request)
            after = clock_ns()
            emit({"index": index, "before_ns": before, "after_ns": after, "request": request, "raw_hex": raw.hex()})
            require(0 <= after - before and after - before + 2 * resolution_ns <= READ_NS
                    and 0 <= after - start and after - start + 2 * resolution_ns <= TOTAL_NS,
                    "isolation observation deadline")
            snapshot = decode(raw, plan["runtime"])
            result = validate(snapshot, plan)
            # DHCSR reset/retire flags clear on reads, including OpenOCD's own
            # polling. Keep their raw values but do not demand sticky equality.
            stable = {**snapshot, "dhcsr": [snapshot["dhcsr"][0] & ~((1 << 25) | (1 << 24))]}
            if first is None:
                first, first_after = stable, after
            else:
                require(snapshot["dhcsr"][0] & (1 << 25) == 0, "new reset observed after first sample")
                require(stable == first, "fault/counters/configuration changed during stable-halt observation")
            records.append({"before_ns": before, "after_ns": after})
            previous_after = after
            if index == 2:
                span = before - first_after - 2 * resolution_ns
                require(span >= MIN_SPAN_NS, "less than ten seconds conservative observation span")
        except Exception as error:
            reader.failed = True
            emit({"index": index, "error": str(error), "partial_raw_hex": getattr(reader, "last_raw", b"").hex()})
            raise
    return {"schema": 1, "status": "ram-observation-only", "samples": records, "conservative_pc_span_ns": span,
            "resolution_ns": resolution_ns, "fault": result, "serial_verified": False,
            "stable_halt_verified": False, "isolation_verified": False, "complete_goal": False}


def expected_fault_line(plan):
    spec = plan["inspection"]
    index = image.ACTORS.index(spec["actor"])
    arena, size, stack, stack_size = spec["rows"][index][:4]
    address = "None" if spec["fault_address"] is None else f"Some({spec['fault_address']})"
    pc = 'None' if spec['fault_pc'] is None else f"Some({spec['fault_pc']})"
    domain='None' if spec.get('domain_known') is False else (f"Some(Protected(Domain {{ arena: Region {{ start: {arena}, size: {size} }}, "
            f"stack: Region {{ start: {stack}, size: {stack_size} }}, permissions: 0 }}))")
    return (f"MPU_FAULT pid=Some({index + 1}) domain={domain} exception={spec.get('exception',4)} "
            f"cfsr=0x{spec['cfsr']:x} hfsr=0x0 exc_return=0x{spec.get('exc_return',0xFFFFFFFD):x} address={address} "
            f"bus_address=None pc={pc}\r\n").encode("ascii")


def validate_serial(raw, plan):
    require(type(raw) is bytes and 0 < len(raw) <= 65536, "serial capture empty/oversize")
    require(all(b in (10, 13) or 32 <= b < 127 for b in raw), "corrupt/non-ASCII serial capture")
    faults = re.findall(rb"(?:^|\n)(MPU_FAULT[^\n]*\n)", raw)
    require(faults == [expected_fault_line(plan)] and raw.count(b"MPU_FAULT") == 1,
            "missing/duplicate/truncated/wrong serial fault")
    suffix = raw.split(expected_fault_line(plan), 1)[1]
    require(not suffix.strip(b"\r\n"), "serial output continued after the fault record")
    require(not re.search(rb"(?i)panic|MPU_PROBE_RESULT|APP_ISOLATION_FAILED|UsageFault|HardFault", raw),
            "unexpected failure marker")
    return {"status": "one-exact-fault-line", "bytes": len(raw), "serial_verified": True,
            "hardware_access": False, "isolation_verified": False, "complete_goal": False}
