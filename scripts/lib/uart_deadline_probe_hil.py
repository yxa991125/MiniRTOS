"""Explicit native UART deadline HIL via the shared owned transport and flash path."""
import argparse
import base64
from datetime import datetime
import json
import math
from pathlib import Path
import time
from uuid import uuid4

import app_isolation_hil as shared
import timing_calibration as clock
import timing_hil as common
import uart_deadline_probe_image as image
import uart_deadline_probe_observation as observe

ROOT = common.ROOT
BUDGET_SHA = 'A7800C2921737605CBDB42A32794E4D0FD802B0ADDCE5D6458FF94282378AD1D'
ELF_SHA = '78F0D07585F30F344683E8402031F458794AFAF582A6ABB324435626AF53E98C'
RESOURCES = {
    ELF_SHA: (BUDGET_SHA, 4828, 'read-before', 200),
    '895B7B01C31DE27F4C9927286297D7BFA75130F1D985D78CA4B3CD82AEFCF359':
        ('266661A54E99AD17647E925EC701E7EA908060C9241F62BAA61851050BE24FEB', 4820, 'read-before', 200),
    '13274D9CF310C3C16B42CCF823C783B835A9586A019B222D076619B0FC7C1115':
        ('582437F8D16383A704A4B7FC2F0D6B56384FAAAFC957ABB93374F9D375224498', 4820, 'read-at', 200),
    '61077457E53FD441B330EB32A2CC95A4DC8E5453D0472130C32ACB535DBE0105':
        ('7F7AEE7BB5E5CD1DE1DB4E88889AF98FD94028ED2A339E8A83C2ECD05A57BB81', 4820, 'read-after', 200),
    '5DA0B19B55E69077A85EDCD5E2CD9F511D839DE91E8B647CA23AE862680A5643':
        ('772714268D5F2918DB8CACE7C54077F3CF0DC00E384F9C3291639468749DC4F3', 4820, 'write-before', 240),
    'D7BEFE79ADA0413D918A116B967173DB383AA95B8274F882444A2A5041DA56DA':
        ('AE994E27E0F54FCBE4C905DDFA9CED6DD36F52CFB7181AE9F77F3091B92C996C', 4820, 'write-at', 240),
    '2B939DB069EF0B4824B86F870F6AB3482672C822D03CB08D76B8A5CB9BC72120':
        ('C9AC93A8060B661658BCEA94B85016560A433407AD7773EF4A3A14F71A992993', 4820, 'write-after', 240),
    '8C71FF4F2BA3540984097ACCE8AA13F666C9AC0A00342E574001E88747236FAC':
        ('163B8453637271904858E241CF164C27D21C7041B3B791959B63FD604E7D17F9', 4820, 'rx-ready-before', 216),
    '6001DEC6E2F1960547D67E1E7A070F7B5EE7F83C05CFD711EDA6A947D209DF07':
        ('14D57F00A30E386D03754BA5230ACAA870678356545BDC94BF59F2C26889D9D3', 4820, 'rx-ready-at', 216),
    '1DEDF5D1FBDEA3C8DF3E6246FDE1F1025E335D26F8A14CEA28A02864E787657A':
        ('80D52F57132FA299518081ECB9F8A5E6452DDA6BADB6F257D9EBA529559B0780', 4820, 'rx-ready-after', 216),
    '03C17C4FF58EB4A1A260F993CE6C0F03CAA525D43E959946AD43B68CBC5556CB':
        ('6115D3D1B88D7D35BFBE417F9DF7573045D3FD9452D0965344E957B4B95DC01B', 4820, 'tx-ready-before', 248),
    '3672754A79FD32D5517D102B3C99788E1175330F8FCA8C9BC78F3A6175BDDD19':
        ('CA1B475139471B8331F1ECAB42A6C65C4AB438CB3C77B7A14F89BF7F1C2401AF', 4820, 'tx-ready-at', 248),
    '93E94C54F07816502028EF663C753C354674478B0AABB5F468D190A5B9DC3C56':
        ('9D50EC2971C562C0966434FFBCBAE82ED45A69E0D9E943399D0A538A02E4552D', 4820, 'tx-ready-after', 248),
}


