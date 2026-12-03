#![allow(dead_code)]
#[path = "../../src/app_protocol.rs"]
mod app_protocol;
#[path = "../../src/app_state.rs"]
mod app_state;
#[path = "../../src/task/domain.rs"]
mod domain;
#[path = "../../src/task/health.rs"]
mod health;
#[path = "../../src/output.rs"]
mod output;
#[path = "../../src/rx_stats.rs"]
mod rx_stats;
#[path = "../../src/task/service_policy.rs"]
mod service_policy;
#[path = "../../src/task/stack_sample.rs"]
mod stack_sample;
#[path = "../../src/task/syscall_abi.rs"]
mod syscall_abi;
#[path = "../../src/task/uart.rs"]
mod uart;
#[path = "../../src/task/wait.rs"]
mod wait;
mod kernel {
    pub use crate::health::{HealthSnapshot, TaskInfo};
    pub use crate::stack_sample::Status as StackSample;
    pub use crate::syscall_abi::{Error as ServiceError, ErrorCode as ServiceErrorCode};
    pub use crate::uart::UartSnapshot;
    pub const TICK_HZ: u32 = 1000;
}
#[path = "../../src/health_worker.rs"]
mod health_worker;
#[path = "../../src/ipc/ringbuf_core.rs"]
mod ringbuf_core;

use app_state::HealthPrivate;
use health_worker::{Error, Io, RxError, cycle};
use kernel::*;

fn private() -> HealthPrivate {
    HealthPrivate {
        output: [0; 512],
        last_report: 0,
        last_diagnostics: 0,
        initialized: false,
        task_ids: [0; 8],
        task_count: 0,
        sample_index: 0,
        sample_known: 0,
        sample_ticks: [0; 8],
        brief_mask: 0,
        diagnostic_mask: 0,
        diagnostic_phase: 0,
        cycles: 0,
        log_records: 0,
        log_drops: 0,
    }
}

const NORMAL_STACK_WORDS: [usize; 5] = [128, 1016, 504, 504, 1016];
const SAMPLE_CANARY: u32 = 0xA5A5_F00D;

struct SampleBank {
    memory: Vec<Vec<u32>>,
    samples: [stack_sample::Sample; 5],
    last: [Option<StackSample>; 5],
    reads: Vec<u32>,
}
impl SampleBank {
    fn new() -> Self {
        Self {
            memory: NORMAL_STACK_WORDS
                .iter()
                .map(|&n| vec![SAMPLE_CANARY; n])
                .collect(),
            samples: [stack_sample::Sample::new(); 5],
            last: [None; 5],
            reads: Vec::new(),
        }
    }
    fn step(&mut self, pid: u32, now: u32) -> StackSample {
        struct CountedWords<'a> {
            memory: &'a [u32],
            reads: u32,
        }
        impl stack_sample::ReadWords for CountedWords<'_> {
            fn len(&self) -> usize {
                self.memory.len()
            }
            fn word(&mut self, index: usize) -> u32 {
                self.reads += 1;
                self.memory[index]
            }
        }
        let index = pid as usize;
        let mut reader = CountedWords {
            memory: &self.memory[index],
            reads: 0,
        };
        let mut status = self.samples[index]
            .step(&mut reader, SAMPLE_CANARY, now)
            .unwrap();
        assert!(reader.reads <= 32);
        assert_eq!(status.words_read, reader.reads);
        status.pid = pid;
        assert_eq!(StackSample::decode(&status.encode()), Some(status));
        self.reads.push(reader.reads);
        self.last[index] = Some(status);
        status
    }
}

