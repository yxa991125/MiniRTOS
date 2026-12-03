"""Trusted F411 clock fixtures: offline image binding and independent record checks."""
import io
import json
from pathlib import Path
import struct
import time

from elftools.elf.elffile import ELFFile
from timing_calibration import require, uint, parse_values
from timing_calibration_image import sha

CASES = {"wfi": 1, "stopped": 2, "prescaler": 3, "sleep-gate": 4}
WORDS = 144
MASK = (1 << 32) - 1
LIVE = ((0x40023808, 1), (0x40023804, 1), (0x40000028, 1), (0x40000000, 1),
        (0x40023860, 1), (0xE0042004, 1), (0xE0042008, 1), (0xE0001000, 1),
        (0x40023C14, 1), (0xE000EDF0, 1), (0xE000ED28, 2))


def layout(data, case):
    require(case in CASES, "unknown clock fixture case")
    elf = ELFFile(io.BytesIO(data))
    require(elf.elfclass == 32 and elf.little_endian and elf["e_machine"] == "EM_ARM"
            and elf["e_type"] == "ET_EXEC", "ARM ELF32 executable required")
    identities = [s for s in elf.iter_sections() if s.name == ".cortexos.identity"]
    require(len(identities) == 1, "unique embedded identity required")
    identity = identities[0]
    address = identity["sh_addr"]
    require(identity["sh_type"] == "SHT_PROGBITS" and identity["sh_size"] == 32
            and identity["sh_addralign"] == 4 and identity["sh_flags"] in (2, 0x200002)
            and address % 4 == 0 and 0x08000000 <= address <= 0x08080000 - 32
            and identity.data() == struct.pack("<8I", 0x43584944, 1, 32, 1, 9, CASES[case], 5, 0),
            "F411 trusted role9/case/flags5 identity required")
    loads = [p for p in elf.iter_segments() if p["p_type"] == "PT_LOAD"
             and p["p_vaddr"] <= address and address + 32 <= p["p_vaddr"] + p["p_filesz"]
             and p["p_paddr"] == p["p_vaddr"] and p["p_flags"] & 6 == 4
             and p["p_offset"] + address - p["p_vaddr"] == identity["sh_offset"]]
    require(len(loads) == 1, "identity not uniquely read-only file-backed Flash")
    table = elf.get_section_by_name(".symtab")
    require(table is not None and elf.has_dwarf_info(), "symbols and DWARF required")
    symbols = [s for s in table.iter_symbols() if s.name == "CORTEXOS_TIMING_PROBE_RESULT"]
    require(len(symbols) == 1, "unique fixture result required")
    symbol = symbols[0]
    at = symbol["st_value"]
    require(symbol["st_size"] == WORDS * 4 and symbol["st_info"]["type"] == "STT_OBJECT"
            and isinstance(symbol["st_shndx"], int) and at % 4 == 0
            and 0x20000000 <= at <= 0x20020000 - WORDS * 4, "fixture result type/range")
    section = elf.get_section(symbol["st_shndx"])
    require(section["sh_flags"] & 7 == 3 and section["sh_addr"] <= at
            and at + WORDS * 4 <= section["sh_addr"] + section["sh_size"], "fixture result section")
    variables = [d for cu in elf.get_dwarf_info().iter_CUs() for d in cu.iter_DIEs()
                 if d.tag == "DW_TAG_variable" and "DW_AT_name" in d.attributes
                 and d.attributes["DW_AT_name"].value == b"CORTEXOS_TIMING_PROBE_RESULT"
                 and "DW_AT_location" in d.attributes
                 and bytes(d.attributes["DW_AT_location"].value) == b"\x03" + struct.pack("<I", at)]
    require(len(variables) == 1, "DWARF fixture address ambiguity")
    die = variables[0].get_DIE_from_attribute("DW_AT_type")
    fields = {d.attributes["DW_AT_name"].value.decode(): d.attributes["DW_AT_data_member_location"].value
              for d in die.iter_children() if d.tag == "DW_TAG_member"}
    require(die.attributes["DW_AT_byte_size"].value == WORDS * 4 and fields == {"status": 0, "words": 4},
            "DWARF fixture record layout")
    return {"record": at, "bytes": WORDS * 4, "identity_address": address,
            "variable_die": variables[0].offset, "type_die": die.offset}


