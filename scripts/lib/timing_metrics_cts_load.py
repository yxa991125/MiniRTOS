"""Finite running-CPU CTS load inside the existing metrics collector."""
import json
from pathlib import Path
import time
from uuid import uuid4

import timing_metrics as metrics
import timing_metrics_cts as transaction
import timing_metrics_load as loads

c = metrics.c
SOURCES = ('scripts/lib/timing_metrics_cts_load.py', 'scripts/lib/timing_metrics_cts.py',
           'scripts/lib/reference_cts.py', 'scripts/lib/reference_cts_transaction.py',
           'scripts/lib/timing_reference_capture.py', 'scripts/lib/app_pressure.ps1',
           'scripts/test/run_app_smoke.ps1', 'scripts/lib/app_framing.ps1')
PROTOCOL = 'metrics-running-cts-load-v1'
# Existing Convert-AppHealthHeader contract; reset is a reason, not CSR bits.
RESET_REASONS = ('power_on', 'pin_reset', 'software', 'iwdg', 'wwdg', 'brownout', 'low_power')


def specification(image=transaction.IMAGE):
    c.require(image in (*transaction.IMAGES, *transaction.IRQ_IMAGES), 'exact running CTS measurement image required')
    return dict(protocol=PROTOCOL, image_sha256=image, hold_seconds=50,
                release_gate_seconds=55, outstanding_requests_during_hold=0,
                input_bytes_during_hold=0, retries=0, reply_deadline_ms=3000,
                cpu_halt_requested=False, ordinary_restore_required=True)


class Exchange:
    """Only fixed transaction scripts, on the collector's owned TCP connection."""
    def __init__(self, reader, backend):
        self.connection, self.backend = reader.connection, backend
        c.require(self.connection.getpeername()[0] in ('127.0.0.1', '::1'), 'loopback CTS transport required')
        self.used, self.failed = set(), False

    def execute(self, label, script):
        c.require(label in ('query', 'arm', 'restore', 'failure-restore')
                  and label not in self.used and not self.failed, 'single owned CTS transaction; no replay')
        self.used.add(label)
        # Recheck executable host inputs, not the large historical resource
        # archive, inside the finite gate. Full pins are checked on completion.
        for path, digest in self.backend.pins.items():
            source = Path(path)
            if source.is_relative_to(self.backend.root/'scripts'):
                c.require(loads.image.sha(source.read_bytes()) == digest, 'CTS executable source drift')
        path = self.backend.run/('metrics-cts-'+label+'.tcl')
        with path.open('x', encoding='ascii', newline='\n') as stream: stream.write(script)
        self.backend.pins[str(path.resolve())] = loads.image.sha(path.read_bytes())
        raw = bytearray()
        deadline = time.monotonic()+10
        try:
            self.connection.sendall(script.encode('ascii')+b'\x1a')
            while True:
                remaining = deadline-time.monotonic()
                c.require(remaining > 0, 'CTS transaction deadline; no replay')
                self.connection.settimeout(remaining)
                chunk = self.connection.recv(8192)
                c.require(bool(chunk), 'CTS connection closed')
                raw.extend(chunk)
                c.require(len(raw) <= 16385, 'CTS transcript too large')
                if b'\x1a' in raw:
                    c.require(raw.endswith(b'\x1a') and raw.count(b'\x1a') == 1, 'CTS framing differs')
                    return raw[:-1].decode('ascii')
        except (OSError, ValueError):
            self.failed = True
            raise
        finally:
            with (self.backend.run/('metrics-cts-'+label+'.response.bin')).open('xb') as stream: stream.write(raw)


