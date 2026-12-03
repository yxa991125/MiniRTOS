"""Backend for run_mpu_hil.ps1 -TimingCalibration; no implicit device selection."""
import argparse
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
import timing_calibration as clock
import timing_calibration_image as image
import timing_endpoints as endpoints
import timing_probe as probe_fixture
import timing_reference as reference_fixture
import timing_reference_capture as reference_capture
import timing_boundary as boundary
import timing_metrics as metrics
import timing_metrics_image as metrics_image
import timing_metrics_load as metrics_load
import timing_metrics_cts_load as metrics_cts
import timing_network_reference as network_reference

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


def sequence(backend, confirmed_f411, motion_disconnected, diagnostic=False, target_connection=False):
    clock.require(confirmed_f411 is True and motion_disconnected is True, "current safety confirmation required")
    clock.require(not (diagnostic and target_connection), "connection and runtime read diagnostics are exclusive")
    backend.preflight()
    backend.identify()
    if target_connection:
        return backend.diagnose_connection()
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

    def prepare_plan(self):
        return image.prepare(self.args.build_meta, ROOT)

    def make_reader(self, connection):
        return clock.ReadOnlyTcl(connection)

    def capture(self, reader, emit, diagnostic):
        protocol = getattr(self.args, "timing_protocol", "full-v1")
        collector = (clock.profile_reads if diagnostic else
                     endpoints.collect if protocol == endpoints.PROTOCOL else clock.collect)
        return ("read-latency.json" if diagnostic else "counter-rate.json",
                collector(reader, self.plan["addresses"], emit))

    def preflight(self):
        validate_reference_options(self.args)
        validate_metrics_options(self.args)
        protocol = getattr(self.args, "timing_protocol", "full-v1")
        clock.require(protocol in ("full-v1", endpoints.PROTOCOL), "unsupported timing protocol")
        clock.require(not getattr(self.args, "read_latency_diagnostic", False) or protocol == "full-v1",
                      "latency diagnostic requires full-v1 protocol")
        write_json(self.run / "host-clock.json", {**clock.host_clock(), "python": sys.version,
                   "executable_sha256": image.sha(Path(sys.executable).read_bytes())})
        self.plan = self.prepare_plan()
        self.plan["timing_protocol"] = self.plan.get("metrics_protocol", self.plan.get("fixture_protocol", protocol))
        if protocol == endpoints.PROTOCOL:
            self.plan["audit_command"] = self.plan.pop("read_command")
            self.plan["counter_command"] = "read_memory 0x40000024 32 1"
            self.plan["sampling"] = {"samples": clock.SAMPLES, "period_ns": clock.PERIOD_NS,
                "total_ns": clock.TOTAL_NS, "min_endpoint_span_ns": clock.MIN_SPAN_NS,
                "max_endpoint_ns": endpoints.POINT_NS, "max_audit_ns": endpoints.AUDIT_NS,
                "max_cycle_ns": endpoints.CYCLE_NS, "rate_tolerance_ppm": clock.TOLERANCE_PPM,
                "rpc_count": 51, "target_words": 1445, "full_v1_accepted": False}
        if "boundary_sampling" in self.plan:
            self.plan["sampling"] = self.plan.pop("boundary_sampling")
            self.plan["timing_protocol"] = self.plan["boundary_protocol"]
        boards = json.loads((ROOT / "scripts/config/board_profiles.json").read_text(encoding="utf-8-sig"))["boards"]
        self.board = next(b for b in boards if b["name"] == "f411-nucleo")
        clock.require(self.board["chip"] == "STM32F411RETx" and self.board["probe_protocol"] == "swd"
                      and self.board["supports"]["protected_app_timing"] is True, "unsupported board profile")
        clock.require(re.fullmatch(r"0483:374[bB]:[0-9a-fA-F]{24}", self.args.probe)
                      and re.fullmatch(r"COM[1-9][0-9]*", self.args.port), "explicit matching endpoint selectors required")
        clock.require(image.sha(self.args.openocd.read_bytes()) == OPENOCD_HASH, "unreviewed OpenOCD binary")
        files = [Path(__file__), ROOT / "scripts/lib/timing_calibration.py", ROOT / "scripts/lib/timing_calibration_image.py",
                 ROOT / "scripts/lib/timing_endpoints.py",
                 ROOT / "scripts/lib/timing_probe.py",
                 ROOT / "scripts/lib/timing_boundary.py",
                 ROOT / "scripts/lib/timing_metrics.py", ROOT / "scripts/lib/timing_metrics_image.py",
                 ROOT / "scripts/lib/timing_svc_envelope.py",
                 ROOT / "scripts/lib/timing_metrics_load.py",
                 ROOT / "scripts/lib/timing_metrics_errors.py",
                 ROOT / "scripts/lib/timing_metrics_pressure.py",
                 ROOT / "scripts/lib/windows_serial.py",
                 ROOT / "scripts/test/run_mpu_hil.ps1", ROOT / "scripts/build/flash_board.ps1",
                 ROOT / "scripts/lib/board_profiles.ps1", ROOT / "scripts/lib/firmware_identity.ps1",
                 ROOT / "scripts/config/board_profiles.json"]
        if getattr(self.args, "clock_reference", False):
            files.extend(ROOT / name for name in (
                'scripts/lib/timing_reference.py', 'scripts/lib/timing_reference_capture.py',
                'scripts/test/run_app_smoke.ps1', 'scripts/lib/app_test_image.ps1',
                'scripts/lib/app_serial.ps1', 'scripts/lib/app_framing.ps1'))
        if getattr(self.args, "metrics_load", "none") == "normal":
            files.extend(ROOT / name for name in metrics_load.SOURCES)
        elif getattr(self.args, "metrics_load", "none") == "errors":
            files.extend(ROOT / name for name in metrics_load.errors.SOURCES)
        elif getattr(self.args, "metrics_load", "none") == "pressure":
            files.extend(ROOT / name for name in metrics_load.pressure.SOURCES)
        if getattr(self.args, "metrics_cts", False):
            files.extend(ROOT / name for name in metrics_cts.SOURCES)
            for module in tuple(sys.modules.values()):
                source = getattr(module, '__file__', None)
                if source:
                    path = Path(source).resolve()
                    if path.is_relative_to(ROOT/'scripts') and path.suffix == '.py': files.append(path)
        if getattr(self.args, 'metrics_network', False):
            files.extend(ROOT/name for name in network_reference.SOURCES)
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

    def diagnose_connection(self):
        validate_metrics_options(self.args)
        clock.require(getattr(self.args, "target_connect_diagnostic", False), "explicit target connection diagnostic required")
        self.board_state = "under-reset-connection-attempted-runtime-unverified"
        self.invoke("target-connect-info", [self.args.probe_rs, "info", "--chip", self.board["chip"],
                    "--protocol", self.board["probe_protocol"], "--probe", self.args.probe,
                    "--speed", "1800", "--connect-under-reset", "--non-interactive"], 30)
        self.board_state = "target-connection-diagnostic-finished-runtime-unverified"
        return {"command_completed": True, "target_connection_verified": False,
                "raw_output_requires_review": True, "firmware_written": False,
                "runtime_verified": False, "timing_performance_accepted": False}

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
        if getattr(self.args, 'metrics_cts', False): self.cts_epoch_started = True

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


