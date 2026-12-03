#![allow(dead_code)]
#[path = "../../src/app_protocol.rs"]
mod app_protocol;
#[path = "../../src/app_state.rs"]
mod app_state;
#[cfg(feature = "mpu-lse-prepared")]
#[path = "../../src/timing_window_witness.rs"]
mod timing_window_witness;
#[path = "../../src/cnc_engine.rs"]
mod cnc_engine;
#[path = "../../src/cnc_gcode.rs"]
mod cnc_gcode;
#[path = "../../src/cnc_output.rs"]
mod cnc_output;
#[path = "../../src/cnc_rpc.rs"]
mod cnc_rpc;
#[path = "../../src/cnc_state.rs"]
mod cnc_state;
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
#[path = "../../src/task/syscall_abi.rs"]
mod syscall_abi;
#[path = "../../src/task/uart.rs"]
mod uart;
#[path = "../../src/task/wait.rs"]
mod wait;
mod kernel {
    pub use crate::health::{HealthSnapshot, TaskInfo};
    pub use crate::syscall_abi::{Error as ServiceError, ErrorCode as ServiceErrorCode};
    pub use crate::uart::UartSnapshot;
}
#[path = "../../src/command_output.rs"]
mod command_output;
#[path = "../../src/command_worker.rs"]
mod command_worker;
use app_protocol::LedCommand;
use app_state::CommandPrivate;
use cnc_rpc::{Request, Response};
use kernel::*;
use std::collections::VecDeque;
struct Wire {
    lines: Vec<Vec<u8>>,
    controls: Vec<u8>,
}
impl cnc_engine::SenderIo for Wire {
    fn ready(&self, _: cnc_state::SenderTransport) -> bool {
        true
    }
    fn line(
        &mut self,
        _: cnc_state::SenderTransport,
        _: u32,
        b: &[u8],
    ) -> Result<(), cnc_engine::SendError> {
        self.lines.push(b.to_vec());
        Ok(())
    }
    fn realtime(
        &mut self,
        _: cnc_state::SenderTransport,
        _: u32,
        b: u8,
    ) -> Result<(), cnc_engine::SendError> {
        self.controls.push(b);
        Ok(())
    }
}
struct Io {
    #[cfg(feature = "mpu-lse-prepared")]
    timing: Option<timing_window_witness::Snapshot>,
    input: VecDeque<Vec<u8>>,
    records: Vec<Vec<u8>>,
    sleeps: Vec<u32>,
    blocks: Vec<bool>,
    calls: Vec<&'static str>,
    heartbeats: usize,
    sender: cnc_state::SenderPrivate,
    wire: Wire,
    backpressure: usize,
    after_commit: Option<ServiceErrorCode>,
    before_commit: Option<ServiceErrorCode>,
    rx_error: Option<ServiceErrorCode>,
    controls_error: Option<ServiceErrorCode>,
    leds: Vec<LedCommand>,
    pwms: Vec<u8>,
    bad_reply: bool,
    task_ids: Vec<u32>,
}
impl Io {
    fn new() -> Self {
        let mut sender = cnc_state::SenderPrivate::new();
        sender.runtime_online = true;
        Self {
            #[cfg(feature = "mpu-lse-prepared")]
            timing: None,
            input: VecDeque::new(),
            records: vec![],
            sleeps: vec![],
            blocks: vec![],
            calls: vec![],
            heartbeats: 0,
            sender,
            wire: Wire {
                lines: vec![],
                controls: vec![],
            },
            backpressure: 0,
            after_commit: None,
            before_commit: None,
            rx_error: None,
            controls_error: None,
            leds: vec![],
            pwms: vec![],
            bad_reply: false,
            task_ids: vec![0, 1],
        }
    }
    fn command(&mut self, s: &mut CommandPrivate, line: &str) {
        s.line[..line.len()].copy_from_slice(line.as_bytes());
        command_worker::handle(s, self, line.len()).unwrap();
    }
    fn text(&self) -> String {
        self.records
            .iter()
            .map(|r| std::str::from_utf8(r).unwrap())
            .collect()
    }
}
fn h() -> HealthSnapshot {
    HealthSnapshot {
        uptime_ticks: 1000,
        live_tasks: 2,
        registered_heartbeats: 1,
        stale_tasks: 0,
        stack_warning_tasks: 0,
        reset_reason: 1,
        watchdog_enabled: true,
        watchdog_feeds: 7,
        uart_rx_bytes: 10,
        uart_tx_bytes: 11,
        uart_rx_overflows: 0,
        uart_tx_overflows: 0,
        uart_rx_errors: 0,
    }
}
fn u() -> UartSnapshot {
    UartSnapshot {
        ready: true,
        rx_bytes: 10,
        tx_bytes: 11,
        rx_overflows: 0,
        tx_overflows: 0,
        rx_errors: 0,
        tx_errors: 2,
        tx_recovers: 3,
        rx_pending: 4,
        tx_pending: 5,
    }
}
fn t(pid: u32) -> TaskInfo {
    TaskInfo {
        pid,
        state: 1,
        protected: true,
        base_priority: 1,
        priority: 1,
        remaining_slice: 9,
        wake_tick: 0,
        has_timeout: false,
        runtime_ticks: 12,
        stack_size_words: 100,
        stack_free_low_water_words: 80,
        stack_used_high_water_words: 20,
        heartbeat_registered: true,
        heartbeat_timeout_ticks: 1000,
        heartbeat_age_ticks: 2,
        heartbeat_stale: false,
    }
}
impl command_worker::Io for Io {
    #[cfg(feature = "mpu-lse-prepared")]
    fn timing_window(&mut self) -> Result<timing_window_witness::Snapshot, ServiceError> {
        self.calls.push("timing_window");
        self.timing.ok_or(ServiceError::new(ServiceErrorCode::NotReady))
    }
    fn heartbeat(&mut self) -> Result<(), ServiceError> {
        self.heartbeats += 1;
        Ok(())
    }
    fn sleep(&mut self, m: u32) -> Result<(), ServiceError> {
        self.sleeps.push(m);
        Ok(())
    }
    fn receive(&mut self, b: &mut [u8; 200], block: bool) -> Result<Option<usize>, ServiceError> {
        self.blocks.push(block);
        let Some(v) = self.input.pop_front() else {
            return Ok(None);
        };
        b[8..8 + v.len()].copy_from_slice(&v);
        Ok(Some(v.len()))
    }
    fn output(&mut self, b: &[u8]) -> Result<(), ServiceError> {
        if self.backpressure != 0 {
            self.backpressure -= 1;
            return Err(ServiceError::new(ServiceErrorCode::TimeoutNotSubmitted));
        }
        self.records.push(b.to_vec());
        Ok(())
    }
    fn rx(&mut self) -> Result<rx_stats::Snapshot, ServiceError> {
        self.calls.push("rx");
        if let Some(e) = self.rx_error {
            return Err(ServiceError::new(e));
        }
        Ok(rx_stats::Snapshot {
            line_drops: 2,
            command_drops: 3,
        })
    }
    fn led(&mut self, c: LedCommand) -> Result<(), ServiceError> {
        if let Some(e) = self.controls_error {
            return Err(ServiceError::new(e));
        }
        self.leds.push(c);
        Ok(())
    }
    fn pwm(&mut self, p: u8) -> Result<(), ServiceError> {
        if let Some(e) = self.controls_error {
            return Err(ServiceError::new(e));
        }
        self.pwms.push(p);
        Ok(())
    }
    fn health(&mut self) -> Result<HealthSnapshot, ServiceError> {
        let mut snapshot = h();
        snapshot.live_tasks = self.task_ids.len() as u32;
        Ok(snapshot)
    }
    fn uart(&mut self) -> Result<UartSnapshot, ServiceError> {
        Ok(u())
    }
    fn queued(&mut self) -> Result<u32, ServiceError> {
        Ok(self.input.len() as u32)
    }
    fn tasks(&mut self, ids: &mut [u32; 8]) -> Result<usize, ServiceError> {
        if self.task_ids.len() <= ids.len() {
            ids[..self.task_ids.len()].copy_from_slice(&self.task_ids);
        }
        Ok(self.task_ids.len())
    }
    fn task(&mut self, p: u32) -> Result<TaskInfo, ServiceError> {
        Ok(t(p))
    }
}
impl command_worker::SenderIo for Io {
    fn sender(&mut self, r: Request<'_>, packet: &mut [u8; 200]) -> Result<Response, ServiceError> {
        self.calls.push("sender");
        if let Some(e) = self.before_commit.take() {
            return Err(ServiceError::new(e));
        }
        let mut input = [0; 192];
        let (op, n) = r.encode(&mut input).unwrap();
        let mut output = [0; 192];
        let n = cnc_rpc::dispatch(
            &mut self.sender,
            op,
            &input[..n],
            0,
            &mut self.wire,
            &mut output,
        );
        packet.fill(0xCC);
        packet[..n].copy_from_slice(&output[..n]);
        if let Some(e) = self.after_commit.take() {
            return Err(ServiceError::new(e));
        }
        if self.bad_reply {
            return Ok(Response::Snapshot(cnc_rpc::Snapshot {
                sender: self.sender.engine().snapshot(),
                runtime_online: true,
                transport: cnc_state::SenderTransport::Bridge,
                link_ready: true,
            }));
        }
        Response::decode(&packet[..n]).map_err(|_| ServiceError::new(ServiceErrorCode::Protocol))
    }
}
fn state() -> CommandPrivate {
    CommandPrivate {
        incoming: [0; 200],
        line: [0; 192],
        output: [0; 512],
        request_sequence: 0,
        #[cfg(feature = "mpu-lse-prepared")]
        timing_window: timing_window_witness::Session::default(),
    }
}
#[test]
fn basic_protocol_and_controls_preserve_exact_wire_text() {
    let mut s = state();
    let mut io = Io::new();
    for c in [
        "PING",
        "ECHO hello",
        "LED ON",
        "LED OFF",
        "LED TOGGLE",
        "PWM 50",
        "PWM 101",
        "LED BAD",
        "CNC BAD",
        "BOGUS",
    ] {
        io.command(&mut s, c);
    }
    assert_eq!(
        io.text(),
        "PONG\r\nhello\r\nOK\r\nOK\r\nOK\r\nOK\r\nERR pwm\r\nERR led\r\nERR cnc\r\nERR unknown\r\n"
    );
    assert_eq!(
        io.leds,
        [LedCommand::On, LedCommand::Off, LedCommand::Toggle]
    );
    assert_eq!(io.pwms, [50]);
    assert!(io.calls.is_empty());
}
#[test]
fn real_sender_codec_dispatch_and_bridge_fallback_use_private_line_copy() {
    let mut s = state();
    let mut io = Io::new();
    for c in [
        "CNC LINK BRIDGE",
        "CNC LOAD BEGIN",
        "CNC LOAD LINE G1 X1",
        "CNC LOAD END",
        "CNC START NORESET",
        "ok",
        "<Idle>",
        "CNC LINK STAT",
        "CNC STAT",
    ] {
        io.command(&mut s, c);
    }
    assert_eq!(io.sender.job.job_lines, 1);
    assert!(io.text().contains("CNC link=bridge\r\nCNC state="));
    assert!(io.text().contains("loading=0 runtime=online"));
    assert_eq!(io.wire.controls.len(), 0);
}
#[test]
fn output_backpressure_retries_only_the_record_not_side_effectful_request() {
    let mut s = state();
    let mut io = Io::new();
    io.backpressure = 3;
    io.command(&mut s, "CNC LOAD BEGIN");
    assert_eq!(io.calls, ["sender"]);
    assert!(io.sender.job.loading);
    assert_eq!(io.text(), "OK\r\n");
    assert_eq!(io.sleeps, [1, 1, 1]);
    assert!(io.heartbeats >= 8);
}
#[test]
fn post_commit_unknown_is_reported_once_and_never_resubmits() {
    let mut s = state();
    let mut io = Io::new();
    io.after_commit = Some(ServiceErrorCode::OutcomeUnknown);
    io.command(&mut s, "CNC LOAD BEGIN");
    assert!(io.sender.job.loading);
    assert_eq!(io.calls, ["sender"]);
    assert_eq!(io.text(), "ERR outcome_unknown\r\n");
    io.command(&mut s, "CNC LINK STAT");
    assert_eq!(io.calls.len(), 2);
}
#[test]
fn pre_submit_timeout_has_no_business_effect_and_no_blind_retry() {
    let mut s = state();
    let mut io = Io::new();
    io.before_commit = Some(ServiceErrorCode::TimeoutNotSubmitted);
    io.command(&mut s, "CNC LOAD BEGIN");
    assert!(!io.sender.job.loading);
    assert_eq!(io.calls.len(), 1);
    assert_eq!(io.text(), "ERR timeout_not_submitted\r\n");
}
#[test]
fn stat_serializes_two_services_and_preserves_full_report_fields() {
    let mut s = state();
    let mut io = Io::new();
    io.command(&mut s, "STAT");
    assert_eq!(io.calls, ["rx", "sender"]);
    assert_eq!(io.records.len(), 4);
    assert_eq!(
        std::str::from_utf8(&io.records[0]).unwrap(),
        "STAT uptime=1000ms reset=power_on wd=true feeds=7 live=2 hb=1 stale=0 stack_warn=0 rx=10 tx=11 rxov=0 txov=0 rxerr=0 txerr=2 txrec=3 rx_pending=4 tx_pending=5 line_drop=2 cmd_drop=3 queue=0\r\n"
    );
    assert!(io.text().contains("loading=false runtime=online"));
    assert!(io.text().contains("TASK pid=1 state=Running prio=1/1 runtime=12 stack_used=20/100w stack_free_low=80w hb=true age=2 timeout=1000 stale=false warn=false\r\n"));
}
#[test]
fn missing_rx_snapshot_is_unknown_not_zero_and_next_service_still_runs() {
    let mut s = state();
    let mut io = Io::new();
    io.rx_error = Some(ServiceErrorCode::OutcomeUnknown);
    io.command(&mut s, "STAT");
    assert_eq!(io.calls, ["rx", "sender"]);
    assert!(io.text().contains("line_drop=unknown cmd_drop=unknown"));
}
#[test]
fn continuous_commands_have_bounded_batch_and_real_sleep() {
    let mut s = state();
    let mut io = Io::new();
    for _ in 0..20 {
        io.input.push_back(b"PING".to_vec());
    }
    command_worker::cycle(&mut s, &mut io).unwrap();
    assert_eq!(io.input.len(), 12);
    assert_eq!(io.records.len(), 8);
    assert_eq!(io.sleeps, [1]);
    assert_eq!(
        io.blocks,
        [true, false, false, false, false, false, false, false]
    );
}
#[test]
fn device_unavailable_is_distinct_from_authorization_failure() {
    let mut s = state();
    let mut io = Io::new();
    io.controls_error = Some(ServiceErrorCode::DeviceUnavailable);
    io.command(&mut s, "LED ON");
    io.command(&mut s, "PWM 2");
    assert_eq!(io.text(), "ERR led_unavailable\r\nERR pwm_unavailable\r\n");
    io.controls_error = Some(ServiceErrorCode::Denied);
    s.line[..6].copy_from_slice(b"LED ON");
    assert_eq!(
        command_worker::handle(&mut s, &mut io, 6),
        Err(ServiceError::new(ServiceErrorCode::Denied))
    );
    assert_eq!(io.records.len(), 2);
}
#[test]
fn malformed_sender_response_is_not_a_false_success() {
    let mut s = state();
    let mut io = Io::new();
    io.bad_reply = true;
    s.line[..14].copy_from_slice(b"CNC LOAD BEGIN");
    assert_eq!(
        command_worker::handle(&mut s, &mut io, 14),
        Err(ServiceError::new(ServiceErrorCode::Protocol))
    );
    assert!(io.records.is_empty());
}
#[test]
fn formatters_reject_short_buffers_and_fit_maximum_counters_without_truncation() {
    let mut h = h();
    h.uptime_ticks = u32::MAX;
    h.watchdog_feeds = u32::MAX;
    h.uart_rx_bytes = u32::MAX;
    h.uart_tx_bytes = u32::MAX;
    h.uart_rx_overflows = u32::MAX;
    h.uart_tx_overflows = u32::MAX;
    h.uart_rx_errors = u32::MAX;
    h.live_tasks = 8;
    h.registered_heartbeats = 8;
    h.stale_tasks = 8;
    h.stack_warning_tasks = 8;
    h.reset_reason = 7;
    let mut u = u();
    u.tx_errors = u32::MAX;
    u.tx_recovers = u32::MAX;
    u.rx_pending = u32::MAX;
    u.tx_pending = u32::MAX;
    let mut out = [0xAA; 512];
    let n = command_output::stat(&mut out, &h, &u, None, u32::MAX)
        .unwrap()
        .len();
    assert!(n < 512);
    assert!(out[n..].iter().all(|&v| v == 0xAA));
    assert!(
        command_output::stat(
            &mut out,
            &h,
            &u,
            Some(rx_stats::Snapshot {
                line_drops: u32::MAX,
                command_drops: u32::MAX
            }),
            8
        )
        .unwrap()
        .len()
            < 512
    );
    for size in 0..n {
        let mut b = vec![0; size];
        assert!(command_output::stat(&mut b, &h, &u, None, u32::MAX).is_err());
    }
    let mut t = t(1);
    t.runtime_ticks = u32::MAX;
    t.heartbeat_age_ticks = u32::MAX;
    t.heartbeat_timeout_ticks = u32::MAX;
    assert!(command_output::task(&mut out, &t).unwrap().len() < 512);
}

