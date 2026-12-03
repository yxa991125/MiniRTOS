//! Fixed serial peer: fill through real commands, hold, then check exact recovery.
use crate::{command_worker_fixture::task_ids, slow_tx_program as program,
    task::{diagnostics::{TraceEvent, TraceEventKind}, domain::TaskPrivilege,
        protection as gate, scheduler, syscall_abi::Operation}, uart_io::{self, UartRole}};
use core::{cell::RefCell, sync::atomic::{AtomicU32, Ordering}};
use cortex_m::interrupt::{Mutex, free};
use cortex_m_semihosting::hprintln;

static COMMAND_BLOCKS: AtomicU32 = AtomicU32::new(0);
static TX_BLOCKS: AtomicU32 = AtomicU32::new(0);
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage { Fill, Hold, Drain, Done }
struct Capture {
    line: [u8; 512], len: usize, cr: bool, stage: Stage, sent: usize, received: usize,
    start: Option<u32>, hold_start: u32, hold_ticks: u32, tx_pending: usize,
    seen: [u32; 5], progress: u32, feeds_start: u32, feeds_advanced: bool,
    command_start: u32, tx_start: u32, command_retries: u32, tx_retries: u32,
}
static CAPTURE: Mutex<RefCell<Capture>> = Mutex::new(RefCell::new(Capture {
    line: [0; 512], len: 0, cr: false, stage: Stage::Fill, sent: 0, received: 0,
    start: None, hold_start: 0, hold_ticks: 0, tx_pending: 0,
    seen: [0; 5], progress: 0, feeds_start: 0, feeds_advanced: false,
    command_start: 0, tx_start: 0, command_retries: 0, tx_retries: 0,
}));
pub fn done() -> bool { free(|cs| CAPTURE.borrow(cs).borrow().stage == Stage::Done) }
pub fn block_counts() -> (u32, u32) {
    (COMMAND_BLOCKS.load(Ordering::Relaxed), TX_BLOCKS.load(Ordering::Relaxed))
}