# Exact post-save-gate images; Idle's new bound is proved per receipt, not a
# replacement for the legacy images' separately reviewed 160-byte contract.
NATIVE_RESOURCES = {
    '7F829E9F2AD2E554B51AA98837505ED8EA65F7367EB068EE24107368CE21BA95':
        ('FD9DB6B4295E4D594B039550ADF47EA97E1EF531DFC3400B3D5E1CC00A8CFC46', 4812, 'read-before', 200, 84, 232),
    '6EA4C46B4331017248BDC624989CB47EBFC294EBA4701ED4E269B94BD7DAB491':
        ('904A3B79BDD772F73104F2C1949AA651DDDAD33E44E371016470B6BB5F8DA40D', 4812, 'read-at', 200, 84, 232),
    '46B903C1035C97E33A51D48B506629A3F73BCF530A584299DBE01B89FDDAE670':
        ('75472B3A09C8C3BC0B5335836F576AD1E788BBFA3B86E83BBE58374F5DB7F5E7', 4812, 'read-after', 200, 84, 232),
    '508C8A07EE070F4D9F7911AB86507720C193C050D15248B11629F4FC840C0EB9':
        ('F2B21E54D2AD6DA08729F16E50225DB38BAA657FCE7282A009D2D1E92A730B5B', 4812, 'write-before', 240, 84, 232),
    'C02E0B5ECB3668C0660BE907F3819A2DB6D248175E75D723CD8D983C951551E6':
        ('FE9A946A4BA19E288BF0E59F41B96F71B57C990B824B47B8B7931CAFB75CFAA2', 4812, 'write-at', 240, 84, 232),
    '4AAAE141B1989C1775C0FCCA61264538B9B699290947E59F38AABBD05071B569':
        ('6C1A3D2922B93791C731C725DF1DD723CE3FD1C29B91FB51A80ED274C0CCC739', 4812, 'write-after', 240, 84, 232),
    'C76F541F59999B2286192F429234FE75E1C1A6704B373B87D00955FF720E7158':
        ('318597BCABDA0E822BD5AEEB5FC274FFF951285CFA863D80D2D2B5014E7F27ED', 4812, 'rx-ready-before', 216, 84, 232),
    '2952A7F6BC3FCAEBB7894AD1CE0F0A7FA1049DFAF31B6EC3A9F4E3DA1E45F0E2':
        ('9C6F3CC3284BA81C4995E5F713BAD8058A2278EE9E0C2E860FD497FB006453B2', 4812, 'rx-ready-at', 216, 84, 232),
    '0C72C5BC15CDA48C655D2D102028743C1AB6CA5F12A3BF5BDB3154137A2FEF16':
        ('AAC4BC7EABA839C633B427914D89866D00B97C48DCF8200D762C6B0F70FB5D2D', 4812, 'rx-ready-after', 216, 84, 232),
    '9A52396D4E877140E4E5A8A331A2E8E1E9AFFAD1A313F20FADD48F7C8580206E':
        ('8FFFB021C6AD2ECB74BD576126606DDA26EFB8485B550F81BE48B617005DEE97', 4812, 'tx-ready-before', 248, 84, 232),
    '129BA598FC1BD9FD6510A614109211DDD691F5E5A20DD041AF2FEC7506C7B546':
        ('87645C8F2653B69056C365FFACCD0B348628237603C20A7981C1551F5AA39579', 4812, 'tx-ready-at', 248, 84, 232),
    '77BC96ED680303E8A871328EE6825AFBDA195BA09ED80FD6CD392235444A911A':
        ('14353F9827C634929A1189A66EAB631716CA3CB65D035536B66A01B5D5E23BBD', 4812, 'tx-ready-after', 248, 84, 232),
}


def read(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))


def resource_inputs(path, plan):
    path = path.resolve()
    native = plan['firmware_sha256'] in NATIVE_RESOURCES
    clock.require(plan['profile'] == 'release' and (native or plan['firmware_sha256'] in RESOURCES),
                  'resource proof requires an exact reviewed release candidate')
    if native:
        expected_sha, expected_msp, expected_case, expected_actor, expected_idle, expected_blocker = NATIVE_RESOURCES[plan['firmware_sha256']]
    else:
        expected_sha, expected_msp, expected_case, expected_actor = RESOURCES[plan['firmware_sha256']]
        expected_idle, expected_blocker = 160, 232
    clock.require(plan['inspection']['case'] == expected_case, 'resource proof case/ELF mismatch')
    clock.require(image.sha(path.read_bytes()) == expected_sha, 'reviewed native UART resource receipt required')
    budget = read(path)
    if native:
        clock.require(budget.get('status') == 'passed', 'native resource producer must have passed')
    clock.require(budget['elf_sha256'] == plan['firmware_sha256'] and budget['profile'] == plan['profile']
                  and budget['case'] == plan['inspection']['case'] and budget['supported_static_msp_verified'] is True
                  and budget['conditional_lifecycle_msp_bytes'] == expected_msp and budget['capacity_bytes'] == 8192
                  and budget['actor_basic_psp_bytes'] == expected_actor and budget['idle_basic_psp_bytes'] == expected_idle
                  and budget['blocker_basic_psp_bytes'] == expected_blocker, 'bound native resource prerequisite')
    inputs = {path.relative_to(ROOT).as_posix(): expected_sha}
    for name, digest in budget['inputs'].items():
        target = (ROOT / name).resolve()
        clock.require(target.is_relative_to(ROOT) and image.sha(target.read_bytes()) == digest,
                      'resource evidence/source changed: ' + name)
        inputs[name] = digest
    return inputs


