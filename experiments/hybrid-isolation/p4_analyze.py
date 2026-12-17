"""Plan, decode and independently replay G3-A UART blocks (Python 3 stdlib).

python -B p4_analyze.py CAPTURE [CAPTURE ...] --json summary.json --csv-dir EXPORT
--binary overrides the recorded ELF location for a relocated single-build audit.
The collector uses --plan and --finalize so the wire contract has one definition.
"""
import argparse
import csv
import hashlib
import json
import math
import random
import re
import statistics
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent
CLOCKS = {"f411-nucleo": 84000000, "f303-discovery": 72000000}
SEED, RESAMPLES = 20261217, 10000
P4 = "parse_ok parse_timeout parse_err rx_ok rx_unknown".split()
COUNTERS = P4 + "health_rx_unknown rxov txov line_drop cmd_drop queue".split()
CONDITION = ("board_id build_id source_sha elf_sha256 deployment tuning priority_map "
             "baud suite rate_hz duration_sec seed silent_per_probe echo_bytes "
             "stat_every_probes phase_offset_ms no_flash").split()
INVALID = {"CNC": "ERR unsupported", "LED bad": "ERR led", "PWM 101": "ERR pwm",
           "BOGUS": "ERR unknown"}
BOOT = re.compile(r"boot ok \([^)]+\)|CortexOS\b")
ASYNC = ("health_sample:", "health_task ", "diag:", "board:", "board=", "mpu_audit:",
         "reset=", "MSP=", "VEC ", "cpu=")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def load(path):
    return json.loads(path.read_text(encoding="utf-8-sig"), parse_constant=invalid_number)


def invalid_number(value):
    raise ValueError(f"non-finite number: {value}")


def plan(c):
    """Absolute deadlines avoid accumulating rounding and host scheduling error."""
    suite = c["suite"]
    require(c["board_id"] in CLOCKS and c["deployment"] in ("D0", "L", "L-CPU", "H"),
            "invalid board or deployment")
    require(re.fullmatch("[0-9a-f]{40}", c["source_sha"]), "invalid source SHA")
    require(suite in ("contract", "silent_cpu", "cli_mix", "wire_heavy"), "invalid suite")
    rate, duration = c["rate_hz"], c["duration_sec"]
    require(0 < rate <= 5500 and 6.5 <= duration <= 3600, "invalid rate or duration")
    require(1 <= c["echo_bytes"] <= 187 and c["stat_every_probes"] >= 2
            and c["silent_per_probe"] > 0 and c["phase_offset_ms"] >= 0, "invalid pacing")
    frames = []

    def add(due, command, ending="\r\n"):
        text = command.strip()
        if len(command) > 192:
            expected = "ERR line_drop"
        elif text.startswith("ECHO "):
            expected = text[5:].strip()
        else:
            expected = {**INVALID, "PING": "PONG", "STAT": "STAT"}[text]
        frames.append(dict(due_us=round(due * 1e6), wire=command + ending, expected=expected))

    if suite == "contract":
        commands = ["PING", "  ECHO   keep  inner spaces  ", *INVALID, "STAT",
                    *("ECHO " + ch * (n - 5) for n, ch in zip((191, 192, 193), "ABC")), "PING"]
        for i, command in enumerate(commands):
            # No quiet gap between the overlength line and its recovery PING.
            add(min(i, len(commands) - 2) * 0.25, command)
        duration = len(commands) * 0.25
    elif suite == "silent_cpu":
        lines = math.ceil(duration * rate)
        silent = c["silent_per_probe"]
        cadence = c["stat_every_probes"]
        chunk = max(1, min(4, math.ceil(rate / 1000)))
        for i, start in enumerate(range(0, lines, silent + 1)):
            probe = min(start + silent, lines - 1)
            for line_idx in range(start, probe, chunk):
                frames.append(dict(due_us=round(line_idx / rate * 1e6),
                                   wire=" \n" * min(chunk, probe - line_idx), expected=None))
            command = "STAT" if (i + 1) % cadence == 0 else f"ECHO p{i:04x}"
            add(probe / rate, command, "\n")
    else:
        rng = random.Random(c["seed"])
        cadence = c["stat_every_probes"]
        mix = []
        for i in range(math.ceil(duration * rate)):
            if (i + 1) % cadence == 0:
                command = "STAT"
            else:
                if suite == "wire_heavy":
                    item = c["echo_bytes"]
                else:
                    if not mix:
                        mix = ["PING"] * 5 + list(INVALID) + [8, 32, 120]
                        rng.shuffle(mix)
                    item = mix.pop()
                command = ("ECHO " + f"{i:08x}".ljust(item, "x")[-item:]
                           if isinstance(item, int) else item)
            add(i / rate, command)
    add(duration + 0.7, "STAT")
    data = "".join(f["wire"] for f in frames).encode("ascii")
    return dict(frames=frames, input_sha256=sha(data), duration_us=round(duration * 1e6),
                traffic_bytes=len(data) - len(frames[-1]["wire"]))


