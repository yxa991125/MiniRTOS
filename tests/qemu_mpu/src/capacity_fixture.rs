//! Serial-only capacity prelude to the existing five-worker protocol regression.
use crate::{capacity_program::Limit, task::protection as gate, uart_io::{self, UartRole}};
use core::cell::RefCell;
use cortex_m::interrupt::{Mutex, free};
use cortex_m_semihosting::hprintln;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reply { Unit, Full, Before, Start, Ack, Idle, After, Confirm, AckConfirm }
struct Capture {
    line: [u8; 512],
    len: usize,
    stage: u8,
    step: usize,
    pending: Option<Reply>,
    triplet: u8,
    loaded: usize,
    loaded_bytes: usize,
    lines: usize,
    wire_bytes: usize,
    ack_sent: usize,
    acked: usize,
    rejected: usize,
    snapshots: usize,
    sequence: usize,
    unknown: usize,
    confirmations: usize,
    query: Option<Reply>,
    query_retries: usize,
    ack_unknown: usize,
    ack_queries: usize,
    ack_applied: usize,
    ack_replays: usize,
    ack_repeat: bool,
    ack_effect: Option<crate::capacity_program::AckEffect>,
}
static CAPTURE: Mutex<RefCell<Capture>> = Mutex::new(RefCell::new(Capture {
    line: [0; 512], len: 0, stage: 0, step: 0, pending: None, triplet: 0,
    loaded: 0, loaded_bytes: 0, lines: 0, wire_bytes: 0, ack_sent: 0, acked: 0,
    rejected: 0, snapshots: 0, sequence: 0, unknown: 0, confirmations: 0, query: None,
    query_retries: 0, ack_unknown: 0, ack_queries: 0, ack_applied: 0, ack_replays: 0,
    ack_repeat: false, ack_effect: None,
}));
pub fn done() -> bool { free(|cs| CAPTURE.borrow(cs).borrow().stage == 3) }
pub fn last_sequence() -> usize { free(|cs| CAPTURE.borrow(cs).borrow().sequence) }

