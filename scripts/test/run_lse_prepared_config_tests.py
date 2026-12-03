"""Negative tests of the formal build selector; no build or device operation."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    script = ROOT / 'scripts/build/build_board.ps1'
    cases = {
        'missing-reference': ['-Board', 'f411-nucleo', '-Mode', 'protected-reference-timing', '-SvcEnvelope'],
        'missing-envelope': ['-Board', 'f411-nucleo', '-Mode', 'protected-reference-timing', '-LseReference'],
        'stages': ['-Board', 'f411-nucleo', '-Mode', 'protected-reference-timing', '-SvcEnvelope', '-LseReference', '-SvcStages'],
        'ordinary': ['-Board', 'f411-nucleo', '-Mode', 'protected-reference', '-SvcEnvelope', '-LseReference'],
        'queue-fixture': ['-Board', 'f411-nucleo', '-Mode', 'queue-cost-probe', '-QueueCostVariant', 'control', '-SvcEnvelope', '-LseReference'],
        'other-board': ['-Board', 'f407vet6-c63a', '-Mode', 'protected-reference-timing', '-SvcEnvelope', '-LseReference'],
    }
    rows = []
    for name, options in cases.items():
        command = ['powershell.exe', '-NoProfile', '-ExecutionPolicy', 'RemoteSigned',
                   '-File', str(script), '-Profile', 'release', '-LsePrepared', *options]
        result = subprocess.run(command, cwd=ROOT, capture_output=True, timeout=30)
        (args.output / (name + '.stdout.log')).write_bytes(result.stdout)
        (args.output / (name + '.stderr.log')).write_bytes(result.stderr)
        passed = (result.returncode != 0 and b'LsePrepared requires' in result.stderr
                  and b'building board=' not in result.stdout)
        rows.append(dict(name=name, command=command, exit_code=result.returncode, passed=passed))
    report = dict(status='PASS' if all(r['passed'] for r in rows) else 'FAIL',
                  cases=rows, hardware_access=False, compilation_requested=False,
                  inputs={str(p.relative_to(ROOT)).replace('\\', '/'):
                          hashlib.sha256(p.read_bytes()).hexdigest().upper()
                          for p in (script, Path(__file__), ROOT/'scripts/config/board_profiles.json')})
    (args.output / 'result.json').write_text(json.dumps(report, indent=2), encoding='utf-8')
    print(json.dumps(dict(status=report['status'], cases=len(rows), hardware_access=False)))
    return 0 if report['status'] == 'PASS' else 1


if __name__ == '__main__':
    raise SystemExit(main())