// Deliberately implements only the common transport, not SenderIo.
struct ReferenceIo(Io);
impl command_worker::Io for ReferenceIo {
    #[cfg(feature = "mpu-lse-prepared")]
    fn timing_window(&mut self) -> Result<timing_window_witness::Snapshot, ServiceError> {
        command_worker::Io::timing_window(&mut self.0)
    }
    fn heartbeat(&mut self) -> Result<(), ServiceError> {
        command_worker::Io::heartbeat(&mut self.0)
    }
    fn sleep(&mut self, ms: u32) -> Result<(), ServiceError> {
        command_worker::Io::sleep(&mut self.0, ms)
    }
    fn receive(
        &mut self,
        packet: &mut [u8; 200],
        block: bool,
    ) -> Result<Option<usize>, ServiceError> {
        command_worker::Io::receive(&mut self.0, packet, block)
    }
    fn output(&mut self, bytes: &[u8]) -> Result<(), ServiceError> {
        command_worker::Io::output(&mut self.0, bytes)
    }
    fn rx(&mut self) -> Result<rx_stats::Snapshot, ServiceError> {
        command_worker::Io::rx(&mut self.0)
    }
    fn led(&mut self, cmd: LedCommand) -> Result<(), ServiceError> {
        command_worker::Io::led(&mut self.0, cmd)
    }
    fn pwm(&mut self, p: u8) -> Result<(), ServiceError> {
        command_worker::Io::pwm(&mut self.0, p)
    }
    fn health(&mut self) -> Result<HealthSnapshot, ServiceError> {
        command_worker::Io::health(&mut self.0)
    }
    fn uart(&mut self) -> Result<UartSnapshot, ServiceError> {
        command_worker::Io::uart(&mut self.0)
    }
    fn queued(&mut self) -> Result<u32, ServiceError> {
        command_worker::Io::queued(&mut self.0)
    }
    fn tasks(&mut self, ids: &mut [u32; 8]) -> Result<usize, ServiceError> {
        command_worker::Io::tasks(&mut self.0, ids)
    }
    fn task(&mut self, pid: u32) -> Result<TaskInfo, ServiceError> {
        command_worker::Io::task(&mut self.0, pid)
    }
}
impl ReferenceIo {
    fn command(&mut self, s: &mut CommandPrivate, text: &str) -> Result<(), ServiceError> {
        s.line[..text.len()].copy_from_slice(text.as_bytes());
        command_worker::reference_handle(s, self, text.len())
    }
}

