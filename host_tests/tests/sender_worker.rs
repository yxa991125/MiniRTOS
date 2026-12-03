#![allow(dead_code)]
#[path = "../../src/app_protocol.rs"]
mod app_protocol;
#[path = "../../src/cnc_engine.rs"]
mod cnc_engine;
#[path = "../../src/cnc_gcode.rs"]
mod cnc_gcode;
#[path = "../../src/cnc_rpc.rs"]
mod cnc_rpc;
#[path = "../../src/cnc_state.rs"]
mod cnc_state;
#[path = "../../src/task/domain.rs"]
mod domain;
#[path = "../../src/task/service_policy.rs"]
mod service_policy;
#[path = "../../src/task/syscall_abi.rs"]
mod syscall_abi;
#[path = "../../src/task/wait.rs"]
mod wait;
mod kernel {
    pub use crate::syscall_abi::{Error as ServiceError, ErrorCode as ServiceErrorCode};
}
#[path = "../../src/sender_worker.rs"]
mod sender_worker;
use cnc_engine::{SendError, SenderIo};
use cnc_rpc::{Rejection, Request, Response};
use cnc_state::{SenderCommandError, SenderPrivate, SenderState, SenderTransport};
use kernel::{ServiceError, ServiceErrorCode as E};
use sender_worker::{Incoming, Io, PACKET_BYTES};
use std::collections::VecDeque;

struct TestIo {
    requests: VecDeque<(u32, u32, Vec<u8>)>,
    replies: Vec<(u32, Response)>,
    stale: Vec<u32>,
    rx: VecDeque<u8>,
    output: Vec<(SenderTransport, u32, Vec<u8>, bool)>,
    error: Option<SendError>,
    fatal: Option<ServiceError>,
    now: u32,
    serial: u32,
    heartbeats: u32,
    sleeps: Vec<u32>,
    read_limit: usize,
    denied: bool,
    oversized: bool,
}
impl TestIo {
    fn new() -> Self {
        Self {
            requests: VecDeque::new(),
            replies: vec![],
            stale: vec![],
            rx: VecDeque::new(),
            output: vec![],
            error: None,
            fatal: None,
            now: 0,
            serial: 0,
            heartbeats: 0,
            sleeps: vec![],
            read_limit: 64,
            denied: false,
            oversized: false,
        }
    }
    fn push(&mut self, request: Request<'_>) -> u32 {
        let mut bytes = [0; 192];
        let (op, n) = request.encode(&mut bytes).unwrap();
        self.serial += 1;
        self.requests
            .push_back((self.serial, op, bytes[..n].to_vec()));
        self.serial
    }
    fn feed(&mut self, bytes: &[u8]) {
        self.rx.extend(bytes);
    }
    fn work(&mut self, state: &mut SenderPrivate) -> sender_worker::Step {
        sender_worker::cycle(state, self).unwrap()
    }
}
impl SenderIo for TestIo {
    fn ready(&self, _: SenderTransport) -> bool {
        true
    }
    fn line(&mut self, t: SenderTransport, s: u32, b: &[u8]) -> Result<(), SendError> {
        if let Some(e) = self.error {
            return Err(e);
        }
        self.output.push((t, s, b.to_vec(), false));
        Ok(())
    }
    fn realtime(&mut self, t: SenderTransport, s: u32, b: u8) -> Result<(), SendError> {
        if let Some(e) = self.error {
            return Err(e);
        }
        self.output.push((t, s, vec![b], true));
        Ok(())
    }
}
impl Io for TestIo {
    fn heartbeat(&mut self) -> Result<(), ServiceError> {
        if self.denied {
            return Err(ServiceError::new(E::Denied));
        }
        self.heartbeats += 1;
        Ok(())
    }
    fn now(&mut self) -> Result<u32, ServiceError> {
        Ok(self.now)
    }
    fn sleep(&mut self, ms: u32) -> Result<(), ServiceError> {
        self.sleeps.push(ms);
        self.now = self.now.wrapping_add(ms);
        Ok(())
    }
    fn refresh(&mut self) -> Result<(), ServiceError> {
        Ok(())
    }
    fn accept(&mut self, p: &mut [u8; PACKET_BYTES]) -> Result<Option<Incoming>, ServiceError> {
        let Some((id, opcode, b)) = self.requests.pop_front() else {
            return Ok(None);
        };
        p[12..12 + b.len()].copy_from_slice(&b);
        Ok(Some(Incoming {
            id,
            opcode,
            len: if self.oversized { 193 } else { b.len() },
        }))
    }
    fn reply(&mut self, id: u32, b: &[u8]) -> Result<bool, ServiceError> {
        if self.stale.contains(&id) {
            return Ok(false);
        }
        self.replies.push((id, Response::decode(b).unwrap()));
        Ok(true)
    }
    fn read(&mut self, b: &mut [u8; 64]) -> Result<usize, ServiceError> {
        let n = b.len().min(self.rx.len()).min(self.read_limit);
        for v in &mut b[..n] {
            *v = self.rx.pop_front().unwrap();
        }
        Ok(n)
    }
    fn check(&mut self) -> Result<(), ServiceError> {
        self.fatal.take().map_or(Ok(()), Err)
    }
}
fn state() -> SenderPrivate {
    let mut s = SenderPrivate::new();
    s.runtime_online = true;
    s
}
fn load(io: &mut TestIo) {
    io.push(Request::BeginLoad);
    io.push(Request::LoadLine("G1 X1"));
    io.push(Request::EndLoad);
}

