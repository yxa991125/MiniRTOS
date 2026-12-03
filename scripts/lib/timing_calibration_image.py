"""Offline binding of clock read spans to a formal measurement build."""
import hashlib
import io
import json
from pathlib import Path
import struct
import timing_retained_sources as retained_sources

from elftools.elf.elffile import ELFFile
from timing_calibration import require, spans, read_command, SAMPLES, PERIOD_NS, TOTAL_NS, READ_NS, TOLERANCE_PPM


def sha(data):
    return hashlib.sha256(data).hexdigest().upper()


def image_layout(data, expected_role=8):
    require(type(expected_role) is int and expected_role in (8, 13), "unsupported measurement role")
    elf = ELFFile(io.BytesIO(data))
    require(elf.elfclass == 32 and elf.little_endian and elf["e_machine"] == "EM_ARM"
            and elf["e_type"] == "ET_EXEC", "ARM ELF32 executable required")
    sections = [s for s in elf.iter_sections() if s.name == ".cortexos.identity"]
    require(len(sections) == 1, "unique embedded identity required")
    identity = sections[0]
    expected = struct.pack("<8I", 0x43584944, 1, 32, 1, expected_role, 0, 7, 0)
    address = identity["sh_addr"]
    require(identity["sh_type"] == "SHT_PROGBITS" and identity["sh_size"] == 32
            and identity["sh_flags"] in (2, 0x200002) and identity["sh_addralign"] == 4
            and address % 4 == 0 and 0x08000000 <= address <= 0x08080000 - 32
            and identity.data() == expected, "matching F411 measurement role/variant0/flags7 identity required")
    loads = [p for p in elf.iter_segments() if p["p_type"] == "PT_LOAD"
             and p["p_vaddr"] <= address and address + 32 <= p["p_vaddr"] + p["p_filesz"]
             and p["p_paddr"] == p["p_vaddr"] and p["p_flags"] & 6 == 4
             and p["p_offset"] + address - p["p_vaddr"] == identity["sh_offset"]
             and p["p_memsz"] >= p["p_filesz"]]
    require(len(loads) == 1, "identity not uniquely file-backed read-only Flash")
    table = elf.get_section_by_name(".symtab")
    require(table is not None, "full symbol table required")
    symbols = list(table.iter_symbols())
    require(not any("__cortexos_timing_fixture" in s.name for s in symbols), "test counter forbidden")
    require(elf.has_dwarf_info(), "DWARF field binding required")
    variables = [d for cu in elf.get_dwarf_info().iter_CUs() for d in cu.iter_DIEs()
                 if d.tag == "DW_TAG_variable" and "DW_AT_name" in d.attributes]
    result = {}
    for label, symbol_name, size, expected_fields in (
            ("boot", "CORTEXOS_TIMING_CLOCK", 64, {"status": 0, "words": 4}),
            ("epoch", "CORTEXOS_TIMING_EPOCH", 12, {"phase": 0, "coarse": 4, "last": 8}),
            ("source", "CORTEXOS_TIMING_SOURCE", 4, {"v": 0})):
        matches = [s for s in symbols if s.name == symbol_name]
        require(len(matches) == 1, "unique clock symbol required: " + symbol_name)
        symbol = matches[0]
        require(symbol["st_size"] == size and isinstance(symbol["st_shndx"], int)
                and symbol["st_info"]["type"] == "STT_OBJECT", "clock symbol size/type")
        section = elf.get_section(symbol["st_shndx"])
        at = symbol["st_value"]
        require(section["sh_flags"] & 7 == 3 and section["sh_addr"] <= at
                and at + size <= section["sh_addr"] + section["sh_size"], "writable non-executable clock section")
        ds = [d for d in variables if d.attributes["DW_AT_name"].value.decode() == symbol_name
              and "DW_AT_location" in d.attributes
              and bytes(d.attributes["DW_AT_location"].value) == b"\x03" + struct.pack("<I", at)]
        require(len(ds) == 1, "DWARF variable/address ambiguity")
        die = ds[0].get_DIE_from_attribute("DW_AT_type")
        require(die.attributes["DW_AT_byte_size"].value == size, "DWARF clock type size")
        fields = {d.attributes["DW_AT_name"].value.decode(): d.attributes["DW_AT_data_member_location"].value
                  for d in die.iter_children() if d.tag == "DW_TAG_member"}
        require(fields == expected_fields, "DWARF clock field offsets")
        result[label] = {"address": at, "bytes": size, "symbol": symbol_name,
                         "variable_die": ds[0].offset, "type_die": die.offset, "fields": fields}
    addresses = {k: v["address"] for k, v in result.items()}
    spans(addresses)
    return {"addresses": addresses, "symbols": result, "identity_address": address,
            "identity_words": list(struct.unpack("<8I", expected)), "read_command": read_command(addresses)}


