"""Build and replay the release host binary. Python 3.9+ standard library only."""
import hashlib
import json
from pathlib import Path
import subprocess

import check

ROOT = Path(__file__).resolve().parent
DEPLOYMENTS = ("D0", "L", "W")


def build():
    cargo = subprocess.run([
        "cargo", "build", "--locked", "--offline", "--release", "--bin", "parser_replay",
        "--manifest-path", "host_tests/Cargo.toml", "--message-format=json-render-diagnostics",
    ], cwd=ROOT.parents[1], check=True, stdout=subprocess.PIPE)
    artifacts = map(json.loads, cargo.stdout.splitlines())
    binary, = (Path(m["executable"]) for m in artifacts
               if m["reason"] == "compiler-artifact" and m["target"]["name"] == "parser_replay"
               and m["executable"])
    return binary


def normalize(line):
    tag, sep, value = line.partition(" ")
    actual = {"tag": tag}
    if tag in ("Echo", "Led", "Pwm"):
        check.require(sep, "missing value: " + line)
        actual["arg_hex" if tag == "Echo" else "value"] = int(value) if tag == "Pwm" else value
    else:
        check.require(not sep, "unexpected value: " + line)
    return actual


def main():
    _, vector_hash = check.validate_vectors()
    vectors = check.read(ROOT / "parser_vectors.json")
    payload = b"".join(bytes([v["bytes"]]) + bytes.fromhex(v["input_hex"]) for v in vectors)
    binary = build()
    digest = hashlib.sha256(binary.read_bytes()).hexdigest()
    print(f"{binary}: {digest}")
    run = subprocess.run([binary], input=payload, stdout=subprocess.PIPE, check=True)
    check.require(hashlib.sha256(binary.read_bytes()).hexdigest() == digest, "binary changed")
    rows = run.stdout.decode("ascii").splitlines()
    check.require(len(rows) == len(DEPLOYMENTS) * len(vectors), "wrong result count")
    directory = ROOT / "replays"
    directory.mkdir(exist_ok=True)
    for i, name in enumerate(DEPLOYMENTS):
        results = [{"case_id": v["case_id"], "actual": normalize(line)}
                   for v, line in zip(vectors, rows[i::len(DEPLOYMENTS)])]
        record = {"deployment": name, "binary_sha256": digest, "vector_sha256": vector_hash,
                  "results": results}
        path = directory / f"{name.lower()}_host_replay.json"
        path.write_bytes((json.dumps(record, indent=2) + "\n").encode("utf-8"))
        check.check_replay(path)


if __name__ == "__main__":
    main()
