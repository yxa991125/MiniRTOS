"""Real PowerShell entry/identity boundaries with device operations forbidden."""
import argparse
from datetime import datetime
import hashlib
import json
from pathlib import Path
import sys
from types import MethodType, SimpleNamespace
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts/lib'))
import timing_metrics_load_cases as retained


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--build-meta', type=Path, action='append', required=True)
    parser.add_argument('--timing-meta', type=Path, action='append', default=[])
    parser.add_argument('--powershell', type=Path, required=True)
    args = parser.parse_args()
    run = ROOT / 'runs/reference-pressure-tests' / (datetime.now().strftime('%Y%m%d-%H%M%S-') + uuid4().hex[:6])
    run.mkdir(parents=True)
    checks, inputs, error = [], {}, None

    def pin(path):
        path = path.resolve()
        inputs[path.relative_to(ROOT).as_posix()] = hashlib.sha256(path.read_bytes()).hexdigest()

    def check(caller, name, command, expected):
        result, path = caller.cli(name, command)
        text = (result.stdout + result.stderr).decode('utf-8-sig', errors='replace')
        assert result.returncode != 0 and expected in text, (name, text)
        assert 'UNEXPECTED_' not in text, (name, text)
        if expected != 'OFFLINE_SERIAL_BOUNDARY':
            assert 'OFFLINE_SERIAL_BOUNDARY' not in text, name
        checks.append(dict(profile=caller.plan['profile'], case=name, expected_boundary=expected,
            exit_code=result.returncode, log_directory=path.relative_to(ROOT).as_posix()))

    try:
        for meta in args.build_meta + args.timing_meta:
            meta = meta.resolve()
            data = json.loads(meta.read_text(encoding='utf-8-sig'))
            normal = meta in [p.resolve() for p in args.build_meta]
            assert data['status']=='passed' and data['mode']==('protected-reference' if normal else 'protected-reference-timing')
            for path in (meta, meta.parent / 'CortexOS.elf', meta.parent / 'source_hashes.json'):
                pin(path)
            for source in json.loads((meta.parent / 'source_hashes.json').read_text(encoding='utf-8-sig')):
                path = ROOT / source['path']
                assert hashlib.sha256(path.read_bytes()).hexdigest()==source['sha256'].lower()
                pin(path)
            caller = SimpleNamespace(root=ROOT, artifacts=run, plan={'profile':data['profile'] + ('-normal' if normal else '-timing')},
                tools=SimpleNamespace(powershell=args.powershell))
            caller.cli = MethodType(retained.Tests.cli, caller)
            mode = 'protected-reference' if normal else 'protected-reference-timing'
            flag = '-ReferencePressure' if normal else '-TimingPressure'
            settings = '-NoFlash -NoReset -FullHealth -DurationSec 60 -PauseMs 100 -StatEvery 1 -ReadSliceMs 1800 -RetryLimit 0 -Baud 115200'

            def command(options, output):
                return ("& '" + str(ROOT / 'scripts/test/soak_default_app.ps1') + "' -Port OFFLINE_FORBIDDEN -Board f411-nucleo -Mode " + mode +
                    " -BuildMeta '" + str(meta) + "' " + options + " -OutputRoot '" + str(output) + "' -RunId boundary")

            for seconds in ((60,3600) if normal else (60,)):
                output = run / (caller.plan['profile'] + '-valid-' + str(seconds))
                options = (settings + ' ' + flag).replace('-DurationSec 60', '-DurationSec ' + str(seconds))
                check(caller, 'valid-' + str(seconds), command(options, output), 'OFFLINE_SERIAL_BOUNDARY')
                evidence = json.loads((output / 'boundary/image_preflight.json').read_text(encoding='utf-8-sig'))
                observed = json.loads((output / 'boundary/soak_meta.json').read_text(encoding='utf-8-sig'))
                assert evidence['firmware_sha256']==data['firmware_sha256'] and evidence['mode']==mode
                assert observed['timing_load']=='pressure' and observed['duration_sec']==seconds
                assert observed['reference_pressure_requested'] is normal
                assert not observed['flash_requested'] and not observed['reset_requested']
            changes = [('-NoFlash',''),('-NoReset',''),('-FullHealth',''),('-PauseMs 100','-PauseMs 0'),
                ('-StatEvery 1','-StatEvery 0'),('-ReadSliceMs 1800','-ReadSliceMs 1500'),
                ('-RetryLimit 0','-RetryLimit 1'),('-Baud 115200','-Baud 9600'),
                ('-DurationSec 60','-DurationSec 59' if normal else '-DurationSec 3600')]
            for index, (old,new) in enumerate(changes):
                check(caller, 'reject-' + str(index), command((settings + ' ' + flag).replace(old,new), run / 'unused'),
                    'APP_PRESSURE_CONFIG:' if normal else 'Timing load requires')
            if normal:
                check(caller, 'reject-both-switches', command(settings + ' -ReferencePressure -TimingPressure', run / 'unused'), 'APP_PRESSURE_CONFIG:')
                for wrong in ('app','protected-app','protected-reference-timing'):
                    code = command(settings + ' -ReferencePressure', run / 'unused').replace('-Mode protected-reference ', '-Mode '+wrong+' ')
                    check(caller, 'reject-mode-' + wrong, code, 'APP_PRESSURE_CONFIG:')
                check(caller, 'unchanged-normal-mode', command(settings, run / (caller.plan['profile']+'-ordinary')), 'OFFLINE_SERIAL_BOUNDARY')
            else:
                check(caller, 'reject-reference-switch', command(settings + ' -ReferencePressure', run / 'unused'), 'APP_PRESSURE_CONFIG:')
        for path in (Path(__file__), Path(retained.__file__), ROOT / 'scripts/test/soak_default_app.ps1', ROOT / 'scripts/lib/app_pressure.ps1'):
            pin(path)
    except Exception as failure:
        error = repr(failure)
    finally:
        result = dict(status='passed' if error is None else 'failed', checks=checks, error=error, inputs=inputs,
            hardware_access=False, serial_guard='Existing AST guard rejects new serial constructors and traps all SerialPort/probe/flash/process operations.',
            actual_firmware_executed=False, timing_performance_accepted=False, one_hour_accepted=False)
        with (run / 'result.json').open('x',encoding='utf-8') as stream:
            json.dump(result,stream,indent=2)
        print(json.dumps(dict(status=result['status'], checks=len(checks), error=error, artifacts=str(run))))
    return 1 if error else 0


if __name__=='__main__':
    raise SystemExit(main())