def validate_reference_options(args):
    enabled = getattr(args, "clock_reference", False)
    normal = getattr(args, "normal_build_meta", None)
    clock.require(bool(enabled or getattr(args, "metrics_cts", False) or getattr(args, 'metrics_network', False)) == bool(normal),
                  "reference/CTS/network capture and normal restore receipt required together")
    if enabled:
        clock.require(getattr(args, "clock_fixture", False) and not getattr(args, "metrics", False)
                      and not getattr(args, "target_connect_diagnostic", False)
                      and not getattr(args, "read_latency_diagnostic", False)
                      and getattr(args, "boundary", "none") == "none"
                      and getattr(args, "timing_protocol", "full-v1") == "full-v1",
                      "reference capture requires explicit fixture without other modes/protocols")


def validate_metrics_options(args):
    enabled = getattr(args, "metrics", False)
    evidence = getattr(args, "budget_evidence", None)
    clock.require(bool(evidence) == bool(enabled), "metrics and explicit budget evidence are required together")
    load = getattr(args, "metrics_load", "none")
    clock.require(load in ("none", "normal", "errors", "pressure") and (load == "none" or enabled), "serial metrics load requires metrics mode")
    if getattr(args, 'metrics_network', False):
        clock.require(enabled and load == 'none' and getattr(args,'normal_build_meta',None)
                      and not getattr(args,'metrics_cts',False) and not getattr(args,'target_connect_diagnostic',False),
                      'network reference requires exclusive metrics, no load and ordinary restore receipt')
    if getattr(args, "metrics_cts", False):
        clock.require(enabled and load == "pressure" and getattr(args, "normal_build_meta", None)
                      and not getattr(args, "target_connect_diagnostic", False),
                      "running CTS requires pressure metrics and ordinary restore receipt")
    if getattr(args, "target_connect_diagnostic", False):
        clock.require(enabled and load == "none", "target connection diagnostic requires metrics without a serial load")
    if enabled:
        clock.require(not getattr(args, "clock_fixture", False)
                      and not getattr(args, "read_latency_diagnostic", False)
                      and getattr(args, "boundary", "none") == "none"
                      and getattr(args, "timing_protocol", "full-v1") == "full-v1",
                      "metrics cannot be combined with calibration protocols, fixture, boundary or diagnostic")


