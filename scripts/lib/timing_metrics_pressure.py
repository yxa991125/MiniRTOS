"""Four-STAT pressure evidence. A host read pause is not UART backpressure proof."""
import base64
import json
from pathlib import Path

import timing_calibration as c
import timing_calibration_image as image

SOURCES = ("scripts/lib/timing_metrics_pressure.py", "scripts/lib/timing_metrics_load.py",
           "scripts/test/soak_default_app.ps1", "scripts/lib/app_pressure.ps1", "scripts/lib/app_health.ps1",
           "scripts/lib/app_serial.ps1", "scripts/lib/app_test_image.ps1", "scripts/lib/bridge_protocol.ps1")
BURST = b"STAT\nSTAT\nSTAT\nSTAT\n"


def specification():
    return {"class": "pressure", "body_seconds": 60, "startup_observation_ms": 2500, "health_warmup_ms": 15000,
            "baud": 115200, "burst_base64": base64.b64encode(BURST).decode(), "burst_width": 4,
            "burst_deadline_ms": 3000, "idle_read_ms": 100, "admission_reply_deadline_ms": 1800,
            "retries": 0, "worker_deadline_seconds": 100, "minimum_nominal_window_room_us": 90_000_000,
            "diagnostic_source": "existing health task: 250 ms cycles, 5000 ms periodic reports and existing brief/detailed records",
            "diagnostic_drop_policy": "reported nonsaturated monotonic health producer drops; preserve raw values",
            "flash_allowed": False, "reset_allowed": False, "all_load_classes_covered": False}


def validate_result(directory, plan, base):
    directory = Path(directory)
    c.require(base["class"] == "pressure" and base["observed"] is True, "pressure needs matching shared health evidence")
    c.require(plan["load"] == specification(), "declared pressure load changed")
    read = lambda name: json.loads((directory / name).read_text(encoding="utf-8-sig"))
    pressure = read("pressure_summary.json")
    bursts = [json.loads(s) for s in (directory / "pressure_bursts.jsonl").read_text(encoding="utf-8-sig").splitlines()]
    frames = [json.loads(s) for s in (directory / "stat_frames.jsonl").read_text(encoding="utf-8-sig").splitlines()]
    summary, health = read("summary.json"), read("health_summary.json")
    for key in ("bursts", "remaining", "first_log_drops", "last_log_drops", "diagnostic_drop_delta", "command_queue_peak", "tx_pending_peak"):
        c.uint(pressure[key], 64)
    c.require(pressure["class"] == "pressure" and pressure["remaining"] == 0 and pressure["failure"] is None
              and pressure["bursts"] == len(bursts) >= 2 and len(frames) == len(bursts) * 4 == summary["commands_sent"] == health["stat_frames"],
              "pressure bursts/frames/requests not conserved")
    c.require(0 <= pressure["first_log_drops"] <= pressure["last_log_drops"] < c.MASK
              and pressure["diagnostic_drop_delta"] == pressure["last_log_drops"] - pressure["first_log_drops"],
              "pressure diagnostic loss accounting invalid")
    previous = 0
    for index, burst in enumerate(bursts, 1):
        for key in ("index", "start_ms", "deadline_ms", "completed_ms", "frames", "bytes_written"):
            c.uint(burst[key], 64)
        c.require(burst["index"] == index and burst["frames"] == 4 and burst["bytes_written"] == 20
                  and previous <= burst["start_ms"] < 60_000 and burst["deadline_ms"] == burst["start_ms"] + 3000
                  and burst["start_ms"] <= burst["completed_ms"] < burst["deadline_ms"], "pressure burst incomplete, replayed or late")
        previous = burst["completed_ms"]
    peak_q, peak_tx = 0, 0
    for frame in frames:
        c.require(set(frame["Tasks"]) == {"idle", "command", "rx", "tx", "health"}, "pressure frame missing roles")
        header = frame["Header"]
        for key in ("queue", "tx_pending", "rx_pending"):
            c.uint(header[key])
        c.require(header["queue"] <= 8 and header["tx_pending"] <= 1024 and header["rx_pending"] <= 1024,
                  "pressure queue occupancy exceeds capacity")
        peak_q, peak_tx = max(peak_q, header["queue"]), max(peak_tx, header["tx_pending"])
    c.require(pressure["command_queue_peak"] == peak_q and pressure["tx_pending_peak"] == peak_tx,
              "pressure occupancy summary differs from actual frames")
    journal = [json.loads(s) for s in (directory / "serial.jsonl").read_text(encoding="utf-8-sig").splitlines()]
    writes = [r for r in journal if r.get("phase", "").startswith("pressure-tx-")]
    phases = [name for _ in bursts for name in ("pressure-tx-attempt", "pressure-tx-written")]
    c.require([r["phase"] for r in writes] == phases and all(r["text"] == specification()["burst_base64"]
              and r["encoding"] == "base64" and r["endpoint"] == "app" for r in writes), "pressure raw write ledger incomplete or replayed")
    first_write = next(i for i, row in enumerate(journal) if row.get("phase") == "pressure-tx-attempt")
    drops = []
    for row in journal[first_write:]:
        if row.get("phase") == "rx-line" and row.get("text", "").startswith("health_sample:"):
            line = row["text"].removesuffix("\r")
            parts = line.split(" ")
            c.require(len(parts) == 7 and parts[-1].startswith("log_drop="), "invalid raw pressure sample")
            value = parts[-1].split("=", 1)[1]
            c.require(value.isascii() and value.isdecimal() and (value == "0" or not value.startswith("0")), "invalid raw drop count")
            drops.append(c.uint(int(value)))
    c.require(len(drops) == health["sample_records"] >= 2 and all(a <= b < c.MASK for a, b in zip(drops, drops[1:]))
              and drops[0] == pressure["first_log_drops"] and drops[-1] == pressure["last_log_drops"] == health["last_sample"]["log_drop"],
              "pressure diagnostic loss summary differs from raw samples")
    files = ("pressure_summary.json", "pressure_bursts.jsonl")
    return {**base, "bursts": len(bursts), "command_queue_peak": peak_q, "tx_pending_peak": peak_tx,
            "diagnostic_drop_delta": pressure["diagnostic_drop_delta"],
            "log_queue_full_observed": pressure["diagnostic_drop_delta"] > 0,
            "diagnostic_drop_window_complete": False,
            "artifacts": {**base["artifacts"], **{name: image.sha((directory / name).read_bytes()) for name in files}},
            "all_load_classes_covered": False, "timing_performance_accepted": False}


def assess_capture(result):
    classes = result["svc"]["classes"]
    c.require(len(classes) == 30 and all(row["operation"] == i for i, row in enumerate(classes)), "pressure SVC ABI mismatch")
    receipt = result["pressure_load"]
    blocked = classes[16]["blocked"]
    submit, drain = classes[19]["histogram"]["count"], classes[20]["histogram"]["count"]
    observed = bool(blocked and submit and drain and receipt["command_queue_peak"] and receipt["tx_pending_peak"])
    return {"uart_space_blocked_samples_in_capture": blocked, "log_submit_samples": submit, "log_drain_samples": drain,
            "pressure_path_observed": observed, "log_queue_full_observed": receipt["log_queue_full_observed"],
            "every_burst_caused_a_block_proven": False, "complete_log_saturation_accepted": False,
            "all_load_classes_covered": False, "timing_performance_accepted": False}