struct TestIo {
    now: u32,
    ids: Vec<u32>,
    h: HealthSnapshot,
    task: TaskInfo,
    uart: UartSnapshot,
    rx: Result<rx_stats::Snapshot, RxError>,
    queue: u32,
    logs: Vec<String>,
    drop: bool,
    heartbeats: u32,
    feeds: u32,
    samples: Vec<u32>,
    progress: [u32; 8],
    steps: u32,
    sample_tick: Option<u32>,
    sample_flags: u32,
    sample_loads: u32,
    health_error: Option<ServiceError>,
    fail_heartbeat: bool,
    fail_log: bool,
    real_samples: Option<SampleBank>,
}
impl TestIo {
    fn new() -> Self {
        Self {
            now: 0,
            ids: (0..6).collect(),
            h: HealthSnapshot::decode(&health::encode::<52>(&[
                0, 6, 5, 0, 0, 2, 1, 0, 12, 13, 1, 2, 3,
            ]))
            .unwrap(),
            task: TaskInfo::decode(&health::encode::<64>(&[
                0, 0, 0, 1, 1, 10, 0, 0, 100, 512, 256, 256, 1, 1000, 0, 0,
            ]))
            .unwrap(),
            uart: UartSnapshot::decode(&health::encode::<40>(&[1, 12, 13, 1, 2, 3, 4, 5, 0, 0]))
                .unwrap(),
            rx: Ok(rx_stats::Snapshot {
                line_drops: 6,
                command_drops: 7,
            }),
            queue: 0,
            logs: vec![],
            drop: false,
            heartbeats: 0,
            feeds: 0,
            samples: vec![],
            progress: [0; 8],
            steps: 1,
            sample_tick: None,
            sample_flags: 3,
            sample_loads: 32,
            health_error: None,
            fail_heartbeat: false,
            fail_log: false,
            real_samples: None,
        }
    }
    fn advance(&mut self, n: u32) {
        self.now = self.now.wrapping_add(n);
    }
    fn error(code: ServiceErrorCode) -> ServiceError {
        ServiceError::new(code)
    }
}
impl Io for TestIo {
    fn now(&mut self) -> Result<u32, ServiceError> {
        Ok(self.now)
    }
    fn sleep(&mut self, n: u32) -> Result<(), ServiceError> {
        self.advance(n);
        Ok(())
    }
    fn heartbeat(&mut self) -> Result<(), ServiceError> {
        if self.fail_heartbeat {
            return Err(Self::error(ServiceErrorCode::Denied));
        }
        self.heartbeats += 1;
        Ok(())
    }
    fn feed(&mut self) -> Result<bool, ServiceError> {
        self.feeds += 1;
        Ok(self.h.stale_tasks == 0)
    }
    fn health(&mut self) -> Result<HealthSnapshot, ServiceError> {
        if let Some(e) = self.health_error {
            return Err(e);
        }
        self.h.uptime_ticks = self.now;
        Ok(self.h)
    }
    fn tasks(&mut self, ids: &mut [u32; 8]) -> Result<usize, ServiceError> {
        ids[..self.ids.len()].copy_from_slice(&self.ids);
        Ok(self.ids.len())
    }
    fn sample(&mut self, pid: u32) -> Result<StackSample, ServiceError> {
        self.samples.push(pid);
        if let Some(bank) = &mut self.real_samples {
            return Ok(bank.step(pid, self.now));
        }
        self.progress[pid as usize] += 1;
        let complete = self.progress[pid as usize] % self.steps == 0;
        Ok(StackSample {
            pid,
            total: 512,
            free: 256,
            cursor: 0,
            tick: self.sample_tick.unwrap_or(self.now),
            passes: 1,
            words_read: self.sample_loads,
            flags: (self.sample_flags & !2) | if complete { 2 } else { 0 },
        })
    }
    fn task(&mut self, pid: u32) -> Result<TaskInfo, ServiceError> {
        let mut t = self.task;
        t.pid = pid;
        Ok(t)
    }
    fn trace(&mut self) -> Result<[u32; 9], ServiceError> {
        Ok([u32::MAX; 9])
    }
    fn uart(&mut self) -> Result<UartSnapshot, ServiceError> {
        Ok(self.uart)
    }
    fn queued(&mut self) -> Result<u32, ServiceError> {
        Ok(self.queue)
    }
    fn rx(&mut self) -> Result<rx_stats::Snapshot, RxError> {
        self.rx
    }
    fn log(&mut self, bytes: &[u8]) -> Result<bool, ServiceError> {
        if self.fail_log {
            return Err(Self::error(ServiceErrorCode::Denied));
        }
        assert!(bytes.len() <= 512 && bytes.ends_with(b"\r\n"));
        self.logs
            .push(core::str::from_utf8(bytes).unwrap().to_owned());
        Ok(!self.drop)
    }
}

