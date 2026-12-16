"""Synthetic M6 UART boots; never use as measurement evidence."""
import csv
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import m6_parse as m6
from test_check import run_log

SHA = "ab" * 32


def fixture(board="f411", peer=1, shift=0):
    lines = [run_log(board).removesuffix("bench complete\n").rstrip(),
             f"m6:meta driver_prio=2 peer_prio={peer} irq_hz=1000", "m6:replay_start vectors=45"]
    for vector in json.loads((HERE / "parser_vectors.json").read_bytes()):
        value = vector["expected"]
        text = value["tag"]
        if "arg_hex" in value:
            text += " " + value["arg_hex"]
        if "value" in value:
            text += " " + str(value["value"])
        for d in ("D0", "L", "W", "H"):
            lines.append(f"m6_replay:{d} {vector['case_id']} {text}")
    lines += ["m6:replay_summary ok=45 fail=0", "m6:edge_checks pass=4 fail=0"]
    for irq in ("none", "tim2_1khz"):
        for size in ([4, 16, 64, 84, 85, 96, 192] if irq == "none" else [64, 192]):
            name = "short_4b" if size == 4 else f"echo_{size}b"
            for i, d in enumerate(("D0", "L", "W", "H")):
                v = (100, 110, 200, 12000)[i] + shift * i
                lines.append(f"m6:latency irq={irq} payload={name} deploy={d} count=500 "
                             f"ok=500 fail=0 timeout=0 min={v}cy avg={v + 249}cy p50={v + 250}cy "
                             f"p95={v + 475}cy max={v + 499}cy chk=0xabcde123"
                             + ("" if irq == "none" else " irqs=3"))
                if size == 64 and irq == "none":
                    for start in range(0, 500, 25):
                        vals = ",".join(str(v + j) for j in range(start, start + 25))
                        lines.append(f"m6_raw:payload=echo_64b deploy={d} start={start} vals={vals}")
    return "\n".join(lines + ["m6 complete", "bench complete", ""])


class M6Tests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(dir=HERE)
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.first = self.root / "run_01.log"
        self.second = self.root / "run_02.log"
        self.out = self.root / "replays"
        self.log = fixture()
        self.first.write_text(self.log, encoding="utf-8")

    def test_cli_two_boot_pairs_and_exports(self):
        self.second.write_text(fixture(shift=6), encoding="utf-8-sig")
        summary = self.root / "summary.json"
        directory = self.root / "csv"
        cmd = [sys.executable, "-B", str(HERE / "m6_parse.py"), str(self.root),
               "--board", "f411", "--elf-sha256", SHA.upper(), "--replay-dir", str(self.out),
               "--summary-json", str(summary), "--export-csv-dir", str(directory)]
        result = subprocess.run(cmd, text=True, capture_output=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.count("MATCH "), 4)
        report = json.loads(summary.read_bytes())
        self.assertEqual(len(report["contrasts"]), 54)
        self.assertEqual(report["boots"][0]["m5_rpc_rtt_64b"]["p50"], 1280)
        self.assertEqual(len(report["boots"][1]["latency"]), 36)
        for i, base in enumerate((10, 90, 11800)):
            diff = report["contrasts"][i]
            self.assertEqual(diff["paired_cycles"], [base, base + 6])
            self.assertEqual(diff["mean_cycles"], base + 3)
            self.assertEqual(diff["ci95"], [base, base + 6])
        for d in ("d0", "l", "w", "h"):
            obj = json.loads((self.out / f"{d}_f411_replay.json").read_bytes())
            self.assertEqual(obj["binary_sha256"], SHA)
            self.assertEqual(len(obj["results"]), 45)
            self.assertEqual(obj["results"][-1]["actual"]["arg_hex"], "61" * 187)
        for name, count in [("runs", 72), ("observations", 4000)]:
            with (directory / f"{name}.csv").open(newline="") as file:
                reader = csv.DictReader(file)
                self.assertEqual(len(list(reader)), count)
                with (HERE / f"{name}.csv").open(encoding="utf-8-sig", newline="") as schema:
                    self.assertEqual(reader.fieldnames, next(csv.reader(schema)))

    def test_f303_and_single_boot(self):
        boot = m6.parse_run(fixture("f303", 3), "f303")
        self.assertEqual(boot["peer_prio"], 3)
        self.assertIsNone(next(m6.contrasts([boot]))["ci95"])
        self.assertEqual(boot["raw"]["H"][-1], 12499)
        with self.assertRaisesRegex(ValueError, "banner"):
            m6.parse_run(self.log, "f303")

    def test_reject_corruption(self):
        for old, new, why in [
            ("m6 complete\n", "", "missing m6 complete"),
            ("bench complete", "", "missing bench complete"),
            ("peer_prio=1", "peer_prio=2", "meta"),
            ("m5_rpc_rtt_64b", "bogus", "unexpected"),
            ("vectors=45", "vectors=44", "replay_start"),
            ("ok=45 fail=0", "ok=44 fail=1", "replay_summary"),
            ("D0 P001", "D0 P002", "duplicate"),
            ("pass=4 fail=0", "pass=3 fail=1", "edge_checks"),
            ("pass=4", "pass=3", "edge_checks"),
            ("irqs=3", "irqs=0", "irqs"),
            (" irqs=3", "", "irqs"),
            ("0xabcde123", "0xabcde124", "checksum"),
            ("timeout=0", "timeout=1", "timeout=1"),
            ("ok=500 fail=0", "ok=499 fail=1", "fail=1"),
            ("start=25", "start=24", "gap"),
            ("vals=100,", "vals=101,", "raw stats"),
            ("deploy=L count", "deploy=D0 count", "duplicate"),
        ]:
            with self.subTest(old=old), self.assertRaisesRegex(ValueError, why):
                m6.parse_run(self.log.replace(old, new, 1), "f411")
        for prefix, why in [("m6_raw:payload=echo_64b deploy=L start=475 ", "500 raw"),
                            ("m6:latency irq=none payload=short_4b ", "incomplete matrix")]:
            with self.assertRaisesRegex(ValueError, why):
                m6.parse_run("\n".join(x for x in self.log.splitlines() if not x.startswith(prefix)), "f411")

    def test_replay_identity_and_consistency(self):
        for d in m6.DEPLOYS:
            bad = self.log.replace(f"{d} P001 Empty", f"{d} P001 Ping")
            self.second.write_text(bad, encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "inconsistent"):
                m6.analyze([self.first, self.second], "f411", SHA, self.out)
            with self.assertRaisesRegex(ValueError, "P001"):
                m6.analyze([self.second], "f411", SHA, self.out)
        self.assertFalse(list(self.out.glob("*.json")))
        self.second.write_text(fixture(peer=3), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "mixed priorities"):
            m6.analyze([self.first, self.second], "f411", SHA, self.out)
        with self.assertRaisesRegex(ValueError, "duplicate run"):
            m6.analyze([self.first, self.first], "f411", SHA, self.out)
        (self.root / "capture_meta.json").write_text(json.dumps({"elf_sha256": "cd" * 32}))
        with self.assertRaisesRegex(ValueError, "ELF mismatch"):
            m6.analyze([self.first], "f411", SHA, self.out)


if __name__ == "__main__":
    unittest.main()
