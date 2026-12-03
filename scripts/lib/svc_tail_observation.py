"""Offline exact-image SVC-tail plan and snapshot validator. No transport."""
import io
import json
from pathlib import Path
import struct

from elftools.elf.elffile import ELFFile
from timing_calibration import require, uint
import timing_calibration_image as image
import timing_metrics as metrics
import timing_metrics_image as metric_image

ELF_SHA = "6DA946B12A3D50E16E20DB2CAED0A0EAD01B350F164F4041DDF807A2B396821E"
BEGIN = 0x080189B6
RETURN = 0x08018A1A
CURRENT_ELF_SHA = "C28B0B487531E0EA4C5FD731B5DC92629623A6A15B17493618AB8B8C340CF05B"
DEFERRED_ELF_SHA = "6F8B8C628D04941E4C75F1A07565F3B0B53DE5FB96BAA74ABC9F10CB75200D31"
OBSERVER_ELF_SHA = "39FBFD003461936A15B123B401E0A8C7E120E5277E44C8B766A34A05D664491E"
PUBLICATION_ELF_SHA = "11B8353D999BCD42BB4F80B31868F55D39057121F92D400607C8D31A026F61C5"
STARTUP_ELF_SHA = "FE45FE19E23F9EF962E53F6028B0DB9C295AC624974F7D342CE0043847094C3E"
# Offsets are relative to the original image; every image retains exact signatures.
PROFILES = {
    ELF_SHA: (BEGIN, RETURN, 0),
    CURRENT_ELF_SHA: (0x0801889A, 0x080188FE, -0x11C),
    DEFERRED_ELF_SHA: (0x08018BBA, 0x08018C1E, 0x204),
    OBSERVER_ELF_SHA: (0x08018C08, 0x08000220, None),
    PUBLICATION_ELF_SHA: (0x08018C40, 0x0800022C, None),
    STARTUP_ELF_SHA: (0x08018C8C, 0x0800022C, None),
}
FRAME_BYTES = 44
MSP_LOW, MSP_HIGH = 0x2001E000, 0x20020000
USER_LOW, USER_HIGH = 0x20010000, MSP_LOW
REGISTERS = {"pc", "sp", "msp", "psp", "lr", "xpsr", "control", "primask", "basepri", "faultmask", "r6", "r12"}
PRIORITIES = [0x10, 0xF0, 0xF0, 0x20, 0]


def checked_sites(plan):
    require(plan.get("protocol") == "svc-return-tail-diagnostic-v1"
            and type(plan.get("firmware_sha256")) is str
            and plan["firmware_sha256"] in PROFILES, "unreviewed tail image")
    begin, returned, _ = PROFILES[plan["firmware_sha256"]]
    require(type(plan.get("begin_pc")) is int and plan["begin_pc"] == begin
            and type(plan.get("return_pc")) is int and plan["return_pc"] == returned,
            "exact image-specific tail sites required")
    return begin, returned


def has_observer(plan):
    checked_sites(plan)
    return plan["firmware_sha256"] in (OBSERVER_ELF_SHA, PUBLICATION_ELF_SHA, STARTUP_ELF_SHA)


def has_publication(plan):
    checked_sites(plan)
    return plan["firmware_sha256"] in (PUBLICATION_ELF_SHA, STARTUP_ELF_SHA)


def frame_bytes(plan):
    return 52 if has_observer(plan) else FRAME_BYTES


def word_bytes(words, count):
    require(type(words) is list and len(words) == count, "fixed native word count required")
    return b"".join(struct.pack("<I", uint(v)) for v in words)


