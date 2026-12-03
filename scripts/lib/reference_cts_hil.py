"""Finite CTS-full observation, only through run_mpu_hil.ps1's explicit mode."""
import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import re
import time
from uuid import uuid4

import reference_backpressure_hil as base
import reference_cts as c
import reference_cts_transaction as transaction
import reference_resource_hil as resources_hil
import timing_hil as common

ROOT = common.ROOT
require = c.require
read = lambda p: json.loads(Path(p).read_text(encoding='utf-8-sig'))
PROTOCOL = 'reference-cts-full-hil-v3'


def prepare(args):
    require(getattr(args, 'cts_log_saturation', False) is True
            and not getattr(args, 'debug_tx_pause', False)
            and not getattr(args, 'debug_backpressure_stimulus', False), 'explicit CTS-only availability mode required')
    plan = base.prepare(args)
    require(plan['profile'] == 'release' and plan['firmware_sha256'] in c.ELF_HASHES,
            'CTS requires an exact bound ordinary Release')
    data = (args.build_meta.resolve().parent/'CortexOS.elf').read_bytes()
    layout = c.geometry(data)
    idle_site = transaction.idle_geometry(data)
    require(plan['layout']['ticks'] == transaction.TICKS, 'compiled target tick address differs')
    plan.update(fixture_protocol=PROTOCOL, resource_protocol=PROTOCOL, cts_layout=layout,
                cts_log_saturation=True, cts_idle_site=idle_site, cts_hold_seconds=50, cts_release_gate_seconds=55,
                performance_sample=False)
    for name in ('scripts/lib/reference_cts.py', 'scripts/lib/reference_cts_transaction.py',
                 'scripts/lib/reference_cts_hil.py', 'scripts/test/run_app_smoke.ps1'):
        plan['inputs'][name] = common.image.sha((ROOT/name).read_bytes())
    return plan


def validate_phase(directory, gate, token):
    receipt = read(directory/'cts-phase.json')
    summary, meta = read(directory/'summary.json'), read(directory/'soak_meta.json')
    for key in ('hold_requested_ms', 'release_deadline_ms', 'after_completed_bursts', 'next_burst_index',
                'outstanding_requests', 'input_bytes_during_hold', 'retries', 'reply_deadline_ms', 'ready_ms', 'released_ms'):
        require(type(receipt[key]) is int and receipt[key] >= 0, 'phase counts/times must be nonnegative integers')
    require(summary.get('cts_log_saturation_requested') is True and meta.get('cts_log_saturation_requested') is True,
            'requested CTS load identity missing')
    require(receipt['protocol'] == 'reference-cts-phase-v2' and receipt['gate_token'] == token
            and receipt['hold_requested_ms'] == 50000 and receipt['release_deadline_ms'] == 55000
            and receipt['after_completed_bursts'] == 1 and receipt['next_burst_index'] == 2
            and receipt['outstanding_requests'] == receipt['input_bytes_during_hold'] == receipt['retries'] == 0
            and receipt['reply_deadline_ms'] == 3000 and receipt['performance_sample'] is False,
            'CTS phase limits changed')
    for key in ('ready_ms', 'released_ms'):
        require(type(receipt[key]) is int and receipt[key] >= 0, 'phase time must be an integer')
    require(50000 <= receipt['released_ms']-receipt['ready_ms'] < 55000, 'CTS gate duration differs')
    require(gate.read_text(encoding='ascii') == 'reference-cts-released-v1|'+token+'\n'
            and Path(str(gate)+'.ready').read_text(encoding='ascii') == 'reference-cts-ready-v1|'+token+'\n',
            'owned gate changed')
    bursts = [json.loads(line) for line in (directory/'pressure_bursts.jsonl').read_text(encoding='utf-8-sig').splitlines()]
    require(len(bursts) >= 2 and bursts[0]['completed_ms'] <= receipt['ready_ms']
            <= receipt['released_ms'] <= bursts[1]['start_ms'], 'hold overlaps outstanding/new requests')
    journal = [json.loads(line) for line in (directory/'serial.jsonl').read_text(encoding='utf-8-sig').splitlines()]
    ready = [i for i, row in enumerate(journal) if row.get('phase') == 'cts-ready']
    released = [i for i, row in enumerate(journal) if row.get('phase') == 'cts-released']
    require(len(ready) == len(released) == 1 and ready[0] < released[0], 'unique ordered CTS journal markers required')
    require(all(journal[i]['text'] == token and journal[i]['encoding'] == 'ascii' for i in (*ready, *released)),
            'CTS journal token differs')
    require(not any('tx-' in row.get('phase', '') for row in journal[ready[0]+1:released[0]]),
            'unexpected serial submission during no-request hold')
    before_writes = [r for r in journal[:ready[0]] if r.get('phase') == 'pressure-tx-written']
    require(len(before_writes) == 1, 'hold did not start after exactly one burst')
    frames = [json.loads(line) for line in (directory/'stat_frames.jsonl').read_text(encoding='utf-8-sig').splitlines()]
    require(len(frames) >= 8, 'pre/post original four-STAT frames required')
    before, after = frames[3], frames[4]
    require(before['Header']['reset'] == after['Header']['reset']
            and 0 < (after['Header']['uptime']-before['Header']['uptime']) & 0xffffffff < 0x80000000
            and after['Header']['feeds'] > before['Header']['feeds'], 'hold epoch/feed did not progress')
    roles = {'idle', 'command', 'rx', 'tx', 'health'}
    require(set(before['Tasks']) == set(after['Tasks']) == roles, 'missing actual reference role')
    for role in roles:
        old, new = before['Tasks'][role], after['Tasks'][role]
        require(old['pid'] == new['pid'] and 0 <= (new['runtime']-old['runtime']) & 0xffffffff < 0x80000000,
                'task identity/runtime regressed')
        if role != 'idle':
            require(new['hb'] is True and new['stale'] is False and new['age'] <= new['timeout'] == 1000,
                    'reference heartbeat not fresh after hold')
    return receipt