def fields(line):
    pairs = [token.split("=", 1) for token in line.split()[1:]]
    require(all(len(p) == 2 for p in pairs), f"malformed: {line}")
    result = {k: int(v) if v.isdecimal() else v for k, v in pairs}
    require(len(result) == len(pairs), f"duplicate field: {line}")
    return result


def snapshot(line, live):
    data = fields(line)
    numeric = "feeds live hb stale stack_warn rx tx rxov txov rxerr".split()
    optional = ["line_drop", "cmd_drop"]
    if line.startswith("STAT "):
        numeric += "txerr txrec queue rx_pending tx_pending".split()
    else:
        optional += "txerr txrec queue".split()
    require(all(isinstance(data.get(k), int) for k in numeric)
            and all(isinstance(data.get(k), int) or data.get(k) == "unknown" for k in optional)
            and (data["line_drop"] == "unknown") == (data["cmd_drop"] == "unknown")
            and re.fullmatch(r"\d+ms", str(data.get("uptime")))
            and data.get("reset") and data.get("wd") == "true" and data["live"] == live,
            f"invalid snapshot: {line}")
    data["uptime_ms"] = int(data.pop("uptime")[:-2])
    return data


def task(line):
    m = re.fullmatch(
        r"TASK pid=(\d+) state=\w+ prio=(\d+)/\d+ runtime=(\d+) stack_used=(\d+)/(\d+)w "
        r"stack_free_low=(\d+)w hb=(?:true|false) age=\d+ timeout=\d+ stale=false warn=false", line)
    require(m, f"invalid TASK: {line}")
    pid, prio, runtime, used, size, free = map(int, m.groups())
    require(free > 64 and used + free == size, f"invalid stack: {line}")
    return dict(pid=pid, prio=prio, runtime=runtime, stack_used_words=used,
                stack_size_words=size, stack_free_low_words=free, stale=False, warn=False)


def parse_lines(raw, times, c):
    """Collapse a multi-line STAT into a single response at its terminal LF."""
    text = raw.decode("ascii").lstrip("\0")
    banners = len(BOOT.findall(text))
    require(banners == 1, "missing or repeated boot banner")
    require(not re.search(r"reset=(?:iwdg|wwdg)|fault|memmanage|panic", text, re.I),
            "watchdog reset or fault")
    require(not re.search(r"\b(?:stale|stale_tasks|stack_warn|stack_warning_tasks|warn|log_drop)="
                          r"(?:[1-9]\d*|true)\b", text), "stale, stack warning or log drop")
    require(text.endswith("\n") and text.count("\n") == len(times), "truncated or mistimed log")
    board = c["board_id"]
    live = 6 if c["deployment"] == "H" else 5  # includes idle
    replies, health, stats, drops = [], [], [], []
    current = None
    for line, us in zip(text.split("\n"), times):
        line = line.rstrip("\r")
        if BOOT.search(line):
            require(line == f"boot ok ({board[:4].upper()})" or line.startswith("CortexOS"),
                    "board mismatch")
        elif line.startswith("board="):
            require(line.split()[0] == f"board={board}", "board mismatch")
        elif line.startswith("cpu="):
            require(line == f"cpu={CLOCKS[board]}Hz", "clock mismatch")
        elif line.startswith("health:"):
            health.append(dict(snapshot(line, live), recv_end_us=us))
        elif line == "ERR line_drop":
            drops.append(us)
        elif line.startswith(ASYNC) or not line:
            continue
        elif line.startswith("STAT "):
            require(current is None, "incomplete STAT")
            current = dict(stat=snapshot(line, live), tasks=[], p4stat=None, header_us=us)
        elif line.startswith("TASK "):
            require(current is not None, "orphan TASK")
            current["tasks"].append(task(line))
        elif line.startswith("P4STAT "):
            require(current is not None and c["deployment"] != "D0", "unexpected P4STAT")
            p = fields(line)
            require(set(p) == set(P4) and all(isinstance(v, int) for v in p.values()),
                    "invalid P4STAT")
            current["p4stat"] = p
        else:
            require(current is None, "interrupted STAT")
            replies.append((line, us))
        if current and (current["p4stat"] or
                        (c["deployment"] == "D0" and len(current["tasks"]) == live)):
            require(sorted(t["pid"] for t in current["tasks"]) == list(range(live)),
                    "missing or duplicate TASK")
            stats.append(current)
            replies.append(("STAT", us))
            current = None
    require(current is None and stats, "missing or incomplete STAT")
    require(health, "missing health:")
    return replies, health, stats, drops, banners


