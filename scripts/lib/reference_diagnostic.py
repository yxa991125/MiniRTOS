"""Fixed read-only role11 failure diagnostic behind run_mpu_hil.ps1, not acceptance."""
import argparse
from datetime import datetime, timezone
import io
import json
from pathlib import Path
import re
import struct
import time
from uuid import uuid4

from elftools.elf.elffile import ELFFile
import app_isolation_image as layout
import timing_calibration as clock
import timing_calibration_image as image
import timing_hil as common

ROOT = common.ROOT
FAILURE_SHA = "FDFFF8F6BFFB95F6F3B321DE03D040FEF2126A371D6CDD568AC5ABAC4F0F4F27"
FIRMWARE_SHA = "7482515B6925229E30EB7347E38B263C25A83839B030F89742FB4A76C6E244AD"
SPAN_SPEC = (("errors", 0x20004880, 1), ("overflows", 0x20004890, 1),
             ("received", 0x20004810, 1), ("header", 0x20018000, 2),
             ("line", 0x20018208, 48), ("incoming", 0x200182C8, 50),
             ("dhcsr", 0xE000EDF0, 1), ("freeze", 0xE0042008, 1))


def json_at(path):
    return json.loads(Path(path).read_text(encoding="utf-8-sig"))


def audit(data):
    clock.require(image.sha(data) == FIRMWARE_SHA, "diagnostic is bound to the failed debug ELF")
    elf = ELFFile(io.BytesIO(data))
    clock.require(elf.elfclass == 32 and elf.little_endian and elf["e_machine"] == "EM_ARM"
                  and elf["e_type"] == "ET_EXEC", "ARM ELF32 executable required")
    identities = [s for s in elf.iter_sections() if s.name == ".cortexos.identity"]
    clock.require(len(identities) == 1, "unique role11 identity required")
    identity = identities[0]
    clock.require(identity["sh_size"] == 32 and identity["sh_type"] == "SHT_PROGBITS"
                  and identity["sh_addralign"] == 4 and identity["sh_addr"] % 4 == 0
                  and identity["sh_flags"] in (2, 0x200002), "malformed role11 identity")
    clock.require(layout.bytes_at(elf, identity["sh_addr"], 32) ==
                  struct.pack("<8I", 0x43584944, 1, 32, 1, 11, 0, 3, 0), "role11/variant0/flags3 required")
    symbols = elf.get_section_by_name(".symtab")
    clock.require(symbols is not None and elf.has_dwarf_info(), "symbols and DWARF required")
    for label, symbol_name in (("errors", "APP_RX_ERRORS"), ("overflows", "APP_RX_OVERFLOWS"),
                               ("received", "APP_RX_BYTES")):
        matches = [s for s in symbols.iter_symbols() if symbol_name in s.name]
        clock.require(len(matches) == 1, "ambiguous UART counter")
        symbol = matches[0]
        at = next(at for name, at, _ in SPAN_SPEC if name == label)
        clock.require(symbol["st_size"] == 4 and symbol["st_value"] == at
                      and isinstance(symbol["st_shndx"], int)
                      and symbol["st_info"]["type"] == "STT_OBJECT", "UART counter binding differs")
        section = elf.get_section(symbol["st_shndx"])
        clock.require(section["sh_flags"] & 7 == 3 and 0x20000000 <= at <= 0x20010000 - 4
                      and section["sh_addr"] <= at <= section["sh_addr"] + section["sh_size"] - 4,
                      "counter outside writable non-executable kernel RAM")
    private, bootstrap = set(), set()
    for unit in elf.get_dwarf_info().iter_CUs():
        for die in unit.iter_DIEs():
            if die.tag != "DW_TAG_structure_type" or "DW_AT_name" not in die.attributes:
                continue
            name = die.attributes["DW_AT_name"].value.decode()
            if name == "CommandPrivate":
                private.add((layout.type_bytes(die), layout.typed_field(die, ("line",)),
                             layout.typed_field(die, ("incoming",))))
            elif name.startswith("Bootstrap<") and "CommandPrivate" in name:
                members = [m for m in die.iter_children() if m.tag == "DW_TAG_member"
                           and m.attributes.get("DW_AT_name") and m.attributes["DW_AT_name"].value == b"state"]
                clock.require(len(members) == 1, "unique bootstrap state field required")
                member = members[0]
                pointer = member.get_DIE_from_attribute("DW_AT_type")
                clock.require(pointer.tag == "DW_TAG_pointer_type" and unit["address_size"] == 4,
                              "32-bit bootstrap state pointer required")
                pointee = pointer.get_DIE_from_attribute("DW_AT_type")
                clock.require(pointee.attributes["DW_AT_name"].value == b"CommandPrivate",
                              "bootstrap state must point to CommandPrivate")
                bootstrap.add((layout.type_bytes(die), (member.attributes["DW_AT_data_member_location"].value, 4)))
    clock.require(private == {(908, (512, 192), (704, 200))}, "command private DWARF differs")
    clock.require(bootstrap == {(8, (4, 4))}, "bootstrap state pointer DWARF differs")
    return dict(identity_address=identity["sh_addr"], private_bytes=908, state_address=0x20018008,
                state_pointer_offset=4, spans=[list(row) for row in SPAN_SPEC])