class MetricsBackend(Backend):
    def save_invalid_window(self, reader, emit, error):
        payload = getattr(error, 'invalid_window_payload', None)
        if payload is None:
            return
        try:
            diagnostic = metrics.invalid_window_snapshot(reader, self.plan, payload, emit)
            write_json(self.run / 'invalid-window-diagnostic.json', diagnostic)
        except Exception as diagnostic_error:
            write_json(self.run / 'invalid-window-diagnostic-error.json',
                       dict(error=str(diagnostic_error), original_error=str(error),
                            timing_performance_accepted=False, measurement_retry=False))

    def prepare_plan(self):
        validate_metrics_options(self.args)
        clock.require(getattr(self.args, "metrics", False), "explicit metrics mode required")
        plan = metrics_image.prepare(self.args.build_meta, ROOT, self.args.budget_evidence)
        if getattr(self.args, "metrics_load", "none") == "normal":
            plan["load"] = metrics_load.specification()
        elif getattr(self.args, "metrics_load", "none") == "errors":
            plan["load"] = metrics_load.errors.specification()
        elif getattr(self.args, "metrics_load", "none") == "pressure":
            plan["load"] = metrics_load.pressure.specification()
        if getattr(self.args, "metrics_cts", False):
            clock.require(plan['profile'] == 'release' and plan['firmware_sha256'] in metrics_cts.transaction.IMAGES,
                          'running CTS requires exact measurement Release 39FBFD, 11B8353D or FE45FE19')
            normal_sha = (reference_capture.STARTUP_NORMAL_SHA
                          if plan['firmware_sha256'] == metrics_cts.transaction.STARTUP_IMAGE
                          else reference_capture.DEFERRED_NORMAL_SHA)
            normal = reference_capture.restore_plan(self.args.normal_build_meta, ROOT,
                                                    expected_sha=normal_sha)
            plan['inputs'].update(normal['inputs'])
            plan.update(cts_load=metrics_cts.specification(plan['firmware_sha256']), normal_restore=normal)
        return plan

    def make_reader(self, connection):
        return metrics.MetricsReader(connection, self.plan)

    def capture(self, reader, emit, diagnostic):
        clock.require(not diagnostic, "metrics cannot run a latency diagnostic")
        mode = getattr(self.args, "metrics_load", "none")
        if mode != "none":
            if getattr(self.args, 'metrics_cts', False):
                load = metrics_cts.Load(self, reader, emit)
                self.cts_load = load
            else:
                load = {"normal": metrics_load.NormalLoad, "errors": metrics_load.ErrorLoad, "pressure": metrics_load.PressureLoad}[mode](self)
            try:
                result = metrics.collect(reader, self.plan, emit, load=load)
                result[mode + "_load"] = load.finish()
                if mode == "pressure":
                    result["pressure_assessment"] = metrics_load.pressure.assess_capture(result)
                return "frozen-metrics.json", result
            except Exception as error:
                load.failure = load.failure or str(error)
                # Stop the owned serial worker before any post-failure reads.
                # A cleanup failure prevents diagnostic access as well.
                if getattr(error, 'invalid_window_payload', None) is not None:
                    load.close()
                    self.save_invalid_window(reader, emit, error)
                raise
            finally:
                load.close()
        try:
            return "frozen-metrics.json", metrics.collect(reader, self.plan, emit)
        except Exception as error:
            self.save_invalid_window(reader, emit, error)
            raise

    def observe(self, diagnostic=False):
        original_error = None
        try:
            result = super().observe(diagnostic)
        except Exception as error:
            original_error = str(error)
            raise
        finally:
            if getattr(self.args, 'metrics_cts', False):
                try:
                    self.cleanup_cts_after_observer()
                except Exception as cleanup_error:
                    write_json(self.run/'metrics-cts-cleanup-error.json', dict(error=str(cleanup_error), original_error=original_error))
                    if original_error is None: raise
        self.board_state = "reference-metrics-frozen-observed-no-performance-acceptance"
        return result

    def cleanup_cts_after_observer(self):
        load = getattr(self, 'cts_load', None)
        if load is None or load.restored or not load.owner.exists(): return
        receipt = self.run/'observer.result.json'
        clock.require(receipt.is_file() and json.loads(receipt.read_text())['owned_process_stopped'] is True
                      and not self.process_tree_unknown and load.closed, 'CTS cleanup requires terminated owned observer/load')
        clock.require(load.query is not None and load.owner.read_text(encoding='ascii') ==
                      metrics_cts.transaction.owner_text(load.query, load.token, load.image)+'\n',
                      'CTS cleanup lacks exact owner')
        script = self.run/'metrics-cts-external-cleanup.tcl'
        script.write_text(observer_config(self.args.probe)+metrics_cts.transaction.restore_script(load.query, load.token, load.owner, load.image)
                          +'\nputs $live_receipt\nshutdown\n', encoding='ascii')
        self.pins[str(script.resolve())] = image.sha(script.read_bytes())
        out, err = self.invoke('metrics-cts-external-cleanup', [self.args.openocd, '-s', self.args.openocd_scripts, '-f', script], 15)
        expected = 'METRICS_CTS_RESTORED|'+metrics_cts.transaction.owner_text(load.query, load.token, load.image)
        clock.require((out+'\n'+err).splitlines().count(expected) == 1
                      and not re.search(r'(?im)^Error:', out+'\n'+err), 'CTS external cleanup unverified')
        load.restored = True
        self.board_state = 'failed-metrics-CTS-fields-restored-without-halt'

    def restore_cts_normal(self):
        if not getattr(self, 'cts_epoch_started', False) or getattr(self, 'cts_normal_attempted', False):
            return dict(attempted=False, normal_app_restored=False)
        receipt = self.run/'observer.result.json'
        load = getattr(self, 'cts_load', None)
        clock.require(receipt.is_file() and json.loads(receipt.read_text())['owned_process_stopped'] is True
                      and not self.process_tree_unknown and (load is None or (load.closed and
                      (load.restored or not load.owner.exists()))), 'ordinary restore requires owned terminal CTS/load state')
        self.cts_normal_attempted = True
        return self.restore_metrics_normal('cts')

    def restore_metrics_normal(self, prefix):
        clock.require(prefix in ('cts','network'), 'fixed measurement restore stage required')
        normal = self.plan['normal_restore']
        policy = 'Bypass' if prefix == 'cts' else 'RemoteSigned'
        self.board_state = prefix+'-measurement-ended-ordinary-restoration-started'
        self.invoke(prefix+'-normal-flash', [self.args.powershell, '-NoProfile', '-NonInteractive', '-ExecutionPolicy', policy,
                    '-File', ROOT/'scripts/build/flash_board.ps1', '-Board', 'f411-nucleo', '-Image', normal['image'],
                    '-Probe', self.args.probe, '-Speed', '1800', '-ResetAfter'], 180)
        self.readback_image(Path(normal['image']).read_bytes(), 'normal-')
        out, _ = self.invoke(prefix+'-normal-warm-smoke', [self.args.powershell, '-NoProfile', '-NonInteractive', '-ExecutionPolicy', policy,
                    '-File', ROOT/'scripts/test/run_app_smoke.ps1', '-Board', 'f411-nucleo', '-Mode', 'protected-reference',
                    '-BuildMeta', normal['meta'], '-Port', self.args.port, '-Probe', self.args.probe,
                    '-BaudRate', '115200', '-ReadTimeoutMs', '3000', '-StartupWindowMs', '2500'], 60)
        paths = re.findall(r'(?m)^smoke ok:\s*([^\r\n]+)', out)
        clock.require(len(paths) == 1, 'one ordinary warm smoke required')
        folder = Path(paths[0].strip()).resolve()
        clock.require(folder.is_relative_to(ROOT/'runs/smoke'), 'ordinary smoke outside formal run root')
        summary = json.loads((folder/'summary.json').read_text(encoding='utf-8-sig'))
        meta = json.loads((folder/'smoke_meta.json').read_text(encoding='utf-8-sig'))
        clock.require(summary['mode'] == 'protected-reference' and summary['firmware_sha256'] == normal['firmware_sha256']
                      and summary['protocol_passed'] is True and summary['commands_sent'] == summary['commands_passed'] == 5
                      and summary['commands_failed'] == 0 and summary['flash_completed'] is False
                      and meta['reset_before_capture'] is False and meta['flash'] is False
                      and meta['status'] == 'protocol-completed', 'ordinary warm recovery failed')
        result = dict(attempted=True, normal_app_restored=True, directory=str(folder),
                      firmware_sha256=normal['firmware_sha256'], strict_boot_banner_test=False,
                      summary_sha256=image.sha((folder/'summary.json').read_bytes()),
                      meta_sha256=image.sha((folder/'smoke_meta.json').read_bytes()))
        write_json(self.run/(prefix+'-normal-restore.json'), result)
        self.board_state = 'ordinary-reference-restored-full-flash-and-default-five-commands-verified'
        return result