class Load(base.Load):
    def specification(self):
        return dict(super().specification(), availability_injection=dict(protocol=PROTOCOL,
            hold_seconds=50, release_gate_seconds=55, input_bytes_during_hold=0,
            outstanding_requests_during_hold=0, reply_deadline_ms=3000, retries=0, performance_sample=False))

    def command(self):
        return super().command()+['-CtsLogSaturation', '-CtsGate', str(self.backend.gate), '-CtsToken', self.backend.token]

    def validate(self):
        result = super().validate()
        receipt = validate_phase(self.directory, self.backend.gate, self.backend.token)
        result['cts_phase'] = receipt
        result['artifacts']['cts-phase.json'] = common.image.sha((self.directory/'cts-phase.json').read_bytes())
        return result

    def wait_ready(self):
        path = Path(str(self.backend.gate)+'.ready')
        deadline = self.now()+5
        while self.now() < deadline:
            self.check()
            require(self.process.poll() is None, 'serial worker stopped before ready')
            if path.exists():
                require(path.read_text(encoding='ascii') == 'reference-cts-ready-v1|'+self.backend.token+'\n',
                        'CTS ready gate differs')
                return
            time.sleep(0.01)
        raise ValueError('CTS serial-ready gate absent within 5s')


class Reader:
    def __init__(self, connection, backend):
        require(connection.getpeername()[0] in ('127.0.0.1', '::1'), 'loopback Tcl only')
        self.connection, self.backend = connection, backend
        self.commands = set()

    def exchange(self, name, script):
        require(name not in self.commands, 'single CTS command; no retries')
        self.commands.add(name)
        common.write_json(self.backend.run/(name+'.command.json'), dict(transport='owned-loopback-Tcl', timeout_seconds=10))
        with (self.backend.run/(name+'.tcl')).open('x', encoding='ascii') as stream:
            stream.write(script)
        raw = bytearray()
        deadline = time.monotonic()+10
        try:
            self.connection.sendall(script.encode('ascii')+b'\x1a')
            while True:
                remaining = deadline-time.monotonic()
                require(remaining > 0, 'CTS Tcl deadline; no replay')
                self.connection.settimeout(remaining)
                chunk = self.connection.recv(8192)
                require(chunk, 'CTS Tcl connection closed')
                raw.extend(chunk)
                require(len(raw) <= 16384, 'CTS transcript too large')
                if b'\x1a' in raw:
                    require(raw.endswith(b'\x1a') and raw.count(b'\x1a') == 1, 'invalid CTS Tcl framing')
                    return raw[:-1].decode('ascii')
        finally:
            with (self.backend.run/(name+'.response.bin')).open('xb') as stream:
                stream.write(raw)


