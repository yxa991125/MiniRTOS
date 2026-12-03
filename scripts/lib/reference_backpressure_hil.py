"""Ordinary F411 backpressure resource sampling, only via run_mpu_hil.ps1."""
import argparse
import base64
import copy
from datetime import datetime, timezone
import json
from pathlib import Path
import re
import subprocess
import time
from uuid import uuid4

import reference_backpressure_capture as capture
import reference_backpressure_event as event
import reference_resource_hil as resources_hil
import reference_resources as resources
import timing_hil as common
from timing_metrics_load import NormalLoad
import timing_metrics_pressure as pressure

ROOT = common.ROOT
require = common.clock.require
read = lambda path: json.loads(Path(path).read_text(encoding='utf-8-sig'))


def prepare(args):
    plan = resources.prepare(args.build_meta, args.resource_budget, args.resource_evidence, ROOT)
    native = event.geometry((args.build_meta.resolve().parent/'CortexOS.elf').read_bytes())
    stimulus = bool(getattr(args, 'debug_backpressure_stimulus', False))
    pause_tx = bool(getattr(args, 'debug_tx_pause', False))
    require(not pause_tx or (not stimulus and native['profile'] == 'debug'
            and native['elf_sha256'] in capture.TX_PAUSE_IMAGES), 'DebugTxPause requires a bound ordinary Debug without the old stimulus')
    require(not stimulus or plan['profile'] == 'debug', 'DebugBackpressureStimulus requires an ordinary Debug receipt')
    if stimulus:
        capacity = capture.prerequisite.rx_capacity((args.build_meta.resolve().parent/'CortexOS.elf').read_bytes())
        require(512 <= capacity['capacity_bytes'],
                'Debug stimulus unavailable: 512-byte lossless burst exceeds native RX capacity without a drain guarantee')
    plan['debug_backpressure_stimulus'] = stimulus
    plan['debug_tx_pause'] = pause_tx
    require(native['elf_sha256'] == plan['firmware_sha256'], 'ordinary resource/event identity differs')
    budget = read(args.resource_budget)
    if plan['budget_kind'] == 'ordinary-basic-context':
        bound = resources.budget_profile(budget, plan['profile'], plan['firmware_sha256'])
        tx_bound = bound['basic_psp']['tx']['bound_bytes']
    else:
        rows = [r for r in budget['profiles'] if r['profile'] == plan['profile']
                and r['normal_elf_sha256'].upper() == plan['firmware_sha256']]
        require(len(rows) == 1, 'unique ordinary resource budget required')
        tx_bound = rows[0]['basic_psp']['tx']['normal_bound']
    plan.update(event=native, fixture_protocol=event.PROTOCOL, resource_protocol=event.PROTOCOL,
                tx_psp_static_bound=tx_bound)
    for name in ('scripts/lib/reference_backpressure_hil.py', 'scripts/lib/reference_backpressure.py',
                 'scripts/lib/reference_backpressure_event.py', 'scripts/lib/reference_backpressure_capture.py',
                 'scripts/lib/reference_resource_hil.py', 'scripts/lib/reference_resources.py',
                 'scripts/lib/app_isolation_image.py', 'scripts/lib/app_isolation_observation.py',
                 *pressure.SOURCES):
        plan['inputs'][name] = common.image.sha((ROOT/name).read_bytes())
    return plan


def sequence(backend, confirmed, disconnected):
    require(confirmed is True and disconnected is True, 'explicit F411/safety selection required')
    backend.preflight()
    backend.identify()
    backend.readback()
    return backend.observe()