#[test]
fn reference_basic_commands_keep_wire_text_and_controls_without_sender_trait() {
    let mut io = ReferenceIo(Io::new());
    let mut s = state();
    for text in [
        "PING",
        "ECHO hello",
        "LED ON",
        "LED OFF",
        "LED TOGGLE",
        "PWM 0",
        "PWM 100",
        "PWM 101",
        "LED BAD",
        "",
        " \t ",
    ] {
        io.command(&mut s, text).unwrap();
    }
    assert_eq!(
        io.0.text(),
        "PONG\r\nhello\r\nOK\r\nOK\r\nOK\r\nOK\r\nOK\r\nERR pwm\r\nERR led\r\n"
    );
    assert_eq!(
        io.0.leds,
        [LedCommand::On, LedCommand::Off, LedCommand::Toggle]
    );
    assert_eq!(io.0.pwms, [0, 100]);
    assert!(io.0.calls.is_empty());
}

#[test]
fn reference_cnc_word_is_unsupported_and_grbl_or_similar_prefixes_are_unknown() {
    let mut io = ReferenceIo(Io::new());
    let mut s = state();
    for text in [
        "CNC",
        "cnc",
        "CnC STAT",
        "CNC LOAD BEGIN",
        "CNC LOAD LINE G1 X1",
        "CNC LOAD END",
        "CNC START NORESET",
        "CNC PAUSE",
        "CNC RESUME",
        "CNC ABORT",
        "CNC LINK BRIDGE",
        "CNC RX ok",
        "CNC BAD",
        " \tCnC\tSTAT ",
        "\u{2003}CNC\u{a0}STAT",
    ] {
        let before = io.0.records.len();
        io.command(&mut s, text).unwrap();
        assert_eq!(
            io.0.records[before..],
            [b"ERR unsupported\r\n".to_vec()],
            "{text:?}"
        );
    }
    for text in [
        "CNCX",
        "SCNC",
        "CN",
        "ok",
        "OK",
        "error:7",
        "<Idle>",
        "[MSG:x]",
        "[VER:a]",
        "[OPT:V,15,128]",
        "Grbl 1.1h",
    ] {
        let before = io.0.records.len();
        io.command(&mut s, text).unwrap();
        assert_eq!(
            io.0.records[before..],
            [b"ERR unknown\r\n".to_vec()],
            "{text:?}"
        );
    }
    assert!(io.0.calls.is_empty());
    assert!(!io.0.sender.job.loading);
    assert_eq!(io.0.sender.job.job_lines, 0);
    assert!(io.0.wire.lines.is_empty());
    assert!(io.0.wire.controls.is_empty());
}