def prepare(meta_path, root, *, retained_serial_sources=False):
    root, meta_path = Path(root).resolve(), Path(meta_path).resolve()
    if retained_serial_sources:
        retained_sources.validate_selection(root, meta_path)
    meta_path.relative_to(root)
    meta_bytes = meta_path.read_bytes()
    meta = json.loads(meta_bytes.decode("utf-8-sig"))
    require(meta["status"] == "passed" and type(meta["exit_code"]) is int and meta["exit_code"] == 0
            and meta["runnable"] is True and meta["flash_allowed"] is True, "passed runnable receipt required")
    roles = {"protected-app-timing": 8, "protected-reference-timing": 13}
    mode = meta.get("mode")
    require(mode in roles, "measurement receipt mode mismatch")
    require((meta["board"], meta["feature"], meta["chip"], meta["target"])
            == ("f411-nucleo", "board-f411-nucleo", "STM32F411RETx", "thumbv7em-none-eabihf")
            and meta["profile"] in ("release", "debug") and meta["mpu_case"] is None
            and meta["timing_stage"] == "metric-hooks-experimental-unvalidated"
            and meta["timing_verified"] is False, "measurement receipt identity mismatch")
    folder = meta_path.parent
    require(Path(meta["output_dir"]).resolve() == folder
            and Path(meta["snapshot"]).resolve() == folder / "CortexOS.elf", "receipt must own archived ELF")
    inputs = {meta_path.relative_to(root).as_posix(): sha(meta_bytes)}
    manifest_path = folder / "source_hashes.json"
    manifest_bytes = manifest_path.read_bytes()
    sources = json.loads(manifest_bytes.decode("utf-8-sig"))
    require(type(sources) is list and len(sources) > 0, "nonempty source manifest required")
    seen = set()
    for row in sources:
        name = row["path"]
        require(type(name) is str and name and not Path(name).is_absolute()
                and ".." not in Path(name).parts and name not in seen, "invalid/duplicate source path")
        path = (root / name).resolve()
        path.relative_to(root)
        normalized = path.relative_to(root).as_posix()
        require(normalized not in seen, "duplicate normalized source path")
        digest = sha(retained_sources.resolve(root, name, retained_serial_sources).read_bytes())
        require(digest == row["sha256"].upper(), "source drift: " + name)
        inputs[normalized] = digest
        seen.add(normalized)
    require({"src/main.rs", "src/arch/cortex_m/timing_clock.rs", "src/bsp/f411_timing.rs",
             "src/bsp/f411_timing_config.rs", "src/task/timing_runtime/engine.rs"} <= seen,
            "measurement sources missing from manifest")
    if mode == "protected-reference-timing":
        require({"src/reference_boot.rs", "src/task/critical.rs", "src/arch/cortex_m/timing_mask_reference.S"} <= seen,
                "reference mask/domain sources missing from manifest")
    inputs[manifest_path.relative_to(root).as_posix()] = sha(manifest_bytes)
    image_path = folder / "CortexOS.elf"
    data = image_path.read_bytes()
    require(sha(data) == meta["firmware_sha256"].upper(), "firmware hash mismatch")
    inputs[image_path.relative_to(root).as_posix()] = sha(data)
    layout = image_layout(data, roles[mode])
    # This is an offline read plan, not an attestation or hardware authorization.
    return {"schema": 1, "status": "offline-read-plan-ready", "profile": meta["profile"], "mode": mode,
            "firmware_sha256": sha(data), "inputs": inputs, **layout,
            "sampling": {"samples": SAMPLES, "period_ns": PERIOD_NS, "total_ns": TOTAL_NS,
                         "max_read_ns": READ_NS, "rate_tolerance_ppm": TOLERANCE_PPM},
            "hardware_access": False, "hardware_authorized": False,
            "runtime_image_attested": False, "physical_calibration_verified": False,
            "timing_performance_accepted": False, "complete_goal": False}
