"""Fixed error-only role11 adapter for the existing nonhalting reference observer."""
import io
import json
from pathlib import Path
import re
import struct
import time

from elftools.elf.elffile import ELFFile
import reference_diagnostic as legacy

clock, image, common = legacy.clock, legacy.image, legacy.common
ROOT = common.ROOT
FIRMWARE_SHA = "46E43BFCC14586CE35C0ECD4B2AE2FC074609046AAFBB85CCE248CCFA1FDDB6F"
PROTOCOL = "reference-rx-errors-read-v1"
FIELDS = ("samples", "parity", "framing", "noise", "overrun", "without_rxne", "first_status", "last_status")
SPAN_SPEC = (("errors", 0x20004A88, 1), ("overflows", 0x20004A98, 1),
             ("received", 0x20004A18, 1), ("error_detail", 0x20004AA8, 8),
             ("dhcsr", 0xE000EDF0, 1), ("freeze", 0xE0042008, 1))


def audit(data):
    clock.require(image.sha(data) == FIRMWARE_SHA, "error diagnostic requires the reviewed debug ELF")
    elf = ELFFile(io.BytesIO(data))
    clock.require(elf.elfclass == 32 and elf.little_endian and elf["e_machine"] == "EM_ARM"
                  and elf["e_type"] == "ET_EXEC", "ARM ELF32 executable required")
    identity = [section for section in elf.iter_sections() if section.name == ".cortexos.identity"]
    clock.require(len(identity) == 1 and identity[0]["sh_size"] == 32,
                  "unique role11 identity required")
    clock.require(identity[0].data() == struct.pack("<8I", 0x43584944, 1, 32, 1, 11, 0, 3, 0),
                  "role11/variant0/flags3 required")
    symbols = elf.get_section_by_name(".symtab")
    clock.require(symbols is not None and elf.has_dwarf_info(), "symbols and DWARF required")
    for (label, address, count), name in zip(SPAN_SPEC[:4],
            ("APP_RX_ERRORS", "APP_RX_OVERFLOWS", "APP_RX_BYTES", "APP_RX_ERROR_DETAIL")):
        matches = [entry for entry in symbols.iter_symbols() if name in entry.name]
        clock.require(len(matches) == 1, "ambiguous error receipt symbol")
        entry = matches[0]
        clock.require(entry["st_size"] == count * 4 and entry["st_value"] == address
                      and isinstance(entry["st_shndx"], int) and entry["st_info"]["type"] == "STT_OBJECT",
                      "error receipt symbol differs")
        section = elf.get_section(entry["st_shndx"])
        clock.require(section["sh_flags"] & 7 == 3 and address % 4 == 0
                      and 0x20000000 <= address <= 0x20010000 - count * 4
                      and section["sh_addr"] <= address <= section["sh_addr"] + section["sh_size"] - count * 4,
                      "error receipt outside writable non-executable kernel RAM")
    layouts = set()
    for unit in elf.get_dwarf_info().iter_CUs():
        for die in unit.iter_DIEs():
            if die.tag == "DW_TAG_structure_type" and die.attributes.get("DW_AT_name") and die.attributes["DW_AT_name"].value == b"RxErrorCounters":
                layouts.add((legacy.layout.type_bytes(die), tuple(legacy.layout.typed_field(die, (name,)) for name in FIELDS)))
    clock.require(layouts == {(32, tuple((4 * index, 4) for index in range(8)))}, "error receipt DWARF differs")
    return dict(spans=[list(row) for row in SPAN_SPEC], fields=list(FIELDS), words_per_observation=13)


