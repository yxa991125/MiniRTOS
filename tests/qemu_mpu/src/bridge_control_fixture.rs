//! Fixed PC peer; every business operation goes through the five real workers.
use crate::{bridge_program as job, command_worker_fixture::task_ids,
    task::{protection as gate, scheduler}, uart_io::{self, UartRole}};
use core::cell::RefCell;
use cortex_m::interrupt::{Mutex, free};
use cortex_m_semihosting::hprintln;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Load, FirstLine, Pause, AckPaused, PausedFirst, Hold, PausedSecond,
    Resume, SecondLine, AckResumed, ThirdLine, Abort, HoldOne, HoldTwo,
    WaitReset, Aborting, Banner, IdleFirst, Quiet, IdleSecond, Done,
}
struct Capture {
    line: [u8; 512], len: usize, stage: Stage, pending: bool, part: u8,
    load_step: usize, loaded: usize, submissions: usize, wire_lines: usize,
    sequence: usize, acks: usize, controls: usize, snapshots: usize,
    unknown: usize, queries: usize, query: bool, confirming: bool,
    hold_start: u32, pause_ticks: u32, quiet_start: u32, quiet_ticks: u32,
    abort_start: u32, reset_tick: u32, seen: [u32; 5], progress: u32,
    feeds_start: u32, feeds_advanced: bool,
}
static CAPTURE: Mutex<RefCell<Capture>> = Mutex::new(RefCell::new(Capture {
    line: [0; 512], len: 0, stage: Stage::Load, pending: false, part: 0,
    load_step: 0, loaded: 0, submissions: 0, wire_lines: 0, sequence: 0,
    acks: 0, controls: 0, snapshots: 0, unknown: 0, queries: 0, query: false, confirming: false,
    hold_start: 0, pause_ticks: 0, quiet_start: 0, quiet_ticks: 0,
    abort_start: 0, reset_tick: 0, seen: [0; 5], progress: 0, feeds_start: 0, feeds_advanced: false,
}));
fn now() -> u32 { crate::timer::systick::now() }
pub fn done() -> bool { free(|cs| CAPTURE.borrow(cs).borrow().stage == Stage::Done) }
pub fn last_sequence() -> usize { free(|cs| CAPTURE.borrow(cs).borrow().sequence) }
impl Capture {
    fn start_progress(&mut self, tick: u32) {
        for (i, pid) in task_ids().as_array().into_iter().enumerate() {
            let task = scheduler::task_diagnostics_cached(pid).unwrap();
            assert!(task.heartbeat_registered && task.heartbeat_age_ticks < 1000);
            self.seen[i] = tick.wrapping_sub(task.heartbeat_age_ticks);
        }
        self.feeds_start = crate::health_io::app_stats().4;
    }
    fn finish_progress(&mut self, tick: u32) {
        for (i, pid) in task_ids().as_array().into_iter().enumerate() {
            let task = scheduler::task_diagnostics_cached(pid).unwrap();
            let seen = tick.wrapping_sub(task.heartbeat_age_ticks);
            if task.heartbeat_registered && task.heartbeat_age_ticks < 1000 && seen != self.seen[i] {
                self.progress |= 1 << pid;
            }
        }
        self.feeds_advanced = crate::health_io::app_stats().4 > self.feeds_start;
    }
    fn advance(&mut self, tick: u32) {
        self.pending = false;
        self.stage = match self.stage {
            Stage::Load => {
                if (2..job::LINES + 2).contains(&self.load_step) { self.loaded += 1; }
                self.load_step += 1;
                if self.load_step == job::LINES + 4 { Stage::FirstLine } else { Stage::Load }
            }
            Stage::Pause => Stage::AckPaused,
            Stage::AckPaused => { self.acks += 1; Stage::PausedFirst }
            Stage::PausedFirst => {
                self.snapshots += 1; self.hold_start = tick; self.start_progress(tick); Stage::Hold
            }
            Stage::PausedSecond => { self.snapshots += 1; Stage::Resume }
            Stage::Resume => Stage::SecondLine,
            Stage::AckResumed => { self.acks += 1; Stage::ThirdLine }
            Stage::Abort => Stage::HoldOne,
            Stage::HoldOne => Stage::HoldTwo,
            Stage::HoldTwo => Stage::WaitReset,
            Stage::Aborting => { self.snapshots += 1; Stage::Banner }
            Stage::Banner => Stage::IdleFirst,
            Stage::IdleFirst => { self.snapshots += 1; self.quiet_start = tick; Stage::Quiet }
            Stage::IdleSecond => { self.snapshots += 1; Stage::Done }
            _ => panic!("unexpected bridge advance"),
        };
    }
    fn snapshot(&mut self, text: &str, tick: u32) {
        let idle = matches!(self.stage, Stage::IdleFirst | Stage::IdleSecond);
        let aborting = self.stage == Stage::Aborting;
        let (state, machine, loading) = if self.confirming { ("idle", "unknown", "1") }
            else if idle { ("idle", "idle", "0") }
            else if aborting { ("aborting", "hold", "0") }
            else { ("hold", "unknown", "0") };
        if self.part == 0 {
            let mut fields = text.split_ascii_whitespace();
            assert_eq!(fields.next(), Some("CNC"));
            for (key, expected) in [("state",state),("machine",machine),("loading",loading),("runtime","online"),("link","bridge")] {
                let (actual, value) = fields.next().unwrap().split_once('=').unwrap();
                assert_eq!(actual, key); assert_eq!(value, expected);
            }
            assert!(fields.next().is_none());
        } else if self.part == 1 {
            let mut fields = text.strip_prefix("CNC ").unwrap().split_ascii_whitespace();
            let sent = if self.confirming || idle {0} else if aborting {3} else {1};
            let acked = if self.confirming || idle {0} else if aborting {2} else {1};
            for (key, expected) in [
                ("lines", if self.confirming {self.loaded + 1} else {job::LINES}),
                ("sent",sent),("acked",acked),("inflight",if aborting {job::LINE_BYTES+1} else {0}),
                ("inflight_lines",usize::from(aborting)),
            ] {
                let (actual,value) = fields.next().unwrap().split_once('=').unwrap();
                assert_eq!(actual,key); assert_eq!(value.parse::<usize>().unwrap(),expected);
            }
            assert!(fields.next().is_none());
        } else {
            assert_eq!(self.part, 2);
            let len = text.strip_prefix("CNC errors=0 last_error=0 last_resp_len=")
                .unwrap().parse::<usize>().unwrap();
            assert!(len <= 96);
        }
        self.part += 1;
        if self.part == 3 {
            self.part = 0;
            if self.confirming { self.confirming = false; self.queries += 1; }
            self.advance(tick);
        }
    }
    fn observe(&mut self, text: &str, tick: u32) {
        if text.starts_with("health:") || text.starts_with("health_sample:")
            || text.starts_with("health_task ") || text.starts_with("diag:") { return; }
        if let Some(rest) = text.strip_prefix("CNCOUT ") {
            let (kind,rest) = rest.split_once(' ').unwrap();
            let (sequence,payload) = rest.split_once(' ').unwrap();
            assert_eq!(sequence.parse::<usize>().unwrap(), self.sequence + 1);
            self.sequence += 1;
            if kind == "LINE" {
                assert!(match self.wire_lines {
                    0 => matches!(self.stage, Stage::Load | Stage::FirstLine),
                    1 => matches!(self.stage, Stage::Resume | Stage::SecondLine),
                    2 => matches!(self.stage, Stage::AckResumed | Stage::ThirdLine),
                    _ => false,
                }, "unexpected stream progress while held or aborted");
                let mut expected = [0; job::LINE_BYTES];
                job::line(self.wire_lines, &mut expected);
                assert_eq!(payload.as_bytes(), &expected);
                self.wire_lines += 1;
            } else {
                assert_eq!(kind, "RT");
                assert_eq!(payload.len(), 2);
                let byte = u8::from_str_radix(payload,16).unwrap();
                if byte != b'?' {
                    assert_eq!(byte, [b'!',b'~',b'!',0x18][self.controls]);
                    self.controls += 1;
                    if byte == 0x18 {
                        self.reset_tick = tick;
                        assert!(tick.wrapping_sub(self.abort_start) < 1000, "reset used timeout fallback");
                    }
                }
            }
            return;
        }
        assert!(self.pending, "unsolicited bridge response");
        if self.stage == Stage::Load && (2..job::LINES+2).contains(&self.load_step)
            && !self.confirming && text == "ERR outcome_unknown" {
            self.unknown += 1; self.query = true; self.pending = false; return;
        }
        if self.confirming || matches!(self.stage, Stage::PausedFirst | Stage::PausedSecond | Stage::Aborting | Stage::IdleFirst | Stage::IdleSecond) {
            self.snapshot(text,tick);
        } else {
            assert_eq!(text, "OK");
            self.advance(tick);
        }
    }
    fn next(&mut self, tick: u32, out: &mut [u8;192]) -> usize {
        if self.pending { return 0; }
        self.stage = match self.stage {
            Stage::FirstLine if self.wire_lines == 1 => Stage::Pause,
            Stage::SecondLine if self.wire_lines == 2 => Stage::AckResumed,
            Stage::ThirdLine if self.wire_lines == 3 => Stage::Abort,
            Stage::Hold if tick.wrapping_sub(self.hold_start) >= 500 => {
                self.pause_ticks = tick.wrapping_sub(self.hold_start);
                self.finish_progress(tick); Stage::PausedSecond
            }
            Stage::WaitReset if self.controls == 4 => Stage::Aborting,
            Stage::Quiet if tick.wrapping_sub(self.quiet_start) >= 500 => {
                self.quiet_ticks = tick.wrapping_sub(self.quiet_start); Stage::IdleSecond
            }
            other => other,
        };
        if self.query {
            self.query = false; self.confirming = true; self.pending = true;
            out[..9].copy_from_slice(b"CNC STAT\n"); return 9;
        }
        let command: &[u8] = match self.stage {
            Stage::Load if (2..job::LINES+2).contains(&self.load_step) => {
                self.submissions += 1; self.pending = true;
                return job::load(self.load_step-2,out);
            }
            Stage::Load if self.load_step == 0 => b"CNC LINK BRIDGE\n",
            Stage::Load if self.load_step == 1 => b"CNC LOAD BEGIN\n",
            Stage::Load if self.load_step == job::LINES+2 => b"CNC LOAD END\n",
            Stage::Load => { assert_eq!(self.load_step,job::LINES+3); b"CNC START NORESET\n" }
            Stage::Pause => b"CNC PAUSE\n",
            Stage::Resume => b"CNC RESUME\n",
            Stage::AckPaused | Stage::AckResumed => b"ok\n",
            Stage::Abort => { self.abort_start = tick; b"CNC ABORT\n" }
            Stage::HoldOne | Stage::HoldTwo => b"CNC RX <Hold>\n",
            Stage::Banner => b"CNC RX Grbl 1.1h\n",
            Stage::PausedFirst | Stage::PausedSecond | Stage::Aborting | Stage::IdleFirst | Stage::IdleSecond => b"CNC STAT\n",
            _ => return 0,
        };
        out[..command.len()].copy_from_slice(command);
        self.pending = true;
        command.len()
    }
}
pub fn observe_byte(byte: u8) {
    free(|cs| {
        let mut c = CAPTURE.borrow(cs).borrow_mut();
        if byte == b'\r' {return;}
        if byte != b'\n' {
            let index = c.len; assert!(index < c.line.len());
            c.line[index] = byte; c.len += 1; return;
        }
        let mut line = [0;512]; let len = c.len;
        line[..len].copy_from_slice(&c.line[..len]); c.len = 0;
        let text = core::str::from_utf8(&line[..len]).unwrap();
        hprintln!("BRIDGE_APP {}",text);
        c.observe(text,now());
    });
}
pub fn on_tick(tick: u32) {
    uart_io::transmit(); gate::uart_irq(UartRole::AppUart); gate::uart_irq(UartRole::CncUart);
    let mut bytes = [0;192];
    let len = free(|cs| CAPTURE.borrow(cs).borrow_mut().next(tick,&mut bytes));
    if len != 0 {uart_io::receive(&bytes[..len]); gate::uart_irq(UartRole::AppUart);}
}
pub fn verified() -> bool {
    free(|cs| {
        let c = CAPTURE.borrow(cs).borrow();
        let valid = c.stage == Stage::Done && !c.pending && c.part == 0 && c.len == 0
            && c.loaded == job::LINES && c.submissions == job::LINES && c.load_step == job::LINES+4
            && c.wire_lines == 3 && c.acks == 2 && c.controls == 4 && c.snapshots == 5
            && c.unknown == c.queries && !c.query && !c.confirming
            && c.pause_ticks >= 500 && c.quiet_ticks >= 500 && c.reset_tick != 0
            && c.progress == task_ids().members() && c.feeds_advanced;
        hprintln!("BRIDGE_CONTROL_RESULT loaded={} wire_lines={} acks={} controls={} snapshots={} pause_ticks={} quiet_ticks={} progress={} feeds_advanced={} unknown={} queries={} submissions={} valid={}",
            c.loaded,c.wire_lines,c.acks,c.controls,c.snapshots,c.pause_ticks,c.quiet_ticks,
            c.progress,c.feeds_advanced,c.unknown,c.queries,c.submissions,valid);
        valid
    })
}