class Load(NormalLoad):
    mode = 'ordinary-pressure'

    def specification(self):
        spec = pressure.specification()
        if self.backend.plan.get('debug_tx_pause', False):
            spec['availability_injection'] = dict(protocol='debug-tx-pause-v1', after_completed_bursts=1,
                next_burst_index=2, input_bytes=20, commands=4, writes_added=0, retries=0,
                arm_gate_deadline_ms=5000, reply_deadline_ms=3000, breakpoint_deadline_ms=10000,
                irq=6, performance_sample=False)
        if self.backend.plan['debug_backpressure_stimulus']:
            spec['debug_subphase'] = dict(protocol='debug-unknown-pressure-v1', after_completed_bursts=1,
                commands=256, input_bytes=512, expected_reply='ERR unknown', expected_reply_bytes=3328,
                arm_gate_deadline_ms=5000, reply_deadline_ms=3000, breakpoint_deadline_ms=10000,
                writes=1, retries=0, performance_sample=False)
        return spec

    @property
    def directory(self):
        return self.backend.run/'load/ordinary'

    def command(self):
        b = self.backend
        command = [str(v) for v in (b.args.powershell, '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass',
            '-File', ROOT/'scripts/test/soak_default_app.ps1', '-Board', 'f411-nucleo', '-Port', b.args.port,
            '-Probe', b.args.probe, '-Baud', '115200', '-Mode', 'protected-reference', '-BuildMeta', b.args.build_meta,
            '-NoFlash', '-NoReset', '-FullHealth', '-ReferencePressure', '-DurationSec', '60', '-PauseMs', '100',
            '-StatEvery', '1', '-ReadSliceMs', '1800', '-RetryLimit', '0', '-OutputRoot', b.run/'load', '-RunId', 'ordinary')]
        if b.plan['debug_backpressure_stimulus']:
            command += ['-DebugBackpressureStimulus', '-DebugBackpressureGate', str(b.arm_gate['path']),
                        '-DebugBackpressureToken', b.arm_gate['token']]
        if b.plan.get('debug_tx_pause', False):
            command += ['-DebugTxPause', '-TxPauseGate', str(b.arm_gate['path']), '-TxPauseToken', b.arm_gate['token']]
        return command

    def start(self):
        require(self.started is None and self.process is None and not self.closed, 'ordinary load cannot restart')
        if self.backend.plan['debug_backpressure_stimulus'] or self.backend.plan.get('debug_tx_pause', False):
            require(not Path(self.backend.arm_gate['path']).exists()
                    and not Path(self.backend.arm_gate['path']).with_suffix('.owned').exists(), 'preexisting stimulus gate/ownership refused')
        for path, digest in self.backend.pins.items():
            require(common.image.sha(Path(path).read_bytes()) == digest, 'input changed before ordinary pressure')
        common.write_json(self.path('command.json'), dict(arguments=self.command(), specification=self.specification(),
            timing_window_used=False, started_utc=datetime.now(timezone.utc).isoformat()))
        self.stdout = self.path('stdout.log').open('xb')
        self.stderr = self.path('stderr.log').open('xb')
        self.started = self.now()
        self.process = subprocess.Popen(self.command(), cwd=ROOT, stdout=self.stdout, stderr=self.stderr,
                                        creationflags=subprocess.CREATE_NO_WINDOW)

    def wait_for_burst(self):
        deadline = self.now()+25
        path = self.directory/'pressure_bursts.jsonl'
        while self.now() < deadline:
            self.check()
            require(self.process.poll() is None and self.completed is None, 'ordinary load ended before event capture')
            if path.exists():
                lines = path.read_text(encoding='utf-8-sig').splitlines()
                if lines:
                    # A concurrent append can have an incomplete final line; only
                    # use its first complete, newline-terminated burst record.
                    text = path.read_text(encoding='utf-8-sig')
                    if '\n' in text:
                        burst = json.loads(text.split('\n', 1)[0])
                        require(burst['index'] == 1 and burst['frames'] == 4 and burst['bytes_written'] == 20
                                and burst['deadline_ms'] == burst['start_ms']+3000
                                and burst['start_ms'] <= burst['completed_ms'] < burst['deadline_ms'],
                                'first ordinary burst incomplete or late')
                        return burst
            time.sleep(0.02)
        raise ValueError('first completed ordinary pressure burst not observed within 25s')

    def validate(self):
        directory = self.directory
        summary, health, meta, provenance = [read(directory/name) for name in
            ('summary.json', 'health_summary.json', 'soak_meta.json', 'image_preflight.json')]
        plan = self.backend.plan
        require(summary['mode'] == health['mode'] == meta['mode'] == provenance['mode'] == 'protected-reference'
                and summary['firmware_sha256'] == provenance['firmware_sha256'] == plan['firmware_sha256']
                and provenance['profile'] == plan['profile'] and provenance['status'] == 'receipt-and-elf-verified',
                'ordinary pressure image/receipt mismatch')
        require(summary['protocol_passed'] is True and summary['reference_pressure_requested'] is True
                and summary['full_stat_observation_passed'] is True and summary['full_health_requested'] is True
                and summary['commands_sent'] == summary['commands_passed'] > 0
                and all(type(summary[k]) is int and summary[k] == 0 for k in
                    ('commands_failed', 'command_retries', 'fault_lines', 'max_stale',
                     'max_rx_overflow', 'max_tx_overflow', 'max_rx_errors', 'max_tx_errors', 'max_tx_recovers',
                     'max_line_drop', 'max_cmd_drop')), 'ordinary load failed or unhealthy')
        expected_errors = 256 if plan['debug_backpressure_stimulus'] else 0
        require(type(summary['error_lines']) is int and summary['error_lines'] == expected_errors,
                'unexpected ordinary load errors')
        stimulus = None
        if plan['debug_backpressure_stimulus']:
            stimulus = self.validate_stimulus(summary, meta)
        else:
            require(not summary.get('debug_backpressure_stimulus_requested', False), 'unrequested Debug stimulus')
        require(meta['status'] == 'protocol-completed' and meta['flash_requested'] is False
                and meta['reset_requested'] is False and summary['flashed'] is False and summary['reset'] is False
                and summary['serial_dtr_enable'] is False and summary['serial_rts_enable'] is False
                and summary['duration_sec'] == 60, 'ordinary load changed/reset/replayed')
        require(health['completed'] is True and health['full_stat_observation_passed'] is True
                and health['failure'] is None and health['observed_ms'] >= 60000
                and health['periodic_records'] >= 2 and health['sample_records'] >= 2
                and health['roles'] == dict(idle=0, command=1, rx=2, tx=3, health=4)
                and health['last_stat']['feeds'] > health['first_stat']['feeds'], 'ordinary load progress incomplete')
        epoch_tick,epoch_reset=resources.epoch_reference(plan)
        require(health['first_stat']['reset'] == health['last_stat']['reset'] == epoch_reset
                and (health['first_stat']['uptime']-epoch_tick) & 0xffffffff < 0x80000000,
                'ordinary load no longer associated with same reset epoch')
        names = ('summary.json', 'health_summary.json', 'soak_meta.json', 'image_preflight.json',
                 'serial.jsonl', 'session.log', 'stat_frames.jsonl')
        base = {'class': 'pressure', 'observed': True, 'commands': summary['commands_sent'],
                'stat_frames': health['stat_frames'], 'periodic_records': health['periodic_records'],
                'sample_records': health['sample_records'],
                'artifacts': {name: common.image.sha((directory/name).read_bytes()) for name in names}}
        # Reuse the unchanged four-STAT/raw-write/drop accounting validator,
        # without pretending this ordinary image has a timing capture window.
        result = pressure.validate_result(directory, {'load': pressure.specification()}, base)
        if plan.get('debug_tx_pause', False):
            gate = read(directory/'debug-tx-pause.json')
            bursts = [json.loads(line) for line in (directory/'pressure_bursts.jsonl').read_text(encoding='utf-8-sig').splitlines()]
            require(summary.get('debug_tx_pause_requested') is True and meta.get('debug_tx_pause_requested') is True
                    and gate['protocol'] == 'debug-tx-pause-v1' and gate['gate_token'] == self.backend.arm_gate['token']
                    and gate['after_completed_bursts'] == 1 and gate['next_burst_index'] == 2
                    and gate['input_bytes'] == 20 and gate['commands'] == 4 and gate['writes_added'] == gate['retries'] == 0
                    and gate['reply_deadline_ms'] == 3000 and gate['performance_sample'] is False
                    and bursts[0]['completed_ms'] <= gate['gate_wait_start_ms'] <= gate['gate_seen_ms'] <= bursts[1]['start_ms']
                    and gate['gate_seen_ms']-gate['gate_wait_start_ms'] < 5000, 'TX pause gate/input phase differs')
            require(Path(self.backend.arm_gate['path']).read_text(encoding='ascii').rstrip('\r\n') ==
                    'debug-tx-pause-v1|'+gate['gate_token'], 'TX pause owned gate differs')
            result['availability_injection'] = gate
        else:
            require(not summary.get('debug_tx_pause_requested', False) and not meta.get('debug_tx_pause_requested', False),
                    'unrequested TX pause')
        if stimulus is not None:
            result['debug_stimulus'] = stimulus
        return result

    def wait_for_capture_window(self):
        if self.backend.plan['debug_backpressure_stimulus'] or self.backend.plan.get('debug_tx_pause', False):
            require(self.process.poll() is None and not Path(self.backend.arm_gate['path']).exists(),
                    'owned stimulus gate window missing')
            return dict(protocol='debug-tx-pause-v1' if self.backend.plan.get('debug_tx_pause', False) else 'debug-unknown-pressure-v1', first_burst_completed=True,
                arm_gate=self.backend.arm_gate, workload_delayed_before_write_for_arming=True,
                post_write_reply_deadline_ms=3000, breakpoint_wait_ms=10000, performance_sample=False)
        deadline = self.now()+5
        journal = self.directory/'serial.jsonl'
        bursts = self.directory/'pressure_bursts.jsonl'
        def snapshot():
            raw = journal.read_bytes()
            end = raw.rfind(b'\n')+1
            rows = [json.loads(line) for line in raw[:end].decode('utf-8-sig').splitlines()]
            writes = [r for r in rows if r.get('phase') == 'pressure-tx-written']
            attempts = [r for r in rows if r.get('phase') == 'pressure-tx-attempt']
            completed = bursts.read_text(encoding='utf-8-sig').count('\n')
            return raw[:end], writes, attempts, completed
        while self.now() < deadline:
            self.check()
            require(self.process.poll() is None, 'ordinary load not live before breakpoint window')
            prefix, writes, attempts, completed = snapshot()
            require(len(writes) <= 2 and len(attempts) <= 2 and completed == 1,
                    'bounded second-burst observation window missed; no retry')
            if len(writes) == len(attempts) == 2:
                # Only observation is delayed. The unchanged workload keeps
                # receiving, so bytes already in flight can reach the fast IRQ.
                time.sleep(0.01)
                prefix, writes, attempts, completed = snapshot()
                require(len(writes) == len(attempts) == 2 and completed == 1,
                        'second-burst observation window moved; no retry')
                require(writes[-1]['encoding'] == 'base64' and writes[-1]['endpoint'] == 'app'
                        and base64.b64decode(writes[-1]['text'],validate=True) == pressure.BURST,
                        'owned second-burst raw write differs')
                return dict(written_bursts=2, completed_bursts=1, observation_settle_ms=10,
                    journal_prefix_bytes=len(prefix), journal_prefix_sha256=common.image.sha(prefix),
                    write_record=writes[-1], workload_delayed=False, wire_drained_proven=False)
            time.sleep(0.01)
        raise ValueError('second-burst raw write not observed within 5s')

    def validate_stimulus(self, summary, meta):
        data = read(self.directory/'debug-backpressure-stimulus.json')
        token = self.backend.arm_gate['token']
        require(meta['debug_backpressure_stimulus_requested'] is True
                and summary['debug_backpressure_stimulus_requested'] is True
                and summary['stimulus_commands_sent'] == summary['stimulus_commands_passed'] == 256
                and summary['expected_stimulus_error_lines'] == 256
                and summary['commands_sent_including_stimulus'] == summary['commands_sent']+256,
                'stimulus command/error accounting differs')
        require(data['protocol'] == 'debug-unknown-pressure-v1' and data['commands'] == 256
                and data['bytes_written'] == 512 and data['expected_error_replies'] == 256
                and data['gate_token'] == token and data['retries'] == 0
                and data['gate_wait_start_ms'] <= data['gate_seen_ms'] == data['start_ms']
                and data['gate_seen_ms']-data['gate_wait_start_ms'] < 5000
                and data['start_ms'] <= data['completed_ms'] < data['deadline_ms'] == data['start_ms']+3000,
                'stimulus gate/deadline/result differs')
        require(Path(self.backend.arm_gate['path']).read_text(encoding='ascii').rstrip('\r\n') ==
                'debug-unknown-pressure-v1|'+token, 'owned arm gate differs')
        payload = base64.b64encode(b'?\n'*256).decode()
        require(data['input_base64'] == payload, 'fixed stimulus payload differs')
        journal = [json.loads(s) for s in (self.directory/'serial.jsonl').read_text(encoding='utf-8-sig').splitlines()]
        writes = [r for r in journal if r['phase'].startswith('debug-backpressure-tx-')]
        require([r['phase'] for r in writes] == ['debug-backpressure-tx-attempt','debug-backpressure-tx-written']
                and all(r['text'] == payload and r['encoding'] == 'base64' and r['endpoint'] == 'app' for r in writes),
                'stimulus raw write replayed or changed')
        start = next(i for i, r in enumerate(journal) if r['phase'] == 'debug-backpressure-tx-written')
        end = next((i for i in range(start+1, len(journal)) if journal[i]['phase'] == 'pressure-tx-attempt'), None)
        require(end is not None, 'ordinary pressure did not resume after Debug stimulus')
        replies = [i for i, r in enumerate(journal) if r['phase'] == 'rx-line' and r['text'].rstrip('\r') == 'ERR unknown']
        require(len(replies) == 256 and all(start < i < end for i in replies), 'raw stimulus replies not conserved in owned phase')
        return dict(protocol=data['protocol'], commands=256, expected_errors=256, raw_write_count=1,
            gate_token=token, ordinary_commands=summary['commands_sent'],
            total_commands=summary['commands_sent_including_stimulus'],
            artifacts={name: common.image.sha((self.directory/name).read_bytes())
                for name in ('debug-backpressure-stimulus.json', 'serial.jsonl')},
            gate_sha256=common.image.sha(Path(self.backend.arm_gate['path']).read_bytes()),
            performance_sample=False)


