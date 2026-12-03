"""Formal entry's bounded LSE observation, using existing flash/restore tools."""
import argparse
from datetime import datetime
import json
from pathlib import Path
import re
import struct
import sys
from uuid import uuid4

import timing_hil as common
import timing_lse as lse
import timing_reference_capture as reference
from timing_calibration import require, parse_values
from timing_calibration_image import sha
from stack_audit import Audit

ROOT = common.ROOT
NORMAL_SHA = reference.STARTUP_NORMAL_SHA

def script_for(probe, data, record):
    _, loads = common.flash_geometry(data)
    sp, pc = struct.unpack('<II', loads[0][1][:8])
    require(sp == 0x20020000, 'LSE exception stack changed')
    text = reference.reset_config(probe, common.observer_config(probe), sp, pc)
    require(text.endswith('shutdown\n'), 'reset script termination changed')
    text = text[:-len('shutdown\n')]
    text += f'''sleep 250
if {{[lindex [read_memory 0x{record:08x} 32 1] 0] != 1 || [lindex [read_memory 0x{record + 63 * 4:08x} 32 1] 0] != 0}} {{ error {{LSE fixture not waiting for arm}} }}
mww 0x{record + 63 * 4:08x} 0x{lse.ARM:08x}
echo {{LSE_CAPTURE_ARMED_ONCE}}
sleep 9000
'''
    for index in range(2):
        for offset in range(0, lse.WORDS, 64):
            count = min(64, lse.WORDS - offset)
            text += f'echo [format "LSE_{index}_{offset}=%s" [read_memory 0x{record + offset * 4:08x} 32 {count}]]\n'
        if index == 0:
            text += 'sleep 100\n'
    for name, at in (('DHCSR', 0xE000EDF0), ('CFSR', 0xE000ED28), ('HFSR', 0xE000ED2C),
                     ('BDCR', 0x40023870), ('FREEZE', 0xE0042008)):
        text += f'echo [format "LSE_LIVE_{name}=%08X" [lindex [read_memory 0x{at:08x} 32 1] 0]]\n'
    return text + 'echo {LSE_CAPTURE_COMPLETE}\nshutdown\n'