#[test]
fn continuous_requests_are_bounded_and_sleep_even_with_work() {
    let mut s = state();
    let mut io = TestIo::new();
    for _ in 0..11 {
        io.push(Request::Snapshot);
    }
    assert_eq!(io.work(&mut s).requests, 4);
    assert_eq!(io.requests.len(), 7);
    assert_eq!(io.sleeps, [10]);
    assert_eq!(io.heartbeats, 6);
    assert_eq!(io.work(&mut s).requests, 4);
    assert_eq!(io.work(&mut s).requests, 3);
    assert_eq!(io.work(&mut s).requests, 0);
    assert_eq!(io.sleeps, [10; 4]);
}
#[test]
fn abandoned_reply_does_not_reexecute_business_or_block_streaming() {
    let mut s = state();
    let mut io = TestIo::new();
    load(&mut io);
    io.stale.push(1);
    io.push(Request::StartNoReset);
    let step = io.work(&mut s);
    assert_eq!((step.requests, step.abandoned), (4, 1));
    assert_eq!(s.job.job_lines, 1);
    assert_eq!(s.core.next_send_line, 1);
    assert_eq!(io.output.len(), 1);
    io.feed(b"ok\n<Idle|MPos:0,0,0>\n");
    io.work(&mut s);
    assert_eq!(s.core.state(), SenderState::Completed);
    assert_eq!(s.core.acked_lines, 1);
}
#[test]
fn bridge_backpressure_does_not_advance_sequence_or_inflight() {
    let mut s = state();
    s.transport_code = 1;
    let mut io = TestIo::new();
    load(&mut io);
    io.push(Request::StartNoReset);
    io.error = Some(SendError::WouldBlock);
    io.work(&mut s);
    assert_eq!(
        (
            s.bridge_sequence,
            s.core.next_send_line,
            s.core.inflight_len
        ),
        (0, 0, 0)
    );
    assert_eq!(s.core.state(), SenderState::Streaming);
    io.error = None;
    io.work(&mut s);
    assert_eq!(
        (
            s.bridge_sequence,
            s.core.next_send_line,
            s.core.inflight_len
        ),
        (1, 1, 1)
    );
    assert_eq!(
        io.output[0],
        (SenderTransport::Bridge, 1, b"G1 X1".to_vec(), false)
    );
    io.push(Request::InjectResponse("ok"));
    io.push(Request::InjectResponse("<Idle>"));
    io.work(&mut s);
    assert_eq!(s.core.state(), SenderState::Completed);
    assert_eq!(io.output.len(), 1);
}
#[test]
fn cnc_input_is_bounded_to_two_64_byte_batches_and_recovers_overlong_line() {
    let mut s = state();
    let mut io = TestIo::new();
    io.feed(&[b'x'; 150]);
    io.feed(b"\nok\n");
    assert_eq!(io.work(&mut s).rx_bytes, 128);
    assert!(!io.rx.is_empty());
    io.work(&mut s);
    assert!(io.rx.is_empty());
    assert_eq!(s.core.last_response_len, 2);
    assert_eq!(&s.core.last_response[..2], b"ok");
}
#[test]
fn partial_banner_continues_across_cycles_and_abort_banner_never_restarts() {
    let mut s = state();
    let mut io = TestIo::new();
    load(&mut io);
    io.push(Request::Start);
    io.work(&mut s);
    assert_eq!(s.core.state(), SenderState::AwaitBanner);
    io.feed(b"Grbl ");
    io.work(&mut s);
    assert_eq!(s.core.state(), SenderState::AwaitBanner);
    io.feed(b"1.1h\n");
    io.work(&mut s);
    assert_eq!(s.core.next_send_line, 1);
    io.push(Request::Abort);
    io.push(Request::InjectResponse("<Hold>"));
    io.push(Request::InjectResponse("<Hold>"));
    io.work(&mut s);
    assert!(s.core.abort_reset_sent);
    let count = io.output.len();
    io.feed(b"Grbl 1.1h\n");
    io.work(&mut s);
    assert_eq!(s.core.state(), SenderState::Idle);
    assert_eq!(s.job.job_lines, 1);
    assert_eq!(io.output.len(), count);
}
#[test]
fn control_backpressure_replies_rejected_without_changing_state() {
    let mut s = state();
    let mut io = TestIo::new();
    load(&mut io);
    io.push(Request::StartNoReset);
    io.work(&mut s);
    io.error = Some(SendError::WouldBlock);
    let id = io.push(Request::Pause);
    io.work(&mut s);
    assert_eq!(s.core.state(), SenderState::Streaming);
    assert_eq!(
        io.replies.last(),
        Some(&(
            id,
            Response::Rejected(Rejection::Command(SenderCommandError::OutputBackpressure))
        ))
    );
}
#[test]
fn banner_timeout_uses_wrapping_clock_while_idle_loop_sleeps() {
    let mut s = state();
    let mut io = TestIo::new();
    io.now = u32::MAX - 1000;
    load(&mut io);
    io.push(Request::Start);
    io.work(&mut s);
    let began = s.core.state_since_ms;
    io.now = began.wrapping_add(1999);
    io.work(&mut s);
    assert_eq!(s.core.state(), SenderState::AwaitBanner);
    io.now = began.wrapping_add(2000);
    io.work(&mut s);
    assert_eq!(s.core.state(), SenderState::Faulted);
    assert_eq!(s.core.last_error_code, 9001);
}
#[test]
fn permission_or_latched_output_errors_fail_stop_instead_of_success() {
    let mut s = state();
    let mut io = TestIo::new();
    io.denied = true;
    load(&mut io);
    assert_eq!(
        sender_worker::cycle(&mut s, &mut io),
        Err(ServiceError::new(E::Denied))
    );
    assert_eq!(io.requests.len(), 3);
    assert!(io.output.is_empty());
    io.denied = false;
    io.fatal = Some(ServiceError::new(E::Denied));
    assert_eq!(
        sender_worker::cycle(&mut s, &mut io),
        Err(ServiceError::new(E::Denied))
    );
    assert!(io.replies.is_empty());
}
#[test]
fn invalid_envelope_is_rejected_before_business_dispatch() {
    let mut s = state();
    let mut io = TestIo::new();
    io.oversized = true;
    io.push(Request::BeginLoad);
    assert_eq!(
        sender_worker::cycle(&mut s, &mut io),
        Err(ServiceError::new(E::Protocol))
    );
    assert!(!s.job.loading);
    assert!(io.replies.is_empty());
}
#[test]
fn unavailable_stream_faults_without_committing_a_line() {
    let mut s = state();
    let mut io = TestIo::new();
    load(&mut io);
    io.push(Request::StartNoReset);
    io.error = Some(SendError::Unavailable);
    io.work(&mut s);
    assert_eq!(s.core.state(), SenderState::Faulted);
    assert_eq!(s.core.next_send_line, 0);
    assert_eq!(s.core.inflight_len, 0);
    assert!(io.output.is_empty());
}