class Backend(resources_hil.Backend):
    def __init__(self, args, run):
        super().__init__(args, run)
        self.token = uuid4().hex
        self.gate = run/'cts.released'
        self.owner = run/'cts.owned'
        self.query = None
        self.restored = False

    def prepare_plan(self):
        return prepare(self.args)

    def make_reader(self, connection):
        return Reader(connection, self)

    def capture(self, reader, emit, diagnostic):
        require(not diagnostic, 'CTS is not a timing diagnostic')
        require(not any(p.exists() for p in (self.gate, Path(str(self.gate)+'.ready'),
            Path(str(self.gate)+'.pending'), Path(str(self.gate)+'.ready.pending'), self.owner)), 'preexisting CTS gate/owner')
        # Full history hashing and command construction happen before the
        # serial worker's bounded gate. The live inputs remain pinned below.
        for path, digest in self.pins.items():
            require(common.image.sha(Path(path).read_bytes()) == digest, 'input changed before CTS load')
        load = Load(self)
        try:
            load.start()
            load.wait_for_burst()
            load.wait_ready()
            require(load.process.poll() is None, 'load not live at CTS query')
            self.query = transaction.parse_query(reader.exchange('cts-query', transaction.query_script()))
            common.write_json(self.run/'cts-original.json', self.query)
            armed_text = reader.exchange('cts-arm', transaction.arm_script(self.query, self.token, self.owner, self.plan['cts_layout']))
            self.restored = armed_text.splitlines().count('CTS_CLEANUP=restored-resumed') == 1
            armed = transaction.parse_phase(armed_text, 'arm', self.plan['firmware_sha256'])
            require(self.owner.read_text(encoding='ascii') == transaction.owner_text(self.query, self.token)+'\n', 'durable owner differs')
            begin = time.monotonic()
            emit(dict(event='CTS-held-running', target_tick=armed['tick'], host_monotonic=begin))
            while time.monotonic()-begin < 50:
                load.check()
                require(load.process.poll() is None, 'load stopped during finite CTS hold')
                time.sleep(0.02)
            finish_started = time.monotonic()
            text = reader.exchange('cts-finish', transaction.finish_script(self.query, self.token, self.owner, self.plan['cts_layout']))
            self.restored = text.splitlines().count('CTS_CLEANUP=restored-resumed') == 1
            finished = transaction.parse_phase(text, 'finish', self.plan['firmware_sha256'])
            require(self.restored and finish_started-begin >= 50, 'finite hold/restore not established')
            delta = c.saturation_delta(armed['channels'], finished['channels'])
            tick_delta = (finished['tick']-armed['tick']) & 0xffffffff
            require(0 < tick_delta < 0x80000000, 'target did not progress across hold')
            temporary = Path(str(self.gate)+'.pending')
            with temporary.open('x', encoding='ascii', newline='\n') as stream:
                stream.write('reference-cts-released-v1|'+self.token+'\n')
            require(not self.gate.exists(), 'foreign release gate exists')
            temporary.rename(self.gate)
            while load.completed is None:
                load.check()
                if load.completed is None:
                    time.sleep(0.05)
            for path, digest in self.pins.items():
                require(common.image.sha(Path(path).read_bytes()) == digest, 'input changed before CTS acceptance')
            load.completed_in_capture = True
            result = dict(protocol=PROTOCOL, hardware_verified=True, actual_diagnostic_full=True,
                diagnostic_drop_delta=delta['diagnostic_drop_delta'], reliable_drops=0,
                arm=armed, finish=finished, target_tick_delta=tick_delta, host_hold_seconds=finish_started-begin,
                original_registers_restored=True, debug_freeze_restored=True, cpu_resumed=True,
                load=load.completed, load_directory=load.directory.relative_to(ROOT).as_posix(),
                no_requests_during_hold=True, continuous_requests_during_hold_proven=False,
                serial_deadlines_unchanged=True, debugger_interference=True, performance_sample=False,
                all_load_classes_covered=False, timing_performance_accepted=False, full_resource_accepted=False)
            self.board_state = 'CTS-full-observed-restored-ordinary-reference-running'
            return 'cts-observation.json', result
        except Exception as error:
            load.failure = load.failure or str(error)
            raise
        finally:
            load.close()

    def observe(self, diagnostic=False):
        try:
            result = super().observe(diagnostic)
            self.board_state = 'CTS-full-observed-restored-ordinary-reference-running'
            return result
        finally:
            if self.owner.exists() and not self.restored:
                self.emergency_cleanup()

    def emergency_cleanup(self):
        require(self.query is not None and not self.process_tree_unknown, 'CTS cleanup lacks known query/process ownership')
        observer = self.run/'observer.result.json'
        require(observer.is_file() and read(observer).get('owned_process_stopped') is True,
                'CTS cleanup cannot compete with an unverified observer')
        require(self.owner.read_text(encoding='ascii') == transaction.owner_text(self.query, self.token)+'\n', 'CTS cleanup owner mismatch')
        script = self.run/'cts-failure-cleanup.tcl'
        with script.open('x', encoding='ascii') as stream:
            stream.write(common.observer_config(self.args.probe)+transaction.cleanup_script(
                         self.query, self.token, self.owner, self.plan['firmware_sha256'])
                         +'\necho CTS_FAILURE_RESTORED_AND_RESUMED\nshutdown\n')
        self.pins[str(script.resolve())] = common.image.sha(script.read_bytes())
        out, err = self.invoke('cts-failure-cleanup', [self.args.openocd, '-s', self.args.openocd_scripts, '-f', script], 15)
        require((out+'\n'+err).splitlines().count('CTS_FAILURE_RESTORED_AND_RESUMED') == 1, 'CTS external cleanup unverified')
        self.restored = True
        self.board_state = 'CTS-test-failed-cleaned-resumed-no-acceptance'

    def post_readback(self):
        require(self.restored and not self.process_tree_unknown, 'post-readback requires restored known ownership')
        observer = self.run/'observer.result.json'
        require(observer.is_file() and read(observer).get('owned_process_stopped') is True,
                'post-readback cannot compete with the observer')
        directory = self.run/'post-readback'
        directory.mkdir()
        backend = common.Backend(self.args, directory)
        backend.data = self.data
        backend.pins = self.pins.copy()
        try:
            backend.readback()
        finally:
            self.process_tree_unknown |= backend.process_tree_unknown
        self.board_state = 'CTS-full-observed-post-Flash-matched-ordinary-reference-running'

    def warm_smoke(self):
        out, _ = self.invoke('cts-warm-smoke', [self.args.powershell, '-NoProfile', '-NonInteractive',
            '-ExecutionPolicy', 'Bypass', '-File', ROOT/'scripts/test/run_app_smoke.ps1',
            '-Board', 'f411-nucleo', '-Port', self.args.port, '-Probe', self.args.probe,
            '-Mode', 'protected-reference', '-BuildMeta', self.args.build_meta,
            '-BaudRate', '115200', '-ReadTimeoutMs', '3000', '-StartupWindowMs', '2500'], 60)
        paths = re.findall(r'(?m)^smoke ok:\s*(.+)$', out)
        require(len(paths) == 1, 'one completed warm smoke required')
        folder = Path(paths[0].strip()).resolve()
        require(folder.is_relative_to(ROOT/'runs/smoke'), 'warm smoke outside formal run root')
        summary, meta = read(folder/'summary.json'), read(folder/'smoke_meta.json')
        require(summary['mode'] == 'protected-reference' and summary['firmware_sha256'] == self.plan['firmware_sha256']
                and summary['protocol_passed'] is True and summary['commands_sent'] == summary['commands_passed'] == 5
                and summary['commands_failed'] == 0 and summary['flash_completed'] is False
                and meta['reset_before_capture'] is False and meta['flash'] is False
                and meta['status'] == 'protocol-completed', 'ordinary warm recovery failed or reset')
        common.write_json(self.run/'warm-smoke-association.json', dict(directory=folder.relative_to(ROOT).as_posix(),
            summary_sha256=common.image.sha((folder/'summary.json').read_bytes()),
            meta_sha256=common.image.sha((folder/'smoke_meta.json').read_bytes()), flash=False, reset=False))
        self.board_state = 'CTS-full-observed-Flash-matched-ordinary-reference-warm-smoke-passed'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta', 'resource-budget', 'resource-evidence', 'openocd', 'openocd-scripts', 'probe-rs', 'powershell'):
        parser.add_argument('--'+name, type=Path, required=True)
    parser.add_argument('--probe', required=True)
    parser.add_argument('--port', required=True)
    for name in ('cts-log-saturation', 'confirmed-f411', 'motion-disconnected'):
        parser.add_argument('--'+name, action='store_true')
    args = parser.parse_args()
    run = ROOT/'runs/mpu-reference-cts-hil'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    backend = Backend(args, run)
    result = dict(status='incomplete', started_utc=datetime.now(timezone.utc).isoformat(), protocol=PROTOCOL,
                  complete_goal=False, timing_performance_accepted=False, full_resource_accepted=False)
    code = 1
    try:
        observation = base.sequence(backend, args.confirmed_f411, args.motion_disconnected)
        backend.post_readback()
        backend.warm_smoke()
        result.update(status='ordinary-reference-CTS-full-observed', diagnostic_drop_delta=observation['diagnostic_drop_delta'])
        code = 0
    except Exception as error:
        result.update(status='failed', error=str(error))
    finally:
        result.update(hardware_access=backend.hardware_access, flashed=False, reset=False,
            board_state=backend.board_state, restored=backend.restored, process_tree_unknown=backend.process_tree_unknown,
            finished_utc=datetime.now(timezone.utc).isoformat())
        common.write_json(run/'result.json', result)
        print(json.dumps(result, indent=2))
        print('Artifacts:', run)
    return code


if __name__ == '__main__':
    raise SystemExit(main())