class NetworkReferenceBackend(MetricsBackend):
    def prepare_plan(self):
        clock.require(getattr(self.args,'metrics_network',False), 'explicit network reference mode required')
        plan = super().prepare_plan()
        network_reference.validate_plan(plan)
        normal = reference_capture.restore_plan(self.args.normal_build_meta, ROOT,
                                               expected_sha=reference_capture.DEFERRED_NORMAL_SHA)
        plan['inputs'].update(normal['inputs'])
        plan.update(normal_restore=normal, network_reference_protocol=network_reference.PROTOCOL,
                    hardware_entry_ready=True)
        return plan

    def reset(self):
        super().reset()
        self.network_epoch_started = True

    def capture(self, reader, emit, diagnostic):
        clock.require(not diagnostic, 'network reference cannot run a read diagnostic')
        def check_inputs():
            for path, digest in self.pins.items():
                clock.require(image.sha(Path(path).read_bytes()) == digest, 'network reference input changed')
        return 'network-reference.json', network_reference.collect(reader, self.plan, emit,
            network_reference.Client(), check_inputs)

    def observe(self, diagnostic=False):
        result = Backend.observe(self, diagnostic)
        self.board_state = 'network-reference-mean-band-observed-no-performance-acceptance'
        return result

    def restore_network_normal(self):
        if not getattr(self,'network_epoch_started',False) or getattr(self,'network_normal_attempted',False):
            return dict(attempted=False, normal_app_restored=False)
        receipt = self.run/'observer.result.json'
        clock.require(receipt.is_file() and json.loads(receipt.read_text())['owned_process_stopped'] is True
                      and not self.process_tree_unknown, 'ordinary restore requires owned terminal network observer')
        self.network_normal_attempted = True
        return self.restore_metrics_normal('network')