def match(frames, sends, replies, drops, suite):
    # A missing reply must not shift all subsequent signatures. Advance only
    # to an already sent compatible request; identical signatures stay FIFO.
    rows = [dict(send_end_us=t, expected=f["expected"], received=None, recv_end_us=None,
                 latency_ms=None, status="timed_out") for f, t in zip(frames, sends)
            if f["expected"] is not None]
    pending = list(range(len(rows) - 1))
    probes = {}
    if suite == "silent_cpu":
        probes = {rows[i]["expected"]: i for i in pending if rows[i]["expected"] != "STAT"}
    if suite == "contract":
        require(len(drops) == 1, "contract: expected one ERR line_drop")
        drop = next(i for i in pending if rows[i]["expected"] == "ERR line_drop")
        pending.remove(drop)
        replies = replies + [("ERR line_drop", drops[0])]
    pos = 0
    unattributed = []
    for value, us in replies:
        if value == "ERR line_drop":
            index = drop
        elif suite == "silent_cpu" and value != "STAT":
            if value in ("ERR parse_service", "ERR parse_timeout"):
                # A parse error may be from a silent line or a probe.
                unattributed.append(dict(received=value, recv_end_us=us))
                continue
            # A tagged reply can never stand in for a dropped probe or STAT.
            require(value in probes, "unsolicited reply")
            index = probes[value]
            pos = max(pos, index + 1)
        elif us >= sends[-1]:
            index = len(rows) - 1
        else:
            require(pos < len(pending) and rows[pending[pos]]["send_end_us"] <= us,
                    "unsolicited reply")
            index = pending[pos]
            for i in range(pos, len(pending)):
                candidate = pending[i]
                if rows[candidate]["send_end_us"] > us:
                    break
                if rows[candidate]["expected"] == value:
                    index, pos = candidate, i
                    break
            pos += 1
        row = rows[index]
        sent = row["send_end_us"]
        require(row["received"] is None and us >= sent, "unexpected or early reply")
        row.update(received=value, recv_end_us=us, latency_ms=(us - sent) / 1000,
                   status="matched" if value == row["expected"] else "mismatched")
    return rows, unattributed