class Reader:
    def __init__(self, connection, backend):
        require(connection.getpeername()[0] in ('127.0.0.1', '::1'), 'loopback Tcl transport required')
        self.connection, self.backend = connection, backend
        self.started = False
        self.prepared = False

    def prepare(self):
        require(not self.prepared and not self.started, 'single capture preparation; no retries')
        pause_tx = self.backend.plan.get('debug_tx_pause', False)
        arm_gate = self.backend.arm_gate if self.backend.plan['debug_backpressure_stimulus'] or pause_tx else None
        script = capture.command(self.backend.plan['event'], arm_gate, pause_tx=pause_tx)
        path = self.backend.run/'capture-command.tcl'
        with path.open('x', encoding='ascii') as stream:
            stream.write(script)
        self.backend.pins[str(path.resolve())] = common.image.sha(path.read_bytes())
        for source, digest in self.backend.pins.items():
            require(common.image.sha(Path(source).read_bytes()) == digest, 'input/tool changed before capture preparation')
        self.inventory = dict(self.backend.pins)
        self.plan = copy.deepcopy(self.backend.plan)
        self.arm_gate = copy.deepcopy(arm_gate)
        self.script = script
        historical = {(ROOT/name).resolve() for name in self.backend.plan['historical_inputs']}
        live = {(ROOT/name).resolve() for name in self.backend.plan['inputs']}
        self.capture_pins = {source:digest for source,digest in self.inventory.items()
                             if Path(source).resolve() not in historical or Path(source).resolve() in live}
        self.prepared = True
        common.write_json(self.backend.run/'capture-preparation.json', dict(
            full_pin_count=len(self.inventory), hot_pin_count=len(self.capture_pins),
            completed_before_load=True, historical_recheck_required_before_acceptance=True,
            gate_deadlines_changed=False, device_operations=False))

    def verify(self, *, complete):
        require(self.prepared and self.backend.pins == self.inventory and self.backend.plan == self.plan,
                'capture inventory/plan changed after preparation')
        pause_tx = self.backend.plan.get('debug_tx_pause', False)
        gate = self.backend.arm_gate if self.backend.plan['debug_backpressure_stimulus'] or pause_tx else None
        require(gate == self.arm_gate, 'capture gate changed after preparation')
        for source, digest in (self.inventory if complete else self.capture_pins).items():
            require(common.image.sha(Path(source).read_bytes()) == digest, 'input/tool changed before capture acceptance')

    def capture(self):
        require(self.prepared and not self.started, 'prepared single event capture required; no retries')
        self.started = True
        self.verify(complete=False)
        pause_tx = self.backend.plan.get('debug_tx_pause', False)
        arm_gate = self.arm_gate
        self.connection.settimeout(18)
        self.backend.capture_attempted = True
        deadline = time.monotonic()+18
        data = bytearray()
        try:
            self.connection.sendall(self.script.encode('ascii')+b'\x1a')
            while True:
                remaining = deadline-time.monotonic()
                require(remaining > 0, 'event transport deadline; no replay')
                self.connection.settimeout(remaining)
                chunk = self.connection.recv(8192)
                require(chunk, 'event Tcl connection closed')
                data.extend(chunk)
                require(len(data) <= 262145, 'event transcript limit exceeded')
                if b'\x1a' in data:
                    require(data.endswith(b'\x1a') and data.count(b'\x1a') == 1, 'event Tcl framing differs')
                    text = data[:-1].decode('ascii')
                    self.backend.capture_restored = text.splitlines().count('BACKPRESSURE_CLEANUP=restored-resumed') == 1
                    return capture.parse(text, self.backend.plan['event'], arm_gate, pause_tx=pause_tx)
        finally:
            with (self.backend.run/'capture-response.bin').open('xb') as stream:
                stream.write(data)


