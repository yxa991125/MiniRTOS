"""Validate M6 boots and estimate paired latency differences (Python 3.9+)."""
import argparse
import csv
import json
from pathlib import Path
import random
import re
import statistics
import sys
import tempfile

import check
from check import require
from replay import normalize

ROOT = Path(__file__).resolve().parent
DEPLOYS = ("D0", "L", "W", "H")
CLEAN = ("short_4b", "echo_16b", "echo_64b", "echo_84b", "echo_85b", "echo_96b", "echo_192b")
GROUPS = [("none", p) for p in CLEAN] + [("tim2_1khz", p) for p in ("echo_64b", "echo_192b")]
SEED = 20261216
RESAMPLES = 2000
LATENCY = re.compile(
    r"m6:latency irq=(\w+) payload=(\w+) deploy=(D0|L|W|H) "
    r"count=(\d+) ok=(\d+) fail=(\d+) timeout=(\d+) "
    r"min=(\d+)cy avg=(\d+)cy p50=(\d+)cy p95=(\d+)cy max=(\d+)cy "
    r"chk=(0x[0-9a-f]{8})(?: irqs=(\d+))?", re.ASCII)
FIELDS = ("count", "ok", "fail", "timeout", "min", "avg", "p50", "p95", "max")


def parse_run(text, board):
    check.check_run(text, board)
    lines = [line for line in text.splitlines() if line]
    require(lines[-1] == "bench complete", "bench complete must be last")
    require(lines[-2] == "m6 complete", "missing m6 complete")
    m5 = next((line for line in lines if line.startswith("bench:m5_rpc_rtt_64b ")), None)
    require(m5, "missing M5 baseline")
    baseline = check.STATS.fullmatch(m5.split(" ", 1)[1])
    require(baseline and baseline["count"] == "500" and baseline["p50"], "invalid M5 baseline")
    start = lines.index(m5) + 1
    require(not any(line.startswith("m6") for line in lines[:start]), "M6 before M5")
    meta = re.fullmatch(r"m6:meta driver_prio=2 peer_prio=([13]) irq_hz=1000", lines[start])
    require(meta, "missing or invalid m6:meta")
    require(lines[start + 1] == "m6:replay_start vectors=45", "invalid replay_start")
    results = {d: {} for d in DEPLOYS}
    rows = {}
    raw = {d: [] for d in DEPLOYS}
    phase = "replay"
    for line in lines[start + 2:-2]:
        if phase == "replay":
            if line.startswith("m6:replay_summary"):
                require(line == "m6:replay_summary ok=45 fail=0", line)
                require(all(len(r) == 45 for r in results.values()), "incomplete replay")
                phase = "edges"
                continue
            match = re.fullmatch(r"m6_replay:(D0|L|W|H) (P[0-9]{3}) (.+)", line)
            require(match, "malformed replay: " + line)
            d, case, value = match.groups()
            require(case not in results[d], f"duplicate {d} {case}")
            results[d][case] = normalize(value)  # Preserve the space after an empty Echo.
        elif phase == "edges":
            edge = re.fullmatch(r"m6:edge_checks pass=([0-9]+) fail=0", line)
            require(edge and int(edge[1]) >= 4, "invalid edge_checks: " + line)
            phase = "matrix"
        elif line.startswith("m6_raw:"):
            match = re.fullmatch(r"m6_raw:payload=echo_64b deploy=(D0|L|W|H) start=([0-9]+) "
                                 r"vals=([0-9]+(?:,[0-9]+){24})", line)
            require(match, "malformed raw batch: " + line)
            d, offset, values = match.groups()
            require(len(raw[d]) == int(offset), f"raw {d} gap or duplicate at {offset}")
            raw[d].extend(map(int, values.split(",")))
        else:
            match = LATENCY.fullmatch(line)
            require(match, "invalid M6 record: " + line)
            irq, payload, d, *numbers, chk, irqs = match.groups()
            key = (irq, payload, d)
            require((irq, payload) in GROUPS and key not in rows, f"unknown/duplicate {key}")
            row = dict(zip(FIELDS, map(int, numbers)))
            require(row["count"] == row["ok"] == 500 and row["fail"] == row["timeout"] == 0,
                    "failed latency: " + line)
            require(row["min"] <= row["avg"] <= row["max"] <= 0xffffffff and
                    row["min"] <= row["p50"] <= row["p95"] <= row["max"], "bad stats: " + line)
            if irq == "none":
                require(irqs is None, "unexpected irqs: " + line)
            else:
                require(irqs and int(irqs) > 0, "bad irqs: " + line)
            rows[key] = dict(row, chk=chk, irqs=int(irqs) if irqs else None)

    for group in GROUPS:
        require(all((*group, d) in rows for d in DEPLOYS), f"incomplete matrix {group}")
        require(len({rows[group + (d,)]["chk"] for d in DEPLOYS}) == 1, f"checksum mismatch {group}")
    for d, values in raw.items():
        require(len(values) == 500, f"expected 500 raw samples for {d}")
        v = sorted(values)
        row = rows["none", "echo_64b", d]
        require([row[k] for k in FIELDS[4:]] == [v[0], sum(v) // 500, v[250], v[475], v[-1]],
                f"raw stats mismatch for {d}")
    return dict(peer_prio=int(meta[1]), replay=results, rows=rows, raw=raw,
                m5={k: int(v) for k, v in baseline.groupdict().items() if v})


def validate_replays(results, board, digest, out):
    _, vector_hash = check.validate_vectors()
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out) as folder:
        paths = []
        for d in DEPLOYS:
            record = dict(deployment=d, binary_sha256=digest, vector_sha256=vector_hash,
                          results=[dict(case_id=k, actual=v) for k, v in sorted(results[d].items())])
            path = Path(folder) / f"{d.lower()}_{board}_replay.json"
            path.write_bytes((json.dumps(record, indent=2) + "\n").encode())
            check.check_replay(path)
            paths.append(path)
        for path in paths:
            path.replace(out / path.name)
    return vector_hash