def prepare(meta_path, failure_path, root=ROOT):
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

    failure = json.loads(bind(failure_path, FAILURE_SHA).decode("utf-8-sig"))
    stopped = failure["stopped"]
    clock.require(failure["report"] == 166 and stopped["failed_stage"] == "debug-smoke"
                  and stopped["exit_code"] == 1 and stopped["admission_writes_completed"] == 1
                  and stopped["basic_commands_written"] == 0 and stopped["automatic_retry"] is False,
                  "sealed failed admission required")
    failed_dir = root / stopped["failed_smoke"]
    serial_path = failed_dir / "serial.jsonl"
    rows = [json.loads(s) for s in bind(serial_path, failure["artifacts"][serial_path.relative_to(root).as_posix()])
            .decode("utf-8-sig").splitlines()]
    writes = [r["text"] for r in rows if r["phase"] == "tx-written"]
    clock.require(writes == [stopped["admission_command"]] and
                  re.fullmatch(r"ECHO admit-[0-9a-f]{32}\r\n", writes[0]) and
                  rows[-1]["text"] == "ERR unknown\r", "failed nonce/reply binding differs")
    failed_image = json.loads(bind(failed_dir / "image_preflight.json",
        failure["artifacts"][(failed_dir / "image_preflight.json").relative_to(root).as_posix()]).decode("utf-8-sig"))
    meta_path = Path(meta_path).resolve()
    clock.require(meta_path == Path(failed_image["build_meta"]).resolve(), "receipt is not the failed image owner")
    meta = json.loads(bind(meta_path, failed_image["build_meta_sha256"]).decode("utf-8-sig"))
    clock.require(meta["status"] == "passed" and type(meta["exit_code"]) is int and meta["exit_code"] == 0
                  and meta["runnable"] is True and meta["flash_allowed"] is True,
                  "passed runnable formal receipt required")
    clock.require((meta["board"], meta["feature"], meta["chip"], meta["target"], meta["mode"], meta["profile"])
                  == ("f411-nucleo", "board-f411-nucleo", "STM32F411RETx", "thumbv7em-none-eabihf",
                      "protected-reference", "debug") and meta["mpu_case"] is None,
                  "failed role11 debug receipt required")
    folder = meta_path.parent
    clock.require(Path(meta["output_dir"]).resolve() == folder and
                  Path(meta["snapshot"]).resolve() == folder / "CortexOS.elf", "receipt must own archived ELF")
    sources = json.loads(bind(folder / "source_hashes.json", failed_image["source_hashes_sha256"]).decode("utf-8-sig"))
    clock.require(isinstance(sources, list) and len(sources) == 149, "complete frozen production manifest required")
    seen = set()
    for row in sources:
        name = row["path"]
        clock.require(isinstance(name, str) and not Path(name).is_absolute() and ".." not in Path(name).parts,
                      "invalid source path")
        path = (root / name).resolve()
        normalized = path.relative_to(root).as_posix()
        clock.require(normalized not in seen, "duplicate normalized source")
        seen.add(normalized)
        bind(path, row["sha256"])
    data = bind(folder / "CortexOS.elf", FIRMWARE_SHA)
    clock.require(meta["firmware_sha256"].upper() == FIRMWARE_SHA, "receipt ELF hash differs")
    for name in ("scripts/lib/reference_diagnostic.py", "scripts/lib/app_isolation_image.py"):
        bind(root / name)
    return dict(schema=1, status="offline-failure-read-plan-ready", profile="debug", inputs=inputs,
                firmware_sha256=FIRMWARE_SHA, failed_nonce=writes[0].strip(), layout=audit(data),
                fixture_protocol="reference-failure-read-v1", runtime_image_attested=False,
                root_cause_proved=False, complete_goal=False, hardware_access=False)