#[test]
fn reference_stat_uses_only_rx_and_the_actual_task_list_without_cnc_lines() {
    let mut io = ReferenceIo(Io::new());
    io.0.task_ids = vec![0, 2, 3, 5, 7];
    io.0.before_commit = Some(ServiceErrorCode::Denied);
    let mut s = state();
    io.command(&mut s, "STAT").unwrap();
    assert_eq!(io.0.calls, ["rx"]);
    assert_eq!(io.0.records.len(), 6);
    assert!(
        io.0.text()
            .starts_with("STAT uptime=1000ms reset=power_on wd=true feeds=7 live=5 ")
    );
    for (record, pid) in io.0.records[1..].iter().zip([0, 2, 3, 5, 7]) {
        assert!(
            std::str::from_utf8(record)
                .unwrap()
                .starts_with(&format!("TASK pid={pid} "))
        );
    }
    assert!(!io.0.text().contains("CNC"));
    assert!(!io.0.text().contains("loading="));
    assert_eq!(io.0.before_commit, Some(ServiceErrorCode::Denied));
}

#[test]
fn reference_stat_preserves_unknown_rx_and_rejects_oversized_task_list() {
    let mut io = ReferenceIo(Io::new());
    let mut s = state();
    for e in [
        ServiceErrorCode::OutcomeUnknown,
        ServiceErrorCode::TimeoutNotSubmitted,
    ] {
        io.0.rx_error = Some(e);
        io.command(&mut s, "STAT").unwrap();
    }
    assert_eq!(io.0.calls, ["rx", "rx"]);
    assert_eq!(
        io.0.text()
            .matches("line_drop=unknown cmd_drop=unknown")
            .count(),
        2
    );
    io.0.rx_error = Some(ServiceErrorCode::Denied);
    let n = io.0.records.len();
    assert_eq!(
        io.command(&mut s, "STAT"),
        Err(ServiceError::new(ServiceErrorCode::Denied))
    );
    assert_eq!(io.0.records.len(), n);
    io.0.rx_error = None;
    io.0.task_ids = (0..9).collect();
    assert_eq!(
        io.command(&mut s, "STAT"),
        Err(ServiceError::new(ServiceErrorCode::Protocol))
    );
    assert_eq!(io.0.records.len(), n + 1);
    io.command(&mut s, "PING").unwrap();
    assert!(io.0.text().ends_with("PONG\r\n"));
}