class BoundaryBackend(Backend):
    def prepare_plan(self):
        mode = getattr(self.args, "boundary", "none")
        clock.require(mode in ("reset", "natural-wrap") and not self.args.read_latency_diagnostic
                      and not self.args.clock_fixture and self.args.timing_protocol == endpoints.PROTOCOL,
                      "boundary requires explicit endpoint-v2 calibration without fixture/diagnostic")
        plan = super().prepare_plan()
        plan["boundary"] = mode
        plan["boundary_protocol"] = "natural-wrap-v1" if mode == "natural-wrap" else "controlled-reset-v1"
        plan["boundary_sampling"] = {"audit_words": 42, "max_audit_ns": endpoints.AUDIT_NS,
             "coarse_period_seconds": 10, "dense_period_seconds": 0.5,
             "max_seconds": 4500 if mode == "natural-wrap" else 10,
             "max_samples": boundary.MAX_SAMPLES if mode == "natural-wrap" else 2, "counter_writes": False,
             "controlled_mcu_reset": mode == "reset"}
        return plan

    def make_reader(self, connection):
        if self.args.boundary == "reset":
            return boundary.ResetChallengeReader(connection)
        return super().make_reader(connection)

    def capture(self, reader, emit, diagnostic):
        clock.require(not diagnostic, "boundary cannot be a read-latency diagnostic")
        return "clock-boundary.json", boundary.collect(reader, self.plan["addresses"], emit, self.args.boundary)

    def observe(self, diagnostic=False):
        result = super().observe(diagnostic)
        self.board_state = "clock-boundary-observed-measurement-firmware-final-runtime-not-attested"
        return result


class FixtureBackend(Backend):
    def prepare_plan(self):
        clock.require(not getattr(self.args, "read_latency_diagnostic", False)
                      and getattr(self.args, "timing_protocol", "full-v1") == "full-v1",
                      "clock fixture cannot use calibration or diagnostic protocols")
        return probe_fixture.prepare(self.args.build_meta, ROOT)

    def flash(self):
        script = self.run / "watchdog-precondition.tcl"
        script.write_text(observer_config(self.args.probe) +
                          "set value [lindex [read_memory 0x40023c14 32 1] 0]\n"
                          "echo [format {TIMING_FIXTURE_OPTCR=%08X} $value]\n"
                          "set debug [lindex [read_memory 0xE0042004 32 1] 0]\n"
                          "echo [format {TIMING_FIXTURE_DBGCR=%08X} $debug]\nshutdown\n", encoding="ascii")
        self.pins[str(script.resolve())] = image.sha(script.read_bytes())
        out, err = self.invoke("watchdog-precondition", [self.args.openocd, "-s", self.args.openocd_scripts, "-f", script], 15)
        values = re.findall(r"(?m)^TIMING_FIXTURE_OPTCR=([0-9A-F]{8})\s*$", out + "\n" + err)
        clock.require(len(values) == 1 and not re.search(r"(?im)^Error:", out + "\n" + err),
                      "missing/error watchdog precondition")
        probe_fixture.watchdog(int(values[0], 16))
        debug = re.findall(r"(?m)^TIMING_FIXTURE_DBGCR=([0-9A-F]{8})\s*$", out + "\n" + err)
        clock.require(debug == ["00000000"], "initial debug configuration must be zero")
        self.initial_debug_cr = 0
        write_json(self.run / "watchdog-precondition.json", {"optcr": int(values[0], 16), "software_watchdog": True,
                   "debug_cr": self.initial_debug_cr, "option_bytes_modified": False})
        super().flash()
        self.board_state = "trusted-clock-fixture-flashed-not-yet-read-back"

    def capture(self, reader, emit, diagnostic):
        clock.require(not diagnostic, "fixture cannot run a latency diagnostic")
        return "clock-fixture.json", probe_fixture.collect(reader, self.plan, emit)

    def reset(self):
        clock.require(getattr(self, "initial_debug_cr", None) == 0, "initial debug configuration not established")
        _, loads = flash_geometry(self.data)
        sp, pc = struct.unpack("<II", loads[0][1][:8])
        script = self.run / "fixture-reset.tcl"
        script.write_text(probe_fixture.reset_config(self.args.probe, observer_config(self.args.probe), sp, pc), encoding="ascii")
        self.pins[str(script.resolve())] = image.sha(script.read_bytes())
        self.board_state = "fixture-reset-started-halt-or-debug-state-unverified"
        out, err = self.invoke("new-epoch-reset", [self.args.openocd, "-s", self.args.openocd_scripts, "-f", script], 30)
        text = out + "\n" + err
        clock.require(text.count("FIXTURE_RESET_VECTOR_DEBUG_CHECKED_AND_RESUMED") == 1
                      and not re.search(r"(?im)^Error:", text), "fixture reset/vector/debug restore incomplete")
        self.board_state = "fixture-reset-vector-debug-restored-resumed-observation-pending"
        time.sleep(0.1)

    def observe(self, diagnostic=False):
        result = super().observe(diagnostic)
        self.board_state = "trusted-clock-fixture-finished-no-normal-app-restoration"
        return result