pub fn trace(event: TraceEvent) {
    if !(crate::protected_startup_fixture::slow_tx() || crate::protected_startup_fixture::output_fairness())
        || event.kind != TraceEventKind::TaskBlock {
        return;
    }
    let ids = task_ids();
    if event.pid != ids.command() && event.pid != ids.tx() { return; }
    let Some(TaskPrivilege::Protected(domain)) = scheduler::task_privilege(event.pid) else { return; };
    let frame = cortex_m::register::psp::read() as usize;
    let ipsr: u32;
    unsafe { core::arch::asm!("mrs {0}, ipsr", out(reg) ipsr, options(nostack)); }
    // Only inspect the integer frame of these non-FP tasks during real SVC blocking.
    if ipsr != 11 || domain.allows_fpu() || frame & 7 != 0 || !domain.stack_contains(frame, 32)
        || scheduler::current_pid() != Some(event.pid) { return; }
    let (operation, handle) = unsafe {
        ((frame as *const u32).read_volatile(), ((frame + 4) as *const u32).read_volatile())
    };
    if event.pid == ids.command() && operation == Operation::QueueSend.selector()
        && handle == crate::protected_app_config::OUT.raw() {
        COMMAND_BLOCKS.fetch_add(1, Ordering::Relaxed);
    }
    if event.pid == ids.tx() && operation == Operation::UartWaitTx.selector()
        && handle == crate::protected_app_config::APP.raw() {
        TX_BLOCKS.fetch_add(1, Ordering::Relaxed);
    }
}
pub fn observe_byte(byte: u8) {
    free(|cs| {
        let mut c = CAPTURE.borrow(cs).borrow_mut();
        assert!(c.stage == Stage::Drain);
        if byte == b'\r' { assert!(!c.cr); c.cr = true; return; }
        if byte != b'\n' {
            assert!(!c.cr, "record contains an embedded carriage return");
            let index = c.len; assert!(index < c.line.len());
            c.line[index] = byte; c.len += 1; return;
        }
        assert!(c.cr, "record is missing its CRLF terminator");
        c.cr = false;
        let text = core::str::from_utf8(&c.line[..c.len]).unwrap();
        hprintln!("SLOW_TX_APP {}", text);
        if text.starts_with("SLOW_TX_") {
            assert!(c.received < program::RECORDS, "duplicate slow TX reply");
            let mut expected = [0; program::PAYLOAD_BYTES];
            program::payload(c.received, &mut expected);
            assert_eq!(text.as_bytes(), &expected);
            c.received += 1;
        } else {
            assert!(text.starts_with("health: ") || text.starts_with("health_sample: ")
                || text.starts_with("health_task ") || text.starts_with("diag "),
                "unexpected slow TX output");
        }
        c.len = 0;
    });
}
pub fn on_tick(tick: u32) {
    if free(|cs| CAPTURE.borrow(cs).borrow().stage == Stage::Drain) { uart_io::transmit(); }
    gate::uart_irq(UartRole::AppUart);
    gate::uart_irq(UartRole::CncUart);
    let stats = uart_io::app_stats();
    let mut input = [0; 192];
    let len = free(|cs| {
        let mut c = CAPTURE.borrow(cs).borrow_mut();
        let start = *c.start.get_or_insert(tick);
        assert!(tick.wrapping_sub(start) < 10_000, "slow TX peer did not recover");
        match c.stage {
            Stage::Fill => {
                if c.sent < program::RECORDS && stats.rx_pending == 0 {
                    let len = program::command(c.sent, &mut input);
                    c.sent += 1;
                    return len;
                }
                let tasks = task_ids().as_array().map(scheduler::task_diagnostics_cached);
                if c.sent == program::RECORDS && stats.rx_pending == 0
                    && COMMAND_BLOCKS.load(Ordering::Relaxed) > 0
                    && TX_BLOCKS.load(Ordering::Relaxed) > 0
                    && gate::uart_probe_tx_ready_waiting()
                    && tasks.iter().all(|t| t.as_ref().is_some_and(|t| t.heartbeat_registered && t.heartbeat_age_ticks < 1000)) {
                    for (i, task) in tasks.into_iter().enumerate() {
                        c.seen[i] = tick.wrapping_sub(task.unwrap().heartbeat_age_ticks);
                    }
                    assert!(stats.tx_pending > 0 && stats.tx_pending <= 1024);
                    c.tx_pending = stats.tx_pending;
                    c.feeds_start = crate::health_io::app_stats().4;
                    c.command_start = COMMAND_BLOCKS.load(Ordering::Relaxed);
                    c.tx_start = TX_BLOCKS.load(Ordering::Relaxed);
                    c.hold_start = tick; c.stage = Stage::Hold;
                }
            }
            Stage::Hold => {
                assert_eq!(stats.tx_pending, c.tx_pending, "UART drained during hold");
                if tick.wrapping_sub(c.hold_start) >= 500 {
                    c.hold_ticks = tick.wrapping_sub(c.hold_start);
                    for (i, pid) in task_ids().as_array().into_iter().enumerate() {
                        let task = scheduler::task_diagnostics_cached(pid).unwrap();
                        if task.heartbeat_registered && task.heartbeat_age_ticks < 1000
                            && tick.wrapping_sub(task.heartbeat_age_ticks) != c.seen[i] {
                            c.progress |= 1 << pid;
                        }
                    }
                    c.feeds_advanced = crate::health_io::app_stats().4 > c.feeds_start;
                    c.command_retries = COMMAND_BLOCKS.load(Ordering::Relaxed) - c.command_start;
                    c.tx_retries = TX_BLOCKS.load(Ordering::Relaxed) - c.tx_start;
                    assert_eq!(c.progress, task_ids().members());
                    assert!(c.feeds_advanced && c.command_retries > 0 && c.tx_retries > 0);
                    c.stage = Stage::Drain;
                }
            }
            Stage::Drain if c.received == program::RECORDS && c.len == 0 && !c.cr && stats.tx_pending == 0
                && gate::probe_wait_snapshot().1 == 2
                && gate::queue_probe_waiting(task_ids().command(), 5)
                && (gate::queue_probe_waiting(task_ids().tx(), 8) || gate::queue_probe_waiting(task_ids().tx(), 9)) => {
                c.stage = Stage::Done;
            }
            _ => (),
        }
        0
    });
    if len != 0 { uart_io::receive(&input[..len]); gate::uart_irq(UartRole::AppUart); }
}
pub fn verified() -> bool {
    free(|cs| {
        let c = CAPTURE.borrow(cs).borrow();
        let valid = c.stage == Stage::Done && c.sent == program::RECORDS
            && c.received == program::RECORDS && c.len == 0 && !c.cr && c.hold_ticks >= 500
            && c.progress == task_ids().members() && c.feeds_advanced
            && c.command_retries > 0 && c.tx_retries > 0;
        hprintln!("SLOW_TX_RESULT sent={} received={} payload_bytes={} wire_bytes={} hold_ticks={} tx_pending={} command_retries={} tx_retries={} progress={} feeds_advanced={} valid={}",
            c.sent, c.received, c.received * program::PAYLOAD_BYTES, c.received * program::WIRE_BYTES, c.hold_ticks, c.tx_pending,
            c.command_retries, c.tx_retries, c.progress, c.feeds_advanced, valid);
        valid
    })
}