#[test]
fn reference_backpressure_retries_records_not_controls_or_rx_queries() {
    let mut io = ReferenceIo(Io::new());
    let mut s = state();
    io.0.backpressure = 3;
    io.command(&mut s, "LED ON").unwrap();
    assert_eq!(io.0.leds, [LedCommand::On]);
    assert_eq!(io.0.records, [b"OK\r\n".to_vec()]);
    io.0.backpressure = 2;
    io.command(&mut s, "STAT").unwrap();
    assert_eq!(io.0.calls, ["rx"]);
    assert_eq!(io.0.records.len(), 4);
    assert_eq!(io.0.sleeps, [1, 1, 1, 1, 1]);
    assert!(io.0.heartbeats >= 10);
}

#[test]
fn reference_cycle_keeps_eight_command_batch_private_copy_and_sleep() {
    let mut io = ReferenceIo(Io::new());
    let mut s = state();
    io.0.input.push_back(b"LED ON".to_vec());
    io.0.input.push_back(b"CNC START".to_vec());
    for _ in 0..18 {
        io.0.input.push_back(b"PING".to_vec());
    }
    command_worker::reference_cycle(&mut s, &mut io).unwrap();
    assert_eq!(io.0.input.len(), 12);
    assert_eq!(io.0.records.len(), 8);
    assert_eq!(io.0.leds, [LedCommand::On]);
    assert_eq!(io.0.records[1], b"ERR unsupported\r\n");
    assert_eq!(io.0.sleeps, [1]);
    assert_eq!(
        io.0.blocks,
        [true, false, false, false, false, false, false, false]
    );
    assert!(io.0.calls.is_empty());
    assert!(!io.0.sender.job.loading);
}