def decode(record, raw):
    c = record["capture"]
    schedule = plan(c)
    frames = schedule["frames"]
    require(record["input_sha256"] == schedule["input_sha256"], "input SHA-256 mismatch")
    require(record["raw_sha256"] == sha(raw), "raw SHA-256 mismatch")
    sends, times = record["send_end_us"], record["recv_end_us"]
    start, end = record["start_us"], record["end_us"]
    for seq in (sends, times):
        require(all(type(t) is int and t >= 0 for t in seq) and seq == sorted(seq),
                "invalid host timestamps")
    require(len(sends) == len(frames) and sends[-2] <= end and sends[-1] >= end + 699999
            and end >= start + schedule["duration_us"] - 1
            and start >= 399999 + 1000 * c["phase_offset_ms"]
            and all(t >= start + f["due_us"] - 1 for f, t in zip(frames, sends)),
            "invalid schedule")
    replies, health, stats, drops, banners = parse_lines(raw, times, c)
    require(banners == record["boot_banner_count"], "boot count mismatch")
    if c["suite"] != "contract":
        require(health[-1]["recv_end_us"] >= start, "missing health: after traffic started")
    rows, unattributed = match(frames, sends, replies, drops, c["suite"])
    traffic = rows[:-1]  # diagnostic STAT is required, not a traffic sample
    lat = sorted(r["latency_ms"] for r in traffic if r["status"] == "matched")
    counts = {s: sum(r["status"] == s for r in traffic)
              for s in ("matched", "mismatched", "timed_out")}
    counts.update(expected=len(traffic), received=len(traffic) - counts["timed_out"])
    latency = {k: lat[math.ceil(len(lat) * p) - 1] if lat else None
               for k, p in (("p50", 0.50), ("p95", 0.95), ("max", 1))}
    minimum = {}
    for stat in stats:
        for t in stat["tasks"]:
            key = str(t["pid"])
            free = t["stack_free_low_words"] * 4
            minimum[key] = min(minimum.get(key, free), free)
    final = stats[-1]
    offered = sum(f["wire"].count("\n") for f in frames[:-1])
    # Includes silent lines, not just the solicited frames. CNC bypasses the
    # service and the deliberate framing rejection is not a parser request.
    parser_inputs = sum(f["wire"].count("\n") for f in frames[:-1]
                        if f["expected"] not in ("ERR unsupported", "ERR line_drop"))
    p = final["p4stat"]
    parser_rate = (p["parse_ok"] - 1) / parser_inputs if p and parser_inputs else None
    return dict(boot_banner_count=banners, replies=rows, counts=counts,
                unattributed_parse_errors=unattributed, parser_completion_rate=parser_rate,
                latency_ms=dict(latency, count=len(lat)),
                completion_rate=counts["matched"] / len(traffic), offered_commands=offered,
                achieved_hz=offered * 1e6 / (end - start), final_stat=final["stat"],
                final_header_us=final["header_us"], tasks=final["tasks"], p4stat=final["p4stat"],
                min_stack_free_bytes=minimum, health=health, line_drop_events=len(drops),
                health_rx_unknown=sum(h["line_drop"] == "unknown" for h in health),
                health_during_traffic=sum(start <= h["recv_end_us"] <= end for h in health))


def validate(c, result):
    rows, stat, p = result["replies"], result["final_stat"], result["p4stat"]
    require(rows[-1]["status"] == "matched" and result["final_header_us"] >= rows[-1]["send_end_us"],
            "missing quiet final STAT")
    for r in rows:
        require(r["status"] != "mismatched" or r["received"] in ("ERR parse_service", "ERR parse_timeout"),
                f"semantic mismatch: {r['expected']} vs {r['received']}")
    if p:
        total = p["parse_ok"] + p["parse_timeout"] + p["parse_err"]
        require(p["parse_ok"] >= 1 and total <= result["offered_commands"] + 1,
                "invalid parser completions")
        rate = result["parser_completion_rate"]
        require(rate is None or 0 <= rate <= 1, "invalid parser completion rate")
        require(p["rx_ok"] + p["rx_unknown"] == sum(r["received"] == "STAT" for r in rows),
                "inconsistent RX RPC count")
        errors = result["unattributed_parse_errors"] + rows
        for name, reply in (("parse_timeout", "ERR parse_timeout"), ("parse_err", "ERR parse_service")):
            require(p[name] == sum(r["received"] == reply for r in errors),
                    f"inconsistent {name} count")
    if c["suite"] == "contract":
        require(result["completion_rate"] == 1 and stat["line_drop"] == 1
                and all(stat[k] == 0 for k in ("cmd_drop", "rxov", "txov", "queue")),
                "contract: framing, CLI or recovery failure")
        # CNC bypasses ParseService; the 193 B line is discarded before dispatch.
        if p:
            require(p["parse_ok"] == len(rows) - 2 and
                    p["parse_timeout"] == p["parse_err"] == p["rx_unknown"] == 0,
                    "contract: P4 counter mismatch")


def finalize(path):
    record = load(path)
    result = decode(record, path.with_suffix(".raw.log").read_bytes())
    record["result"] = result
    path.write_text(json.dumps(record, allow_nan=False), encoding="utf-8")
    validate(record["capture"], result)