def contrasts(boots):
    # The same resampled boot indices are used for every paired contrast.
    rng = random.Random(SEED)
    n = len(boots)
    indices = [rng.choices(range(n), k=n) for _ in range(RESAMPLES)] if n > 1 else []
    tail = RESAMPLES // 40  # nearest-rank 2.5% and 97.5% endpoints
    for irq, payload in GROUPS:
        for metric in ("p50", "p95"):
            for left, right in zip(DEPLOYS[1:], DEPLOYS):
                delta = [b["rows"][irq, payload, left][metric] - b["rows"][irq, payload, right][metric]
                         for b in boots]
                means = sorted(sum(delta[i] for i in sample) / n for sample in indices)
                yield dict(irq=irq, payload=payload, metric=metric, contrast=f"{left}-{right}",
                           paired_cycles=delta, mean_cycles=statistics.mean(delta),
                           ci95=[means[tail - 1], means[-tail - 1]] if means else None)


def export_csv(directory, boots, board, digest, vector_hash):
    directory.mkdir(parents=True, exist_ok=True)
    for name in ("runs.csv", "observations.csv"):
        require(not (directory / name).exists(), f"refusing to overwrite {directory / name}")

    def writer(file):
        with (ROOT / Path(file.name).name).open(encoding="utf-8-sig") as schema:
            fields = next(csv.reader(schema))
        result = csv.DictWriter(file, fieldnames=fields)
        result.writeheader()
        return result

    with (directory / "runs.csv").open("x", newline="", encoding="utf-8") as runs, \
         (directory / "observations.csv").open("x", newline="", encoding="utf-8") as observations:
        run, obs = writer(runs), writer(observations)
        for i, boot in enumerate(boots, 1):
            block = f"{board}-{digest[:12]}-{i:02d}"
            for irq, payload in GROUPS:
                for d in DEPLOYS:
                    rid = f"{block}-{irq}-{payload}-{d}"
                    run.writerow(dict(run_id=rid, block_id=block, board_id=board, elf_sha256=digest,
                                      input_sha256=vector_hash, firmware_tag="hybrid-m6",
                                      clock_hz=check.BOARD_HZ[board], deployment=d, workload=payload,
                                      irq_mode=irq, priority_map=f"driver=2 peer={boot['peer_prio']}",
                                      warmup_n=16, samples_n=500, raw_log_path=boot["path"], status="ok"))
                    if irq == "none" and payload == "echo_64b":
                        for j, cycles in enumerate(boot["raw"][d]):
                            obs.writerow(dict(run_id=rid, sample_id=j, case_id="P037",
                                              elapsed_cycles=cycles, completed=1, timeouts=0))


