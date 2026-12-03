//! Five real workers, serial-only pressure, fixed CNC peer and read-only receipts.
use crate::{bridge_program as job, command_worker_fixture::task_ids,
    output_fairness_program as plan, slow_tx_program as echo,
    task::{domain::TaskPrivilege, protection as gate, scheduler, syscall_abi::Operation},
    uart_io::{self, UartRole}};
use core::cell::RefCell;
use cortex_m::interrupt::{Mutex, free};
use cortex_m_semihosting::hprintln;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage { Setup, Clear, Fill, Logs, Hold, Drain, Snapshot, Done }
struct Capture {
    line: [u8; 512], len: usize, cr: bool, stage: Stage, start: Option<u32>,
    setup: usize, pending: bool, health_seen: bool, query: bool, confirming: bool,
    unknown: usize, queries: usize, part: usize, sent: usize, received: usize,
    bad: usize, log_attempts: usize, log_drops: usize, diag_received: usize,
    fairness: plan::Fairness, command_before: u32, tx_before: u32,
    hold_start: u32, hold_ticks: u32, tx_pending: usize, seen: [u32; 5],
    progress: u32, feeds_before: u32, feeds_advanced: bool, lines_held: usize,
    cnc: [u8; job::LINE_BYTES], cnc_len: usize, cnc_lines: usize, cnc_before: usize, last_ack: u32,
}
static CAPTURE: Mutex<RefCell<Capture>> = Mutex::new(RefCell::new(Capture {
    line: [0; 512], len: 0, cr: false, stage: Stage::Setup, start: None,
    setup: 0, pending: false, health_seen: false, query: false, confirming: false,
    unknown: 0, queries: 0, part: 0, sent: 0, received: 0,
    bad: 0, log_attempts: 0, log_drops: 0, diag_received: 0,
    fairness: plan::Fairness::new(), command_before: 0, tx_before: 0,
    hold_start: 0, hold_ticks: 0, tx_pending: 0, seen: [0; 5],
    progress: 0, feeds_before: 0, feeds_advanced: false, lines_held: 0,
    cnc: [0; job::LINE_BYTES], cnc_len: 0, cnc_lines: 0, cnc_before: 0, last_ack: 0,
}));
pub fn done() -> bool { free(|cs| CAPTURE.borrow(cs).borrow().stage == Stage::Done) }