#[test]
fn reference_full_length_echo_and_bad_private_input_do_not_truncate_or_call_services() {
    let mut io = ReferenceIo(Io::new());
    let mut s = state();
    let text = format!("ECHO {}", "x".repeat(187));
    assert_eq!(text.len(), 192);
    io.0.input.push_back(text.into_bytes());
    io.0.input.push_back(b"PING".to_vec());
    command_worker::reference_cycle(&mut s, &mut io).unwrap();
    assert_eq!(
        io.0.records,
        [
            format!("{}\r\n", "x".repeat(187)).into_bytes(),
            b"PONG\r\n".to_vec()
        ]
    );
    let heartbeats = io.0.heartbeats;
    for len in [193, usize::MAX] {
        assert_eq!(
            command_worker::reference_handle(&mut s, &mut io, len),
            Err(ServiceError::new(ServiceErrorCode::Protocol))
        );
    }
    s.line[0] = 0xFF;
    assert_eq!(
        command_worker::reference_handle(&mut s, &mut io, 1),
        Err(ServiceError::new(ServiceErrorCode::Protocol))
    );
    assert_eq!(io.0.records.len(), 2);
    assert_eq!(io.0.heartbeats, heartbeats);
    assert!(io.0.calls.is_empty());
}

#[cfg(feature = "mpu-lse-prepared")]
fn witness_command(s: &mut CommandPrivate, io: &mut Io, text: &str) {
    s.line[..text.len()].copy_from_slice(text.as_bytes());
    command_worker::reference_handle(s, io, text.len()).unwrap();
}