def prepare(meta_path, root):
    root, path = Path(root).resolve(), Path(meta_path).resolve()
    path.relative_to(root)
    raw = path.read_bytes()
    meta = json.loads(raw.decode("utf-8-sig"))
    require(meta["status"] == "passed" and type(meta["exit_code"]) is int and meta["exit_code"] == 0
            and meta["runnable"] is True and meta["flash_allowed"] is True, "passed runnable receipt required")
    require((meta["board"], meta["feature"], meta["chip"], meta["target"], meta["mode"], meta["profile"])
            == ("f411-nucleo", "board-f411-nucleo", "STM32F411RETx", "thumbv7em-none-eabihf", "timing-probe", "release")
            and meta["timing_case"] in CASES and meta["mpu_case"] is None
            and meta["timing_stage"] is None and meta["timing_verified"] is False, "trusted fixture receipt required")
    folder = path.parent
    require(Path(meta["output_dir"]).resolve() == folder
            and Path(meta["snapshot"]).resolve() == folder / "CortexOS.elf", "receipt must own archived ELF")
    manifest = folder / "source_hashes.json"
    source_bytes = manifest.read_bytes()
    sources = json.loads(source_bytes.decode("utf-8-sig"))
    require(type(sources) is list and sources, "nonempty source manifest required")
    inputs = {path.relative_to(root).as_posix(): sha(raw), manifest.relative_to(root).as_posix(): sha(source_bytes)}
    seen = set()
    for row in sources:
        name = row["path"]
        require(type(name) is str and name and not Path(name).is_absolute()
                and ".." not in Path(name).parts, "invalid source path")
        source = (root / name).resolve()
        normalized = source.relative_to(root).as_posix()
        require(normalized not in seen, "duplicate source path")
        digest = sha(source.read_bytes())
        require(digest == row["sha256"].upper(), "source drift: " + name)
        seen.add(normalized)
        inputs[normalized] = digest
    require({"tests/fixtures/timing_probe/Cargo.toml", "tests/fixtures/timing_probe/Cargo.lock",
             "tests/fixtures/timing_probe/build.rs", "tests/fixtures/timing_probe/src/main.rs",
             "tests/fixtures/timing_probe/src/contract.rs", "src/firmware_identity.rs",
             "src/bsp/f411_timing.rs", "src/bsp/f411_timing_config.rs",
             "src/arch/cortex_m/timing_clock.rs", "src/arch/cortex_m/timing_epoch.rs"} <= seen,
            "fixture production sources missing")
    data = (folder / "CortexOS.elf").read_bytes()
    require(sha(data) == meta["firmware_sha256"].upper(), "firmware hash mismatch")
    inputs[(folder / "CortexOS.elf").relative_to(root).as_posix()] = sha(data)
    return {"schema": 1, "status": "trusted-fixture-offline-plan", "fixture_protocol": "clock-fixture-v1",
            "timing_case": meta["timing_case"],
            "firmware_sha256": sha(data), "inputs": inputs, "addresses": layout(data, meta["timing_case"]),
            "sampling": {"reads": 2, "settle_ms": 200, "between_reads_ms": 100, "total_ns": 3_000_000_000},
            "physical_calibration_verified": False, "complete_goal": False}


def watchdog(optcr):
    require(uint(optcr) & (1 << 5), "hardware IWDG option enabled; no option-byte changes permitted")


def reset_config(probe, prefix, sp, pc):
    require(type(probe) is str and prefix.endswith("init\n"), "reviewed observer prefix required")
    require(uint(sp) % 8 == 0 and 0x20000000 < sp <= 0x20020000
            and uint(pc) & 1 and 0x08000000 < pc < 0x08080000, "invalid fixture reset vectors")
    return prefix + f"""
reset halt
wait_halt 1000
set registers [stm32f4x.cpu get_reg -force {{pc sp}}]
set pc [dict get $registers pc]
set sp [dict get $registers sp]
if {{($pc & 0xfffffffe) != {pc & ~1} || $sp != {sp}}} {{ error {{Not halted at the reset vector}} }}
set debug [lindex [read_memory 0xE0042004 32 1] 0]
set freeze [lindex [read_memory 0xE0042008 32 1] 0]
if {{($debug & 0xfffffff8) != 0 || $freeze != 0}} {{ error {{Unexpected reset debug configuration}} }}
echo [format {{FIXTURE_RESET_DEBUG_BEFORE=%08X}} $debug]
mww 0xE0042004 0
set restored [lindex [read_memory 0xE0042004 32 1] 0]
if {{$restored != 0}} {{ error {{Reset debug restore failed}} }}
echo [format {{FIXTURE_RESET_PC_SP=%08X,%08X}} $pc $sp]
echo {{FIXTURE_RESET_DEBUG_RESTORED=00000000}}
resume
echo {{FIXTURE_RESET_VECTOR_DEBUG_CHECKED_AND_RESUMED}}
shutdown
"""


