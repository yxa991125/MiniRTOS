"""Synthetic G3-A protocol fixtures only. No devices, probes or measured data."""
import csv
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import p4_analyze as p4


def config(suite="contract", deployment="L", **changes):
    c = dict(board_id="f411-nucleo", build_id="f411-L-T", deployment=deployment,
             source_sha="a" * 40, tuning="T", priority_map="1 2 3 4", baud=115200,
             suite=suite, duration_sec=6.5, rate_hz=8, seed=20261217, silent_per_probe=15,
             echo_bytes=120, stat_every_probes=3, phase_offset_ms=0, no_flash=False,
             created_utc=suite, blocks=1)
    return dict(c, **changes)


def fixture(c, lost=(), unknown=False, delay=1000):
    schedule = p4.plan(c)
    start = 400000 + c["phase_offset_ms"] * 1000
    frames = schedule["frames"]
    sends = [start + f["due_us"] for f in frames]
    live = 6 if c["deployment"] == "H" else 5
    board = c["board_id"]
    events = [(0, ""), (1, f"boot ok ({board[:4].upper()})"),
              (2, "reset=software"), (3, f"cpu={p4.CLOCKS[board]}Hz")]
    header = (f"reset=software wd=true feeds=20 live={live} hb={live-1} stale=0 stack_warn=0 "
              "rx=123 tx=246 rxov=0 txov=0 rxerr=0 txerr=0 txrec=0")
    drops = "unknown" if unknown else 0
    events.append((5000000, f"health: uptime=5000ms {header} line_drop={drops} cmd_drop={drops} queue=0"))
    events.append((5000020, "health_sample: known=5 unknown=0 stale=0 oldest_age=0ms steps=1 log_drop=0"))
    parses = stats = line_drop = cmd_drop = 0
    for i, frame in enumerate(frames):
        t = sends[i] + delay
        wire = frame["wire"]
        if i in lost:
            cmd_drop += wire.count("\n")
            continue
        if frame["expected"] is None:
            parses += wire.count("\n")
            continue
        command = wire.strip()
        if len(command) > 192:
            line_drop += 1
            events.append((t + 50, "ERR line_drop"))  # async, after recovery PONG
            continue
        parses += command != "CNC"
        if command != "STAT":
            response = {"CNC": "ERR unsupported", "LED bad": "ERR led", "PWM 101": "ERR pwm",
                        "BOGUS": "ERR unknown", "PING": "PONG"}.get(command, command[5:].strip())
            events.append((t, response))
            continue
        stats += 1
        events.append((t, f"STAT uptime={t//1000}ms {header} rx_pending=0 tx_pending=0 "
                       f"line_drop={line_drop} cmd_drop={cmd_drop} queue=0"))
        events.append((t + 1, "health_task pid=1 state=Blocked"))
        events.append((t + 2, "diag: trace create=1"))
        for pid in range(live):
            events.append((t + 3 + pid, f"TASK pid={pid} state=Ready prio=1/1 runtime=33 "
                           f"stack_used={28+pid}/128w stack_free_low={100-pid}w "
                           "hb=true age=0 timeout=1000 stale=false warn=false"))
        if c["deployment"] != "D0":
            events.append((t + 12, f"P4STAT parse_ok={parses} parse_timeout=0 parse_err=0 "
                           f"rx_ok={stats} rx_unknown=0"))
    times, lines = zip(*sorted(events))
    raw = ("\r\n".join(lines) + "\r\n").encode()
    return dict(capture=c, block=1, boot_banner_count=1, input_sha256=schedule["input_sha256"],
                raw_sha256=p4.sha(raw), start_us=start, end_us=start + schedule["duration_us"],
                send_end_us=sends, recv_end_us=list(times)), raw


def replay(record, raw):
    result = p4.decode(dict(record, raw_sha256=p4.sha(raw)), raw)
    p4.validate(record["capture"], result)
    return result


