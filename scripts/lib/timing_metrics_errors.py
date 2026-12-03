"""Declared reference framing/error stimulus and evidence checks, separate from health."""
import base64
import json
import re
import secrets

import timing_calibration as c
import timing_calibration_image as image

SOURCES = ("scripts/lib/timing_metrics_errors.py", "scripts/lib/timing_metrics_load.py",
           "scripts/test/run_app_smoke.ps1", "scripts/lib/app_framing.ps1",
           "scripts/lib/app_test_image.ps1", "scripts/lib/app_serial.ps1")


def cases(nonce):
    c.require(type(nonce) is str and re.fullmatch(r"[0-9a-f]{6}", nonce), "invalid declared framing nonce")
    payload = ("max-" + nonce + "-" + "X" * 187)[:187]
    overflow = "ECHO " + "Y" * 188
    definitions = [
        ("max-192", [f"ECHO {payload}\r\n"], [payload], 0),
        ("fragmented", ["EC", f"HO frag-{nonce}", "-end\r", "\n"], [f"frag-{nonce}-end"], 0),
        ("coalesced", [f"ECHO pair-{nonce}-1\nECHO pair-{nonce}-2\r\nECHO pair-{nonce}-3\n"],
         [f"pair-{nonce}-{i}" for i in (1, 2, 3)], 0),
        ("empty-cr", [f"\r\n\n\r\r\nECHO empty-{nonce}\r\n"], [f"empty-{nonce}"], 0),
        ("filtered-noise", [f"E\x00C\x7fH\x80O noise-{nonce}\r\n"], [f"noise-{nonce}"], 0),
        ("parser-errors", [f"NO_SUCH_COMMAND\nLED BLINK\nPWM 101\nCNC BOGUS\nECHO errors-{nonce}\n"],
         ["ERR unknown", "ERR led", "ERR pwm", "ERR unsupported", f"errors-{nonce}"], 0),
        ("overflow-193", [f"{overflow}\r\nECHO recovered-{nonce}\n"], [f"recovered-{nonce}"], 1),
        ("overflow-tail", [overflow, f"PING\nECHO discard-{nonce}\n"], [f"discard-{nonce}"], 1),
    ]
    return [{"id": name, "fragments": [base64.b64encode(text.encode("latin-1")).decode() for text in fragments],
             "expected": expected, "line_drops": drops} for name, fragments, expected, drops in definitions]


def specification(nonce=None):
    nonce = secrets.token_hex(3) if nonce is None else nonce
    return {"class": "errors", "nonce": nonce, "cases": cases(nonce), "baud": 115200,
            "startup_observation_ms": 2500, "reply_deadline_ms": 3000, "case_timeout_ms": 3000,
            "fragment_quiet_ms": 40, "final_quiet_ms": 80, "worker_deadline_seconds": 55,
            "minimum_nominal_window_room_us": 65_000_000, "flash_allowed": False, "reset_allowed": False,
            "full_health_accepted": False, "all_load_classes_covered": False}


def command(backend):
    nonce = backend.plan["load"]["nonce"]
    cases(nonce)
    return [str(p) for p in (backend.args.powershell, "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
            "-File", backend.root / "scripts/test/run_app_smoke.ps1", "-Board", "f411-nucleo",
            "-Port", backend.args.port, "-Probe", backend.args.probe, "-BaudRate", "115200", "-ReadTimeoutMs", "3000",
            "-StartupWindowMs", "2500", "-Mode", "protected-reference-timing", "-BuildMeta", backend.args.build_meta.resolve(),
            "-FramingValidation", "-FramingNonce", nonce, "-TimingOutputDir", backend.run / "load/errors")]