def validate(words, live, case):
    require(case in CASES and type(words) is list and len(words) == WORDS, "fixture record length/case")
    require(type(live) is list and len(live) == 12, "fixture live registers length")
    for word in words + live:
        uint(word)
    require(words[:4] == [2, 1, CASES[case], 0], "fixture status/schema/case/error")
    count = 16 if case in ("wfi", "sleep-gate") else 1
    require(words[4] == count and words[6] == 0 and words[7] == (0 if case == "wfi" else 1),
            "fixture count/capture results")
    require(words[8:16] == live[:8], "fixture recorded/live configuration mismatch")
    cfgr, pll, psc, cr1, lpen, debug, freeze, dwt = live[:8]
    require(cfgr & 0xFF == 10 and ((cfgr >> 10) & 7) == 4 and pll & (1 << 22) == 0,
            "fixture clock source/AHB/APB")
    m, n, p = pll & 63, (pll >> 6) & 511, 2 * (((pll >> 16) & 3) + 1)
    require(8 <= m <= 16 and 50 <= n <= 432 and 100_000_000 * m <= 16_000_000 * n <= 432_000_000 * m
            and 16_000_000 * n == 84_000_000 * m * p,
            "fixture PLL not 84 MHz HSI")
    require(debug & 1 == 0 and freeze & 0x1801 == 0 and dwt & (1 << 19) and dwt & 1
            and dwt & ((1 << 24) | (1 << 25)) == 0, "fixture debug/sleep/DWT configuration")
    watchdog(live[8])
    require(live[9] & (1 << 17) == 0 and live[10:] == [0, 0], "halted/faulted fixture")
    require(psc == (84 if case == "prescaler" else 83) and cr1 == (0 if case == "stopped" else 1)
            and bool(lpen & 1) == (case != "sleep-gate"), "fixture PSC/CEN/sleep clock")
    samples, sleeping = [], 0
    for index in range(count):
        sample = words[16 + 8 * index:24 + 8 * index]
        tick, timer, cycles = [(sample[i + 1] - sample[i]) & MASK for i in (0, 2, 4)]
        require(sample[6] <= 255 and sample[7] <= 255, "invalid 8-bit SleepCount")
        slept = (sample[7] - sample[6]) & 255
        sleeping += int(slept != 0)
        require(cycles != 0, "fixture core counter did not progress")
        if count == 16:
            require(tick == 1 and ((500 <= timer <= 1500) if case == "wfi" else timer < 250),
                    "WFI tick/TIM2 sample outside contract")
        else:
            require(2 <= tick <= 4 and (timer == 0 if case == "stopped" else timer != 0),
                    "stopped/prescaler stimulus not observed")
        samples.append({"tick_delta": tick, "timer_delta": timer, "cycles_delta": cycles, "sleep_mod256_delta": slept})
    require(words[5] == sleeping and (count != 16 or sleeping > 0), "missing/mismatched sleep evidence")
    require(not any(words[16 + count * 8:]), "unexpected unused samples")
    return {"timing_case": case, "samples": samples, "positive_sleep_samples": sleeping,
            "wfi_crossing_verified": case == "wfi", "hardware_rejection_verified": case != "wfi",
            "physical_calibration_verified": False, "timing_performance_accepted": False, "complete_goal": False}


def command(addresses):
    at = uint(addresses["record"])
    require(at % 4 == 0 and 0x20000000 <= at <= 0x20020000 - WORDS * 4, "result address outside F411 RAM")
    return "list " + " ".join(f"{{*}}[read_memory 0x{address:08x} 32 {count}]"
                              for address, count in ((at, WORDS), *LIVE))


def collect(reader, plan, emit, clock_ns=time.perf_counter_ns, sleep=time.sleep):
    request = command(plan["addresses"])
    start = clock_ns()
    sleep(0.2)
    first = None
    result = None
    for index in range(2):
        before = clock_ns()
        try:
            raw = reader._exchange(request)
            after = clock_ns()
            emit({"index": index, "before_ns": before, "after_ns": after,
                  "request": request, "raw_hex": raw.hex()})
            values = parse_values(raw)
            require(len(values) == WORDS + 12, "incomplete/extra fixture reply")
            require(0 <= after - before <= 1_000_000_000 and 0 <= after - start <= 3_000_000_000,
                    "fixture read window exceeded")
            result = validate(values[:WORDS], values[WORDS:], plan["timing_case"])
            if first is None:
                first = values[:WORDS]
                sleep(0.1)
            else:
                require(first == values[:WORDS], "published fixture result changed")
        except Exception as error:
            reader.failed = True
            emit({"index": index, "error": str(error), "partial_raw_hex": reader.last_raw.hex()})
            raise
    return {"schema": 1, "status": "trusted-clock-fixture-observed", "stable_reads": 2, **result}