def analyze(paths, board, digest, replay_dir, csv_dir=None):
    require(re.fullmatch("[0-9a-f]{64}", digest), "invalid ELF SHA-256")
    require(paths, "no run_*.log files")
    require(len(set(p.resolve() for p in paths)) == len(paths), "duplicate run path")
    boots = []
    for path in paths:
        try:
            meta = path.parent / "capture_meta.json"
            if meta.exists():
                capture = check.read(meta)
                require(isinstance(capture, dict) and capture.get("elf_sha256") == digest,
                        "capture ELF mismatch")
            boot = parse_run(path.read_text(encoding="utf-8-sig"), board)
            if boots:
                require(boot["peer_prio"] == boots[0]["peer_prio"], "mixed priorities")
                require(boot["replay"] == boots[0]["replay"], "inconsistent replay")
        except ValueError as e:
            raise ValueError(f"{path}: {e}") from e
        boots.append(dict(boot, path=str(path)))
    vector_hash = validate_replays(boots[0]["replay"], board, digest, replay_dir)
    if csv_dir:
        export_csv(csv_dir, boots, board, digest, vector_hash)
    return dict(board=board, elf_sha256=digest, vector_sha256=vector_hash,
                peer_prio=boots[0]["peer_prio"], seed=SEED, resamples=RESAMPLES,
                boots=[dict(path=b["path"], m5_rpc_rtt_64b=b["m5"],
                            latency=[dict(irq=k[0], payload=k[1], deploy=k[2], **v)
                                     for k, v in b["rows"].items()]) for b in boots],
                contrasts=list(contrasts(boots)))


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("logs", nargs="+", type=Path, help="log files or capture directories")
    ap.add_argument("--board", choices=check.BOARD_HZ, required=True)
    ap.add_argument("--elf-sha256", type=str.lower, required=True)
    ap.add_argument("--replay-dir", type=Path, default=ROOT / "replays")
    ap.add_argument("--summary-json", type=Path)
    ap.add_argument("--export-csv-dir", type=Path)
    args = ap.parse_args()
    paths = []
    for x in args.logs:
        batch = sorted(x.glob("run_*.log")) if x.is_dir() else [x]
        require(batch, f"{x}: no run_*.log files")
        paths.extend(batch)
    summary = analyze(paths, args.board, args.elf_sha256, args.replay_dir, args.export_csv_dir)
    if args.summary_json:
        args.summary_json.write_bytes((json.dumps(summary, indent=2) + "\n").encode())
    baseline = statistics.median(b["m5_rpc_rtt_64b"]["p50"] for b in summary["boots"])
    print(f"{args.board} boots={len(paths)} peer={summary['peer_prio']} M5 median p50={baseline}cy")
    print("Paired mean p50 differences (cycles), boot bootstrap 95% CI")
    for irq, payload in GROUPS:
        fields = []
        for c in summary["contrasts"]:
            if (c["irq"], c["payload"], c["metric"]) == (irq, payload, "p50"):
                ci = c["ci95"]
                interval = f"[{ci[0]:.1f},{ci[1]:.1f}]" if ci else "NA"
                fields.append(f"{c['contrast']}={c['mean_cycles']:.1f} {interval}")
        print(irq, payload, *fields)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError) as error:
        sys.exit(f"REVIEW: {error}")