def read_command(plan):
    clock.require(plan["layout"]["spans"] == [list(row) for row in SPAN_SPEC], "fixed diagnostic spans changed")
    return "concat " + " ".join(f"[read_memory 0x{at:08x} 32 {count}]" for _, at, count in SPAN_SPEC)


class FixedReader(clock.ReadOnlyTcl):
    def __init__(self, connection, plan):
        super().__init__(connection)
        self.request = read_command(plan)

    def _exchange(self, command):
        clock.require(command == self.request, "only the fixed failure read is permitted")
        return super()._exchange(command)

    def snapshot(self):
        try:
            words = clock.parse_values(self._exchange(self.request))
            clock.require(len(words) == sum(n for _, _, n in SPAN_SPEC), "incomplete/extra diagnostic words")
            result, offset = {}, 0
            for name, _, count in SPAN_SPEC:
                result[name] = words[offset:offset + count]
                offset += count
            return result
        except (OSError, ValueError):
            self.failed = True
            raise


def interpret(snapshots, plan):
    clock.require(len(snapshots) == 2, "two complete observations required")
    decoded = []
    for snapshot in snapshots:
        clock.require(set(snapshot) == {name for name, _, _ in SPAN_SPEC}, "unexpected read fields")
        for name, _, count in SPAN_SPEC:
            clock.require(len(snapshot[name]) == count, "invalid span count")
            for word in snapshot[name]:
                clock.uint(word)
        clock.require(snapshot["header"][1] == 0x20018008, "bootstrap pointer differs; no follow-up pointer read")
        clock.require(snapshot["dhcsr"][0] & (1 << 17) == 0, "CPU observed halted")
        clock.require(snapshot["freeze"][0] & 0x1800 == 0, "watchdog debug freeze observed")
        incoming = struct.pack("<50I", *snapshot["incoming"])
        tag, length = struct.unpack_from("<2I", incoming)
        line = struct.pack("<48I", *snapshot["line"])
        valid = tag == 0 and 0 < length <= 192
        decoded.append(dict(counters={k: snapshot[k][0] for k in ("errors", "overflows", "received")},
                            incoming_tag=tag, incoming_length=length, incoming_header_valid=valid,
                            incoming_hex=incoming.hex(), line_hex=line.hex(),
                            payload_hex=incoming[8:8 + length].hex() if valid else None,
                            copied_line_matches=valid and line[:length] == incoming[8:8 + length],
                            failed_nonce_matches=valid and incoming[8:8 + length] == plan["failed_nonce"].encode()))
    return dict(status="fixed-memory-observed-not-root-cause-or-runtime-acceptance", snapshots=decoded,
                buffers_stable=all(snapshots[0][k] == snapshots[1][k] for k in ("header", "line", "incoming")),
                runtime_image_attested=False, root_cause_proved=False, isolation_verified=False,
                timing_verified=False, resource_budget_verified=False, complete_goal=False,
                limitation="Live sequential reads are non-atomic; no proof of wire bytes or same reset epoch")