def prepare(meta_path, failure_path, root=ROOT, allow_test=False):
    root = Path(root).resolve()
    inputs = {}

    def bind(path, expected=None):
        path = Path(path).resolve()
        relative = path.relative_to(root).as_posix()
        raw = path.read_bytes()
        digest = image.sha(raw)
        clock.require(expected is None or digest == expected.upper(), "input hash mismatch: " + relative)
        clock.require(relative not in inputs or inputs[relative] == digest, "conflicting input")
        inputs[relative] = digest
        return raw

    failure = json.loads(bind(failure_path).decode("utf-8-sig"))
    clock.require(not failure.get("test_only", False) or allow_test, "test-only failure evidence cannot authorize hardware")
    clock.require(failure["schema"] == "reference-rx-error-failure-v1"
                  and failure["firmware_sha256"].upper() == FIRMWARE_SHA
                  and type(failure["smoke_exit_code"]) is int and failure["smoke_exit_code"] == 1
                  and failure["automatic_retry"] is False, "new reviewed-image failed smoke required")
    relative = Path(failure["smoke"])
    clock.require(not relative.is_absolute() and ".." not in relative.parts
                  and relative.as_posix().startswith("runs/smoke/"), "invalid failed smoke path")
    folder = root / relative
    artifact_hashes = failure["artifacts"]
    clock.require(set(artifact_hashes) == {"serial.jsonl", "image_preflight.json", "smoke_meta.json"},
                  "exact failed smoke artifacts required")
    artifacts = {name: bind(folder / name, digest) for name, digest in artifact_hashes.items()}
    events = [json.loads(line) for line in artifacts["serial.jsonl"].decode("utf-8-sig").splitlines()]
    attempts = [event["text"] for event in events if event["phase"] == "tx-attempt"]
    writes = [event["text"] for event in events if event["phase"] == "tx-written"]
    clock.require(len(attempts) == 1 and attempts == writes
                  and re.fullmatch(r"ECHO admit-[0-9a-f]{32}\r\n", writes[0]), "one completed fresh nonce without replay required")
    write_index = next(index for index, event in enumerate(events) if event["phase"] == "tx-written")
    clock.require(events[-1]["phase"] == "rx-line" and events[-1]["text"] in ("ERR line_drop\r", "ERR unknown\r")
                  and write_index < len(events) - 1, "failed admission reply required")
    preflight = json.loads(artifacts["image_preflight.json"].decode("utf-8-sig"))
    smoke = json.loads(artifacts["smoke_meta.json"].decode("utf-8-sig"))
    meta_path = Path(meta_path).resolve()
    clock.require(meta_path == Path(preflight["build_meta"]).resolve(), "receipt is not the failed image owner")
    clock.require(smoke["status"] == "incomplete" and smoke["mode"] == "protected-reference"
                  and smoke["board"] == "f411-nucleo" and smoke["reset_before_capture"] is True
                  and (preflight["status"], preflight["board"], preflight["mode"], preflight["profile"])
                      == ("receipt-and-elf-verified", "f411-nucleo", "protected-reference", "debug")
                  and preflight["firmware_sha256"].upper() == FIRMWARE_SHA,
                  "failed ordinary reference debug admission required")
    meta = json.loads(bind(meta_path, preflight["build_meta_sha256"]).decode("utf-8-sig"))
    clock.require(meta["status"] == "passed" and type(meta["exit_code"]) is int and meta["exit_code"] == 0
                  and meta["runnable"] is True and meta["flash_allowed"] is True, "passed runnable receipt required")
    clock.require((meta["board"], meta["feature"], meta["chip"], meta["target"], meta["mode"], meta["profile"])
                  == ("f411-nucleo", "board-f411-nucleo", "STM32F411RETx", "thumbv7em-none-eabihf", "protected-reference", "debug")
                  and meta["mpu_case"] is None and meta["firmware_sha256"].upper() == FIRMWARE_SHA,
                  "reviewed role11 debug receipt required")
    build = meta_path.parent
    clock.require(Path(meta["output_dir"]).resolve() == build
                  and Path(meta["snapshot"]).resolve() == build / "CortexOS.elf", "receipt must own archived ELF")
    sources = json.loads(bind(build / "source_hashes.json", preflight["source_hashes_sha256"]).decode("utf-8-sig"))
    clock.require(isinstance(sources, list) and len(sources) == 151, "complete frozen 151-input manifest required")
    seen = set()
    for row in sources:
        name = Path(row["path"])
        clock.require(not name.is_absolute() and ".." not in name.parts, "invalid source path")
        normalized = (root / name).resolve().relative_to(root).as_posix()
        clock.require(normalized not in seen, "duplicate normalized source")
        seen.add(normalized)
        bind(root / name, row["sha256"])
    data = bind(build / "CortexOS.elf", FIRMWARE_SHA)
    bind(Path(smoke["image"]), FIRMWARE_SHA)
    for name in ("scripts/lib/reference_rx_diagnostic.py", "scripts/lib/reference_diagnostic.py", "scripts/lib/app_isolation_image.py"):
        bind(root / name)
    return dict(schema=1, status="offline-error-failure-read-plan-ready", profile="debug", inputs=inputs,
                firmware_sha256=FIRMWARE_SHA, failed_nonce=writes[0].strip(), failed_reply=events[-1]["text"].strip(),
                layout=audit(data), fixture_protocol=PROTOCOL, runtime_image_attested=False,
                root_cause_proved=False, complete_goal=False, hardware_access=False)


