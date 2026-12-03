"""Prepare an offline clock observation plan; never opens a device or socket."""
import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import sys
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/lib"))
import timing_calibration_image as image


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build-meta", type=Path, required=True)
    args = parser.parse_args()
    run = ROOT / "runs/timing-calibration-preparation" / (datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid4().hex[:6])
    run.mkdir(parents=True)
    result = {"started_utc": datetime.now(timezone.utc).isoformat(), "status": "incomplete", "hardware_access": False}
    code = 1
    try:
        plan = image.prepare(args.build_meta, ROOT)
        sources = dict(plan["inputs"])
        for path in (Path(__file__).resolve(), Path(image.__file__).resolve(), ROOT / "scripts/lib/timing_calibration.py"):
            sources[path.relative_to(ROOT).as_posix()] = image.sha(path.read_bytes())
        for name, digest in sources.items():
            data = (ROOT / name).read_bytes()
            image.require(image.sha(data) == digest, "input changed while preparing")
            path = run / "inputs" / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        plan["inputs"] = sources
        (run / "plan.json").write_text(json.dumps(plan, indent=2) + "\n", encoding="utf-8")
        result.update(status="passed", inputs=len(sources), firmware_sha256=plan["firmware_sha256"],
                      physical_calibration_verified=False, hardware_authorized=False)
        code = 0
    except Exception as error:
        result.update(status="failed", error=str(error))
    finally:
        result["finished_utc"] = datetime.now(timezone.utc).isoformat()
        (run / "result.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        print(json.dumps(result, indent=2))
        print(f"Artifacts: {run}")
    return code


if __name__ == "__main__":
    raise SystemExit(main())
