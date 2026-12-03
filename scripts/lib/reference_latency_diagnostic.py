"""Fixed nonhalting reader for one explicitly identified RX-latency image."""
import io
import json
from pathlib import Path
import struct
import time
from elftools.elf.elffile import ELFFile
import reference_diagnostic as legacy

clock, image, common = legacy.clock, legacy.image, legacy.common
ROOT = common.ROOT
FIRMWARE_SHA = "4F62D101FF86EAA8DC6E9926515C255547B256068EE8659F8A4AA1BDB8ECF88C"
PROTOCOL = "reference-rx-latency-read-v1"
SPAN_SPEC = (("errors", 0x20004a88, 1), ("overflows", 0x20004a98, 1), ("received", 0x20004a18, 1),
             ("detail", 0x20004aa8, 8), ("latency", 0x20006f9c, 44),
             ("dwt_ctrl", 0xe0001000, 1), ("demcr", 0xe000edfc, 1),
             ("dhcsr", 0xe000edf0, 1), ("freeze", 0xe0042008, 1), ("cfsr", 0xe000ed28, 1))


def audit(data):
    clock.require(image.sha(data) == FIRMWARE_SHA, "reviewed role12 debug image required")
    elf = ELFFile(io.BytesIO(data))
    identity = [section for section in elf.iter_sections() if section.name == ".cortexos.identity"]
    clock.require(len(identity) == 1 and identity[0].data() == struct.pack("<8I", 0x43584944, 1, 32, 1, 12, 0, 7, 0),
                  "explicit role12 diagnostic identity required")
    table = elf.get_section_by_name(".symtab")
    for (_, at, count), name in zip(SPAN_SPEC[:5],
            ("APP_RX_ERRORS", "APP_RX_OVERFLOWS", "APP_RX_BYTES", "APP_RX_ERROR_DETAIL", "CORTEXOS_RX_LATENCY")):
        matches = [entry for entry in table.iter_symbols() if name in entry.name]
        clock.require(len(matches) == 1, "ambiguous latency symbol")
        entry = matches[0]
        clock.require(entry["st_value"] == at and entry["st_size"] == count * 4 and isinstance(entry["st_shndx"], int),
                      "latency symbol differs")
        section = elf.get_section(entry["st_shndx"])
        clock.require(section["sh_flags"] & 7 == 3 and at % 4 == 0 and 0x20000000 <= at <= 0x20010000 - 4 * count
                      and section["sh_addr"] <= at <= section["sh_addr"] + section["sh_size"] - 4 * count,
                      "latency record outside writable kernel RAM")
    return dict(spans=[list(row) for row in SPAN_SPEC], words=60, stages=["svc", "rx_loop", "uart_tail"])


def prepare(meta_path):
    meta_path = Path(meta_path).resolve()
    inputs = {}
    def bind(path, expected=None):
        raw = path.read_bytes()
        digest = image.sha(raw)
        clock.require(expected is None or digest == expected.upper(), "input hash mismatch: " + str(path))
        relative = path.resolve().relative_to(ROOT).as_posix()
        clock.require(relative not in inputs or inputs[relative] == digest, "conflicting input")
        inputs[relative] = digest
        return raw
    meta = json.loads(bind(meta_path).decode("utf-8-sig"))
    clock.require(meta["status"] == "passed" and type(meta["exit_code"]) is int and meta["exit_code"] == 0
                  and meta["runnable"] and meta["flash_allowed"], "passed runnable build required")
    clock.require((meta["board"], meta["mode"], meta["profile"], meta["target"], meta["chip"])
                  == ("f411-nucleo", "protected-reference-rx-latency", "debug", "thumbv7em-none-eabihf", "STM32F411RETx")
                  and meta["firmware_sha256"].upper() == FIRMWARE_SHA, "reviewed role12 debug receipt required")
    directory = meta_path.parent
    clock.require(Path(meta["output_dir"]).resolve() == directory and Path(meta["snapshot"]).resolve() == directory / "CortexOS.elf",
                  "receipt must own archived image")
    sources = json.loads(bind(directory / "source_hashes.json").decode("utf-8-sig"))
    clock.require(len(sources) == 153, "153-input manifest required")
    seen = set()
    for row in sources:
        path = Path(row["path"])
        clock.require(not path.is_absolute() and ".." not in path.parts, "invalid source path")
        relative = (ROOT / path).resolve().relative_to(ROOT).as_posix()
        clock.require(relative not in seen, "duplicate source path")
        seen.add(relative)
        bind(ROOT / path, row["sha256"])
    data = bind(directory / "CortexOS.elf", FIRMWARE_SHA)
    for relative in ("scripts/lib/reference_latency_diagnostic.py", "scripts/lib/reference_diagnostic.py"):
        bind(ROOT / relative)
    return dict(status="latency-read-plan-ready", layout=audit(data), inputs=inputs, firmware_sha256=FIRMWARE_SHA,
                fixture_protocol=PROTOCOL, hardware_access=False, runtime_image_attested=False, complete_goal=False)