def transcript(raw):
    require(raw.count('LSE_CAPTURE_ARMED_ONCE') == 1 and raw.count('LSE_CAPTURE_COMPLETE') == 1
            and raw.count('FIXTURE_RESET_VECTOR_DEBUG_CHECKED_AND_RESUMED') == 1
            and not re.search(r'(?im)^Error:', raw), 'incomplete LSE transaction')
    rows = re.findall(r'(?m)^LSE_([01])_([0-9]+)=([^\r\n]+)', raw)
    require(len(rows) == 2 * ((lse.WORDS + 63) // 64), 'missing/extra LSE record chunks')
    copies = [[], []]
    for index, offset, words in rows:
        i, at = int(index), int(offset)
        require(at == len(copies[i]), 'duplicate or reordered LSE chunk')
        values = parse_values(words.encode('ascii'))
        require(len(values) == min(64, lse.WORDS - at), 'LSE chunk width')
        copies[i].extend(values)
    require(copies[0] == copies[1], 'LSE publication changed')
    live_rows = re.findall(r'(?m)^LSE_LIVE_([A-Z]+)=([0-9A-F]{8})\s*$', raw)
    require(len(live_rows) == 5 and len(dict(live_rows)) == 5, 'missing/duplicate live state')
    live = {name: int(value, 16) for name, value in live_rows}
    require(live.keys() == {'DHCSR', 'CFSR', 'HFSR', 'BDCR', 'FREEZE'}
            and live['DHCSR'] & ((1 << 17) | (1 << 19)) == 0
            and all(live[name] == 0 for name in ('CFSR', 'HFSR', 'BDCR', 'FREEZE')), 'faulted/halted/unrestored LSE state')
    return copies[0], live

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta', 'restore-build-meta', 'openocd', 'openocd-scripts', 'probe-rs', 'powershell'):
        parser.add_argument('--' + name, required=True, type=Path)
    parser.add_argument('--probe', required=True)
    parser.add_argument('--port', required=True)
    args = parser.parse_args()
    run = ROOT / 'runs/mpu-lse-clock-hil' / (datetime.now().strftime('%Y%m%d-%H%M%S') + '-' + uuid4().hex[:6])
    run.mkdir(parents=True)
    backend = common.Backend(args, run)
    outcome = dict(status='offline-preparation', hardware_access=False, normal_app_restored=False,
                   timing_performance_accepted=False, complete_goal=False)
    flash_started = False
    try:
        plan = lse.prepare(args.build_meta, ROOT, expected_mode='timing-probe')
        normal = lse.prepare(args.restore_build_meta, ROOT, expected_mode='protected-reference')
        require(normal['firmware_sha256'] == NORMAL_SHA, 'restore must preserve exact ordinary DB74')
        boards = json.loads((ROOT / 'scripts/config/board_profiles.json').read_text(encoding='utf-8-sig'))['boards']
        backend.board = next(b for b in boards if b['name'] == 'f411-nucleo')
        require(backend.board['chip'] == 'STM32F411RETx' and backend.board['probe_protocol'] == 'swd', 'F411 profile changed')
        require(args.probe == '0483:374b:02290191523200213638414B' and args.port == 'COM6', 'explicit known board endpoint required')
        require(sha(args.openocd.read_bytes()) == common.OPENOCD_HASH, 'unreviewed OpenOCD')
        for relative, expected in common.CONFIG_HASHES.items():
            path = args.openocd_scripts / relative
            require(sha(path.read_bytes()) == expected, 'OpenOCD configuration changed')
            backend.pins[str(path.resolve())] = expected
        inputs = {**plan['inputs'], **normal['inputs']}
        for module in tuple(sys.modules.values()):
            name = getattr(module, '__file__', None)
            if name:
                path = Path(name).resolve()
                if path.is_relative_to(ROOT / 'scripts') and path.suffix == '.py':
                    inputs[path.relative_to(ROOT).as_posix()] = sha(path.read_bytes())
        for name in ('scripts/test/run_mpu_hil.ps1', 'scripts/build/flash_board.ps1',
                     'scripts/test/run_app_smoke.ps1', 'scripts/lib/app_test_image.ps1',
                     'scripts/lib/app_serial.ps1', 'scripts/lib/app_framing.ps1', 'scripts/config/board_profiles.json'):
            inputs[name] = sha((ROOT / name).read_bytes())
        for name, digest in inputs.items():
            path = ROOT / name
            require(sha(path.read_bytes()) == digest, 'input changed during preflight')
            target = run / 'inputs' / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(path.read_bytes())
            backend.pins[str(path.resolve())] = digest
        for path in (args.openocd, args.probe_rs, args.powershell, Path(sys.executable)):
            backend.pins[str(path.resolve())] = sha(path.read_bytes())
        data = Path(plan['image']).read_bytes()
        audit = Audit(data)
        resources = audit.run([{'name': n, 'symbol': n} for n in ('Reset', 'main', 'HardFault', 'DefaultHandler')])
        common.write_json(run / 'stack-extraction.json', resources)
        require(len(resources['roots']) == 4 and all(r['reachable_gap_sites'] == 0
            and r['ordinary_call_chain_upper_bytes'] is not None for r in resources['roots']), 'fixture stack proof incomplete')
        upper = max(r['ordinary_call_chain_upper_bytes'] for r in resources['roots']) + 2 * (108 + 8)
        ram_end = max(p['p_vaddr'] + p['p_memsz'] for p in audit.elf.iter_segments()
            if p['p_type'] == 'PT_LOAD' and 0x20000000 <= p['p_vaddr'] < 0x20020000)
        require(upper <= 8192 and ram_end <= 0x2001E000, 'LSE fixture exceeds exception stack/RAM budget')
        plan.update(normal_restore=normal, fixture_msp_upper_bytes=upper, ram_objects_end=ram_end,
                    resources_scope='dedicated trusted fixture only', pins=backend.pins)
        common.write_json(run / 'plan.json', plan)
        backend.identify()
        outcome['hardware_access'] = True
        # Admit only unoccupied debug facilities and software-started watchdog.
        pre = run / 'debug-precondition.tcl'
        pre.write_text(common.observer_config(args.probe) + reference.debug_checks(halted=False)
            + 'if {([lindex [read_memory 0x40023C14 32 1] 0] & 32) == 0} { error {Hardware watchdog option enabled} }\n'
            + 'echo {LSE_DEBUG_PRECONDITION_OK}\nshutdown\n', encoding='ascii')
        out, err = backend.invoke('debug-precondition', [args.openocd, '-s', args.openocd_scripts, '-f', pre], 20)
        require((out + err).count('LSE_DEBUG_PRECONDITION_OK') == 1, 'debug precondition missing')
        flash_started = True
        outcome['status'] = 'fixture-flash-started'
        backend.invoke('fixture-flash', [args.powershell, '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'RemoteSigned',
            '-File', ROOT / 'scripts/build/flash_board.ps1', '-Board', backend.board['name'], '-Image', plan['image'],
            '-Probe', args.probe, '-Speed', '1800', '-ResetAfter'], 180)
        backend.readback_image(data, '')
        capture = run / 'lse-capture.tcl'
        capture.write_text(script_for(args.probe, data, plan['record']), encoding='ascii')
        backend.pins[str(capture)] = sha(capture.read_bytes())
        out, err = backend.invoke('lse-capture', [args.openocd, '-s', args.openocd_scripts, '-f', capture], 25)
        words, live = transcript(out + '\n' + err)
        common.write_json(run / 'raw-record.json', {'words': words, 'live': live})
        outcome['observation'] = lse.decode(words)
        outcome['status'] = outcome['observation']['status']
    except Exception as error:
        outcome.update(status='failed', error=str(error))
    finally:
        # Known terminated owned processes only. Restoration never changes a FAIL.
        if flash_started and not backend.process_tree_unknown:
            try:
                backend.invoke('normal-restore-flash', [args.powershell, '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'RemoteSigned',
                    '-File', ROOT / 'scripts/build/flash_board.ps1', '-Board', backend.board['name'], '-Image', normal['image'],
                    '-Probe', args.probe, '-Speed', '1800', '-ResetAfter'], 180)
                backend.readback_image(Path(normal['image']).read_bytes(), 'normal-')
                out, _ = backend.invoke('normal-restore-smoke', [args.powershell, '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'RemoteSigned',
                    '-File', ROOT / 'scripts/test/run_app_smoke.ps1', '-Board', backend.board['name'], '-Mode', 'protected-reference',
                    '-BuildMeta', normal['meta'], '-Port', args.port, '-Probe', args.probe, '-ProbeSpeed', '1800',
                    '-ResetBeforeCapture', '-RequireBootBanner'], 90)
                # Check the ordinary smoke directly; its source inventory was verified above.
                found = re.findall(r'(?m)^smoke ok: ([^\r\n]+)', out)
                require(len(found) == 1, 'missing ordinary restore smoke')
                directory = Path(found[0].strip()).resolve()
                directory.relative_to(ROOT / 'runs/smoke')
                smoke = json.loads((directory / 'summary.json').read_text(encoding='utf-8-sig'))
                require(smoke['firmware_sha256'] == NORMAL_SHA and smoke['boot_seen'] is True
                        and smoke['commands_sent'] == smoke['commands_passed'] == 5 and smoke['commands_failed'] == 0,
                        'ordinary restore boot/commands incomplete')
                outcome.update(normal_app_restored=True, restore_smoke=str(directory))
            except Exception as error:
                outcome.update(status='failed', restore_error=str(error))
        outcome['process_tree_unknown'] = backend.process_tree_unknown
        common.write_json(run / 'result.json', outcome)
    print(json.dumps({'directory': str(run), **outcome}, indent=2))
    return 1 if outcome['status'] == 'failed' else 0

if __name__ == '__main__':
    sys.exit(main())
