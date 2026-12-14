"""Common F411 observation, image verification and process lifecycle."""
from datetime import datetime, timezone
import io
import json
from pathlib import Path
import re
import socket
import struct
import subprocess
import sys
import time
from uuid import uuid4

from elftools.elf.elffile import ELFFile
import hil_observation as clock
import hil_digest as image
import hil_reset as probe_fixture

ROOT = Path(__file__).resolve().parents[2]
CONFIG_HASHES = {
    "interface/stlink.cfg": "B082525A7E5E6828D6B052BE4A587E6A9AF47C5A97836AA3D816577686DBBEEA",
    "target/stm32f4x.cfg": "ABAF2F78E389E1C17C73A4E32187B846130FACF54E6CCBEE2E08140A99279539",
    "target/swj-dp.tcl": "AAD132008735BBAFEA3D18A304632C638F0FB99BFC19530C9F577EDA2B10410A",
    "mem_helper.tcl": "01794A37E9A8BDC20E2304EE64E9D70549C0872F5F6C40FA032A165BCBBA1FD2",
}
OPENOCD_HASH = "8E0EFE3B28FBFC20D0148A1FDB007838A097B19D208FBC3065EEA0B2700DD17F"


def write_json(path, value):
    with path.open("x", encoding="utf-8") as stream:
        json.dump(value, stream, indent=2)
        stream.write("\n")


def endpoint(probe, port, probe_text, devices):
    match = re.fullmatch(r"0483:(374[bB]):([0-9a-fA-F]{24})", probe)
    clock.require(match is not None and re.fullmatch(r"COM[1-9][0-9]*", port), "explicit ST-Link V2-1 and COM port required")
    rows = re.findall(r"(?m)^\[\d+\]:[^\r\n]*", probe_text)
    clock.require(len(rows) == 1 and re.search(r"(?i)(?<![0-9a-f:])" + re.escape(probe) + r"(?![0-9a-f:])", rows[0]),
                  "exactly one matching current probe required")
    if isinstance(devices, dict):
        devices = [devices]
    clock.require(isinstance(devices, list), "invalid PnP inventory")
    matches = [d for d in devices if re.search(r"\(" + re.escape(port) + r"\)$", d["friendly_name"])]
    expected = "USB\\VID_0483&PID_374B\\" + match[2]
    clock.require(len(matches) == 1 and matches[0]["status"] == "OK"
                  and matches[0]["parent"].upper() == expected.upper(), "serial port is not the selected probe child")
    return matches[0]


def flash_geometry(data):
    elf = ELFFile(io.BytesIO(data))
    loads = []
    for segment in elf.iter_segments():
        if segment["p_type"] != "PT_LOAD" or segment["p_filesz"] == 0:
            continue
        start, size = segment["p_paddr"], segment["p_filesz"]
        clock.require(0x08000000 <= start < start + size <= 0x08080000
                      and segment["p_memsz"] >= size, "file-backed load outside F411 Flash")
        loads.append((start, segment.data()))
    loads.sort()
    clock.require(loads and loads[0][0] == 0x08000000, "missing Flash vectors")
    clock.require(all(a + len(x) <= b for (a, x), (b, _) in zip(loads, loads[1:])), "overlapping Flash loads")
    span = loads[-1][0] + len(loads[-1][1]) - 0x08000000
    clock.require(span % 4 == 0, "unaligned Flash span")
    return span, loads


def observer_config(probe, port=None):
    clock.require(re.fullmatch(r"0483:374[bB]:[0-9a-fA-F]{24}", probe), "invalid probe selector")
    clock.require(port is None or type(port) is int and 1024 <= port <= 65535, "invalid Tcl port")
    return "\n".join([
        "source [find interface/stlink.cfg]", "transport select hla_swd",
        "adapter serial " + probe.rsplit(":", 1)[1], "set WORKAREASIZE 0",
        "source [find target/stm32f4x.cfg]",
        "stm32f4x.cpu configure -event examine-end {}",
        "stm32f4x.cpu configure -event reset-init {}",
        "stm32f4x.cpu configure -event reset-start {}",
        "adapter speed 1800", "reset_config none", "bindto 127.0.0.1",
        "gdb_port disabled", "telnet_port disabled", "tcl_port " + (str(port) if port else "disabled"),
        "init", "",
    ])