def audit(directory, binary=None):
    meta = load(directory / "capture_meta.json")
    c = meta["capture"]
    elf = binary or Path(c["binary"])
    require(sha(elf.read_bytes()) == c["elf_sha256"], f"ELF SHA-256 mismatch: {elf}")
    count = c["blocks"]
    require(count > 0 and meta["completed_blocks"] == count == len(meta["block_sha256"]),
            "incomplete capture")
    bases = [f"block_{i:02}" for i in range(1, count + 1)]
    for ext in (".json", ".raw.log"):
        require({p.name for p in directory.glob("block_*" + ext)} == {b + ext for b in bases},
                f"missing or extra {ext} blocks")
    for i, base in enumerate(bases, 1):
        path = directory / (base + ".json")
        raw = directory / (base + ".raw.log")
        try:
            data = path.read_bytes()
            require(sha(data) == meta["block_sha256"][i - 1], "block SHA-256 mismatch")
            record = json.loads(data, parse_constant=invalid_number)
            require(record["capture"] == c and record["block"] == i, "metadata mismatch")
            result = decode(record, raw.read_bytes())
            validate(c, result)
            require(result == record["result"], "raw/JSON result mismatch")
        except (ValueError, KeyError, TypeError) as exc:
            raise ValueError(f"{path}: {exc}") from exc
        yield dict(path=str(raw), block=i, input_sha256=record["input_sha256"], capture=c,
                   **{k: v for k, v in result.items() if k != "replies"})


def estimate(values):
    # Do not silently exclude blocks with zero successful responses.
    if None in values:
        return dict(median=None, ci95=None)
    ci = None
    n = len(values)
    if n > 1:
        rng = random.Random(SEED)
        samples = sorted(statistics.median(rng.choices(values, k=n)) for _ in range(RESAMPLES))
        tail = RESAMPLES // 40
        ci = [samples[tail - 1], samples[-tail - 1]]
    return dict(median=statistics.median(values), ci95=ci)


def summarize(blocks):
    counts = {k: sum(b["counts"][k] for b in blocks) for k in blocks[0]["counts"]}
    counters = {}
    for key in COUNTERS:
        values = [(b["p4stat"] or {}).get(key) if key in P4 else
                  b[key] if key == "health_rx_unknown" else b["final_stat"][key] for b in blocks]
        unknown = sum(not isinstance(v, int) for v in values)
        counters[key] = dict(total=None if unknown else sum(values),
                             median=None if unknown else statistics.median(values), unknown=unknown)
    return dict(condition={k: blocks[0]["capture"][k] for k in CONDITION},
                blocks=blocks, counts=counts, counters=counters,
                completion_rate=estimate([b["completion_rate"] for b in blocks]),
                parser_completion_rate=estimate([b["parser_completion_rate"] for b in blocks]),
                pooled_completion_rate=counts["matched"] / counts["expected"],
                latency_ms={k: estimate([b["latency_ms"][k] for b in blocks])
                            for k in ("p50", "p95", "max")},
                min_stack_free_bytes={pid: min(b["min_stack_free_bytes"][pid] for b in blocks)
                                      for pid in blocks[0]["min_stack_free_bytes"]})


def analyze(directories, binary=None):
    groups = defaultdict(list)
    seen = set()
    for directory in directories:
        for block in audit(directory, binary):
            c = block["capture"]
            identity = (c["created_utc"], c["elf_sha256"], block["block"])
            require(identity not in seen, "duplicate block")
            seen.add(identity)
            groups[tuple(c[k] for k in CONDITION)].append(block)
    require(groups, "no blocks")
    return dict(bootstrap_seed=SEED, resamples=RESAMPLES,
                conditions=[summarize(blocks) for blocks in groups.values()])


def markdown(report):
    def fmt(metric):
        value, ci = metric["median"], metric["ci95"]
        if value is None:
            return "NA"
        return f"{value:.5g}" + (f" [{ci[0]:.5g}, {ci[1]:.5g}]" if ci else "")

    lines = ["Block medians [95% bootstrap CI]; E2E milliseconds for matched replies. "
             "Reply completion includes missing probes; parser completion includes silent lines. "
             "Quiet final STAT excluded.", "",
             "| # | Board / build | Suite / Hz / phase ms | Blocks | Matched / expected | "
             "Reply completion | Parser completion | p50 | p95 | max | Min stack bytes by PID |",
             "|---|---|---|---:|---:|---|---|---|---|---|---|"]
    for n, group in enumerate(report["conditions"], 1):
        c, counts = group["condition"], group["counts"]
        lat = " | ".join(fmt(group["latency_ms"][k]) for k in ("p50", "p95", "max"))
        stack = " ".join(f"{k}:{v}" for k, v in group["min_stack_free_bytes"].items())
        lines.append(f"| {n} | {c['board_id']} / {c['build_id']} | {c['suite']} / {c['rate_hz']} / "
                     f"{c['phase_offset_ms']} | {len(group['blocks'])} | "
                     f"{counts['matched']} / {counts['expected']} | {fmt(group['completion_rate'])} | "
                     f"{fmt(group['parser_completion_rate'])} | {lat} | {stack} |")
    lines += ["", "Counters: total / block median. NA means absent or unknown.", "",
              "| # | " + " | ".join(COUNTERS) + " |", "|---|" + "---|" * len(COUNTERS)]
    for n, group in enumerate(report["conditions"], 1):
        cells = ["NA" if v["total"] is None else f"{v['total']} / {v['median']}"
                 for v in group["counters"].values()]
        lines.append(f"| {n} | " + " | ".join(cells) + " |")
    return "\n".join(lines) + "\n"