class Backend(common.Backend):
    def prepare_plan(self):
        return prepare(self.args.build_meta, self.args.failure_evidence)

    def flash(self):
        raise clock.Refusal("reference diagnostic cannot flash")

    def readback(self):
        raise clock.Refusal("reference diagnostic cannot halt for Flash readback")

    def reset(self):
        raise clock.Refusal("reference diagnostic cannot reset")

    def make_reader(self, connection):
        return FixedReader(connection, self.plan)

    def capture(self, reader, emit, diagnostic):
        clock.require(diagnostic is True, "explicit diagnostic sequence required")
        snapshots = []
        for index in range(2):
            before = time.perf_counter_ns()
            try:
                snapshot = reader.snapshot()
            except Exception:
                emit(dict(index=index, before_ns=before, after_ns=time.perf_counter_ns(),
                          raw_hex=reader.last_raw.hex(), failed=True))
                raise
            emit(dict(index=index, before_ns=before, after_ns=time.perf_counter_ns(),
                      raw_hex=reader.last_raw.hex(), words=snapshot, failed=False))
            snapshots.append(snapshot)
            # Reject the first malformed/precondition sample before another device request.
            interpret([snapshot, snapshot], self.plan)
        return "reference-diagnostic.json", interpret(snapshots, self.plan)

    def observe(self, diagnostic=False):
        result = super().observe(diagnostic)
        self.board_state = "reference-debug-read-only-observed-final-runtime-not-attested"
        return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("build-meta", "openocd", "openocd-scripts", "probe-rs", "powershell"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--failure-evidence", type=Path)
    for name in ("probe", "port"):
        parser.add_argument("--" + name, required=True)
    parser.add_argument("--confirmed-f411", action="store_true")
    parser.add_argument("--motion-disconnected", action="store_true")
    parser.add_argument("--rx-errors", action="store_true")
    parser.add_argument("--rx-latency", action="store_true")
    args = parser.parse_args()
    if args.rx_latency and (args.rx_errors or args.failure_evidence) or not args.rx_latency and not args.failure_evidence:
        parser.error("rx-latency is exclusive; other reference modes require failure-evidence")
    run = ROOT / "runs/mpu-reference-diagnostic" / (datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid4().hex[:6])
    run.mkdir(parents=True)
    if args.rx_latency:
        import reference_latency_diagnostic as latency
        backend = latency.Backend(args, run)
    elif args.rx_errors:
        import reference_rx_diagnostic as rx_errors
        import reference_burst_rx_diagnostic as burst_errors
        if burst_errors.selected(args.failure_evidence):
            rx_errors = burst_errors
        backend = rx_errors.Backend(args, run)
    else:
        backend = Backend(args, run)
    result = dict(status="incomplete", protocol="reference-rx-latency-read-v1" if args.rx_latency else "reference-rx-errors-read-v1" if args.rx_errors else "reference-failure-read-v1", runtime_image_attested=False,
                  root_cause_proved=False, isolation_verified=False, timing_verified=False, complete_goal=False)
    code = 1
    try:
        result["observation"] = common.sequence(backend, args.confirmed_f411, args.motion_disconnected, diagnostic=True)
        result["status"] = "diagnostic-captured-not-acceptance"
        code = 0
    except Exception as error:
        result.update(status="failed", error=str(error))
    finally:
        result.update(hardware_access=backend.hardware_access, board_state=backend.board_state,
                      process_tree_unknown=backend.process_tree_unknown,
                      finished_utc=datetime.now(timezone.utc).isoformat())
        common.write_json(run / "result.json", result)
        print("Artifacts:", run)
    return code


if __name__ == "__main__":
    raise SystemExit(main())