pub fn before_log(sp: *mut u32, exc_return: u32) -> Option<usize> {
    if !crate::protected_startup_fixture::output_fairness() { return None; }
    let pid = scheduler::current_pid()?;
    if pid != task_ids().rx() { return None; }
    let Some(TaskPrivilege::Protected(domain)) = scheduler::task_privilege(pid) else { return None; };
    let frame = sp as usize;
    if exc_return != 0xFFFF_FFFD || frame & 7 != 0 || !domain.stack_contains(frame, 32) { return None; }
    let (operation, handle) = unsafe {
        ((frame as *const u32).read_volatile(), ((frame + 4) as *const u32).read_volatile())
    };
    (operation == Operation::LogSubmit.selector() && handle == crate::protected_app_config::LOG.raw())
        .then_some(frame)
}
pub fn after_log(frame: Option<usize>) {
    let Some(frame) = frame else { return; };
    // The complete basic frame was checked before the unchanged dispatcher ran.
    let (status, accepted) = unsafe {
        ((frame as *const u32).read_volatile(), ((frame + 4) as *const u32).read_volatile())
    };
    assert_eq!(status, 0);
    assert!(accepted <= 1);
    free(|cs| {
        let mut c = CAPTURE.borrow(cs).borrow_mut();
        assert!(c.stage == Stage::Logs);
        c.log_attempts += 1;
        if accepted == 1 { c.fairness.accepted += 1; } else { c.log_drops += 1; }
    });
}
pub fn committed(bytes: &[u8]) {
    if !crate::protected_startup_fixture::output_fairness() { return; }
    free(|cs| {
        let mut c = CAPTURE.borrow(cs).borrow_mut();
        if c.stage != Stage::Drain { return; }
        assert!(bytes == b"ERR line_drop\r\n" || bytes.starts_with(b"SLOW_TX_"));
        c.fairness.commit(bytes == b"ERR line_drop\r\n").expect("diagnostic fairness violated");
    });
}
fn field(text: &str, key: &str) -> usize {
    text.split_ascii_whitespace().find_map(|word| word.strip_prefix(key)).unwrap().parse().unwrap()
}
impl Capture {
    fn setup_done(&mut self) {
        self.pending = false;
        self.setup += 1;
        if self.setup == plan::JOB_LINES + 4 { self.stage = Stage::Clear; }
    }
    fn snapshot(&mut self, text: &str) {
        if self.part == 0 {
            assert_eq!(text, if self.confirming {
                "CNC state=idle machine=unknown loading=1 runtime=online link=uart"
            } else { "CNC state=completed machine=idle loading=0 runtime=online link=uart" });
        } else if self.part == 1 {
            assert!(text.starts_with("CNC lines="));
            assert_eq!(field(text,"lines="), if self.confirming {self.setup - 1} else {plan::JOB_LINES});
            let count = if self.confirming {0} else {plan::JOB_LINES};
            for key in ["sent=", "acked="] { assert_eq!(field(text,key),count); }
            for key in ["inflight=", "inflight_lines="] { assert_eq!(field(text,key),0); }
        } else {
            assert!(text.starts_with("CNC errors=0 last_error=0 "));
            self.part = 0;
            if self.confirming { self.confirming = false; self.setup_done(); }
            else { self.pending = false; self.stage = Stage::Done; }
            return;
        }
        self.part += 1;
    }
    fn observe(&mut self, text: &str) {
        if text.starts_with("health_sample: ") { self.health_seen = true; return; }
        if text.starts_with("health: ") || text.starts_with("health_task ") { return; }
        match self.stage {
            Stage::Setup if self.confirming => self.snapshot(text),
            Stage::Setup => {
                assert!(self.pending);
                if text == "ERR outcome_unknown" && (2..plan::JOB_LINES + 2).contains(&self.setup) {
                    self.unknown += 1; self.query = true; self.pending = false;
                } else { assert_eq!(text,"OK"); self.setup_done(); }
            }
            Stage::Drain => {
                if text == "ERR line_drop" { self.diag_received += 1; assert!(self.diag_received <= plan::DIAGNOSTICS); }
                else {
                    assert!(self.received < echo::RECORDS);
                    let mut expected = [0; echo::PAYLOAD_BYTES];
                    echo::payload(self.received,&mut expected);
                    assert_eq!(text.as_bytes(),&expected);
                    self.received += 1;
                }
            }
            Stage::Snapshot => { assert!(self.pending); self.snapshot(text); }
            _ => panic!("unexpected APP output during fairness hold"),
        }
    }
}
pub fn observe_byte(byte: u8) {
    free(|cs| {
        let mut c = CAPTURE.borrow(cs).borrow_mut();
        if byte == b'\r' { assert!(!c.cr); c.cr = true; return; }
        if byte != b'\n' {
            assert!(!c.cr); let index = c.len; assert!(index < c.line.len());
            c.line[index] = byte; c.len += 1; return;
        }
        assert!(c.cr); c.cr = false;
        let mut line = [0;512]; let len = c.len;
        line[..len].copy_from_slice(&c.line[..len]); c.len = 0;
        let text = core::str::from_utf8(&line[..len]).unwrap();
        hprintln!("FAIR_APP {}",text);
        c.observe(text);
    });
}
fn cnc_tick(tick: u32) {
    for _ in 0..64 {
        let Some(byte) = uart_io::sender_transmit_cnc() else { break; };
        let reply = free(|cs| {
            let mut c = CAPTURE.borrow(cs).borrow_mut();
            if byte == b'?' { assert_eq!(c.cnc_len,0); return 0; }
            if byte != b'\r' {
                let index = c.cnc_len; assert!(index < c.cnc.len());
                c.cnc[index] = byte; c.cnc_len += 1; return 0;
            }
            assert_eq!(c.cnc_len,job::LINE_BYTES);
            assert!(c.cnc_lines < plan::JOB_LINES);
            let mut expected = [0;job::LINE_BYTES]; job::line(c.cnc_lines,&mut expected);
            assert_eq!(c.cnc,expected);
            c.cnc_lines += 1; c.cnc_len = 0; c.last_ack = tick;
            if c.cnc_lines == plan::JOB_LINES {2} else {1}
        });
        if reply == 1 { uart_io::receive_control(b"ok\n"); }
        if reply == 2 { uart_io::receive_control(b"ok\n<Idle|MPos:0,0,0>\n"); }
    }
}
pub fn after_tick(tick: u32) { cnc_tick(tick); }
pub fn on_tick(tick: u32) {
    crate::rpc_timing::maybe_release_fair_sender();
    let stage = free(|cs| CAPTURE.borrow(cs).borrow().stage);
    if free(|cs| {
        let c = CAPTURE.borrow(cs).borrow();
        c.stage == Stage::Setup && c.setup == plan::JOB_LINES + 3 && !c.pending
    }) {
        // Discard only old pre-start status queries; no job/ACK exists yet.
        while let Some(byte) = uart_io::sender_transmit_cnc() { assert_eq!(byte,b'?'); }
    }
    if matches!(stage, Stage::Setup | Stage::Clear | Stage::Drain | Stage::Snapshot) { uart_io::transmit(); }
    if matches!(stage, Stage::Hold | Stage::Drain | Stage::Snapshot) { cnc_tick(tick); }
    gate::uart_irq(UartRole::AppUart); gate::uart_irq(UartRole::CncUart);
    let stats = uart_io::app_stats();
    let cnc = uart_io::kernel::stats(UartRole::CncUart);
    let mut bytes = [0;200];
    let len = free(|cs| {
        let mut c = CAPTURE.borrow(cs).borrow_mut();
        let start = *c.start.get_or_insert(tick);
        assert!(tick.wrapping_sub(start) < 20_000,"fairness peer stalled");
        match c.stage {
            Stage::Setup if !c.pending => {
                if c.query {
                    c.query = false; c.confirming = true; c.queries += 1; c.pending = true;
                    bytes[..9].copy_from_slice(b"CNC STAT\n"); return 9;
                }
                if c.setup == plan::JOB_LINES + 3 && !c.health_seen { return 0; }
                c.pending = true;
                if (2..plan::JOB_LINES+2).contains(&c.setup) {
                    let mut command = [0;192]; let len = job::load(c.setup-2,&mut command);
                    bytes[..len].copy_from_slice(&command[..len]); return len;
                }
                let command: &[u8] = match c.setup {
                    0 => b"CNC LINK UART\n", 1 => b"CNC LOAD BEGIN\n",
                    n if n == plan::JOB_LINES+2 => b"CNC LOAD END\n",
                    _ => b"CNC START NORESET\n",
                };
                bytes[..command.len()].copy_from_slice(command); return command.len();
            }
            Stage::Clear if stats.tx_pending == 0 && c.len == 0 && !c.cr => {
                (c.command_before,c.tx_before) = crate::slow_tx_fixture::block_counts();
                c.stage = Stage::Fill;
            }
            Stage::Fill => {
                if c.sent < echo::RECORDS && stats.rx_pending == 0 {
                    let mut command = [0;192]; let len = echo::command(c.sent,&mut command);
                    bytes[..len].copy_from_slice(&command[..len]); c.sent += 1; return len;
                }
                let (command,tx) = crate::slow_tx_fixture::block_counts();
                if c.sent == echo::RECORDS && stats.rx_pending == 0 && command > c.command_before
                    && tx > c.tx_before && gate::uart_probe_tx_ready_waiting() {
                    assert!(stats.tx_pending > 0); c.tx_pending = stats.tx_pending; c.stage = Stage::Logs;
                }
            }
            Stage::Logs => {
                assert_eq!(stats.tx_pending,c.tx_pending);
                if c.bad < plan::BAD_LINES && stats.rx_pending == 0 {
                    c.bad += 1; return plan::bad_line(&mut bytes);
                }
                if c.log_attempts == plan::BAD_LINES && stats.rx_pending == 0 {
                    crate::rpc_timing::fair_release_requested(cnc.tx_pending);
                    assert_eq!(c.fairness.accepted,plan::DIAGNOSTICS);
                    assert_eq!(c.log_drops,plan::BAD_LINES-plan::DIAGNOSTICS);
                    assert_eq!(c.cnc_lines,0);
                    assert_eq!(cnc.rx_pending,0);
                    if cnc.tx_pending <= job::LINE_BYTES { return 0; }
                    // Two whole 65-byte job lines cannot already be buffered.
                    assert!((job::LINE_BYTES+1..=127).contains(&cnc.tx_pending),
                        "fairness tick={} stage=logs cnc_pending={} app_pending={} cnc_lines={} log_attempts={}",
                        tick, cnc.tx_pending, stats.tx_pending, c.cnc_lines, c.log_attempts);
                    c.cnc_before = cnc.tx_pending;
                    for (i,pid) in task_ids().as_array().into_iter().enumerate() {
                        let task = scheduler::task_diagnostics_cached(pid).unwrap();
                        assert!(task.heartbeat_registered && task.heartbeat_age_ticks < 1000);
                        c.seen[i] = tick.wrapping_sub(task.heartbeat_age_ticks);
                    }
                    c.feeds_before = crate::health_io::app_stats().4;
                    c.hold_start = tick; c.stage = Stage::Hold;
                }
            }
            Stage::Hold => {
                assert_eq!(stats.tx_pending,c.tx_pending);
                if tick.wrapping_sub(c.hold_start) >= 500 {
                    c.hold_ticks = tick.wrapping_sub(c.hold_start); c.lines_held = c.cnc_lines;
                    assert!(c.lines_held >= 4,"Sender did not advance its real job during APP backpressure");
                    for (i,pid) in task_ids().as_array().into_iter().enumerate() {
                        let task = scheduler::task_diagnostics_cached(pid).unwrap();
                        if task.heartbeat_registered && task.heartbeat_age_ticks < 1000
                            && tick.wrapping_sub(task.heartbeat_age_ticks) != c.seen[i] { c.progress |= 1 << pid; }
                    }
                    c.feeds_advanced = crate::health_io::app_stats().4 > c.feeds_before;
                    assert_eq!(c.progress,task_ids().members()); assert!(c.feeds_advanced);
                    c.stage = Stage::Drain;
                }
            }
            Stage::Drain if c.received == echo::RECORDS && c.diag_received == plan::DIAGNOSTICS
                && c.cnc_lines == plan::JOB_LINES && tick.wrapping_sub(c.last_ack) >= 100
                && stats.rx_pending == 0 && stats.tx_pending == 0 && c.len == 0 && !c.cr => {
                assert_eq!(c.fairness.diagnostics,plan::DIAGNOSTICS);
                assert_eq!(c.fairness.max_run,8,"no full fairness burst was exercised");
                c.stage = Stage::Snapshot; c.pending = true;
                bytes[..9].copy_from_slice(b"CNC STAT\n"); return 9;
            }
            _ => (),
        }
        0
    });
    if len != 0 { uart_io::receive(&bytes[..len]); gate::uart_irq(UartRole::AppUart); }
}
pub fn verified() -> bool {
    if !crate::rpc_timing::fair_gate_receipt() { return false; }
    free(|cs| {
        let c = CAPTURE.borrow(cs).borrow();
        let valid = c.stage == Stage::Done && !c.pending && c.part == 0 && c.len == 0 && !c.cr
            && c.sent == echo::RECORDS && c.received == echo::RECORDS
            && c.bad == plan::BAD_LINES && c.log_attempts == plan::BAD_LINES
            && c.fairness.accepted == plan::DIAGNOSTICS && c.log_drops == plan::BAD_LINES-plan::DIAGNOSTICS
            && c.diag_received == plan::DIAGNOSTICS && c.fairness.diagnostics == plan::DIAGNOSTICS
            && c.fairness.max_run == 8 && (8..=echo::RECORDS).contains(&c.fairness.reliable)
            && c.hold_ticks >= 500 && c.lines_held >= 4
            && (job::LINE_BYTES+1..=127).contains(&c.cnc_before)
            && c.cnc_lines == plan::JOB_LINES && c.cnc_len == 0
            && c.progress == task_ids().members() && c.feeds_advanced && c.unknown == c.queries
            && uart_io::kernel::stats(UartRole::CncUart).tx_pending == 0
            && uart_io::kernel::stats(UartRole::CncUart).rx_pending == 0;
        hprintln!("OUTPUT_FAIRNESS_RESULT echo={} attempted={} accepted={} dropped={} diagnostic={} max_run={} reliable_pending={} hold_ticks={} sender_queued={} sender_held={} sender_lines={} progress={} feeds_advanced={} unknown={} queries={} valid={}",
            c.received,c.log_attempts,c.fairness.accepted,c.log_drops,c.diag_received,c.fairness.max_run,
            c.fairness.reliable,c.hold_ticks,c.cnc_before,c.lines_held,c.cnc_lines,c.progress,c.feeds_advanced,c.unknown,c.queries,valid);
        valid
    })
}