def validate_phase(directory, gate, token):
    read = lambda name: json.loads((directory/name).read_text(encoding='utf-8-sig'))
    receipt, summary, meta = (read(name) for name in ('timing-cts-phase.json', 'summary.json', 'soak_meta.json'))
    keys = ('ready_ms', 'released_ms', 'hold_requested_ms', 'release_deadline_ms', 'after_completed_bursts',
            'next_burst_index', 'outstanding_requests', 'input_bytes_during_hold', 'reply_deadline_ms', 'retries')
    c.require(all(type(receipt[k]) is int and receipt[k] >= 0 for k in keys), 'CTS phase requires integer counts/times')
    c.require(receipt['protocol'] == 'metrics-cts-phase-v1' and receipt['gate_token'] == token
              and receipt['hold_requested_ms'] == 50000 and receipt['release_deadline_ms'] == 55000
              and receipt['after_completed_bursts'] == 1 and receipt['next_burst_index'] == 2
              and receipt['outstanding_requests'] == receipt['input_bytes_during_hold'] == receipt['retries'] == 0
              and receipt['reply_deadline_ms'] == 3000 and receipt['performance_sample'] is True
              and receipt['cpu_halt_requested'] is False, 'running CTS phase limits changed')
    c.require(50000 <= receipt['released_ms']-receipt['ready_ms'] < 55000, 'CTS phase outside original 50/55s gate')
    c.require(all(row.get('timing_cts_log_saturation_requested') is True
                  and row.get('cts_log_saturation_requested') is False for row in (summary, meta)), 'wrong CTS load identity')
    c.require(gate.read_bytes() == ('reference-cts-released-v1|'+token+'\n').encode('ascii')
              and Path(str(gate)+'.ready').read_bytes() == ('reference-cts-ready-v1|'+token+'\n').encode('ascii'),
              'CTS gate ownership differs')
    bursts = [json.loads(line) for line in (directory/'pressure_bursts.jsonl').read_text(encoding='utf-8-sig').splitlines()]
    c.require(len(bursts) >= 2 and bursts[0]['completed_ms'] <= receipt['ready_ms']
              <= receipt['released_ms'] <= bursts[1]['start_ms'], 'CTS hold overlaps requests')
    journal = [json.loads(line) for line in (directory/'serial.jsonl').read_text(encoding='utf-8-sig').splitlines()]
    ready = [i for i, row in enumerate(journal) if row.get('phase') == 'cts-ready']
    released = [i for i, row in enumerate(journal) if row.get('phase') == 'cts-released']
    c.require(len(ready) == len(released) == 1 and ready[0] < released[0], 'unique ordered CTS serial markers required')
    c.require(all(journal[i]['text'] == token and journal[i]['encoding'] == 'ascii' for i in (*ready, *released)), 'CTS serial token differs')
    c.require(not any('tx-' in row.get('phase', '') for row in journal[ready[0]+1:released[0]]), 'input submitted during CTS hold')
    c.require(sum(row.get('phase') == 'pressure-tx-written' for row in journal[:ready[0]]) == 1, 'CTS requires exactly one prior burst')
    frames = [json.loads(line) for line in (directory/'stat_frames.jsonl').read_text(encoding='utf-8-sig').splitlines()]
    c.require(len(frames) >= 8, 'pre/post CTS STAT frames required')
    before, after = frames[3], frames[4]
    for frame in (before, after):
        c.require(type(frame['Header']['reset']) is str and frame['Header']['reset'] in RESET_REASONS,
                  'unknown/nontextual CTS reset reason')
        for key in ('uptime', 'feeds'): c.uint(frame['Header'][key])
    c.require(before['Header']['reset'] == after['Header']['reset']
              and 0 < (after['Header']['uptime']-before['Header']['uptime']) & c.MASK < 0x80000000
              and after['Header']['feeds'] > before['Header']['feeds'], 'CTS epoch/feed did not progress')
    roles = {'idle', 'command', 'rx', 'tx', 'health'}
    c.require(set(before['Tasks']) == set(after['Tasks']) == roles, 'missing CTS reference role')
    for role in roles:
        old, new = before['Tasks'][role], after['Tasks'][role]
        for row in (old, new):
            c.uint(row['pid'])
            c.uint(row['runtime'])
        c.require(old['pid'] == new['pid'] and (new['runtime']-old['runtime']) & c.MASK < 0x80000000,
                  'CTS task identity/runtime regressed')
        if role != 'idle':
            c.require(new['hb'] is True and new['stale'] is False and 0 <= new['age'] <= new['timeout'] == 1000,
                      'CTS reference heartbeat not fresh')
    return receipt


