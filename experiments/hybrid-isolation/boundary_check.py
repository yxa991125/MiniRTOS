"""Offline G1 dependency and paired Rust compile checks (Python 3.9+)."""
import json
from pathlib import Path
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
PARSER = "cortexos-command-parser"
SERVICE = "cortexos-parse-service"


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def cargo(*args):
    return subprocess.check_output(["cargo", *args, "--offline", "--locked"], cwd=ROOT)


def audit():
    # --no-deps still includes every declared edge, including optional, build,
    # dev and target-specific edges. Both endpoints are workspace members.
    metadata = json.loads(cargo("metadata", "--format-version=1", "--no-deps"))
    packages = {p["name"]: p for p in metadata["packages"]}
    for name in (PARSER, SERVICE):
        package = packages[name]
        folder = ROOT / "crates" / name
        require(Path(package["manifest_path"]) == folder / "Cargo.toml", name + ": manifest")
        require(package["edition"] == "2024", name + ": edition")
        require(not (folder / "build.rs").exists(), name + ": build.rs")
        target, = package["targets"]
        require(target["kind"] == ["lib"] and target["crate_types"] == ["lib"],
                name + ": expected a plain library only")
        source = Path(target["src_path"]).read_text(encoding="utf-8")
        require(source.startswith("#![no_std]\n#![forbid(unsafe_code)]\n"),
                name + ": missing crate-level restrictions")
        deps = package["dependencies"]
        if name == PARSER:
            require(not deps, name + ": unexpected dependencies")
        else:
            dep, = deps
            require(dep["name"] == PARSER and dep["kind"] is None and
                    not dep["optional"] and dep["target"] is None and
                    Path(dep["path"]) == ROOT / "crates" / PARSER, name + ": dependency")
        print("CLOSURE OK", name, [d["name"] for d in deps])


def parser_rlib():
    output = cargo("build", "-p", SERVICE, "--message-format=json-render-diagnostics")
    artifacts = map(json.loads, output.splitlines())
    rlib, = (path for m in artifacts if m["reason"] == "compiler-artifact"
             and m["target"]["name"] == "cortexos_command_parser"
             for path in m["filenames"] if path.endswith(".rlib"))
    return rlib


def compile_case(rlib, out, case, expected):
    result = subprocess.run([
        "rustc", "--edition=2024", "--crate-type=lib", "--emit=metadata",
        "--extern", f"cortexos_command_parser={rlib}", "--error-format=json",
        "--out-dir", out, "--cfg", case, HERE / "boundary_cases.rs",
    ], cwd=ROOT, stderr=subprocess.PIPE)
    messages = [json.loads(line) for line in result.stderr.splitlines()]
    errors = [(m["code"]["code"], m["message"]) for m in messages
              if m["level"] == "error" and m.get("code")]
    require(result.returncode == (1 if expected else 0) and len(errors) == len(expected)
            and all(any(code == want and token in msg for code, msg in errors)
                    for want, token in expected), f"{case}: {result.stderr.decode()}")
    print(case, "rejected as expected" if expected else "compiled", errors)


def main():
    audit()
    rlib = parser_rlib()
    with tempfile.TemporaryDirectory() as out:
        compile_case(rlib, out, "pass_narrow_api", [])
        compile_case(rlib, out, "fail_unsafe", [("unsafe_code", "unsafe")])
        compile_case(rlib, out, "fail_kernel_bsp_access",
                     [("E0432", "cortexos_core"), ("E0432", "cortexos_bsp")])
        compile_case(rlib, out, "fail_host_private_state", [("E0616", "device")])
        compile_case(rlib, out, "control_exposed_interface_passes", [])


if __name__ == "__main__":
    main()