#[test]
fn real_sampler_and_worker_finish_normal_cold_round_in_thirteen_cycles_including_wrap() {
    assert_eq!(health_worker::SAMPLE_STEPS, 8);
    let steps: usize = NORMAL_STACK_WORDS.iter().map(|n| n.div_ceil(32)).sum();
    assert_eq!(steps, 100);
    for start in [0, u32::MAX - 1000] {
        let mut s = private();
        let mut io = TestIo::new();
        io.ids = (0..5).collect();
        io.now = start;
        io.real_samples = Some(SampleBank::new());
        health_worker::initialize(&mut s, &mut io).unwrap();
        for round in 1..=13 {
            io.advance(health_worker::PERIOD_MS);
            let before = io.real_samples.as_ref().unwrap().reads.len();
            cycle(&mut s, &mut io).unwrap();
            let bank = io.real_samples.as_ref().unwrap();
            assert_eq!(bank.reads.len() - before, 8);
            assert!(bank.reads[before..].iter().sum::<u32>() <= 256);
            assert_eq!(s.sample_known == 0b11111, round == 13);
        }
        let bank = io.real_samples.as_ref().unwrap();
        assert_eq!(bank.reads.len(), 104);
        for (pid, &total) in NORMAL_STACK_WORDS.iter().enumerate() {
            let status = bank.last[pid].unwrap();
            assert!(status.valid() && status.complete());
            assert_eq!(status.free, total as u32);
            assert!(io.now.wrapping_sub(status.tick) <= 13 * health_worker::PERIOD_MS);
        }
        assert_eq!((io.heartbeats, io.feeds), (26, 13));
    }
}

#[test]
fn real_sampler_worker_detects_behind_cursor_growth_without_recovering_low_watermark() {
    let mut s = private();
    let mut io = TestIo::new();
    io.ids = (0..5).collect();
    io.now = u32::MAX - 2000;
    io.real_samples = Some(SampleBank::new());
    for _ in 0..14 {
        io.advance(health_worker::PERIOD_MS);
        cycle(&mut s, &mut io).unwrap();
    }
    let bank = io.real_samples.as_mut().unwrap();
    assert_eq!(bank.last[1].unwrap().cursor, 256);
    bank.memory[1][5] = 0;
    for _ in 0..3 {
        io.advance(health_worker::PERIOD_MS);
        cycle(&mut s, &mut io).unwrap();
    }
    assert_eq!(io.real_samples.as_ref().unwrap().samples[1].free(), Some(1016));
    io.drop = true;
    for _ in 0..26 {
        io.advance(health_worker::PERIOD_MS);
        cycle(&mut s, &mut io).unwrap();
    }
    assert_eq!(io.real_samples.as_ref().unwrap().samples[1].free(), Some(5));
    io.real_samples.as_mut().unwrap().memory[1][5] = SAMPLE_CANARY;
    for _ in 0..26 {
        io.advance(health_worker::PERIOD_MS);
        cycle(&mut s, &mut io).unwrap();
    }
    let bank = io.real_samples.as_ref().unwrap();
    assert_eq!(bank.samples[1].free(), Some(5));
    assert!(bank.reads.iter().all(|&n| n <= 32));
    assert_eq!(io.samples.len(), s.cycles as usize * 8);
    let reports = io.logs.iter().filter(|line| line.starts_with("health:")).count() as u32;
    assert_eq!(io.heartbeats, (s.cycles + reports) * 2);
    assert_eq!(io.feeds, s.cycles);
    assert!(s.log_drops > 0);
}

#[test]
fn report_period_and_wrap_preserve_original_health_fields() {
    let mut s = private();
    let mut io = TestIo::new();
    io.now = u32::MAX - 2000;
    cycle(&mut s, &mut io).unwrap();
    io.advance(4999);
    cycle(&mut s, &mut io).unwrap();
    assert!(io.logs.is_empty());
    io.advance(1);
    cycle(&mut s, &mut io).unwrap();
    let report = &io.logs[0];
    for field in [
        "health: uptime=",
        "reset=pin_reset",
        "wd=true",
        "feeds=",
        "live=6",
        "hb=5",
        "stale=0",
        "stack_warn=0",
        "rx=12",
        "tx=13",
        "rxov=1",
        "txov=2",
        "rxerr=3",
        "txerr=4",
        "txrec=5",
        "line_drop=6",
        "cmd_drop=7",
        "queue=0",
    ] {
        assert!(report.contains(field), "missing {field}: {report}");
    }
    assert_eq!(io.logs.len(), 2);
    assert!(io.logs[1].starts_with("health_sample:"));
}