def prepare(meta_path, root, *, publication_span=False):
    root, meta_path = Path(root).resolve(), Path(meta_path).resolve()
    base = image.prepare(meta_path, root)
    meta = json.loads(meta_path.read_text(encoding="utf-8-sig"))
    data = (meta_path.parent / "CortexOS.elf").read_bytes()
    digest = image.sha(data)
    require(digest in PROFILES and meta["mode"] == "protected-reference-timing"
            and meta["profile"] == "release", "exact current reference timing Release required")
    require(digest not in (PUBLICATION_ELF_SHA, STARTUP_ELF_SHA) or publication_span is True,
            "publication image requires the explicit same-call span mode")
    begin, returned, delta = PROFILES[digest]
    elf = ELFFile(io.BytesIO(data))
    table = elf.get_section_by_name(".symtab")
    require(table is not None, "linked stack symbols required")
    for name, expected in (("_stack_end", MSP_LOW), ("_stack_start", MSP_HIGH)):
        symbols = table.get_symbol_by_name(name) or []
        require(len(symbols) == 1 and symbols[0]["st_value"] == expected,
                "linked MSP boundary differs: " + name)
    def code(address, expected):
        sections = [s for s in elf.iter_sections() if s["sh_flags"] & 6 == 6
                    and s["sh_addr"] <= address and address + len(expected) <= s["sh_addr"] + s["sh_size"]]
        require(len(sections) == 1, "tail site not uniquely executable")
        section = sections[0]
        offset = address - section["sh_addr"]
        require(section.data()[offset:offset + len(expected)] == expected, "tail instruction signature differs")
    legacy_signatures = [(0x08018954, "f0b5"), (0x08018958, "2de9000f"), (0x0801895C, "82b0"),
                               (0x080189A6, "d4f800c0"), (0x080189B4, "3668"), (BEGIN, "04e0"),
                               (0x08018A0E, "0177"), (0x08018A10, "02b0"),
                               (0x08018A12, "bde8000f"), (0x08018A16, "bde8f040"), (RETURN, "7047")]
    if digest == STARTUP_ELF_SHA:
        for address, signature in [(0x080001F8, "10b503b40c4c2468"),
                                   (0x0800020A, "18f001fd58b107490968091b074800f00ef804490968091b044800f01cf8bde810407047"),
                                   (0x08018C10, "f0b503af2de9000f82b0"),
                                   (0x08018C7C, "d4f800c0"), (0x08018C8A, "366804e0"),
                                   (0x08018CDC, "02b0bde8000ff0bd")]:
            code(address, bytes.fromhex(signature))
    elif digest == PUBLICATION_ELF_SHA:
        for address, signature in [(0x080001F8, "10b503b40c4c2468"),
                                   (0x0800020A, "18f0dbfc58b107490968091b074800f00ef804490968091b044800f01cf8bde810407047"),
                                   (0x08018BC4, "f0b503af2de9000f82b0"),
                                   (0x08018C30, "d4f800c0"), (0x08018C3E, "366804e0"),
                                   (0x08018C90, "02b0bde8000ff0bd")]:
            code(address, bytes.fromhex(signature))
    elif digest == OBSERVER_ELF_SHA:
        # The 44 B callee frame is nested in an 8 B wrapper save. Its saved
        # LR returns to the wrapper, not to Thread; EXC_RETURN is at MSP+48.
        for address, signature in [(0x080001F8, "10b503b4094c2468"),
                                   (0x0800020A, "18f0bffc28b104490968091b044800f008f8bde810407047"),
                                   (0x08018B8C, "f0b503af2de9000f82b0"),
                                   (0x08018BF8, "d4f800c0"), (0x08018C06, "366804e0"),
                                   (0x08018C58, "02b0bde8000ff0bd")]:
            code(address, bytes.fromhex(signature))
    else:
        for address, signature in legacy_signatures:
            code(address + delta, bytes.fromhex(signature))
    layout = metric_image.metric_layout(data)
    return dict(protocol="svc-return-tail-diagnostic-v1", status="offline-plan-only",
                firmware_sha256=digest, inputs=base["inputs"], metrics=layout,
                begin_pc=begin, return_pc=returned, saved_frame_bytes=52 if digest in (OBSERVER_ELF_SHA, PUBLICATION_ELF_SHA, STARTUP_ELF_SHA) else FRAME_BYTES,
                msp_bounds=[MSP_LOW, MSP_HIGH], psp_envelope=[USER_LOW, USER_HIGH],
                handler_control=1,
                frame_basis=("44 B svc_end callee plus 8 B wrapper; EXC_RETURN at MSP+48; wrapper pop checked"
                             if digest in (OBSERVER_ELF_SHA, PUBLICATION_ELF_SHA, STARTUP_ELF_SHA) else
                             "push5 GPR words + push4 GPR words +8 local bytes, all inverses checked"),
                initial_sample_policy="first completed ordinary SVC, cold SvcBank; no filtering or retry",
                priority_order="SVC,SysTick,PendSV,completion IRQ6,capture IRQ38", priorities=PRIORITIES,
                prospective_bounds={"halt_wait_ms": 1000, "counter_stability_min_ns": 1_000_000},
                hardware_entry_ready=False, cycle_cost_observed=False, physical_calibration_verified=False,
                timing_performance_accepted=False, complete_goal=False)