def validate_result(directory, plan):
    names = ("summary.json", "smoke_meta.json", "image_preflight.json", "framing-plan.json", "framing-result.json",
             "serial.jsonl", "session.log")
    for name in names:
        c.require((directory / name).is_file() and (directory / name).stat().st_size > 0, "missing errors-load evidence: " + name)
    read = lambda name: json.loads((directory / name).read_text(encoding="utf-8-sig"))
    summary, meta, provenance = read("summary.json"), read("smoke_meta.json"), read("image_preflight.json")
    declared, observed, result = plan["load"], read("framing-plan.json"), read("framing-result.json")
    expected = cases(declared["nonce"])
    c.require(declared == specification(declared["nonce"]), "declared errors load changed")
    c.require(summary["mode"] == meta["mode"] == provenance["mode"] == "protected-reference-timing"
              and summary["firmware_sha256"] == provenance["firmware_sha256"] == plan["firmware_sha256"]
              and provenance["profile"] == plan["profile"] and provenance["status"] == "receipt-and-elf-verified",
              "errors-load candidate/mode/receipt mismatch")
    c.require(meta["status"] == "protocol-completed" and meta["flash"] is False and meta["reset_before_capture"] is False
              and meta["require_boot_banner"] is False and summary["flash_completed"] is False
              and meta["baud_rate"] == 115200 and meta["read_timeout_ms"] == 3000 and meta["startup_window_ms"] == 2500
              and meta["serial_dtr_enable"] is False and meta["serial_rts_enable"] is False,
              "errors load changed parameters or attempted flash/reset")
    for key in ("commands_sent", "commands_passed", "commands_failed"):
        c.uint(summary[key])
    c.require(summary["protocol_passed"] is True and summary["framing_validation_requested"] is True
              and summary["framing_validation_passed"] is True and summary["startup_channel_synchronized"] is True
              and summary["commands_sent"] == summary["commands_passed"] == 5 and summary["commands_failed"] == 0,
              "errors-load smoke/admission incomplete")
    c.require(observed["protocol"] == result["protocol"] == "app-framing-v1"
              and observed["mode"] == result["mode"] == "protected-reference"
              and observed["nonce"] == result["nonce"] == declared["nonce"]
              and observed["case_timeout_ms"] == 3000 and observed["fragment_quiet_ms"] == 40 and observed["final_quiet_ms"] == 80
              and result["passed"] is True and result["error"] is None
              and len(observed["cases"]) == len(result["cases"]) == 8, "errors-load plan/result mismatch")
    flattened = []
    for want, stimulus, record in zip(expected, observed["cases"], result["cases"]):
        fragments = stimulus["fragments"]
        c.uint(stimulus["line_drops"])
        c.require(stimulus["id"] == record["id"] == want["id"] and stimulus["expected"] == want["expected"]
                  and stimulus["line_drops"] == want["line_drops"] and len(fragments) == len(want["fragments"]),
                  "errors-load case changed")
        for fragment, encoded in zip(fragments, want["fragments"]):
            c.require(fragment["base64"] == encoded and type(fragment["bytes"]) is list
                      and fragment["bytes"] == list(base64.b64decode(encoded)), "errors-load bytes/boundary changed")
            for byte in fragment["bytes"]:
                c.uint(byte, 8)
        for key in ("writes_completed", "replies", "line_drops", "elapsed_ms"):
            c.uint(record[key], 64)
        c.require(record["status"] == "passed" and record["writes_completed"] == len(fragments)
                  and record["replies"] == len(want["expected"]) and record["line_drops"] == want["line_drops"]
                  and record["elapsed_ms"] < 3000, "errors-load case incomplete or late")
        flattened.extend(want["fragments"])
    journal = [json.loads(line) for line in (directory / "serial.jsonl").read_text(encoding="utf-8-sig").splitlines()]
    writes = [row for row in journal if row.get("phase", "").startswith("framing-tx-")]
    required = [(phase, encoded) for encoded in flattened for phase in ("framing-tx-attempt", "framing-tx-written")]
    c.require([(row["phase"], row["text"]) for row in writes] == required
              and all(row["encoding"] == "base64" and row["endpoint"] == "app" for row in writes),
              "errors-load raw write ledger incomplete or replayed")
    return {"class": "errors", "observed": True, "cases": 8, "expected_line_drops": 2, "expected_parser_refusals": 4,
            "nonce": declared["nonce"], "artifacts": {name: image.sha((directory / name).read_bytes()) for name in names},
            "full_health_accepted": False, "all_load_classes_covered": False, "timing_performance_accepted": False}