def transport(run, plan, token, process_id):
    """Bind the one-byte write to the owned post-reset capture, not a self-report."""
    want = observe.expected(plan)
    result = read(run / 'serial.result.json')
    clock.require(result['token'] == token and result['pid'] == process_id and result['status'] == 'passed'
                  and result['armed'] is True and result['serial_closed'] is True and result['error'] is None,
                  'native serial owner/termination')
    rx = not want['tx']
    clock.require(result['uart_input'] == dict(variant=want['variant'], armed=True, requested=rx, attempted=rx, sent=rx),
                  'single admitted native input state')
    raw = (run / 'serial.capture.bin').read_bytes()
    pre = (run / 'serial.pre-reset.bin').read_bytes()
    clock.require(len(raw) == result['bytes_capture'] and len(pre) == result['bytes_pre_reset'], 'raw capture sizes')
    frequency, end = result['stopwatch_frequency'], result['elapsed_ticks']
    clock.require(type(frequency) is int and frequency > 0 and type(end) is int and end > 0,
                  'collector monotonic clock')
    combined, before, previous, armed_at = bytearray(), bytearray(), 0, None
    for line in (run / 'serial.chunks.jsonl').read_text(encoding='utf-8').splitlines():
        row = json.loads(line)
        clock.require(set(row) == {'phase', 'elapsed_ticks', 'bytes_base64'} and row['phase'] in ('pre-reset', 'capture')
                      and type(row['elapsed_ticks']) is int and previous <= row['elapsed_ticks'] <= end,
                      'serial journal ordering')
        previous = row['elapsed_ticks']
        data = base64.b64decode(row['bytes_base64'], validate=True)
        clock.require(0 < len(data) <= 512, 'serial chunk extent')
        if row['phase'] == 'pre-reset':
            clock.require(not combined, 'pre-reset chunk after capture')
            before.extend(data)
        else:
            combined.extend(data)
            if armed_at is None and b'watchdog=false\r\n' in combined:
                armed_at = previous
    clock.require(bytes(combined) == raw and bytes(before) == pre and armed_at is not None,
                  'journal/raw admission mismatch')
    names = ('uart-input.intent.json', 'uart-input.sent.json')
    if rx:
        ticks = []
        for name in names:
            record = read(run / name)
            clock.require(set(record) == {'token', 'pid', 'elapsed_ticks', 'stopwatch_frequency', 'input'}
                          and record['token'] == token and record['pid'] == process_id
                          and record['stopwatch_frequency'] == frequency
                          and record['input'] == dict(variant=want['variant'], operation=want['operation'],
                                                       bytes_base64='0w==', count=1, attempt=1)
                          and type(record['elapsed_ticks']) is int, 'owned exact one-byte input record')
            ticks.append(record['elapsed_ticks'])
        clock.require(armed_at <= ticks[0] <= ticks[1] <= end, 'input before admission or after close')
    else:
        clock.require(all(not (run / name).exists() for name in names), 'TX cases cannot send input')
    return dict(owned_input_verified=True, transmitted_input_bytes=int(rx), journal_verified=True)


class FixedReader(clock.ReadOnlyTcl):
    def __init__(self, connection, plan):
        super().__init__(connection)
        self.request = observe.command(plan)

    def _exchange(self, command):
        clock.require(command == self.request, 'native UART transport permits only its fixed non-DR snapshot')
        return super()._exchange(command)


class SerialCollector(shared.SerialCollector):
    def extra_arguments(self):
        return ['-UartDeadlineVariant', str(self.backend.plan['inspection']['variant'])]

    def close(self):
        result = super().close()
        proof = transport(self.backend.run, self.backend.plan, self.token, self.process.pid)
        common.write_json(self.backend.run / 'uart-input-validation.json', proof)
        return dict(result, **proof)