def snapshot(value, plan, site):
    require(site in ("begin", "return"), "unknown tail boundary")
    begin, returned = checked_sites(plan)
    require(type(value) is dict and set(value) == {"registers", "cycles", "counter_gap_ns", "faults",
            "window", "svc", "saved_lr", "dhcsr", "dwtctrl", "demcr", "freeze", "priorities"}, "snapshot schema")
    r = value["registers"]
    require(type(r) is dict and set(r) == REGISTERS, "native register schema")
    for number in r.values():
        uint(number)
    if has_observer(plan):
        require(type(value["window"]) is list and len(value["window"]) == 8
                and type(value["window"][7]) is int and value["window"][7] & 0xFF00 == 0,
                "reserved observer-window byte is nonzero")
        require(r["msp"] == MSP_HIGH-(frame_bytes(plan) if site == "begin" else 0),
                "observer End/return frame is not at the registered MSP top")
    for name in ("saved_lr", "dhcsr", "dwtctrl", "demcr", "freeze"):
        uint(value[name])
    require(type(value["counter_gap_ns"]) is int and 1_000_000 <= value["counter_gap_ns"] <= 1_000_000_000,
            "halted-counter observation gap")
    word_bytes(value["cycles"], 2)
    require(value["cycles"][0] == value["cycles"][1], "DWT progresses while halted")
    require(value["dwtctrl"] & ((1 << 25) | 1) == 1 and value["demcr"] & (1 << 24), "cycle counter not running outside halt")
    require(value["dhcsr"] & 0x20A0001 == 0x20001, "unexpected core halt/reset/lockup state")
    require(value["freeze"] == 0x1800, "only owned watchdog freeze is permitted; TIM2 must not be frozen")
    word_bytes(value["faults"], 3)
    require(value["faults"] == [0, 0, 2], "CFSR/HFSR or breakpoint cause differs")
    require(type(value["priorities"]) is list and all(type(n) is int for n in value["priorities"])
            and value["priorities"] == PRIORITIES, "reference IRQ contract differs")
    require(r["pc"] == (begin if site == "begin" else returned)
            and r["xpsr"] & 0x1FF == 11 and r["xpsr"] & (1 << 24)
            and r["xpsr"] & ((3 << 25) | (63 << 10)) == 0, "not the unconditional SVC boundary")
    require(r["control"] == 1 and [r["primask"], r["basepri"], r["faultmask"]] == [0, 0, 0], "Handler CONTROL/masks differ")
    require(MSP_LOW <= r["msp"] <= MSP_HIGH and r["msp"] % 4 == 0 and r["sp"] == r["msp"]
            and USER_LOW <= r["psp"] < USER_HIGH and r["psp"] % 4 == 0, "stack bank/range differs")
    window = metrics.window(word_bytes(value["window"], 8), plan)
    require(window["phase"] == 2 and not any(window["owners"][:6]), "not a sole first SVC writer")
    bank = metrics.unbank(metrics.decode(word_bytes(value["svc"], 606), plan["metrics"]["svc"]["layout"]))
    if site == "begin":
        require(r["msp"] + frame_bytes(plan) <= MSP_HIGH and value["saved_lr"] == 0xFFFFFFFD, "saved EXC_RETURN outside registered MSP")
        require(not any(value["svc"]), "first boundary is not the cold SVC bank")
        owner = window["owners"][6]
        require(owner & 0x80 and owner != 0xE0 and 1 <= owner & 31 <= 29 and (owner >> 5) & 3 <= 2,
                "no reported normal SVC sample")
    else:
        require(r["lr"] == 0xFFFFFFFD and value["saved_lr"] == 0 and window["owners"][6] == 0,
                "SVC owner/EXC_RETURN not released")
    return dict(registers=r, window=window, svc=bank)


def validate(plan, before, after):
    checked_sites(plan)
    a, b = snapshot(before, plan, "begin"), snapshot(after, plan, "return")
    ar, br = a["registers"], b["registers"]
    require(br["msp"] == ar["msp"] + frame_bytes(plan) and br["psp"] == ar["psp"], "software frame did not unwind without thread execution")
    excluded = {"owners", "svc_observed_cycles"} if has_observer(plan) else {"owners"}
    require({k: v for k, v in a["window"].items() if k not in excluded}
            == {k: v for k, v in b["window"].items() if k not in excluded}, "SVC epoch changed")
    operation = a["window"]["owners"][6] & 31
    outcome = (a["window"]["owners"][6] >> 5) & 3
    rows = b["svc"]["classes"]
    for index, row in enumerate(rows):
        histogram = metrics.histogram(row["histogram"], 100)
        require(histogram["count"] == int(index == operation), "not exactly one original SVC histogram update")
        require(row["rejected"] == int(index == operation and outcome == 1)
                and row["blocked"] == int(index == operation and outcome == 2), "SVC outcome changed")
    witness = b["svc"]["largest"]
    require(witness["operation"] == operation, "wrong sample witness")
    sample = metrics.sample(witness["sample"], rows[operation]["histogram"]["maximum"])
    if has_observer(plan):
        require(a["window"]["svc_observed_cycles"] == 0
                and sample["cycles"] <= b["window"]["svc_observed_cycles"] < 65535,
                "cold independent observation missing or smaller than original sample")
    metrics.faults(b["svc"]["faults"], sample["upper_us"] > 100)
    require(a["window"]["svc_hi"] == 0
            and sample["wall_delta_us"] == (ar["r6"] - a["window"]["svc_lo"]) & 0xFFFFFFFF
            and sample["cycles"] == (ar["r12"] - a["window"]["svc_cycles"]) & 0xFFFFFFFF,
            "End register witness does not match the original sample")
    cycles = (after["cycles"][0] - before["cycles"][0]) & 0xFFFFFFFF
    require(0 < cycles < (1 << 31), "stopped/reset/ambiguous diagnostic cycle delta")
    return dict(protocol=plan["protocol"], operation=operation, outcome=outcome, snapshot_active_cycles=cycles,
                original_sample=sample, includes_possible_capture_IRQ_and_debug_resume_cost=True,
                BX_and_hardware_unstack_included=False, entry_prefix_included=False,
                cold_single_path_only=True, WCET_proved=False, cycle_cost_observed=False,
                physical_calibration_verified=False, timing_performance_accepted=False, complete_goal=False)