class Backend(resources_hil.Backend):
    def __init__(self, args, run):
        super().__init__(args, run)
        self.capture_attempted = False
        self.capture_restored = False
        self.arm_gate = dict(path=str(run/('debug-tx-pause.armed' if getattr(args, 'debug_tx_pause', False)
                                        else 'debug-backpressure.armed')), token=uuid4().hex)

    def prepare_plan(self):
        return prepare(self.args)

    def make_reader(self, connection):
        return Reader(connection, self)

    def capture(self, reader, emit, diagnostic):
        require(not diagnostic, 'ordinary resource event is not a timing diagnostic')
        load = Load(self)
        try:
            reader.prepare()
            load.start()
            first_burst = load.wait_for_burst()
            emit(dict(event='first-owned-burst-completed', burst=first_burst))
            window = load.wait_for_capture_window()
            common.write_json(self.run/'capture-load-window.json',window)
            require(load.process.poll() is None, 'load process not live at capture')
            before = time.perf_counter_ns()
            result, snapshots, registers = reader.capture()
            after = time.perf_counter_ns()
            emit(dict(event='resource-event-returned', before_ns=before, after_ns=after,
                      pc=registers['pc'], ticket=result['ticket']))
            require(result['tx_psp_watermark_bytes'] <= self.plan['tx_psp_static_bound']
                    and result['msp_watermark_bytes'] <= self.plan['msp_static_bound']
                    and result['msp_instant_bytes'] <= self.plan['msp_static_bound'],
                    'event resource observation exceeds existing static bounds')
            common.write_json(self.run/'event-decoded.json', result)
            for p, snapshot in enumerate(snapshots, 1):
                for name, raw in snapshot.items():
                    with (self.run/('%s-%d.bin' % (name, p))).open('xb') as stream:
                        stream.write(raw)
            while load.completed is None:
                load.check()
                if load.completed is None:
                    time.sleep(0.05)
            health = read(load.directory/'health_summary.json')
            first, last, tick = health['first_stat']['uptime'], health['last_stat']['uptime'], result['tick']
            require((tick-first) & 0xffffffff <= (last-first) & 0xffffffff < 0x80000000,
                    'event tick not inside owned load interval')
            reader.verify(complete=True)
            result.update(hardware_verified=True, halt_ownership_verified=True, debug_freeze_restored=True,
                hardware_breakpoint_removed=True, cpu_resumed=True, load=load.completed,
                tx_psp_static_bound=self.plan['tx_psp_static_bound'], msp_static_bound=self.plan['msp_static_bound'],
                load_directory=load.directory.relative_to(ROOT).as_posix(), event_host_interval_ns=[before, after],
                serial_deadlines_unchanged=True, debugger_interference=True, performance_sample=False)
            # The owned resource capture method spans the load's completion;
            # this is not a nominal timing-window assertion.
            load.completed_in_capture = True
            self.board_state = 'ordinary-reference-backpressure-observed-restored-running'
            return 'backpressure-observation.json', result
        except Exception as error:
            load.failure = load.failure or str(error)
            raise
        finally:
            load.close()

    def observe(self, diagnostic=False):
        try:
            result = super().observe(diagnostic)
            self.board_state = 'ordinary-reference-backpressure-observed-restored-running'
            return result
        finally:
            if self.capture_attempted and not self.capture_restored:
                self.emergency_cleanup()
            elif self.capture_restored and self.board_state != 'ordinary-reference-backpressure-observed-restored-running':
                self.board_state = 'event-failed-debug-state-restored-no-acceptance'

    def emergency_cleanup(self):
        # Only clean a transaction which recorded exclusive empty-FPB/running
        # ownership before any debug write. Never turn cleanup into a retry.
        text = '\n'.join(p.read_text(encoding='utf-8', errors='replace') for p in
            (self.run/'observer.stdout.log', self.run/'observer.stderr.log') if p.exists())
        fpb = re.findall(r'(?m)^BACKPRESSURE_FPB_ORIGINAL=([0-9A-F]{8})\s*$', text)
        pause_owned = None
        if self.plan.get('debug_tx_pause', False):
            require(self.plan['event']['elf_sha256'] in capture.TX_PAUSE_IMAGES
                    and self.plan['event']['profile'] == 'debug', 'TX cleanup image differs')
            receipt = Path(self.arm_gate['path']).with_suffix('.owned')
            if receipt.exists():
                fields = receipt.read_text(encoding='ascii').rstrip('\r\n').split('|')
                require(len(fields) == 5 and fields[:2] == ['debug-tx-pause-v1', self.arm_gate['token']]
                        and all(re.fullmatch('[0-9A-F]{8}', v) for v in fields[2:]), 'TX cleanup ownership receipt differs')
                irq0, irq1, prior_fpb = [int(v, 16) for v in fields[2:]]
                require(irq0 & 0x40 and irq1 & 0x40 and prior_fpb & ~1 == 0x260, 'TX cleanup original enable/FPB differs')
                require(len(fpb) <= 1 and (not fpb or int(fpb[0], 16) == prior_fpb), 'TX cleanup debug receipt conflicts')
                pause_owned = (irq0, irq1)
                fpb = ['%08X' % prior_fpb]
        if (pause_owned is None and text.count('BACKPRESSURE_FREEZE_ORIGINAL=00000000') != 1) or len(fpb) != 1:
            self.board_state = 'capture-failed-without-owned-debug-state-see-raw'
            return
        require(not self.process_tree_unknown, 'unknown process tree; no competing cleanup command')
        pc = self.plan['event']['trigger']['breakpoint_pc']
        comparator = (pc & 0x1ffffffc) | 1 | (0x80000000 if pc & 2 else 0x40000000)
        script = common.observer_config(self.args.probe)+('\nset expected 0x%08x\n' % comparator)+'''
proc bp_read32 {addr count} {
    set words {}
    for {set i 0} {$i < $count} {incr i} {
        lappend words {*}[read_memory [expr {$addr + $i * 4}] 32 1]
    }
    return $words
}
set cleanup_freeze [lindex [read_memory 0xE0042008 32 1] 0]
if {$cleanup_freeze != 0 && $cleanup_freeze != 0x1800} {error {Unowned freeze; cleanup refused}}
'''
        if pause_owned is not None:
            script += '''
set cleanup_comparators [bp_read32 0xE0002008 6]
if {[llength $cleanup_comparators] != 6} {error {Incomplete comparator ownership read}}
foreach value $cleanup_comparators {if {$value != 0 && $value != $expected} {error {Unowned comparator; TX cleanup refused}}}
set cleanup_irqs [bp_read32 0xE000E100 2]
if {[llength $cleanup_irqs] != 2 ||
    ([lindex $cleanup_irqs 0] != %d && [lindex $cleanup_irqs 0] != %d) ||
    [lindex $cleanup_irqs 1] != %d} {error {Unowned IRQ state; TX cleanup refused}}
mww 0xE000E100 0x40
set cleanup_irqs [bp_read32 0xE000E100 2]
if {[llength $cleanup_irqs] != 2 || [lindex $cleanup_irqs 0] != %d || [lindex $cleanup_irqs 1] != %d} {error {TX cleanup restore differs}}
echo BACKPRESSURE_TX_AVAILABILITY_RESTORED
''' % (pause_owned[0], pause_owned[0] & ~0x40, pause_owned[1], *pause_owned)
        script += '''
for {set at 0xE0002008} {$at < 0xE0002020} {incr at 4} {
    set value [lindex [read_memory $at 32 1] 0]
    if {$value == $expected} {mww $at 0} elseif {$value != 0} {error {Unowned comparator; cleanup refused}}
}
foreach value [bp_read32 0xE0002008 6] {if {$value != 0} {error {FPB cleanup readback differs}}}
'''+('mww 0xE0002000 %d\n' % ((int(fpb[0], 16) & 1) | 2))+(
    'if {([lindex [read_memory 0xE0002000 32 1] 0] & 1) != %d} {error {FPB enable cleanup differs}}\n' % (int(fpb[0],16)&1))+'''
mww 0xE0042008 0
if {[lindex [read_memory 0xE0042008 32 1] 0] != 0} {error {Freeze cleanup failed}}
if {([lindex [read_memory 0xE000EDF0 32 1] 0] & 0x20000) != 0} {resume}
if {([lindex [read_memory 0xE000EDF0 32 1] 0] & 0x20000) != 0} {error {Cleanup did not resume CPU}}
echo BACKPRESSURE_FAILURE_CLEANED_AND_RESUMED
shutdown
'''
        path = self.run/'failure-cleanup.tcl'
        path.write_text(script, encoding='ascii')
        self.pins[str(path.resolve())] = common.image.sha(path.read_bytes())
        out, err = self.invoke('failure-cleanup', [self.args.openocd, '-s', self.args.openocd_scripts, '-f', path], 15)
        require((out+err).count('BACKPRESSURE_FAILURE_CLEANED_AND_RESUMED') == 1, 'cleanup not established')
        require(pause_owned is None or (out+err).count('BACKPRESSURE_TX_AVAILABILITY_RESTORED') == 1,
                'TX availability cleanup not established')
        self.board_state = 'event-failed-cleaned-resumed-no-acceptance'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta', 'resource-budget', 'resource-evidence', 'openocd', 'openocd-scripts', 'probe-rs', 'powershell'):
        parser.add_argument('--'+name, type=Path, required=True)
    parser.add_argument('--probe', required=True)
    parser.add_argument('--port', required=True)
    parser.add_argument('--confirmed-f411', action='store_true')
    parser.add_argument('--motion-disconnected', action='store_true')
    parser.add_argument('--debug-backpressure-stimulus', action='store_true')
    parser.add_argument('--debug-tx-pause', action='store_true')
    args = parser.parse_args()
    run = ROOT/'runs/mpu-reference-backpressure-hil'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    backend = Backend(args, run)
    result = dict(status='incomplete', protocol=event.PROTOCOL, started_utc=datetime.now(timezone.utc).isoformat(),
        full_resource_accepted=False, runtime_margin_accepted=False, timing_performance_accepted=False,
        goal_complete=False, flashed=False, reset=False, canary_repainted=False)
    code = 1
    try:
        observation = sequence(backend, args.confirmed_f411, args.motion_disconnected)
        result.update(status='ordinary-reference-backpressure-resource-observed', elf_sha256=observation['elf_sha256'],
                      profile=observation['profile'], ticket=observation['ticket'])
        code = 0
    except Exception as error:
        result.update(status='failed', error=str(error))
    finally:
        result.update(finished_utc=datetime.now(timezone.utc).isoformat(), hardware_access=backend.hardware_access,
                      board_state=backend.board_state, process_tree_unknown=backend.process_tree_unknown)
        common.write_json(run/'result.json', result)
        print(json.dumps(result, indent=2))
        print('Artifacts:', run)
    return code


if __name__ == '__main__':
    raise SystemExit(main())