impl Capture {
    fn finish_reply(&mut self, limit: Limit) {
        match self.pending.take().expect("unsolicited capacity reply") {
            Reply::Unit => {
                if (2..2 + limit.lines()).contains(&self.step) {
                    let mut expected = [0; 120];
                    self.loaded_bytes += limit.line(self.step - 2, &mut expected);
                    self.loaded += 1;
                }
                self.step += 1;
            }
            Reply::Full => { self.rejected += 1; self.step += 1; }
            Reply::Before => { self.snapshots += 1; self.step += 1; }
            Reply::Start => { self.stage = 1; self.step += 1; }
            Reply::Ack => self.acked += 1,
            Reply::Idle => self.stage = 2,
            Reply::After => { self.snapshots += 1; self.stage = 3; }
            Reply::Confirm => {
                self.confirmations += 1;
                self.pending = Some(Reply::Unit);
                self.finish_reply(limit);
            }
            Reply::AckConfirm => {
                self.ack_queries += 1;
                match self.ack_effect.take().unwrap() {
                    crate::capacity_program::AckEffect::Applied => {
                        self.ack_applied += 1;
                        self.pending = Some(Reply::Ack);
                        self.finish_reply(limit);
                    }
                    crate::capacity_program::AckEffect::NotApplied => self.ack_repeat = true,
                }
            }
        }
    }
    fn observe(&mut self, text: &str, limit: Limit) {
        if text.starts_with("health:") || text.starts_with("health_sample:")
            || text.starts_with("health_task ") || text.starts_with("diag:") {
            return;
        }
        if let Some(rest) = text.strip_prefix("CNCOUT LINE ") {
            assert_eq!(self.stage, 1);
            let (sequence, payload) = rest.split_once(' ').unwrap();
            assert_eq!(sequence.parse::<usize>().unwrap(), self.sequence + 1);
            self.sequence += 1;
            let mut expected = [0; 120];
            let len = limit.line(self.lines, &mut expected);
            assert_eq!(payload.as_bytes(), &expected[..len]);
            self.lines += 1;
            self.wire_bytes += len;
            return;
        }
        if let Some(rest) = text.strip_prefix("CNCOUT RT ") {
            assert_eq!(self.stage, 1);
            let (sequence, byte) = rest.split_once(' ').unwrap();
            assert_eq!(sequence.parse::<usize>().unwrap(), self.sequence + 1);
            assert_eq!(byte, "3F");
            self.sequence += 1;
            return;
        }
        let pending = self.pending.expect("unexpected capacity output");
        if pending == Reply::Unit && (2..2 + limit.lines()).contains(&self.step)
            && text == "ERR outcome_unknown" {
            self.unknown += 1;
            self.query = Some(Reply::Confirm);
            self.pending = None;
            return;
        }
        if pending == Reply::Ack && text == "ERR outcome_unknown" {
            self.ack_unknown += 1;
            self.query = Some(Reply::AckConfirm);
            self.pending = None;
            return;
        }
        if matches!(pending, Reply::Before | Reply::After | Reply::Confirm | Reply::AckConfirm)
            && text == "ERR outcome_unknown" {
            assert_eq!(self.triplet, 0);
            self.query_retries += 1;
            assert!(self.query_retries <= 8, "read-only snapshot retry budget");
            self.query = Some(pending);
            self.pending = None;
            return;
        }
        if matches!(pending, Reply::Before | Reply::After | Reply::Confirm | Reply::AckConfirm) {
            let complete = pending == Reply::After;
            match self.triplet {
                0 => assert_eq!(text, if pending == Reply::AckConfirm {
                    "CNC state=streaming machine=unknown loading=0 runtime=online link=bridge"
                } else if complete {
                    "CNC state=completed machine=idle loading=0 runtime=online link=bridge"
                } else {
                    "CNC state=idle machine=unknown loading=1 runtime=online link=bridge"
                }),
                1 => {
                    let mut fields = text.strip_prefix("CNC ").unwrap().split_ascii_whitespace();
                    if pending == Reply::AckConfirm {
                        let values: [usize; 5] = core::array::from_fn(|index| {
                            let (key, value) = fields.next().unwrap().split_once('=').unwrap();
                            assert_eq!(key, ["lines", "sent", "acked", "inflight", "inflight_lines"][index]);
                            value.parse().unwrap()
                        });
                        assert!(fields.next().is_none());
                        assert_eq!(values[0], limit.lines());
                        assert!((self.ack_sent..=limit.lines()).contains(&values[1]));
                        assert!(values[2] <= values[1]);
                        assert_eq!(values[4], values[1]-values[2]);
                        assert!(values[3] < 127);
                        self.ack_effect = Some(crate::capacity_program::resolve_ack(self.acked, self.ack_sent, values[2]).expect("ACK snapshot skipped or duplicated a business effect"));
                    } else {
                    for (key, expected) in [
                        ("lines", if pending == Reply::Confirm {self.loaded + 1} else {limit.lines()}), ("sent", if complete {limit.lines()} else {0}),
                        ("acked", if complete {limit.lines()} else {0}), ("inflight", 0), ("inflight_lines", 0),
                    ] {
                        let (actual_key, value) = fields.next().unwrap().split_once('=').unwrap();
                        assert_eq!(actual_key, key);
                        assert_eq!(value.parse::<usize>().unwrap(), expected);
                    }
                    assert!(fields.next().is_none());
                    }
                }
                2 => {
                    let len = text.strip_prefix("CNC errors=0 last_error=0 last_resp_len=")
                        .unwrap().parse::<usize>().unwrap();
                    assert!(len <= 96 && (complete || pending == Reply::AckConfirm || len == 0));
                }
                _ => unreachable!(),
            }
            self.triplet += 1;
            if self.triplet == 3 { self.triplet = 0; self.finish_reply(limit); }
        } else {
            assert_eq!(text, if pending == Reply::Full {"ERR job_full"} else {"OK"},
                "capacity tick={} stage={} pending={} step={} loaded={} wire_lines={} ack_sent={} acked={}",
                crate::timer::systick::now(), self.stage, pending as u8, self.step,
                self.loaded, self.lines, self.ack_sent, self.acked);
            self.finish_reply(limit);
        }
    }
    fn next(&mut self, limit: Limit, out: &mut [u8; 192]) -> usize {
        if self.pending.is_some() { return 0; }
        if let Some(reply) = self.query.take() {
            self.pending = Some(reply);
            out[..9].copy_from_slice(b"CNC STAT\n");
            return 9;
        }
        if self.ack_repeat {
            self.ack_repeat = false;
            self.ack_replays += 1;
            self.pending = Some(Reply::Ack);
            out[..10].copy_from_slice(b"CNC RX ok\n");
            return 10;
        }
        let (reply, command): (Reply, &[u8]) = match self.stage {
            0 => {
                if (2..2 + limit.lines()).contains(&self.step) {
                    let len = limit.load_command(self.step - 2, out);
                    self.pending = Some(Reply::Unit);
                    return len;
                }
                if self.step == 0 { (Reply::Unit, b"CNC LINK BRIDGE\n") }
                else if self.step == 1 { (Reply::Unit, b"CNC LOAD BEGIN\n") }
                else if self.step == limit.lines() + 2 { (Reply::Full, crate::capacity_program::OVERFLOW_COMMAND) }
                else if self.step == limit.lines() + 3 { (Reply::Before, b"CNC STAT\n") }
                else if self.step == limit.lines() + 4 { (Reply::Unit, b"CNC LOAD END\n") }
                else { assert_eq!(self.step, limit.lines() + 5); (Reply::Start, b"CNC START NORESET\n") }
            }
            1 if self.lines > self.ack_sent => {
                self.ack_sent += 1;
                crate::rpc_timing::begin_ack(self.ack_sent);
                (Reply::Ack, b"ok\n")
            }
            1 if self.acked == limit.lines() => (Reply::Idle, b"CNC RX <Idle|MPos:0,0,0>\n"),
            2 => (Reply::After, b"CNC STAT\n"),
            _ => return 0,
        };
        out[..command.len()].copy_from_slice(command);
        self.pending = Some(reply);
        command.len()
    }
}
pub fn observe_byte(byte: u8) {
    let limit = crate::protected_startup_fixture::capacity_limit().unwrap();
    free(|cs| {
        let mut c = CAPTURE.borrow(cs).borrow_mut();
        if byte == b'\r' { return; }
        if byte != b'\n' {
            let index = c.len;
            assert!(index < c.line.len());
            c.line[index] = byte;
            c.len += 1;
            return;
        }
        let mut line = [0; 512];
        let len = c.len;
        line[..len].copy_from_slice(&c.line[..len]);
        c.len = 0;
        let text = core::str::from_utf8(&line[..len]).unwrap();
        hprintln!("CAPACITY_APP {}", text);
        c.observe(text, limit);
    });
}
pub fn on_tick() {
    let limit = crate::protected_startup_fixture::capacity_limit().unwrap();
    uart_io::transmit();
    gate::uart_irq(UartRole::AppUart);
    gate::uart_irq(UartRole::CncUart);
    let mut bytes = [0; 192];
    let len = free(|cs| CAPTURE.borrow(cs).borrow_mut().next(limit, &mut bytes));
    if len != 0 {
        uart_io::receive(&bytes[..len]);
        gate::uart_irq(UartRole::AppUart);
    }
}
pub fn verified() -> bool {
    let limit = crate::protected_startup_fixture::capacity_limit().unwrap();
    let deadline_valid = (!crate::protected_startup_fixture::delay_reply() || crate::rpc_timing::verified_delay())
        && crate::rpc_timing::verified_ack_delays();
    free(|cs| {
        let c = CAPTURE.borrow(cs).borrow();
        let valid = c.stage == 3 && c.pending.is_none() && c.len == 0 && c.triplet == 0
            && c.step == limit.lines() + 6 && c.loaded == limit.lines() && c.loaded_bytes == limit.bytes()
            && c.lines == limit.lines() && c.wire_bytes == limit.bytes() && c.ack_sent == limit.lines()
            && c.acked == limit.lines() && c.rejected == 1 && c.snapshots == 2
            && c.unknown == c.confirmations && c.query.is_none() && deadline_valid
            && c.ack_unknown == c.ack_queries && c.ack_queries == c.ack_applied+c.ack_replays
            && !c.ack_repeat && c.ack_effect.is_none()
            && crate::rpc_timing::ack_submissions() as usize == limit.lines()+1
            && (!crate::protected_startup_fixture::delay_reply() || c.unknown == 1)
            && crate::rpc_timing::load_submissions() == limit.lines() + 1;
        hprintln!("CAPACITY_RESULT limit={} loaded={} stored_bytes={} wire_lines={} wire_bytes={} acked={} rejected={} snapshots={} unknown={} queries={} submissions={} valid={}",
            limit.name(), c.loaded, c.loaded_bytes, c.lines, c.wire_bytes, c.acked, c.rejected, c.snapshots,
            c.unknown, c.confirmations, crate::rpc_timing::load_submissions(), valid);
        hprintln!("CAPACITY_ACK_RESULT unknown={} queries={} applied={} replays={} inject_submissions={} snapshot_retries={} valid={}",
            c.ack_unknown, c.ack_queries, c.ack_applied, c.ack_replays, crate::rpc_timing::ack_submissions(), c.query_retries, valid);
        valid
    })
}