#[test]
fn sampling_budget_keeps_current_task_until_completion_then_rotates() {
    let mut s = private();
    let mut io = TestIo::new();
    io.steps = 3;
    cycle(&mut s, &mut io).unwrap();
    assert_eq!(io.samples, [0, 0, 0, 1, 1, 1, 2, 2]);
    cycle(&mut s, &mut io).unwrap();
    assert_eq!(&io.samples[8..], [2, 3, 3, 3, 4, 4, 4, 5]);
    assert_eq!(io.samples.len(), 2 * health_worker::SAMPLE_STEPS);
    assert_eq!(s.sample_index, 5);
}

#[test]
fn queued_briefs_and_alarm_diagnostics_are_bounded_and_complete() {
    let mut s = private();
    let mut io = TestIo::new();
    io.queue = 1;
    io.h.stack_warning_tasks = 1;
    cycle(&mut s, &mut io).unwrap();
    io.advance(5000);
    for _ in 0..10 {
        let before = io.logs.len();
        cycle(&mut s, &mut io).unwrap();
        assert!(io.logs.len() - before <= 4);
        io.advance(250);
    }
    assert_eq!(
        io.logs
            .iter()
            .filter(|l| l.starts_with("health_task "))
            .count(),
        6
    );
    assert_eq!(
        io.logs
            .iter()
            .filter(|l| l.starts_with("diag: task "))
            .count(),
        6
    );
    assert_eq!(
        io.logs
            .iter()
            .filter(|l| l.starts_with("diag: trace "))
            .count(),
        1
    );
    assert_eq!(
        io.logs
            .iter()
            .filter(|l| l.starts_with("diag: health "))
            .count(),
        1
    );
    assert_eq!(
        (s.brief_mask, s.diagnostic_mask, s.diagnostic_phase),
        (0, 0, 0)
    );
}

#[test]
fn transient_rx_timeout_is_unknown_not_zero_and_drops_do_not_block_heartbeats() {
    let mut s = private();
    let mut io = TestIo::new();
    io.drop = true;
    io.rx = Err(RxError::Service(ServiceError::detail(
        ServiceErrorCode::OutcomeUnknown,
        123,
    )));
    cycle(&mut s, &mut io).unwrap();
    io.advance(5000);
    cycle(&mut s, &mut io).unwrap();
    assert!(io.logs[0].contains("line_drop=unknown cmd_drop=unknown"));
    assert_eq!((s.log_records, s.log_drops), (0, 2));
    assert_eq!(s.cycles, 2);
    assert!(io.heartbeats >= 6);
    assert_eq!(io.feeds, 2);
    s.log_drops = u32::MAX;
    io.advance(5000);
    cycle(&mut s, &mut io).unwrap();
    assert_eq!(s.log_drops, u32::MAX);
}

#[test]
fn unknown_and_stale_sampling_are_not_reported_as_fresh() {
    let mut s = private();
    let mut io = TestIo::new();
    io.sample_tick = Some(u32::MAX - 100);
    io.now = u32::MAX - 100;
    cycle(&mut s, &mut io).unwrap();
    io.advance(health_worker::SAMPLE_STALE_MS + 1);
    cycle(&mut s, &mut io).unwrap();
    assert!(io.logs[1].contains("known=6 unknown=0 stale=6"));
    io.logs.clear();
    io.sample_flags = 0;
    io.advance(5000);
    cycle(&mut s, &mut io).unwrap();
    assert!(io.logs[1].contains("known=0 unknown=6 stale=0"));
}