def interpret(snapshots):
    clock.require(len(snapshots) == 2, "two latency reads required")
    decoded = []
    for snapshot in snapshots:
        clock.require(set(snapshot) == {name for name, _, _ in SPAN_SPEC}, "unexpected latency fields")
        for name, _, count in SPAN_SPEC:
            clock.require(len(snapshot[name]) == count, "latency span count differs")
            for value in snapshot[name]: clock.uint(value)
        words = snapshot["latency"]
        clock.require(words[:5] == [0x52584c31, 1, 2, 0, 84_000_000], "frozen valid initialized cycle receipts required")
        clock.require(all(value > 0 for value in words[5:8]), "all three stage observations required")
        clock.require(snapshot["dwt_ctrl"][0] & 1 and snapshot["demcr"][0] & (1 << 24), "DWT must remain enabled")
        clock.require(snapshot["dhcsr"][0] & (1 << 17) == 0 and snapshot["freeze"][0] & 0x1800 == 0
                      and snapshot["cfsr"][0] == 0, "halt/freeze/fault invalidates observation")
        decoded.append(dict(counts=words[5:8], maxima_cycles=words[8:11], last_cycles=words[11:14],
                            svc_maxima_by_operation=words[14:44], rx_error_detail=snapshot["detail"],
                            errors=snapshot["errors"][0], software_overflows=snapshot["overflows"][0]))
    clock.require(snapshots[0]["latency"] == snapshots[1]["latency"], "frozen cycle record changed")
    return dict(status="frozen-cycle-receipts-observed-not-performance-acceptance", observations=decoded,
                root_cause_proved=False, timing_verified=False, runtime_image_attested=False, complete_goal=False,
                limitation="Instrumented debug cycles include probe costs, exclude assembly edges, are not externally calibrated, and do not attribute each error. RX-loop duration is not an interval without DR reads.")


class FixedReader(clock.ReadOnlyTcl):
    def __init__(self, connection, plan):
        clock.require(plan["layout"]["spans"] == [list(row) for row in SPAN_SPEC], "fixed latency spans changed")
        super().__init__(connection)
        self.request = "concat " + " ".join(f"[read_memory 0x{at:08x} 32 {count}]" for _, at, count in SPAN_SPEC)
    def _exchange(self, command):
        clock.require(command == self.request, "only the fixed latency read is permitted")
        return super()._exchange(command)
    def snapshot(self):
        try:
            words = clock.parse_values(self._exchange(self.request))
            clock.require(len(words) == 60, "exactly 60 latency words required")
            result, offset = {}, 0
            for name, _, count in SPAN_SPEC:
                result[name] = words[offset:offset + count]
                offset += count
            return result
        except (OSError, ValueError):
            self.failed = True
            raise


class Backend(legacy.Backend):
    def prepare_plan(self): return prepare(self.args.build_meta)
    def make_reader(self, connection): return FixedReader(connection, self.plan)
    def capture(self, reader, emit, diagnostic):
        clock.require(diagnostic, "explicit latency diagnostic required")
        snapshots = []
        for index in range(2):
            before = time.perf_counter_ns()
            try:
                snapshot = reader.snapshot()
            except Exception:
                emit(dict(index=index, before_ns=before, after_ns=time.perf_counter_ns(), raw_hex=reader.last_raw.hex(), failed=True))
                raise
            emit(dict(index=index, before_ns=before, after_ns=time.perf_counter_ns(), raw_hex=reader.last_raw.hex(), words=snapshot, failed=False))
            snapshots.append(snapshot)
            interpret([snapshot, snapshot])
        return "reference-rx-latency.json", interpret(snapshots)