class Load(loads.PressureLoad):
    def __init__(self, backend, reader, emit, *, now=time.monotonic):
        super().__init__(backend, now=now)
        self.image = backend.plan['firmware_sha256']
        self.reader, self.emit = reader, emit
        self.exchange = Exchange(reader, backend)
        self.token = uuid4().hex
        self.gate, self.owner = backend.run/'cts.released', backend.run/'metrics-cts.owned'
        self.query, self.armed_at, self.restored = None, None, False
        self.last_phase, self.guards, self.initial_words = None, [], None

    def specification(self): return dict(super().specification(), availability_injection=specification(self.image))

    def command(self):
        return super().command()+['-TimingCtsLogSaturation', '-TimingCtsGate', str(self.gate), '-TimingCtsToken', self.token]

    def start(self, window, words):
        c.require(self.backend.plan['firmware_sha256'] == self.image
                  and self.backend.plan.get('cts_load') == specification(self.image), 'exact running CTS plan required')
        c.require(not any(path.exists() for path in (self.owner, self.gate, Path(str(self.gate)+'.ready'),
                  Path(str(self.gate)+'.pending'), Path(str(self.gate)+'.ready.pending'))), 'preexisting CTS journal/gate')
        self.last_phase, self.initial_words = window['phase'], words
        super().start(window, words)

    def guard(self, label):
        before = time.perf_counter_ns()
        row = dict(event='metrics-cts-capture-guard', label=label, before_ns=before)
        try:
            words = self.reader.read(self.backend.plan['addresses'])
            after = time.perf_counter_ns()
            row.update(after_ns=after, words=words, clock_raw_hex=self.reader.last_raw.hex())
            c.require(0 <= after-before <= 100_000_000, 'CTS clock guard exceeds original audit budget')
            c.validate_words(words)
            c.require(metrics.clock_signature(words) == metrics.clock_signature(self.initial_words), 'clock configuration changed during CTS')
            payload = self.reader.read_metric('window')
            row.update(window_hex=payload.hex(), window_chunks=self.reader.last_chunks)
            window = metrics.window(payload, self.backend.plan)
            row['phase'] = window['phase']
            c.require(window['phase'] == 2, 'CTS transaction must remain within CAPTURE')
            loads.nominal_room(window, words, 0)
            self.guards.append(row)
        except Exception as error:
            row.update(error=str(error), last_raw_hex=self.reader.last_raw.hex())
            raise
        finally:
            self.emit(row)

    def check(self):
        super().check()
        if self.started is None: return
        ready = Path(str(self.gate)+'.ready')
        if self.armed_at is None and ready.exists():
            c.require(ready.read_bytes() == ('reference-cts-ready-v1|'+self.token+'\n').encode('ascii'), 'CTS ready token differs')
            self.guard('before-arm')
            self.query = transaction.parse_query(self.exchange.execute('query', transaction.query_script()))
            loads.write_json(self.backend.run/'metrics-cts-original.json', self.query)
            text = self.exchange.execute('arm', transaction.arm_script(self.query, self.token, self.owner, self.image))
            transaction.validate_receipt(text, self.query, self.token, 'armed', self.image)
            self.armed_at = self.now()
            self.emit(dict(event='metrics-cts-armed-running', host_monotonic=self.armed_at, token=self.token))
            self.guard('after-arm')
        elif self.armed_at is not None and not self.restored and self.now()-self.armed_at >= 50:
            self.guard('before-restore')
            self.restore('restore')
            self.guard('after-restore')
            c.require(self.now()-self.armed_at < 55, 'CTS restore exceeded finite gate')
            with Path(str(self.gate)+'.pending').open('xb') as stream:
                stream.write(('reference-cts-released-v1|'+self.token+'\n').encode('ascii'))
            Path(str(self.gate)+'.pending').rename(self.gate)
            self.emit(dict(event='metrics-cts-released-running', host_monotonic=self.now(), token=self.token))

    def restore(self, label):
        text = self.exchange.execute(label, transaction.restore_script(self.query, self.token, self.owner, self.image))
        transaction.validate_receipt(text, self.query, self.token, 'restored', self.image)
        self.restored = True

    def observe_window(self, window):
        self.last_phase = window['phase']
        return super().observe_window(window)

    def validate(self):
        for path, digest in self.backend.pins.items():
            c.require(loads.image.sha(Path(path).read_bytes()) == digest, 'CTS input changed before acceptance')
        result = super().validate()
        c.require(self.restored and len(self.guards) == 4, 'running CTS interval/restoration incomplete')
        receipt = validate_phase(self.backend.run/'load/pressure', self.gate, self.token)
        return dict(result, cts_phase=receipt, cts_protocol=PROTOCOL, cpu_halt_requested=False,
                    artifacts={**result['artifacts'], 'timing-cts-phase.json': loads.image.sha(
                        (self.backend.run/'load/pressure/timing-cts-phase.json').read_bytes())})

    def close(self):
        try:
            if self.query is not None and self.owner.exists() and not self.restored:
                self.exchange.failed |= bool(self.reader.failed)
                if not self.exchange.failed: self.restore('failure-restore')
        finally:
            super().close()