#[test]
fn missing_cache_is_explicit_and_configuration_errors_stop_the_worker() {
    let mut s = private();
    let mut io = TestIo::new();
    io.health_error = Some(TestIo::error(ServiceErrorCode::NotReady));
    cycle(&mut s, &mut io).unwrap();
    io.advance(5000);
    cycle(&mut s, &mut io).unwrap();
    assert!(io.logs[0].starts_with("health: unavailable"));
    io.fail_heartbeat = true;
    let feeds = io.feeds;
    assert!(matches!(cycle(&mut s, &mut io), Err(Error::Service(_))));
    assert_eq!(feeds, io.feeds);
    io.fail_heartbeat = false;
    io.fail_log = true;
    io.advance(5000);
    assert!(matches!(cycle(&mut s, &mut io), Err(Error::Service(_))));
}

#[test]
fn malformed_service_results_and_business_rejection_are_not_silently_healthy() {
    let mut s = private();
    let mut io = TestIo::new();
    io.sample_loads = 33;
    assert_eq!(
        cycle(&mut s, &mut io),
        Err(Error::Service(TestIo::error(ServiceErrorCode::Protocol)))
    );
    io.sample_loads = 32;
    io.rx = Err(RxError::Rejected);
    io.advance(5000);
    assert_eq!(cycle(&mut s, &mut io), Err(Error::Rx(RxError::Rejected)));
    assert!(io.logs.is_empty());
}

#[test]
fn largest_counters_and_task_diagnostics_stay_within_one_record() {
    let mut s = private();
    let mut io = TestIo::new();
    io.h.stack_warning_tasks = 6;
    io.h.reset_reason = 4;
    io.h.watchdog_feeds = u32::MAX;
    io.h.uart_rx_bytes = u32::MAX;
    io.h.uart_tx_bytes = u32::MAX;
    io.h.uart_rx_overflows = u32::MAX;
    io.h.uart_tx_overflows = u32::MAX;
    io.h.uart_rx_errors = u32::MAX;
    io.task.priority = u32::MAX;
    io.task.base_priority = u32::MAX;
    io.task.remaining_slice = u32::MAX;
    io.task.runtime_ticks = u32::MAX;
    io.task.stack_size_words = u32::MAX;
    io.task.stack_used_high_water_words = u32::MAX;
    io.task.stack_free_low_water_words = 0;
    io.task.wake_tick = u32::MAX;
    io.task.heartbeat_age_ticks = u32::MAX;
    io.task.heartbeat_timeout_ticks = u32::MAX;
    io.uart.tx_errors = u32::MAX;
    io.uart.tx_recovers = u32::MAX;
    io.rx = Ok(rx_stats::Snapshot {
        line_drops: u32::MAX,
        command_drops: u32::MAX,
    });
    io.queue = u32::MAX;
    cycle(&mut s, &mut io).unwrap();
    io.advance(5000);
    for _ in 0..10 {
        cycle(&mut s, &mut io).unwrap();
        io.advance(250);
    }
    assert!(io.logs.iter().any(|l| l.contains("sample_tick=")));
    assert!(io.logs.iter().any(|l| l.contains("reset=iwdg")));
}

#[test]
fn changed_task_list_invalidates_cached_identity_and_pending_presentation() {
    let mut s = private();
    let mut io = TestIo::new();
    cycle(&mut s, &mut io).unwrap();
    s.brief_mask = 63;
    s.diagnostic_mask = 63;
    s.diagnostic_phase = 3;
    io.ids.swap(4, 5);
    io.sample_flags = 0;
    cycle(&mut s, &mut io).unwrap();
    assert_eq!(
        (
            s.sample_known,
            s.brief_mask,
            s.diagnostic_mask,
            s.diagnostic_phase
        ),
        (0, 0, 0, 0)
    );
    assert_eq!(s.task_ids[4], 5);
    assert!(io.logs.is_empty());
    io.ids = vec![0, 0];
    assert_eq!(
        cycle(&mut s, &mut io),
        Err(Error::Service(TestIo::error(ServiceErrorCode::Protocol)))
    );
}