class Backend(shared.Backend):
    def __init__(self, args, run):
        super().__init__(args, run)
        self.ram_result = None

    def prepare_plan(self):
        plan = image.prepare(self.args.build_meta, ROOT)
        resources = resource_inputs(self.args.uart_resource_evidence, plan)
        receipt = self.args.uart_resource_evidence.resolve().relative_to(ROOT).as_posix()
        plan['historical_inputs'] = {name: digest for name, digest in resources.items()
            if name.startswith('runs/') and name not in plan['inputs'] and name != receipt}
        plan['inputs'].update({name: digest for name, digest in resources.items() if name not in plan['historical_inputs']})
        plan['sampling'] = dict(samples=3, settle_ns=1_000_000_000, period_ns=5_500_000_000,
            max_read_ns=1_000_000_000, total_ns=16_000_000_000, min_span_ns=10_000_000_000)
        for name in ('scripts/lib/uart_deadline_probe_hil.py', 'scripts/lib/uart_deadline_probe_image.py',
                     'scripts/lib/uart_deadline_probe_observation.py', 'scripts/lib/uart_deadline_input.ps1',
                     'scripts/lib/app_isolation_hil.py', 'scripts/lib/app_isolation_serial.ps1'):
            plan['inputs'][name] = image.sha((ROOT / name).read_bytes())
        return plan

    def preflight(self):
        super().preflight()
        # Reuse the reference-resource convention: retain sealed historical
        # artifacts by hash, without recursively nesting their source snapshots.
        for name, digest in self.plan['historical_inputs'].items():
            path = (ROOT / name).resolve()
            clock.require(image.sha(path.read_bytes()) == digest, 'historical resource evidence changed')
            self.pins[str(path)] = digest
        common.write_json(self.run / 'historical-inputs.json', self.plan['historical_inputs'])

    def make_serial_collector(self):
        return SerialCollector(self)

    def make_reader(self, connection):
        return FixedReader(connection, self.plan)

    def validate_serial(self, raw, plan):
        clock.require(self.ram_result is not None, 'physical serial acceptance requires completed RAM observation')
        return observe.validate_serial(raw, plan, self.ram_result['samples'][-1]['observation'])

    def capture(self, reader, emit, diagnostic):
        clock.require(not diagnostic and self.serial is not None and self.serial.process.poll() is None,
                      'native UART observation requires the live owned collector')
        resolution = math.ceil(time.get_clock_info('perf_counter').resolution * 1_000_000_000)
        self.ram_result = observe.collect(reader, self.plan, emit, resolution_ns=resolution)
        return 'ram-observation.json', self.ram_result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta', 'openocd', 'openocd-scripts', 'probe-rs', 'powershell', 'uart-resource-evidence'):
        parser.add_argument('--' + name, type=Path, required=True)
    for name in ('probe', 'port'):
        parser.add_argument('--' + name, required=True)
    parser.add_argument('--confirmed-f411', action='store_true')
    parser.add_argument('--motion-disconnected', action='store_true')
    args = parser.parse_args()
    run = ROOT / 'runs/mpu-uart-deadline-hil' / (datetime.now().strftime('%Y%m%d-%H%M%S-') + uuid4().hex[:6])
    run.mkdir(parents=True)
    backend = Backend(args, run)
    ram, serial, error, cleanup = None, None, None, None
    try:
        ram = common.sequence(backend, args.confirmed_f411, args.motion_disconnected)
    except Exception as failure:
        error = repr(failure)
    finally:
        if (run / 'observer.command.json').exists() and not (run / 'observer.result.json').exists():
            backend.process_tree_unknown = True
        if backend.serial is not None:
            try:
                serial = backend.serial.close()
            except Exception as failure:
                cleanup = repr(failure)
        try:
            shared.check_pins(backend.pins)
        except Exception as failure:
            cleanup = repr(failure)
        passed = ram is not None and serial is not None and error is None and cleanup is None and not backend.process_tree_unknown
        if passed:
            backend.board_state = 'native-uart-terminal-observed-no-normal-app-restoration'
        common.write_json(run / 'result.json', dict(status='passed' if passed else 'failed', error=error,
            cleanup_error=cleanup, ram_observation=ram, serial=serial, hardware_access=backend.hardware_access,
            process_tree_unknown=backend.process_tree_unknown, board_state=backend.board_state,
            uart_deadline_fixture_verified=passed, physical_verified=passed,
            case=backend.plan['inspection']['case'] if backend.plan else None,
            normal_app_accepted=False, timing_performance_accepted=False, complete_goal=False))
        print('Artifacts:', run)
    return 0 if passed else 2


if __name__ == '__main__':
    raise SystemExit(main())