class P4Tests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def capture(self, suite="cli_mix", blocks=1):
        directory = self.root / suite
        directory.mkdir()
        elf = directory / "test.elf"
        elf.write_bytes(b"\x7fELF synthetic test input")
        c = config(suite, blocks=blocks, binary=str(elf), elf_sha256=p4.sha(elf.read_bytes()))
        hashes = []
        for i in range(1, blocks + 1):
            record, raw = fixture(c, delay=1000*i)
            path = directory / f"block_{i:02}.json"
            path.with_suffix(".raw.log").write_bytes(raw)
            path.write_text(json.dumps(dict(record, block=i)), encoding="utf-8")
            p4.finalize(path)
            hashes.append(p4.sha(path.read_bytes()))
        meta = dict(capture=c, completed_blocks=blocks, block_sha256=hashes)
        (directory / "capture_meta.json").write_text(json.dumps(meta), encoding="utf-8")
        return directory

    def test_contract_boundaries_and_recovery(self):
        c = config()
        frames = p4.plan(c)["frames"]
        self.assertEqual([len(f["wire"].rstrip()) for f in frames[-5:-2]], [191, 192, 193])
        self.assertEqual(frames[-2]["wire"], "PING\r\n")
        result = replay(*fixture(c))
        self.assertEqual(result["completion_rate"], 1)
        self.assertEqual(result["p4stat"]["parse_ok"], 10)
        self.assertEqual(result["final_stat"]["line_drop"], 1)
        self.assertEqual(result["replies"][-1]["latency_ms"], 1.012)
        self.assertEqual(result["tasks"][1]["runtime"], 33)
        self.assertEqual(result["min_stack_free_bytes"]["4"], 384)

    def test_contract_rejects_bad_echo_drop_or_recovery(self):
        record, raw = fixture(config())
        for old, new in ((b"A"*186, b"A"*185), (b"B"*187, b"B"*186),
                         (b"keep  inner", b"keep inner"), (b"line_drop=1", b"line_drop=0"),
                         (b"ERR unsupported", b"ERR unknown"), (b"ERR line_drop", b"ERR led")):
            with self.subTest(old=old), self.assertRaises(ValueError):
                replay(record, raw.replace(old, new))
        with self.assertRaises(ValueError):
            replay(*fixture(config(), lost=[10]))

    def test_d0_and_remote_terminal_line(self):
        for deployment, expected_latency in (("H", 1.012), ("D0", 1.007)):
            record, raw = fixture(config(deployment=deployment, board_id="f303-discovery"))
            result = replay(record, raw)
            self.assertEqual(result["replies"][-1]["latency_ms"], expected_latency)
            self.assertEqual(result["p4stat"] is None, deployment == "D0")
            with self.assertRaises(ValueError):
                replay(record, raw.replace(b"TASK pid=3", b"TASK pid=2"))
            if deployment == "H":
                with self.assertRaises(ValueError):
                    replay(record, raw.replace(b"P4STAT ", b"diag: "))

    def test_missing_middle_and_last_reply_stay_in_denominator(self):
        result = replay(*fixture(config("wire_heavy"), lost=[1, 51]))
        self.assertEqual(result["counts"], dict(expected=52, received=50, matched=50,
                                                mismatched=0, timed_out=2))
        self.assertEqual(result["completion_rate"], 50 / 52)
        self.assertEqual(result["latency_ms"]["count"], 50)
        self.assertEqual(result["final_stat"]["cmd_drop"], 2)
        self.assertEqual(result["replies"][1]["status"], "timed_out")

    def test_zero_completions_are_not_zero_latency(self):
        c = config("silent_cpu")
        lost = [i for i, f in enumerate(p4.plan(c)["frames"][:-1]) if f["expected"] is not None]
        result = replay(*fixture(c, lost=lost))
        self.assertEqual(result["completion_rate"], 0)
        self.assertEqual(result["counts"]["timed_out"], 4)
        self.assertIsNone(result["latency_ms"]["p50"])
        self.assertIsNone(p4.estimate([None, 1])["median"])

    def test_unknown_health_and_phase(self):
        result = replay(*fixture(config("silent_cpu", phase_offset_ms=350), unknown=True))
        self.assertEqual(result["health"][0]["line_drop"], "unknown")
        self.assertEqual(result["health"][0]["cmd_drop"], "unknown")
        self.assertEqual(result["health_rx_unknown"], 1)
        self.assertEqual(result["health_during_traffic"], 1)
        self.assertEqual(result["final_stat"]["line_drop"], 0)

    def test_silent_parse_errors_not_assigned_to_probe(self):
        record, raw = fixture(config("silent_cpu"))
        raw = raw.replace(b"p0000", b"ERR parse_timeout\r\np0000", 1)
        record["recv_end_us"].insert(4, record["recv_end_us"][4])
        raw = raw.replace(b"parse_ok=53", b"parse_ok=52").replace(
            b"parse_ok=48", b"parse_ok=47").replace(b"parse_timeout=0", b"parse_timeout=1")
        result = replay(record, raw)
        self.assertEqual(len(result["unattributed_parse_errors"]), 1)
        self.assertEqual(result["completion_rate"], 1)
        self.assertEqual(result["parser_completion_rate"], 51 / 52)

    def test_reset_fault_liveness_and_missing_data(self):
        record, raw = fixture(config())
        for old, new in ((b"reset=software", b"reset=iwdg"), (b"diag:", b"HardFault:"),
                         (b"diag:", b"boot ok (F411)"), (b"diag:", b"CortexOS"),
                         (b"stale=0", b"stale=2"), (b"warn=false", b"warn=true"),
                         (b"stack_warn=0", b"stack_warn=1"), (b"health:", b"diag:"),
                         (b"STAT uptime", b"diag: uptime"), (b"log_drop=0", b"log_drop=1")):
            with self.subTest(new=new), self.assertRaises(ValueError):
                replay(record, raw.replace(old, new, 1))

    def test_deterministic_wire_and_pacing(self):
        c = config("silent_cpu", rate_hz=5500, silent_per_probe=63)
        plan = p4.plan(c)
        frames = plan["frames"]
        self.assertEqual(frames[0]["wire"], " \n" * 4)
        self.assertEqual(frames[16]["wire"], "ECHO p0000\n")
        self.assertEqual(frames[50]["wire"], "STAT\n")
        self.assertEqual(frames[-1]["wire"], "STAT\r\n")
        self.assertEqual(frames[16]["due_us"], round(63 / 5500 * 1e6))
        self.assertEqual(frames[17]["due_us"], round(64 / 5500 * 1e6))
        self.assertEqual(sum(f["wire"].count("\n") for f in frames[:-1]), 35750)
        self.assertGreater(plan["traffic_bytes"] * 10 / 6.5, 115200)
        sparse = p4.plan(dict(c, silent_per_probe=127))
        self.assertLess(sparse["traffic_bytes"] * 10 / 6.5, 115200)
        self.assertEqual(plan["input_sha256"], p4.sha("".join(f["wire"] for f in frames).encode()))
        self.assertEqual(len(p4.plan(config("wire_heavy"))["frames"][0]["expected"]), 120)
        a = config("cli_mix")
        self.assertEqual(p4.plan(a), p4.plan(a))
        self.assertNotEqual(p4.plan(a)["input_sha256"], p4.plan(dict(a, seed=7))["input_sha256"])

    def test_silent_cpu_chunking_and_line_deadlines(self):
        for rate, chunk in ((500, 1), (1000, 1), (2500, 3), (4800, 4)):
            with self.subTest(rate=rate):
                c = config("silent_cpu", rate_hz=rate)
                frames = p4.plan(c)["frames"]
                total = math.ceil(c["duration_sec"] * rate)
                line_idx = 0
                for f in frames[:-1]:
                    n = f["wire"].count("\n")
                    self.assertEqual(f["due_us"], round(line_idx / rate * 1e6))
                    probe = min(line_idx // 16 * 16 + 15, total - 1)
                    if line_idx == probe:
                        i = line_idx // 16
                        expected = "STAT" if (i + 1) % 3 == 0 else f"p{i:04x}"
                        self.assertEqual(f["expected"], expected)
                        self.assertEqual(f["wire"], "STAT\n" if expected == "STAT" else f"ECHO {expected}\n")
                    else:
                        self.assertLessEqual(n, 4)
                        self.assertEqual(n, min(chunk, probe - line_idx))
                        self.assertEqual(f["wire"], " \n" * n)
                        self.assertIsNone(f["expected"])
                    line_idx += n
                self.assertEqual(line_idx, total)

    def test_silent_cpu_matches_exact_probe_after_middle_drop(self):
        c = config("silent_cpu", stat_every_probes=4)
        frames = p4.plan(c)["frames"]
        probes = {f["expected"]: i for i, f in enumerate(frames[:-1]) if f["expected"] is not None}
        record, raw = fixture(c, lost=[probes["p0001"]])
        record["recv_end_us"][raw.splitlines().index(b"p0002")] += 1250
        result = replay(record, raw)
        self.assertEqual(result["counts"], dict(expected=4, received=3, matched=3,
                                                mismatched=0, timed_out=1))
        self.assertEqual(result["offered_commands"], 52)
        self.assertEqual(result["parser_completion_rate"], 51 / 52)
        self.assertEqual(result["final_stat"]["cmd_drop"], 1)
        self.assertEqual(result["latency_ms"], dict(p50=1.012, p95=2.25, max=2.25, count=3))
        rows = result["replies"]
        self.assertEqual([r["expected"] for r in rows], ["p0000", "p0001", "p0002", "STAT", "STAT"])
        for row, status, latency in zip(rows, ("matched", "timed_out", "matched"), (1.0, None, 2.25)):
            self.assertEqual(row["send_end_us"], record["send_end_us"][probes[row["expected"]]])
            self.assertEqual(row["status"], status)
            self.assertEqual(row["latency_ms"], latency)
            self.assertEqual(row["received"], row["expected"] if status == "matched" else None)
        self.assertEqual(rows[-1]["send_end_us"], record["send_end_us"][-1])
        self.assertEqual(rows[-1]["latency_ms"], 1.012)

    def test_silent_cpu_validates_all_frame_timestamps(self):
        record, raw = fixture(config("silent_cpu"))
        sends = record["send_end_us"]
        for bad in (sends[1:], [sends[0], sends[1] - 2, *sends[2:]]):
            with self.assertRaisesRegex(ValueError, "invalid schedule"):
                replay(dict(record, send_end_us=bad), raw)

    def test_silent_cpu_keeps_quiet_stat_separate_from_traffic(self):
        frames = p4.plan(config("silent_cpu"))["frames"]
        sends = [f["due_us"] for f in frames]
        replies = [("STAT", sends[-1] - 1), ("p0003", sends[-1]), ("STAT", sends[-1])]
        rows, _ = p4.match(frames, sends, replies, [], "silent_cpu")
        self.assertEqual(rows[2]["recv_end_us"], sends[-1] - 1)
        self.assertEqual(rows[3]["received"], "p0003")
        self.assertEqual(rows[-1]["recv_end_us"], sends[-1])

    def test_condition_aggregation_and_bootstrap(self):
        dirs = [self.capture(s, blocks=2) for s in ("cli_mix", "wire_heavy", "silent_cpu")]
        report = p4.analyze(dirs)
        self.assertEqual(len(report["conditions"]), 3)
        for group in report["conditions"]:
            self.assertEqual(group["completion_rate"], dict(median=1, ci95=[1, 1]))
            self.assertEqual(group["latency_ms"]["p50"], dict(median=1.5, ci95=[1, 2]))
            self.assertEqual(group["counters"]["health_rx_unknown"]["total"], 0)
            self.assertGreater(group["counters"]["parse_ok"]["total"], 0)
        self.assertEqual(p4.estimate([0, 1, 3]), p4.estimate([0, 1, 3]))
        with self.assertRaisesRegex(ValueError, "duplicate"):
            p4.analyze([dirs[0], dirs[0]])

    def test_hashes_and_raw_json_disagreement(self):
        directory = self.capture()
        path = directory / "block_01.json"
        meta_path = directory / "capture_meta.json"
        original, meta = p4.load(path), p4.load(meta_path)
        for key in ("input_sha256", "raw_sha256", "result"):
            path.write_text(json.dumps(dict(original, **{key: "0"*64})), encoding="utf-8")
            meta["block_sha256"] = [p4.sha(path.read_bytes())]
            meta_path.write_text(json.dumps(meta), encoding="utf-8")
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, "mismatch"):
                p4.analyze([directory])
        (directory / "test.elf").write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "ELF SHA-256"):
            p4.analyze([directory])

    def test_cli_and_csv_schemas(self):
        directory = self.capture()
        out = self.root / "export"
        run = subprocess.run([sys.executable, "-B", str(HERE / "p4_analyze.py"),
                              str(directory), "--csv-dir", str(out)], capture_output=True, text=True)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertIn("cli_mix", run.stderr)
        self.assertEqual(json.loads(run.stdout)["conditions"][0]["counts"]["expected"], 52)
        for name, size in (("runs.csv", 26), ("memory.csv", 15)):
            with (HERE / name).open(encoding="utf-8-sig") as src:
                header = next(csv.reader(src))
            with (out / name).open(encoding="utf-8") as dest:
                schema, data = csv.reader(dest)
            self.assertEqual(schema, header)
            self.assertEqual(len(data), size)
            self.assertEqual(dict(zip(schema, data))["samples_n" if size == 26 else "min_stack_free_bytes"],
                             "52" if size == 26 else "384")


if __name__ == "__main__":
    unittest.main()