def interpret(snapshots, plan):
    clock.require(plan["fixture_protocol"] == PROTOCOL and len(snapshots) == 2, "two error observations required")
    decoded = []
    for snapshot in snapshots:
        clock.require(set(snapshot) == {name for name, _, _ in SPAN_SPEC}, "unexpected error read fields")
        for name, _, count in SPAN_SPEC:
            clock.require(len(snapshot[name]) == count, "invalid error span count")
            for word in snapshot[name]:
                clock.uint(word)
        clock.require(snapshot["dhcsr"][0] & (1 << 17) == 0, "CPU observed halted")
        clock.require(snapshot["freeze"][0] & 0x1800 == 0, "watchdog debug freeze observed")
        detail = dict(zip(FIELDS, snapshot["error_detail"]))
        flags = lambda status: {name: bool(status & (1 << index)) for index, name in enumerate(FIELDS[1:5])}
        decoded.append(dict(counters={name: snapshot[name][0] for name in ("errors", "overflows", "received")},
                            detail=detail, first_flags=flags(detail["first_status"]), last_flags=flags(detail["last_status"])))
    return dict(status="error-receipts-observed-not-root-cause-or-runtime-acceptance", snapshots=decoded,
                detail_stable=snapshots[0]["error_detail"] == snapshots[1]["error_detail"],
                counters_stable=all(snapshots[0][name] == snapshots[1][name] for name in ("errors", "overflows", "received")),
                runtime_image_attested=False, root_cause_proved=False, isolation_verified=False,
                timing_verified=False, complete_goal=False,
                limitation="Non-atomic live reads; no proof of wire bytes, error latency, same reset epoch or attribution to the failed nonce; error bookkeeping changes that path")


class FixedReader(clock.ReadOnlyTcl):
    def __init__(self, connection, plan):
        clock.require(plan["fixture_protocol"] == PROTOCOL and plan["layout"]["spans"] == [list(row) for row in SPAN_SPEC],
                      "fixed error diagnostic spans changed")
        super().__init__(connection)
        self.request = "concat " + " ".join(f"[read_memory 0x{at:08x} 32 {count}]" for _, at, count in SPAN_SPEC)

    def _exchange(self, command):
        clock.require(command == self.request, "only the fixed error read is permitted")
        return super()._exchange(command)

    def snapshot(self):
        try:
            words = clock.parse_values(self._exchange(self.request))
            clock.require(len(words) == 13, "exactly 13 error diagnostic words required")
            result, offset = {}, 0
            for name, _, count in SPAN_SPEC:
                result[name] = words[offset:offset + count]
                offset += count
            return result
        except (OSError, ValueError):
            self.failed = True
            raise


class Backend(legacy.Backend):
    def prepare_plan(self):
        return prepare(self.args.build_meta, self.args.failure_evidence)

    def make_reader(self, connection):
        return FixedReader(connection, self.plan)

    def capture(self, reader, emit, diagnostic):
        clock.require(diagnostic is True, "explicit error diagnostic sequence required")
        snapshots = []
        for index in range(2):
            before = time.perf_counter_ns()
            try:
                snapshot = reader.snapshot()
            except Exception:
                emit(dict(index=index, before_ns=before, after_ns=time.perf_counter_ns(), raw_hex=reader.last_raw.hex(), failed=True))
                raise
            emit(dict(index=index, before_ns=before, after_ns=time.perf_counter_ns(),
                      raw_hex=reader.last_raw.hex(), words=snapshot, failed=False))
            snapshots.append(snapshot)
            interpret([snapshot, snapshot], self.plan)
        return "reference-rx-errors.json", interpret(snapshots, self.plan)