// Capacity arithmetic only: real formatting/TX/ring algorithms, synthetic
// channel admission and a stopped byte sink. This does not model UART timing.
struct CtsBudget {
    records: std::collections::VecDeque<Vec<u8>>,
    ring: ringbuf_core::RingBuf<1024>,
    hardware_bytes: usize,
    dropped: usize,
    received: usize,
}
impl output::TxTransport for CtsBudget {
    fn receive(
        &mut self,
        stream: output::Stream,
        out: &mut [u8; output::RECORD_BYTES],
    ) -> Result<usize, output::PortError> {
        if stream == output::Stream::Reliable {
            return Err(output::PortError::WouldBlock);
        }
        let bytes = self.records.pop_front().ok_or(output::PortError::WouldBlock)?;
        out[..bytes.len()].copy_from_slice(&bytes);
        self.received += 1;
        Ok(bytes.len())
    }
    fn submit(&mut self, bytes: &[u8]) -> Result<(), output::PortError> {
        self.ring.push_exact(bytes).map_err(|_| output::PortError::WouldBlock)?;
        while self.hardware_bytes > 0 && self.ring.pop().is_some() {
            self.hardware_bytes -= 1;
        }
        Ok(())
    }
}
fn cts_trace(hold_ms: u32, phase: u32, unavailable: bool, start: u32) -> Vec<String> {
    let mut state = private();
    let mut io = TestIo::new();
    io.now = start;
    io.ids = (0..5).collect();
    io.h = HealthSnapshot::decode(&health::encode::<52>(&[
        0, 5, 4, 0, 0, 4, 1, 0, 0, 0, 0, 0, 0,
    ])).unwrap();
    io.uart.tx_errors = 0;
    io.uart.tx_recovers = 0;
    io.rx = Ok(rx_stats::Snapshot { line_drops: 0, command_drops: 0 });
    if unavailable {
        io.health_error = Some(TestIo::error(ServiceErrorCode::NotReady));
    }
    health_worker::initialize(&mut state, &mut io).unwrap();
    state.last_report = start.wrapping_sub(phase);
    for _ in 0..hold_ms / health_worker::PERIOD_MS {
        io.advance(health_worker::PERIOD_MS);
        cycle(&mut state, &mut io).unwrap();
    }
    assert!(io.logs.iter().all(|line| line.starts_with("health:") || line.starts_with("health_sample:")));
    io.logs
}
fn cts_budget(records: &[String], hardware_bytes: usize) -> (CtsBudget, output::TxState) {
    let mut io = CtsBudget {
        records: std::collections::VecDeque::new(),
        ring: ringbuf_core::RingBuf::new(),
        hardware_bytes,
        dropped: 0,
        received: 0,
    };
    let mut tx = output::TxState::new();
    let mut buffer = [0; output::RECORD_BYTES];
    for record in records {
        if io.records.len() == 8 {
            io.dropped += 1;
        } else {
            io.records.push_back(record.as_bytes().to_vec());
        }
        while matches!(tx.step(&mut buffer, &mut io).unwrap(), output::Progress::Committed(_)) {}
        assert!(io.records.len() <= 8 && io.ring.len() <= 1024);
    }
    assert_eq!(records.len(), io.records.len() + io.received + io.dropped);
    (io, tx)
}

#[test]
fn cts_thirty_seconds_does_not_imply_diagnostic_saturation() {
    let records = cts_trace(30_000, 0, false, 0);
    assert_eq!(records.len(), 12);
    let (io, tx) = cts_budget(&records, 2);
    assert!(tx.pending());
    assert!(io.records.len() < 8);
    assert_eq!(io.dropped, 0);
}

#[test]
fn cts_fifty_seconds_can_fill_normal_periodic_output_across_report_phases() {
    for start in [0, u32::MAX - 10_000] {
        for phase in (0..health_worker::REPORT_MS).step_by(250) {
            let records = cts_trace(50_000, phase, false, start);
            assert_eq!(records.len(), 20);
            for hardware_bytes in 0..=2 {
                let (io, tx) = cts_budget(&records, hardware_bytes);
                assert!(tx.pending());
                assert_eq!(io.records.len(), 8, "phase={phase} start={start}");
                assert!(io.dropped > 0, "phase={phase} start={start}");
            }
        }
    }
}

#[test]
fn cts_time_budget_cannot_substitute_for_actual_full_counter_evidence() {
    let records = cts_trace(50_000, 0, true, 0);
    assert_eq!(records.len(), 20);
    assert!(records.iter().any(|line| line.starts_with("health: unavailable")));
    let (io, _) = cts_budget(&records, 2);
    assert_eq!(io.dropped, 0);
    assert!(io.records.len() < 8);
}