def readback_config(probe, span):
    clock.require(type(span) is int and 0 < span <= 512 * 1024 and span % 4 == 0, "invalid Flash read span")
    return observer_config(probe) + f"""
set prior [lindex [read_memory 0xE0042008 32 1] 0]
echo [format "DEBUG_FREEZE_ORIGINAL=%08X" $prior]
if {{$prior != 0}} {{ error "Unexpected preexisting debug freeze" }}
set result [catch {{
    mww 0xE0042008 0x1800
    halt
    wait_halt 1000
    for {{set address 0x08000000}} {{$address < {0x08000000 + span}}} {{incr address 256}} {{
        set count [expr {{({0x08000000 + span} - $address) / 4}}]
        if {{$count > 64}} {{ set count 64 }}
        set words [read_memory $address 32 $count]
        if {{[llength $words] != $count}} {{ error "Incomplete Flash read" }}
        echo [format "FLASH_CHUNK_%08X=%s" $address $words]
    }}
    echo "FLASH_WORD_READ_COMPLETE"
}} failure]
mww 0xE0042008 $prior
set restored [lindex [read_memory 0xE0042008 32 1] 0]
echo [format "DEBUG_FREEZE_RESTORED=%08X" $restored]
resume
if {{$restored != $prior}} {{ error "Debug freeze restore mismatch" }}
echo "DEBUG_FREEZE_RESTORED_AND_RESUMED"
if {{$result}} {{ error $failure }}
shutdown
"""


