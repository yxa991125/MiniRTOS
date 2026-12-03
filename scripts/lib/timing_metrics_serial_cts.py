"""Serial window admission with all four original live CTS guards retained."""
import time
from pathlib import Path

import timing_metrics_cts_load as live
import timing_window_witness as wire

c = live.c


class Load(live.Load):
    def start_serial(self, raw):
        c.require(self.image in (live.transaction.SERIAL_WINDOW_IRQ_IMAGE, live.transaction.ROUTE1_SERIAL_WINDOW_IRQ_IMAGE)
                  and self.backend.plan.get('cts_load') == live.specification(self.image),
                  'exact serial CTS candidate and original load specification required')
        c.require(not any(p.exists() for p in (self.owner,self.gate,Path(str(self.gate)+'.ready'),
            Path(str(self.gate)+'.pending'),Path(str(self.gate)+'.ready.pending'))),
            'preexisting CTS journal/gate')
        row = wire.parse(raw)
        c.require(row['action'] == 'START','CTS requires original serial START')
        self.serial_start = row
        self.last_phase = row['phase']
        # The first before-arm audit supplies real register words, not a
        # fabricated snapshot derived from the serial clock-ok bit.
        super().start_serial(raw)

    def guard(self, label):
        before = time.perf_counter_ns()
        row = dict(event='metrics-cts-capture-guard',label=label,before_ns=before,
                   admission='serial-start-and-full-live-register-audits')
        try:
            words = self.reader.read(self.backend.plan['addresses'])
            after = time.perf_counter_ns()
            row.update(after_ns=after,words=words,clock_raw_hex=self.reader.last_raw.hex())
            c.require(0 <= after-before <= 100_000_000,'CTS clock guard exceeds original audit budget')
            c.validate_words(words)
            if self.initial_words is None:
                c.require(label == 'before-arm' and not self.guards and self.serial_start['phase'] == 2,
                          'first CTS register audit must precede arm')
                self.initial_words = words
            c.require(live.metrics.clock_signature(words) == live.metrics.clock_signature(self.initial_words),
                      'clock configuration changed during CTS')
            payload = self.reader.read_metric('window')
            row.update(window_hex=payload.hex(),window_chunks=self.reader.last_chunks)
            window = live.metrics.window(payload,self.backend.plan)
            row['phase'] = window['phase']
            c.require(window['phase'] == 2,'CTS transaction must remain within CAPTURE')
            room = live.loads.nominal_room(window,words,0)
            deadline = window['end_lo'] | window['end_hi'] << 32
            c.require(deadline == self.serial_start['deadline']
                      and deadline-room >= self.serial_start['now'],
                      'CTS audit differs from serial START window')
            self.guards.append(row)
        except Exception as error:
            row.update(error=str(error),last_raw_hex=self.reader.last_raw.hex())
            raise
        finally:
            self.emit(row)