class ReferenceFixtureBackend(FixtureBackend):
    def prepare_plan(self):
        validate_reference_options(self.args)
        plan = reference_fixture.prepare(self.args.build_meta, ROOT)
        resources = reference_capture.resources(ROOT, plan["firmware_sha256"])
        normal = reference_capture.restore_plan(self.args.normal_build_meta, ROOT)
        plan["inputs"].update(resources["inputs"])
        plan["inputs"].update(normal["inputs"])
        plan.update(resources=resources, normal_restore=normal, hardware_entry_ready=True,
                    sampling={"reads": 2, "settle_ms": 200, "between_reads_ms": 100, "total_ns": 3_000_000_000})
        reference_capture.command(plan["addresses"])
        return plan

    def flash(self):
        script = self.run / "reference-debug-precondition.tcl"
        script.write_text(observer_config(self.args.probe) + reference_capture.debug_checks(halted=False)
                          + 'echo {REFERENCE_DEBUG_ADMISSION_OK}\nshutdown\n', encoding="ascii")
        self.pins[str(script.resolve())] = image.sha(script.read_bytes())
        out, err = self.invoke("reference-debug-precondition", [self.args.openocd, "-s", self.args.openocd_scripts, "-f", script], 15)
        clock.require((out + err).count("REFERENCE_DEBUG_ADMISSION_OK") == 1
                      and not re.search(r"(?im)^Error:", out + "\n" + err), "reference debug admission failed")
        super().flash()

    def reset(self):
        clock.require(getattr(self, "initial_debug_cr", None) == 0, "initial debug configuration missing")
        self.reference_epoch_resumed = False
        _, loads = flash_geometry(self.data)
        sp, pc = struct.unpack("<II", loads[0][1][:8])
        clock.require(sp == 0x20020000, "reference stack placement changed")
        script = self.run / "reference-reset.tcl"
        script.write_text(reference_capture.reset_config(self.args.probe, observer_config(self.args.probe), sp, pc), encoding="ascii")
        self.pins[str(script.resolve())] = image.sha(script.read_bytes())
        self.board_state = "reference-reset-attempted-state-unverified"
        out, err = self.invoke("new-epoch-reset", [self.args.openocd, "-s", self.args.openocd_scripts, "-f", script], 30)
        text = out + "\n" + err
        clock.require(text.count("REFERENCE_RESET_NO_BREAKPOINTS_OR_FREEZE") == 1
                      and text.count("FIXTURE_RESET_VECTOR_DEBUG_CHECKED_AND_RESUMED") == 1
                      and not re.search(r"(?im)^Error:", text), "reference reset incomplete")
        self.board_state = "reference-reset-verified-resumed-no-more-halt-before-capture"
        self.reference_epoch_resumed = True

    def capture(self, reader, emit, diagnostic):
        clock.require(not diagnostic, "reference capture cannot run diagnostic")
        return "clock-reference.json", reference_capture.collect(reader, self.plan, emit)

    def observe(self, diagnostic=False):
        self.reference_observer_stopped = False
        try:
            return super().observe(diagnostic)
        finally:
            receipt = self.run / "observer.result.json"
            if receipt.exists():
                value = json.loads(receipt.read_text(encoding="utf-8"))
                self.reference_observer_stopped = value.get("owned_process_stopped") is True

    def restore_normal(self):
        clock.require(not self.process_tree_unknown, "cannot restore while process ownership is unknown")
        clock.require(getattr(self, "reference_epoch_resumed", False)
                      and getattr(self, "reference_observer_stopped", False)
                      and not getattr(self, "normal_restore_attempted", False),
                      "normal restore requires verified reference epoch and terminated owned observer, no retry")
        self.normal_restore_attempted = True
        normal = self.plan["normal_restore"]
        self.board_state = "reference-captured-normal-restoration-started"
        self.invoke("normal-restore-flash", [self.args.powershell, "-NoProfile", "-ExecutionPolicy", "Bypass", "-File",
                    ROOT / "scripts/build/flash_board.ps1", "-Board", self.board["name"], "-Image", normal["image"],
                    "-Probe", self.args.probe, "-Speed", "1800", "-ResetAfter"], 180)
        self.readback_image(Path(normal["image"]).read_bytes(), "normal-")
        out, _ = self.invoke("normal-restore-smoke", [self.args.powershell, "-NoProfile", "-ExecutionPolicy", "Bypass", "-File",
                    ROOT / "scripts/test/run_app_smoke.ps1", "-Board", "f411-nucleo", "-Mode", "protected-reference",
                    "-BuildMeta", normal["meta"], "-Port", self.args.port, "-Probe", self.args.probe,
                    "-ProbeSpeed", "1800", "-ResetBeforeCapture", "-RequireBootBanner"], 90)
        result = reference_capture.smoke_summary(out, ROOT, expected_sha=normal["firmware_sha256"])
        write_json(self.run / "normal-restore.json", result)
        self.board_state = "ordinary-reference-restored-full-flash-and-new-epoch-five-commands-verified"
        return result

    def restore_failed_capture(self):
        eligible = (getattr(self, "reference_epoch_resumed", False)
                    and getattr(self, "reference_observer_stopped", False)
                    and not self.process_tree_unknown and not getattr(self, "normal_restore_attempted", False))
        if not eligible:
            return {"attempted": False, "reason": "no eligible owned capture state or restore already attempted"}
        return {"attempted": True, "normal_app_restored": True, "restoration": self.restore_normal(),
                "measurement_failure_preserved": True}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("build-meta", "openocd", "openocd-scripts", "probe-rs", "powershell"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--probe", required=True)
    parser.add_argument("--port", required=True)
    parser.add_argument("--confirmed-f411", action="store_true")
    parser.add_argument("--motion-disconnected", action="store_true")
    parser.add_argument("--read-latency-diagnostic", action="store_true")
    parser.add_argument("--clock-fixture", action="store_true")
    parser.add_argument("--clock-reference", action="store_true")
    parser.add_argument("--normal-build-meta", type=Path)
    parser.add_argument("--metrics", action="store_true")
    parser.add_argument("--metrics-cts", action="store_true")
    parser.add_argument('--metrics-network', action='store_true')
    parser.add_argument("--budget-evidence", type=Path)
    parser.add_argument("--metrics-load", choices=("none", "normal", "errors", "pressure"), default="none")
    parser.add_argument("--target-connect-diagnostic", action="store_true")
    parser.add_argument("--boundary", choices=("none", "reset", "natural-wrap"), default="none")
    parser.add_argument("--timing-protocol", choices=("full-v1", endpoints.PROTOCOL), default="full-v1")
    args = parser.parse_args()
    category = ('runs/mpu-network-reference-hil' if args.metrics_network else
                "runs/mpu-target-connection" if args.target_connect_diagnostic else "runs/mpu-timing-metrics-hil" if args.metrics else
                "runs/mpu-timing-boundaries" if args.boundary != "none" else
                "runs/mpu-timing-fixtures" if args.clock_fixture else
                "runs/mpu-timing-diagnostic" if args.read_latency_diagnostic else
                "runs/mpu-timing-endpoint-v2" if args.timing_protocol == endpoints.PROTOCOL else "runs/mpu-timing-hil")
    run = ROOT / category / (datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid4().hex[:6])
    run.mkdir(parents=True)
    backend = (NetworkReferenceBackend(args, run) if args.metrics_network else
               ReferenceFixtureBackend(args, run) if args.clock_reference else MetricsBackend(args, run) if args.metrics else
               BoundaryBackend(args, run) if args.boundary != "none" else
               FixtureBackend(args, run) if args.clock_fixture else Backend(args, run))
    result = {"started_utc": datetime.now(timezone.utc).isoformat(), "status": "incomplete",
              "confirmed_f411": args.confirmed_f411, "motion_disconnected": args.motion_disconnected,
              "read_latency_diagnostic": args.read_latency_diagnostic, "counter_rate_accepted": False,
              "timing_protocol": reference_fixture.PROTOCOL if args.clock_reference else metrics.PROTOCOL if args.metrics else "clock-fixture-v1" if args.clock_fixture else args.timing_protocol,
              "full_v1_accepted": False, "metrics_readout_verified": False, "workload_coverage_accepted": False,
              "metrics_load": args.metrics_load, "normal_load_observed": False,
              "metrics_cts": args.metrics_cts,
              "errors_load_observed": False,
              "pressure_load_observed": False,
              "target_connect_diagnostic": args.target_connect_diagnostic, "target_connection_verified": False,
              "physical_calibration_verified": False, "timing_performance_accepted": False,
              "full_resource_accepted": False, "complete_goal": False}
    result["clock_fixture"] = args.clock_fixture
    result['metrics_network'] = args.metrics_network
    result["fixture_verified"] = False
    result["clock_reference"] = args.clock_reference
    result["reference_capture_verified"] = False
    result["normal_app_restored"] = False
    result["boundary"] = args.boundary
    result["boundary_verified"] = False
    if args.boundary != "none":
        result["boundary_protocol"] = "natural-wrap-v1" if args.boundary == "natural-wrap" else "controlled-reset-v1"
    code = 1
    try:
        if args.target_connect_diagnostic:
            observation = sequence(backend, args.confirmed_f411, args.motion_disconnected, target_connection=True)
            write_json(run / "connection-observation.json", observation)
            result["status"] = "target-connection-diagnostic-only"
            return 0
        observation = sequence(backend, args.confirmed_f411, args.motion_disconnected, args.read_latency_diagnostic)
        result["status"] = ("read-latency-diagnostic-only" if args.read_latency_diagnostic else
                            "counter-rate-observed-remaining-calibration-pending")
        result["counter_rate_accepted"] = not args.read_latency_diagnostic and not args.metrics
        if not args.read_latency_diagnostic and not args.metrics:
            result["full_v1_accepted"] = args.timing_protocol == "full-v1"
            if args.timing_protocol == endpoints.PROTOCOL:
                result["status"] = "endpoint-v2-counter-rate-observed-remaining-calibration-pending"
        if args.clock_fixture:
            result.update(status="trusted-clock-fixture-observed", counter_rate_accepted=False,
                          full_v1_accepted=False, timing_case=backend.plan["timing_case"], fixture_verified=True)
        if args.clock_reference:
            result.update(status="reference-frequency-ratio-observed-restoration-pending", fixture_verified=False,
                          reference_capture_verified=True)
            result["normal_restore"] = backend.restore_normal()
            result.update(status="reference-frequency-ratio-observed-normal-app-restored", normal_app_restored=True)
        if args.boundary != "none":
            result.update(status="clock-boundary-observed-remaining-calibration-pending", counter_rate_accepted=False,
                          full_v1_accepted=False, boundary_verified=True)
        code = 0
        if args.metrics_network:
            result.update(status='network-reference-mean-band-observed', counter_rate_accepted=False,
                          full_v1_accepted=False, network_reference_observed=True,
                          timing_protocol=network_reference.PROTOCOL,
                          normal_restore=backend.restore_network_normal())
            clock.require(result['normal_restore']['normal_app_restored'] is True, 'ordinary restoration incomplete')
            result['normal_app_restored'] = True
        if args.metrics and not args.metrics_network:
            within = observation["nominal_budgets_within"]
            result.update(status="frozen-metrics-readout-only" if within else "nominal-budget-exceeded",
                          metrics_readout_verified=observation["metrics_readout_verified"],
                          nominal_budgets_within=within, counter_rate_accepted=False, full_v1_accepted=False)
            code = 0 if within else 1
            if args.metrics_load != "none":
                clock.require(observation[args.metrics_load + "_load"]["observed"] is True, "declared metrics load not observed")
                result[args.metrics_load + "_load_observed"] = True
            if args.metrics_load == "pressure":
                assessment = observation["pressure_assessment"]
                result["pressure_assessment"] = assessment
                if not assessment["pressure_path_observed"]:
                    result["status"] = "pressure-path-not-observed"
                    code = 1
                elif within and not assessment["log_queue_full_observed"]:
                    result["status"] = "pressure-observed-log-full-pending"
            if args.metrics_cts:
                result['metrics_cts'] = True
                result['normal_restore'] = backend.restore_cts_normal()
                clock.require(result['normal_restore']['normal_app_restored'] is True, 'ordinary restoration incomplete')
                result['normal_app_restored'] = True
    except Exception as error:
        code = 1
        result.update(status="failed", error=str(error))
        if args.metrics_cts or args.metrics_network:
            try:
                cleanup = backend.restore_network_normal() if args.metrics_network else backend.restore_cts_normal()
                result['failure_cleanup'] = cleanup
                result['normal_app_restored'] = cleanup['normal_app_restored']
            except Exception as cleanup_error:
                result['normal_restore_error'] = str(cleanup_error)
        if isinstance(backend, ReferenceFixtureBackend):
            try:
                cleanup = backend.restore_failed_capture()
                result["failure_cleanup"] = cleanup
                if cleanup.get("normal_app_restored") is True:
                    result["normal_app_restored"] = True
            except Exception as cleanup_error:
                result["normal_restore_error"] = str(cleanup_error)
    finally:
        result.update(finished_utc=datetime.now(timezone.utc).isoformat(),
                      hardware_access=backend.hardware_access, board_state=backend.board_state,
                      process_tree_unknown=backend.process_tree_unknown)
        write_json(run / "result.json", result)
        print(json.dumps(result, indent=2))
        print(f"Artifacts: {run}")
    return code


if __name__ == "__main__":
    raise SystemExit(main())