#[cfg(feature = "mpu-lse-prepared")]
#[test]
fn serial_witness_uses_real_dispatch_and_private_session() {
    use timing_window_witness::{CAPTURE, FROZEN, Snapshot};
    let mut s = state();
    let mut io = Io::new();
    io.timing = Some(Snapshot { phase: CAPTURE, invalid: false, clock_ok: true,
        now: 1000, deadline: 120_000_100 });
    witness_command(&mut s, &mut io, "TIMING START 00000001000000020000000300000004");
    assert_eq!(io.text(), "TIMING v=2 action=START nonce=00000001000000020000000300000004 stage=1 phase=2 invalid=0 clock=1 now_lo=1000 now_hi=0 deadline_lo=120000100 deadline_hi=0\r\n");
    io.timing.as_mut().unwrap().now = 80_000_000;
    witness_command(&mut s, &mut io, "TIMING END 00000001000000020000000300000004");
    assert!(io.text().contains("stage=2 phase=2 invalid=0 clock=1 now_lo=80000000 now_hi=0 deadline_lo=120000100 deadline_hi=0\r\n"));
    let v = io.timing.as_mut().unwrap();
    v.now = 120_001_000; v.deadline = 120_000_200; v.phase = FROZEN;
    witness_command(&mut s, &mut io, "TIMING FROZEN 00000001000000020000000300000004");
    assert!(io.text().contains("stage=3 phase=4 invalid=0 clock=1 now_lo=120001000 now_hi=0 deadline_lo=120000200 deadline_hi=0\r\n"));
    assert_eq!(io.calls, ["timing_window"; 3]);
    assert!(io.records.iter().all(|r| r.len() <= 512));
    let mut reset = state();
    witness_command(&mut reset, &mut io, "TIMING FROZEN 00000001000000020000000300000004");
    assert_eq!(io.records.last().unwrap(), b"ERR timing_session\r\n");
}