def compare_readback(text, data):
    span, loads = flash_geometry(data)
    clock.require(text.count("FLASH_WORD_READ_COMPLETE") == 1
                  and text.count("DEBUG_FREEZE_ORIGINAL=00000000") == 1
                  and text.count("DEBUG_FREEZE_RESTORED=00000000") == 1
                  and text.count("DEBUG_FREEZE_RESTORED_AND_RESUMED") == 1
                  and not re.search(r"(?im)^Error:", text), "incomplete/error Flash observation or restore")
    raw, position = bytearray(), 0x08000000
    for address, values in re.findall(r"(?m)^FLASH_CHUNK_([0-9A-F]{8})=([^\r\n]+)", text):
        clock.require(int(address, 16) == position, "missing/reordered/duplicate Flash chunk")
        tokens = values.split()
        expected = min(64, (0x08000000 + span - position) // 4)
        clock.require(expected > 0 and len(tokens) == expected, "invalid Flash chunk length")
        for token in tokens:
            clock.require(re.fullmatch(r"0x[0-9a-fA-F]{1,8}|0|[1-9][0-9]*", token), "invalid Flash word")
            raw.extend(struct.pack("<I", clock.uint(int(token, 16 if token.startswith("0x") else 10))))
        position += 4 * expected
    clock.require(len(raw) == span, "truncated Flash transcript")
    for address, expected in loads:
        offset = address - 0x08000000
        clock.require(raw[offset:offset + len(expected)] == expected, "Flash load byte mismatch")
    return bytes(raw), {"status": "all-file-backed-PT_LOAD-bytes-match", "elf_sha256": image.sha(data),
                        "readback_sha256": image.sha(raw), "readback_bytes": span,
                        "compared_bytes": sum(len(v) for _, v in loads), "runtime_image_attested": False}


def sequence(backend, confirmed_f411, motion_disconnected, diagnostic=False):
    clock.require(confirmed_f411 is True and motion_disconnected is True, "current safety confirmation required")
    backend.preflight()
    backend.identify()
    if diagnostic:
        return backend.observe(diagnostic=True)
    backend.flash()
    backend.readback()
    backend.reset()
    return backend.observe()


class Backend:
    def __init__(self, args, run):
        self.args, self.run = args, run
        self.hardware_access = False
        self.board_state = "untouched"
        self.plan = None
        self.pins = {}
        self.process_tree_unknown = False
        self.root = ROOT

    def invoke(self, name, arguments, timeout):
        clock.require(not self.process_tree_unknown, "previous process tree is unverified; no further device commands")
        for path, digest in self.pins.items():
            clock.require(image.sha(Path(path).read_bytes()) == digest, "input/tool changed before stage")
        write_json(self.run / (name + ".command.json"), {"arguments": [str(v) for v in arguments],
                   "timeout_seconds": timeout, "started_utc": datetime.now(timezone.utc).isoformat()})
        process, timed_out, error, cleanup_error = None, False, None, None
        out_path, err_path = self.run / (name + ".stdout.log"), self.run / (name + ".stderr.log")
        # Direct files preserve partial output even if start/termination fails;
        # inherited pipes cannot hold communicate() open after the parent exits.
        with out_path.open("xb") as out, err_path.open("xb") as err:
            try:
                process = subprocess.Popen([str(v) for v in arguments], cwd=ROOT, stdout=out,
                                           stderr=err, creationflags=subprocess.CREATE_NO_WINDOW)
                try:
                    process.wait(timeout=timeout)
                except subprocess.TimeoutExpired:
                    timed_out = True
                    if process.poll() is None:
                        try:
                            killed = subprocess.run(["taskkill", "/PID", str(process.pid), "/T", "/F"],
                                      capture_output=True, timeout=10, creationflags=subprocess.CREATE_NO_WINDOW)
                            (self.run / (name + ".taskkill.stdout.log")).write_bytes(killed.stdout)
                            (self.run / (name + ".taskkill.stderr.log")).write_bytes(killed.stderr)
                            self.process_tree_unknown = killed.returncode != 0
                            if self.process_tree_unknown:
                                cleanup_error = "taskkill exit " + str(killed.returncode)
                        except (OSError, subprocess.SubprocessError) as failure:
                            cleanup_error = str(failure)
                            self.process_tree_unknown = True
                            (self.run / (name + ".taskkill.stdout.log")).write_bytes(getattr(failure, "output", None) or b"")
                            (self.run / (name + ".taskkill.stderr.log")).write_bytes(getattr(failure, "stderr", None) or b"")
                    else:
                        self.process_tree_unknown = True
            except (OSError, subprocess.SubprocessError) as failure:
                error = str(failure)
            finally:
                if process is not None and process.poll() is None:
                    if error is not None:
                        self.process_tree_unknown = True
                    try:
                        process.kill()
                        process.wait(timeout=10)
                    except (OSError, subprocess.SubprocessError) as failure:
                        cleanup_error = str(failure)
                        self.process_tree_unknown = True
                parent_live = process is not None and process.poll() is None
                write_json(self.run / (name + ".result.json"), {
                    "started": process is not None, "pid": process.pid if process is not None else None,
                    "exit_code": process.returncode if process is not None else None, "parent_live": parent_live,
                    "timed_out": timed_out, "error": error, "cleanup_error": cleanup_error,
                    "process_tree_unknown": self.process_tree_unknown,
                    "finished_utc": datetime.now(timezone.utc).isoformat()})
        clock.require(error is None and not timed_out and process is not None
                      and process.returncode == 0 and not parent_live and not self.process_tree_unknown,
                      "stage failed: " + name)
        return out_path.read_text(encoding="utf-8-sig", errors="replace"), err_path.read_text(encoding="utf-8-sig", errors="replace")

    def make_reader(self, connection):
        return clock.ReadOnlyTcl(connection)

    def preflight(self):
        write_json(self.run / "host-clock.json", {**clock.host_clock(), "python": sys.version,
                   "executable_sha256": image.sha(Path(sys.executable).read_bytes())})
        self.plan = self.prepare_plan()
        boards = json.loads((ROOT / "scripts/config/board_profiles.json").read_text(encoding="utf-8-sig"))["boards"]
        self.board = next(b for b in boards if b["name"] == "f411-nucleo")
        clock.require(self.board["chip"] == "STM32F411RETx" and self.board["probe_protocol"] == "swd"
                      and self.board["supports"]["protected_reference"] is True, "unsupported board profile")
        clock.require(re.fullmatch(r"0483:374[bB]:[0-9a-fA-F]{24}", self.args.probe)
                      and re.fullmatch(r"COM[1-9][0-9]*", self.args.port), "explicit matching endpoint selectors required")
        clock.require(image.sha(self.args.openocd.read_bytes()) == OPENOCD_HASH, "unreviewed OpenOCD binary")
        files = [Path(__file__), ROOT / "scripts/lib/hil_observation.py", ROOT / "scripts/lib/hil_digest.py",
                 ROOT / "scripts/lib/hil_reset.py",
                 ROOT / "scripts/lib/windows_serial.py",
                 ROOT / "scripts/test/run_mpu_hil.ps1", ROOT / "scripts/build/flash_board.ps1",
                 ROOT / "scripts/lib/board_profiles.ps1", ROOT / "scripts/lib/firmware_identity.ps1",
                 ROOT / "scripts/config/board_profiles.json"]
        for module in tuple(sys.modules.values()):
            source = getattr(module, "__file__", None)
            if source:
                path = Path(source).resolve()
                if path.is_relative_to(ROOT / "scripts") and path.suffix == ".py":
                    files.append(path)
        for relative, digest in self.plan["inputs"].items():
            path = ROOT / relative
            clock.require(image.sha(path.read_bytes()) == digest, "source changed during preparation")
            files.append(path)
        for path in set(files):
            data = path.read_bytes()
            relative = path.resolve().relative_to(ROOT).as_posix()
            target = self.run / "inputs" / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
            self.pins[str(path.resolve())] = image.sha(data)
        for relative, digest in CONFIG_HASHES.items():
            path = self.args.openocd_scripts / relative
            clock.require(image.sha(path.read_bytes()) == digest, "unreviewed OpenOCD configuration")
            target = self.run / "openocd-config" / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(path.read_bytes())
            self.pins[str(path.resolve())] = digest
        for path in (self.args.openocd, self.args.probe_rs, self.args.powershell):
            self.pins[str(path.resolve())] = image.sha(path.read_bytes())
        write_json(self.run / "plan.json", self.plan)
        source_image = self.args.build_meta.resolve().parent / "CortexOS.elf"
        self.data = source_image.read_bytes()
        self.elf = self.run / "CortexOS.elf"
        self.elf.write_bytes(self.data)
        clock.require(image.sha(self.data) == self.plan["firmware_sha256"], "image changed while preparing")
        self.pins[str(self.elf.resolve())] = image.sha(self.data)
        write_json(self.run / "inputs.json", self.pins)

    def identify(self):
        self.hardware_access = True
        probe_text, _ = self.invoke("probe-list", [self.args.probe_rs, "list"], 15)
        inventory, _ = self.invoke("serial-inventory", [sys.executable, ROOT / "scripts/lib/windows_serial.py",
                                   "--probe", self.args.probe, "--port", self.args.port], 20)
        device = endpoint(self.args.probe, self.args.port, probe_text, json.loads(inventory))
        write_json(self.run / "endpoints.json", {"observed_utc": datetime.now(timezone.utc).isoformat(),
                   "probe": self.args.probe, "port": self.args.port, "serial_opened": False, "device": device})

    def flash(self):
        self.board_state = "flash-attempted-state-unverified"
        self.invoke("flash", [self.args.powershell, "-NoProfile", "-ExecutionPolicy", "Bypass", "-File",
                    ROOT / "scripts/build/flash_board.ps1", "-Board", self.board["name"], "-Image", self.elf,
                    "-Probe", self.args.probe, "-Speed", "1800", "-ResetAfter"], 180)
        self.board_state = "measurement-image-flashed-not-yet-read-back"

    def readback(self):
        return self.readback_image(self.data, "")

    def readback_image(self, data, prefix):
        clock.require(prefix in ("", "normal-"), "fixed readback stage required")
        span, _ = flash_geometry(data)
        script = self.run / (prefix + "readback.tcl")
        script.write_text(readback_config(self.args.probe, span), encoding="ascii")
        self.pins[str(script.resolve())] = image.sha(script.read_bytes())
        self.board_state = "readback-started-restore-not-yet-confirmed"
        try:
            out, err = self.invoke(prefix + "flash-readback", [self.args.openocd, "-s", self.args.openocd_scripts, "-f", script], 120)
            raw, comparison = compare_readback(out + "\n" + err, data)
        except Exception:
            self.board_state = "readback-failed-debug-state-unknown-see-raw-logs"
            text = "\n".join(p.read_text(encoding="utf-8", errors="replace")
                             for p in (self.run / (prefix + "flash-readback.stdout.log"), self.run / (prefix + "flash-readback.stderr.log")) if p.exists())
            if "DEBUG_FREEZE_RESTORED_AND_RESUMED" in text:
                self.board_state = "readback-failed-restore-reported-no-acceptance"
            elif text.count("DEBUG_FREEZE_ORIGINAL=00000000") == 1 and not self.process_tree_unknown:
                # Cleanup is not a measurement retry; the sequence still fails.
                cleanup = self.run / (prefix + "readback-cleanup.tcl")
                cleanup.write_text(observer_config(self.args.probe) + "mww 0xE0042008 0\n"
                                   "set restored [lindex [read_memory 0xE0042008 32 1] 0]\n"
                                   "resume\nif {$restored != 0} { error {Freeze cleanup failed} }\n"
                                   "echo TIMING_FAILURE_FREEZE_CLEANED_AND_RESUMED\nshutdown\n", encoding="ascii")
                self.pins[str(cleanup.resolve())] = image.sha(cleanup.read_bytes())
                try:
                    a, b = self.invoke(prefix + "readback-cleanup", [self.args.openocd, "-s", self.args.openocd_scripts, "-f", cleanup], 15)
                    if "TIMING_FAILURE_FREEZE_CLEANED_AND_RESUMED" in a + b:
                        self.board_state = "failed-readback-cleaned-no-measurement-started"
                except Exception as error:
                    write_json(self.run / (prefix + "cleanup-error.json"), {"error": str(error), "board_state": self.board_state})
            raise
        (self.run / (prefix + "flash-readback.bin")).write_bytes(raw)
        write_json(self.run / (prefix + "flash-comparison.json"), comparison)
        self.board_state = "readback-matched-freeze-restored-resumed-new-epoch-required"

    def reset(self):
        self.invoke("new-epoch-reset", [self.args.probe_rs, "reset", "--chip", self.board["chip"],
                    "--protocol", self.board["probe_protocol"], "--probe", self.args.probe, "--speed", "1800"], 30)
        self.board_state = "new-reset-issued-runtime-unverified"

    def observer_script(self, port):
        return observer_config(self.args.probe, port)

    def observe(self, diagnostic=False):
        # Both attach and the full Flash halt/read/restore are outside samples.
        with socket.socket() as reservation:
            reservation.bind(("127.0.0.1", 0))
            port = reservation.getsockname()[1]
        token = "TIMING_OBSERVER_READY_" + uuid4().hex
        script = self.run / "observer.tcl"
        script.write_text(self.observer_script(port) + "echo " + token + "\n", encoding="ascii")
        self.pins[str(script.resolve())] = image.sha(script.read_bytes())
        arguments = [str(self.args.openocd), "-s", str(self.args.openocd_scripts), "-f", str(script)]
        write_json(self.run / "observer.command.json", {"arguments": arguments, "startup_seconds": 10})
        self.board_state = "observer-attaching-runtime-unverified"
        process = None
        with (self.run / "observer.stdout.log").open("xb") as out, (self.run / "observer.stderr.log").open("xb") as err:
            try:
                for path, digest in self.pins.items():
                    clock.require(image.sha(Path(path).read_bytes()) == digest, "input/tool changed before observation")
                process = subprocess.Popen(arguments, cwd=ROOT, stdout=out, stderr=err,
                                           creationflags=subprocess.CREATE_NO_WINDOW)
                deadline = time.monotonic() + 10
                connection = None
                while time.monotonic() < deadline:
                    clock.require(process.poll() is None, "observer process exited before capture")
                    text = (self.run / "observer.stderr.log").read_text(encoding="utf-8", errors="replace")
                    text += (self.run / "observer.stdout.log").read_text(encoding="utf-8", errors="replace")
                    if token in text:
                        connection = socket.create_connection(("127.0.0.1", port), timeout=1)
                        break
                    time.sleep(0.05)
                clock.require(connection is not None, "observer startup timeout")
                self.board_state = "capture-started-final-runtime-state-not-attested"
                with connection, (self.run / "observations.jsonl").open("x", encoding="utf-8") as journal:
                    def emit(event):
                        journal.write(json.dumps(event) + "\n")
                        journal.flush()
                    filename, result = self.capture(self.make_reader(connection), emit, diagnostic)
                clock.require(process.poll() is None, "observer exited during capture")
                write_json(self.run / filename, result)
                self.board_state = ("read-latency-diagnostic-no-runtime-attestation" if diagnostic
                                    else "counter-rate-observed-no-final-runtime-attestation")
                return result
            finally:
                if process is not None:
                    if process.poll() is None:
                        process.terminate()
                    try:
                        process.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        process.wait(timeout=5)
                    write_json(self.run / "observer.result.json", {"exit_code": process.returncode,
                               "owned_process_stopped": True, "termination_outside_samples": True})
