"""Offline reference-capture binding/decoding. No device transport or SI claim."""
import io
import json
from pathlib import Path
import struct

from elftools.elf.elffile import ELFFile
from timing_calibration import require, uint
from timing_calibration_image import sha

WORDS = 192
CASE = "reference-capture"
PROTOCOL = "clock-reference-v1"
MASK = (1 << 32) - 1
IDENTITY = struct.pack("<8I", 0x43584944, 1, 32, 1, 9, 5, 5, 0)


def validate(words):
    require(type(words) is list and len(words) == WORDS, "reference packet length")
    for word in words:
        uint(word)
    require(words[:8] == [2, 1, 5, 0, 16, 0, WORDS, 0],
            f"reference packet incomplete/failed: status={words[0]:08X}, error={words[3]}, cleanup={words[5]}")
    require(words[55:64] == [6, 60_000, 100_000, 84_000_000, 0, 0, 0, 0, 0],
            "reference phase/budgets/initialization/reserved fields")
    before, during, after = words[8:15], words[15:22], words[22:29]
    cr, pll, cfgr, dck, enable, reset, backup = before
    require(cr & 0x03000003 == 0x03000003 and cr & 0xF0000 == 0
            and pll & (1 << 22) == 0 and cfgr & 0xFFFF == 0x100A
            and cfgr & 0x1F0000 == 0 and dck & (1 << 24) == 0,
            "reference requires independent HSI PLL and undivided AHB/APB2")
    m, n, p = pll & 63, (pll >> 6) & 511, 2 * (((pll >> 16) & 3) + 1)
    require(2 <= m <= 63 and 50 <= n <= 432
            and 1_000_000 * m <= 16_000_000 <= 2_000_000 * m
            and 100_000_000 * m <= 16_000_000 * n <= 432_000_000 * m
            and 16_000_000 * n == 84_000_000 * m * p, "unsupported HSI PLL")
    require(enable & (1 << 18) == 0 and reset & (1 << 18) == 0 and backup & (3 << 8) == 0,
            "preexisting TIM11/RTC ownership")
    require(during == [cr | 0x70000, pll, cfgr | 0x1F0000, dck, enable | (1 << 18), reset, backup]
            and after == before, "reference clock acquisition/restoration mismatch")
    require(words[29:36] == [1, 0, 13, 1, 0, 65535, 2], "TIM11 capture configuration")
    ipsr, control, primask, basepri, faultmask, systick, dwt, demcr, debug_apb2, nvic = words[45:55]
    require([ipsr, control, primask, basepri, faultmask] == [0] * 5
            and systick & 3 == 0 and dwt & ((1 << 25) | 1) == 1
            and demcr & (1 << 24) and debug_apb2 & (1 << 18) == 0 and nvic == 0,
            "reference preflight context/counter/interrupts")
    start, start_after, stop_before, stop, timer_start, timer_stop, counter_start = words[36:43]
    require(counter_start <= 65535, "reference initial counter width")
    span, earliest, latest = [(x - start) & MASK for x in (stop, start_after, stop_before)]
    timer_span = (timer_stop - timer_start) & MASK
    require(0 < span <= 60_000 and earliest <= latest <= span and timer_span > 0
            and max(0, (latest - earliest) // 84 - 1) <= timer_span <= (span + 83) // 84 + 1,
            "whole-window wrap or TIM2 coherence")
    previous_cycle, previous_timer, previous_capture = earliest, 0, 0
    captures = []
    for index in range(16):
        ccr, sr_before, sr_after, polls, cy_before, cy_after, t_before, t_after = words[64 + 8 * index:72 + 8 * index]
        a, b = (cy_before - start) & MASK, (cy_after - start) & MASK
        x, y = (t_before - timer_start) & MASK, (t_after - timer_start) & MASK
        capture = (ccr - counter_start) & 65535
        require(ccr <= 65535 and 0 < polls <= 100_000 and sr_before & 2
                and (sr_before | sr_after) & ~3 == 0, "capture status/width/polls")
        require(previous_cycle <= a <= b <= latest and previous_timer <= x <= y <= timer_span
                and 0 < capture <= b and (index == 0 or capture > previous_capture)
                and y - x <= (b - a + 83) // 84 + 1, "capture order/counter/read bracket")
        captures.append(capture)
        previous_cycle, previous_timer, previous_capture = b, y, capture
    numerator, denominator = captures[-1] - captures[0], 15 * 31 * 8
    require(words[43:45] == [numerator, denominator], "self-reported ratio mismatch")
    return dict(protocol=PROTOCOL, counter_ticks=numerator, reference_periods=denominator,
                window_cycles=span, samples=16, physical_calibration_verified=False,
                timing_performance_accepted=False, complete_goal=False)


def layout(data):
    elf = ELFFile(io.BytesIO(data))
    require(elf.elfclass == 32 and elf.little_endian and elf["e_machine"] == "EM_ARM"
            and elf["e_type"] == "ET_EXEC", "reference ARM ELF32 executable required")
    identities = [s for s in elf.iter_sections() if s.name == ".cortexos.identity"]
    require(len(identities) == 1, "unique reference identity required")
    identity = identities[0]
    at = identity["sh_addr"]
    require(identity["sh_type"] == "SHT_PROGBITS" and identity["sh_size"] == 32
            and identity["sh_addralign"] == 4 and identity["sh_flags"] in (2, 0x200002)
            and at % 4 == 0 and 0x08000000 <= at <= 0x08080000 - 32
            and identity.data() == IDENTITY, "reference role9/variant5/flags5 identity required")
    loads = [p for p in elf.iter_segments() if p["p_type"] == "PT_LOAD"
             and p["p_vaddr"] == p["p_paddr"] and p["p_flags"] & 6 == 4
             and p["p_vaddr"] <= at and at + 32 <= p["p_vaddr"] + p["p_filesz"]
             and p["p_memsz"] >= p["p_filesz"]
             and p["p_offset"] + at - p["p_vaddr"] == identity["sh_offset"]]
    require(len(loads) == 1, "reference identity not uniquely read-only Flash-backed")
    table = elf.get_section_by_name(".symtab")
    require(table is not None and elf.has_dwarf_info(), "reference symbols/DWARF required")
    symbols = [s for s in table.iter_symbols() if s.name == "CORTEXOS_REFERENCE_CAPTURE_RESULT"]
    require(len(symbols) == 1, "unique reference result required")
    symbol = symbols[0]
    record = symbol["st_value"]
    require(symbol["st_info"]["type"] == "STT_OBJECT" and symbol["st_size"] == WORDS * 4
            and isinstance(symbol["st_shndx"], int) and record % 4 == 0
            and 0x20000000 <= record <= 0x20020000 - WORDS * 4, "reference record type/size/range")
    section = elf.get_section(symbol["st_shndx"])
    require(section["sh_flags"] & 7 == 3 and section["sh_addr"] <= record
            and record + WORDS * 4 <= section["sh_addr"] + section["sh_size"], "reference result section")
    dies = [d for cu in elf.get_dwarf_info().iter_CUs() for d in cu.iter_DIEs()
            if d.tag == "DW_TAG_variable" and "DW_AT_name" in d.attributes
            and d.attributes["DW_AT_name"].value == b"CORTEXOS_REFERENCE_CAPTURE_RESULT"
            and "DW_AT_location" in d.attributes
            and bytes(d.attributes["DW_AT_location"].value) == b"\x03" + struct.pack("<I", record)]
    require(len(dies) == 1, "reference result DWARF address ambiguity")
    die = dies[0].get_DIE_from_attribute("DW_AT_type")
    fields = {d.attributes["DW_AT_name"].value.decode(): d.attributes["DW_AT_data_member_location"].value
              for d in die.iter_children() if d.tag == "DW_TAG_member"}
    require(die.attributes["DW_AT_byte_size"].value == WORDS * 4 and fields == {"status": 0, "words": 4},
            "reference result DWARF layout")
    return dict(record=record, bytes=WORDS * 4, identity_address=at,
                variable_die=dies[0].offset, type_die=die.offset)


def prepare(meta_path, root):
    root, path = Path(root).resolve(), Path(meta_path).resolve()
    path.relative_to(root)
    raw = path.read_bytes()
    meta = json.loads(raw.decode("utf-8-sig"))
    require(meta["status"] == "passed" and type(meta["exit_code"]) is int and meta["exit_code"] == 0
            and meta["runnable"] is True and meta["flash_allowed"] is True, "passed reference build required")
    require((meta["board"], meta["feature"], meta["chip"], meta["target"], meta["mode"], meta["profile"], meta["timing_case"])
            == ("f411-nucleo", "board-f411-nucleo", "STM32F411RETx", "thumbv7em-none-eabihf", "timing-probe", "release", CASE)
            and meta["mpu_case"] is None and meta["timing_stage"] is None
            and meta["timing_verified"] is False, "explicit reference-capture receipt required")
    folder = path.parent
    require(Path(meta["output_dir"]).resolve() == folder
            and Path(meta["snapshot"]).resolve() == folder / "CortexOS.elf", "reference receipt must own ELF")
    sources_path = folder / "source_hashes.json"
    source_bytes = sources_path.read_bytes()
    sources = json.loads(source_bytes.decode("utf-8-sig"))
    require(type(sources) is list and sources, "reference sources missing")
    inputs = {path.relative_to(root).as_posix(): sha(raw), sources_path.relative_to(root).as_posix(): sha(source_bytes)}
    seen = set()
    for row in sources:
        name = row["path"]
        require(type(name) is str and name and not Path(name).is_absolute() and ".." not in Path(name).parts,
                "reference source path invalid")
        source = (root / name).resolve()
        normalized = source.relative_to(root).as_posix()
        require(normalized not in seen, "duplicate reference source")
        digest = sha(source.read_bytes())
        require(digest == row["sha256"].upper(), "reference source drift: " + normalized)
        inputs[normalized] = digest
        seen.add(normalized)
    require({"tests/fixtures/timing_probe/src/" + name for name in
             ("main.rs", "reference_contract.rs", "reference_capture.rs", "reference_packet.rs", "reference_output.rs")}
            | {"tests/fixtures/timing_probe/build.rs", "src/firmware_identity.rs", "src/bsp/f411_timing.rs", "src/bsp/f411_timing_config.rs"} <= seen,
            "reference capture sources incomplete")
    data = (folder / "CortexOS.elf").read_bytes()
    require(sha(data) == meta["firmware_sha256"].upper(), "reference firmware hash mismatch")
    inputs[(folder / "CortexOS.elf").relative_to(root).as_posix()] = sha(data)
    return dict(protocol=PROTOCOL, fixture_protocol=PROTOCOL, timing_case=CASE, firmware_sha256=sha(data),
                status="offline-reference-layout-only", addresses=layout(data), inputs=inputs,
                hardware_entry_ready=False, physical_calibration_verified=False, complete_goal=False)
