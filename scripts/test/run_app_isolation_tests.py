"""Offline inspection of every built five-role fixture; never opens a device."""
import argparse
import base64
from datetime import datetime
import hashlib
import json
from pathlib import Path
import sys
import subprocess
import unittest
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/lib"))
import app_isolation_image as audit
import timing_calibration_image
import timing_probe


class Tests(unittest.TestCase):
    def test_all_descriptor_variants_and_one_peer_per_source(self):
        for variant in range(1, 31):
            words = [1, variant, (variant-1)//6, (variant-1)%6, 0]
            for row, (_, _, n) in zip(audit.LAYOUT, audit.TYPES):
                words.extend((*row, row[0]+8, 1000, row[0]+8, n))
            result = audit.descriptor(words, variant)
            self.assertEqual(result["variant"], variant)
            for index in (0, 1, 2, 3, 4):
                broken = words.copy()
                broken[index] += 1
                with self.assertRaises(ValueError): audit.descriptor(broken, variant)
            for role in range(5):
                for field in range(8):
                    broken = words.copy()
                    broken[5+8*role+field] = 0xffffffff
                    with self.assertRaises(ValueError): audit.descriptor(broken, variant)

    def test_invalid_variant_word_count_and_opcode_images(self):
        for variant in (0, 31, -1, True):
            with self.assertRaises(ValueError): audit.descriptor([], variant)
        for raw in (b"", b"not an ELF"):
            with self.assertRaises(Exception): audit.audit(raw, 1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build-matrix", type=Path, required=True)
    args = parser.parse_args()
    run = ROOT / "runs/app-isolation-tests" / (datetime.now().strftime("%Y%m%d-%H%M%S-")+uuid4().hex[:6])
    run.mkdir(parents=True)
    sha = lambda path: hashlib.sha256(path.read_bytes()).hexdigest().upper()
    completed, inspections, refusals = False, [], []
    try:
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(Tests)
        result = unittest.TextTestRunner(verbosity=2).run(suite)
        if not result.wasSuccessful(): raise ValueError("audit model tests failed")
        matrix = json.loads(args.build_matrix.read_text(encoding="utf-8-sig"))
        seen = set()
        for item in matrix:
            if item["mode"] != "app-isolation-probe": continue
            folder = ROOT / "runs/build" / item["directory"]
            meta = json.loads((folder / "build_meta.json").read_text(encoding="utf-8-sig"))
            actor = audit.ACTORS.index(meta["app_actor"])
            case = audit.CASES.index(meta["fault_case"])
            variant = 1 + actor*6 + case
            path = folder / "CortexOS.elf"
            assert meta["status"] == "passed" and sha(path) == meta["firmware_sha256"] == item["elf"]
            inspection = audit.audit(path.read_bytes(), variant)
            inspection.update(build=item["directory"], profile=meta["profile"], firmware_sha256=sha(path))
            inspections.append(inspection)
            seen.add((meta["profile"], variant))
        assert {("release", v) for v in range(1,31)} <= seen, "missing release matrix"
        first = ROOT / "runs/build" / inspections[0]["build"] / "build_meta.json"
        for name, prepare in (("TimingCalibration", timing_calibration_image.prepare), ("TimingProbe", timing_probe.prepare)):
            try:
                prepare(first, ROOT)
            except ValueError as error:
                refusals.append({"mode": name, "error": str(error), "hardware_access": False})
            else:
                raise AssertionError("role10 accepted as " + name)
        commands = [
            ("normal-smoke", "scripts/test/run_app_smoke.ps1", f"-Board f411-nucleo -Port OFFLINE_FORBIDDEN -Mode protected-app -BuildMeta '{first}'", "does not match selection"),
            ("default-mpu-hil", "scripts/test/run_mpu_hil.ps1", f"-Port OFFLINE_FORBIDDEN -Probe OFFLINE_FORBIDDEN -BuildMeta '{first}' -ConfirmF411 -MotionDisconnected", "Only dedicated F411 MPU fixtures"),
            ("actor-on-normal", "scripts/build/build_board.ps1", "-Board f411-nucleo -Mode protected-app -AppActor command", "AppActor/FaultCase require"),
            ("fault-on-trusted", "scripts/build/build_board.ps1", "-Board f411-nucleo -FaultCase guard", "AppActor/FaultCase require"),
            ("non-f411-probe", "scripts/build/build_board.ps1", "-Board f103c8-bluepill -Mode app-isolation-probe", "requires the supported F411")]
        powershell = Path("C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe")
        for name, script, arguments, message in commands:
            program = ("$ErrorActionPreference='Stop'; function global:probe-rs { throw 'DEVICE_FORBIDDEN' }; "
                       "function global:Start-Process { throw 'DEVICE_FORBIDDEN' }; "
                       "function global:New-Object { if ($args -contains 'System.IO.Ports.SerialPort') { throw 'DEVICE_FORBIDDEN' }; Microsoft.PowerShell.Utility\\New-Object @args }; "
                       f"& '{ROOT / script}' {arguments}")
            encoded = base64.b64encode(program.encode("utf-16le")).decode()
            child_args = [str(powershell), "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", encoded]
            process = subprocess.run(child_args, cwd=ROOT, capture_output=True, timeout=20, creationflags=subprocess.CREATE_NO_WINDOW)
            (run / (name + ".stdout.log")).write_bytes(process.stdout)
            (run / (name + ".stderr.log")).write_bytes(process.stderr)
            (run / (name + ".command.txt")).write_text(program, encoding="utf-8")
            text = (process.stdout + process.stderr).decode(errors="replace")
            assert process.returncode != 0 and message in text and "DEVICE_FORBIDDEN" not in text, text
            refusals.append({"mode": name, "exit_code": process.returncode, "hardware_access": False})
        completed = True
    finally:
        paths = [Path(__file__), args.build_matrix.resolve()]
        paths += [ROOT / p for p in ("scripts/lib/app_isolation_image.py", "scripts/lib/timing_probe.py",
            "scripts/lib/timing_calibration_image.py", "scripts/lib/timing_calibration.py",
            "scripts/lib/firmware_identity.ps1", "scripts/lib/app_test_image.ps1", "scripts/lib/board_profiles.ps1",
            "scripts/config/board_profiles.json", "scripts/test/run_app_smoke.ps1", "scripts/lib/app_serial.ps1",
            "scripts/lib/app_framing.ps1", "scripts/test/run_mpu_hil.ps1", "scripts/build/build_board.ps1")]
        sources = {str(p): sha(p) for p in paths}
        for path in paths:
            relative = path.resolve().relative_to(ROOT)
            target = run / "inputs" / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(path.read_bytes())
        (run / "result.json").write_text(json.dumps({"completed": completed, "sources": sources,
            "model_tests": 2, "elf_inspections": inspections, "mode_refusals": refusals, "hardware_access": False,
            "isolation_verified": False, "complete_goal": False}, indent=2)+"\n", encoding="utf-8")
        print("Artifacts:", run)


if __name__ == "__main__": main()