#[cfg(feature = "mpu-lse-prepared")]
#[test]
fn serial_witness_failures_do_not_change_session_or_call_sender() {
    let mut s = state();
    let mut io = Io::new();
    witness_command(&mut s, &mut io, "TIMING START bad");
    assert!(io.calls.is_empty());
    witness_command(&mut s, &mut io, "TIMING START 00000001000000020000000300000004");
    assert_eq!(io.text(), "ERR timing_syntax\r\nERR timing_service\r\n");
    assert_eq!(s.timing_window, timing_window_witness::Session::default());
    witness_command(&mut s, &mut io, "PING");
    assert_eq!(io.records.last().unwrap(), b"PONG\r\n");
}

#[cfg(feature = "mpu-lse-prepared")]
#[test]
fn serial_witness_preserves_high_clock_words_and_retries_only_output() {
    use timing_window_witness::{CAPTURE, Snapshot, SPAN};
    let mut s = state();
    let mut io = Io::new();
    let now = u64::MAX - SPAN;
    io.timing = Some(Snapshot { phase: CAPTURE, invalid: false, clock_ok: true,
        now, deadline: u64::MAX });
    io.backpressure = 2;
    witness_command(&mut s, &mut io, "TIMING START ffffffffffffffffffffffffffffffff");
    assert_eq!(io.calls, ["timing_window"]);
    assert_eq!(io.sleeps, [1, 1]);
    assert_eq!(io.records.len(), 1);
    assert!(io.records[0].len() <= 512);
    assert!(io.text().ends_with(&format!("now_lo={} now_hi={} deadline_lo=4294967295 deadline_hi=4294967295\r\n",
        now as u32, (now >> 32) as u32)));
}

#[cfg(not(feature = "mpu-lse-prepared"))]
#[test]
fn ordinary_reference_has_no_timing_command() {
    let mut s = state();
    let mut io = Io::new();
    let text = "TIMING START 00000001000000020000000300000004";
    s.line[..text.len()].copy_from_slice(text.as_bytes());
    command_worker::reference_handle(&mut s, &mut io, text.len()).unwrap();
    assert_eq!(io.text(), "ERR unknown\r\n");
    assert!(io.calls.is_empty());
}