def export_csv(directory, report):
    directory.mkdir(parents=True, exist_ok=True)
    rows, memory, builds = [], {}, {}
    for group in report["conditions"]:
        for block in group["blocks"]:
            c = block["capture"]
            key = c["build_id"]
            identity = (c["board_id"], c["elf_sha256"], c["deployment"], c["tuning"])
            require(builds.setdefault(key, identity) == identity, f"ambiguous build_id: {key}")
            ident = f"{key}-{c['created_utc']}-{block['block']:02}"
            rows.append(dict(run_id=ident, block_id=ident, board_id=c["board_id"],
                             source_sha=c["source_sha"], elf_sha256=c["elf_sha256"],
                             input_sha256=block["input_sha256"], firmware_tag=key,
                             clock_hz=CLOCKS[c["board_id"]], flash_ws=2,
                             art="prefetch_only_no_art" if c["board_id"] == "f303-discovery"
                             else "prefetch+icache+dcache",
                             deployment=c["deployment"], tuning=c["tuning"], workload=c["suite"],
                             irq_mode="uart", offered_rate=c["rate_hz"], priority_map=c["priority_map"],
                             trace_mode="off", warmup_n=0, samples_n=block["counts"]["expected"],
                             reset_reason=block["final_stat"]["reset"], raw_log_path=block["path"],
                             status="ok"))
            minimum = min(block["min_stack_free_bytes"].values())
            old = memory.setdefault(key, dict(build_id=key, deployment=c["deployment"],
                                              tuning=c["tuning"], min_stack_free_bytes=minimum))
            old["min_stack_free_bytes"] = min(old["min_stack_free_bytes"], minimum)
    for name in ("runs.csv", "memory.csv"):
        require(not (directory / name).exists(), f"refusing to overwrite {directory / name}")
    for name, records in (("runs.csv", rows), ("memory.csv", memory.values())):
        with (ROOT / name).open(encoding="utf-8-sig") as template:
            header = next(csv.reader(template))
        with (directory / name).open("x", encoding="utf-8", newline="") as out:
            writer = csv.DictWriter(out, fieldnames=header)
            writer.writeheader()
            writer.writerows(records)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("directories", type=Path, nargs="*")
    ap.add_argument("--binary", type=Path)
    ap.add_argument("--json", type=Path, help="JSON output (default: stdout)")
    ap.add_argument("--markdown", type=Path, help="Markdown output (default: stderr)")
    ap.add_argument("--csv-dir", type=Path, help="export runs.csv and memory.csv helper rows")
    internal = ap.add_mutually_exclusive_group()
    internal.add_argument("--plan", type=Path, help=argparse.SUPPRESS)
    internal.add_argument("--finalize", type=Path, help=argparse.SUPPRESS)
    args = ap.parse_args()
    try:
        if args.plan:
            print(json.dumps(plan(load(args.plan)["capture"])))
            return
        if args.finalize:
            finalize(args.finalize)
            return
        report = analyze(args.directories, args.binary)
        if args.csv_dir:
            export_csv(args.csv_dir, report)
        for path, text, stream in ((args.json, json.dumps(report, indent=2, allow_nan=False) + "\n", sys.stdout),
                                   (args.markdown, markdown(report), sys.stderr)):
            if path:
                with path.open("x", encoding="utf-8") as out:
                    out.write(text)
            else:
                stream.write(text)
    except (OSError, ValueError, KeyError, TypeError) as exc:
        ap.error(str(exc))


if __name__ == "__main__":
    main()
