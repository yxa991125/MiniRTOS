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

use cnc_engine::{SendError, SenderIo};
use cnc_rpc::{Rejection, Request, Response};
use cnc_state::{
    LoadLineOutcome, SenderCommandError as Error, SenderPrivate, SenderState, SenderTransport,
};

#[derive(Debug)]
struct Output {
    sequence: u32,
    transport: SenderTransport,
    bytes: Vec<u8>,
    realtime: bool,
}
struct Io {
    ready: bool,
    failure: Option<SendError>,
    output: Vec<Output>,
}
impl Io {
    fn new() -> Self {
        Self {
            ready: true,
            failure: None,
            output: Vec::new(),
        }
    }
}
impl SenderIo for Io {
    fn ready(&self, _: SenderTransport) -> bool {
        self.ready
    }
    fn line(&mut self, t: SenderTransport, s: u32, line: &[u8]) -> Result<(), SendError> {
        if let Some(error) = self.failure {
            return Err(error);
        }
        self.output.push(Output {
            sequence: s,
            transport: t,
            bytes: line.to_vec(),
            realtime: false,
        });
        Ok(())
    }
    fn realtime(&mut self, t: SenderTransport, s: u32, b: u8) -> Result<(), SendError> {
        if let Some(error) = self.failure {
            return Err(error);
        }
        self.output.push(Output {
            sequence: s,
            transport: t,
            bytes: vec![b],
            realtime: true,
        });
        Ok(())
    }
}
fn call(s: &mut SenderPrivate, io: &mut Io, request: Request<'_>, now: u32) -> Response {
    let mut input = [0; 192];
    let (op, len) = request.encode(&mut input).unwrap();
    let mut output = [0xCC; 192];
    let n = cnc_rpc::dispatch(s, op, &input[..len], now, io, &mut output);
    assert!(output[n..].iter().all(|b| *b == 0));
    Response::decode(&output[..n]).unwrap()
}
fn unit(s: &mut SenderPrivate, io: &mut Io, r: Request<'_>, now: u32) {
    assert_eq!(call(s, io, r, now), Response::Unit);
}
fn loaded(lines: &[&str]) -> (SenderPrivate, Io) {
    let mut s = SenderPrivate::new();
    s.runtime_online = true;
    let mut io = Io::new();
    unit(
        &mut s,
        &mut io,
        Request::SetTransport(SenderTransport::Bridge),
        0,
    );
    unit(&mut s, &mut io, Request::BeginLoad, 0);
    for line in lines {
        assert_eq!(
            call(&mut s, &mut io, Request::LoadLine(line), 0),
            Response::Load(LoadLineOutcome::Stored)
        );
    }
    unit(&mut s, &mut io, Request::EndLoad, 0);
    (s, io)
}
fn rejected(error: Error) -> Response {
    Response::Rejected(Rejection::Command(error))
}

#[test]
fn actual_command_parser_maps_all_sender_operations_to_checked_wire() {
    for text in [
        "CNC CLEAR",
        "CNC LOAD BEGIN",
        "CNC LOAD LINE g1 x2 ; comment",
        "CNC LOAD END",
        "CNC START",
        "CNC START NORESET",
        "CNC PAUSE",
        "CNC RESUME",
        "CNC ABORT",
        "CNC STAT",
        "CNC LINK UART",
        "CNC LINK BRIDGE",
        "CNC LINK STAT",
        "CNC RX ok",
    ] {
        let app_protocol::ParsedCommand::Cnc(command) = app_protocol::parse_command(text).unwrap()
        else {
            panic!()
        };
        let request = Request::from_command(command);
        let mut bytes = [0; 192];
        let (op, len) = request.encode(&mut bytes).unwrap();
        assert_eq!(Request::decode(op, &bytes[..len]), Ok(request));
    }
}
#[test]
fn invalid_request_fields_never_change_business_state_or_touch_io() {
    let (mut s, mut io) = loaded(&["G1 X1"]);
    let before = s.engine().snapshot();
    for (op, bytes) in [
        (0, &b""[..]),
        (99, &b""[..]),
        (1, &b"extra"[..]),
        (10, &b""[..]),
        (10, &b"\x02"[..]),
        (10, &b"\x01\x00"[..]),
        (3, &b"\xFF"[..]),
    ] {
        let mut out = [0; 192];
        let n = cnc_rpc::dispatch(&mut s, op, bytes, 1, &mut io, &mut out);
        assert_eq!(
            Response::decode(&out[..n]),
            Ok(Response::Rejected(Rejection::InvalidRequest))
        );
        assert_eq!(s.engine().snapshot(), before);
        assert!(io.output.is_empty());
    }
    assert!(Request::decode(3, &[b'X'; 193]).is_err());
}
#[test]
fn raw_192_byte_load_preserves_preprocessing_and_rejects_193_without_truncation() {
    let mut s = SenderPrivate::new();
    let mut io = Io::new();
    unit(&mut s, &mut io, Request::BeginLoad, 0);
    let raw = format!("g1 x2 ;{}", "x".repeat(185));
    assert_eq!(raw.len(), 192);
    assert_eq!(
        call(&mut s, &mut io, Request::LoadLine(&raw), 0),
        Response::Load(LoadLineOutcome::Stored)
    );
    let mut line = [0; 120];
    assert_eq!(s.job.copy_line(0, &mut line), Some(5));
    assert_eq!(&line[..5], b"G1 X2");
    assert!(
        Request::LoadLine(&format!("{}x", raw))
            .encode(&mut [0; 192])
            .is_err()
    );
    assert_eq!(
        call(&mut s, &mut io, Request::LoadLine(&"X".repeat(121)), 0),
        rejected(Error::LineTooLong)
    );
    assert_eq!(s.job.job_lines, 1);
}
#[test]
fn loading_errors_and_ignored_comments_keep_legacy_precedence() {
    let mut s = SenderPrivate::new();
    let mut io = Io::new();
    assert_eq!(
        call(&mut s, &mut io, Request::LoadLine("; comment"), 0),
        Response::Load(LoadLineOutcome::Ignored)
    );
    assert_eq!(
        call(&mut s, &mut io, Request::LoadLine("G1 X1"), 0),
        rejected(Error::NotLoading)
    );
    assert_eq!(
        call(&mut s, &mut io, Request::EndLoad, 0),
        rejected(Error::NotLoading)
    );
    unit(&mut s, &mut io, Request::BeginLoad, 0);
    unit(&mut s, &mut io, Request::EndLoad, 0);
    assert!(!s.job.loading && !s.core.loading);
}
#[test]
fn start_checks_online_ready_loading_and_job_before_any_output() {
    let mut s = SenderPrivate::new();
    let mut io = Io::new();
    assert_eq!(
        call(&mut s, &mut io, Request::Start, 0),
        rejected(Error::SenderOffline)
    );
    s.runtime_online = true;
    io.ready = false;
    assert_eq!(
        call(&mut s, &mut io, Request::Start, 0),
        rejected(Error::UartUnavailable)
    );
    io.ready = true;
    assert_eq!(
        call(&mut s, &mut io, Request::Start, 0),
        rejected(Error::NoJob)
    );
    unit(&mut s, &mut io, Request::BeginLoad, 0);
    assert_eq!(
        call(&mut s, &mut io, Request::Start, 0),
        rejected(Error::Busy)
    );
    assert!(io.output.is_empty());
}
#[test]
fn bridge_load_reset_banner_stream_ack_and_idle_use_real_engine() {
    let (mut s, mut io) = loaded(&["g1 x1", "g1 x2"]);
    unit(&mut s, &mut io, Request::Start, 1);
    assert_eq!(s.core.state(), SenderState::AwaitBanner);
    assert_eq!(io.output[0].bytes, [0x18]);
    assert!(!s.engine().stream_lines(1, &mut io));
    unit(&mut s, &mut io, Request::InjectResponse("Grbl 1.1h"), 2);
    assert!(s.engine().stream_lines(2, &mut io));
    assert_eq!(s.core.next_send_line, 2);
    assert_eq!(
        io.output.iter().map(|o| o.sequence).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert_eq!(io.output[1].bytes, b"G1 X1");
    assert!(io.output[0].realtime && !io.output[1].realtime);
    unit(&mut s, &mut io, Request::InjectResponse("<Run>"), 2);
    unit(&mut s, &mut io, Request::InjectResponse("ok"), 3);
    unit(&mut s, &mut io, Request::InjectResponse("ok"), 4);
    assert_eq!(s.core.acked_lines, 2);
    assert_eq!(s.core.state(), SenderState::Streaming);
    unit(
        &mut s,
        &mut io,
        Request::InjectResponse("<Idle|MPos:0,0,0>"),
        5,
    );
    assert_eq!(s.core.state(), SenderState::Completed);
    assert_eq!(s.core.inflight_len, 0);
}
#[test]
fn duplicate_start_and_busy_job_mutations_do_not_reset_progress() {
    let (mut s, mut io) = loaded(&["G1 X1"]);
    unit(&mut s, &mut io, Request::StartNoReset, 1);
    s.engine().stream_lines(2, &mut io);
    let before = s.engine().snapshot();
    for request in [
        Request::Start,
        Request::StartNoReset,
        Request::Clear,
        Request::BeginLoad,
    ] {
        assert_eq!(call(&mut s, &mut io, request, 3), rejected(Error::Busy));
    }
    assert_eq!(s.engine().snapshot(), before);
    assert_eq!(io.output.len(), 1);
}
#[test]
fn pause_resume_backpressure_has_no_state_or_sequence_side_effect() {
    let (mut s, mut io) = loaded(&["G1 X1"]);
    unit(&mut s, &mut io, Request::StartNoReset, 0);
    io.failure = Some(SendError::WouldBlock);
    assert_eq!(
        call(&mut s, &mut io, Request::Pause, 1),
        rejected(Error::OutputBackpressure)
    );
    assert_eq!(s.core.state(), SenderState::Streaming);
    assert_eq!(s.bridge_sequence, 0);
    io.failure = None;
    unit(&mut s, &mut io, Request::Pause, 2);
    assert_eq!(s.core.state(), SenderState::Hold);
    assert!(!s.engine().stream_lines(3, &mut io));
    unit(&mut s, &mut io, Request::Resume, 4);
    assert_eq!(
        io.output.iter().map(|o| o.bytes[0]).collect::<Vec<_>>(),
        vec![b'!', b'~']
    );
    assert_eq!(s.bridge_sequence, 2);
}
#[test]
fn stream_backpressure_does_not_fault_or_advance_and_retries_exactly_once() {
    let (mut s, mut io) = loaded(&["G1 X1"]);
    unit(&mut s, &mut io, Request::StartNoReset, 0);
    io.failure = Some(SendError::WouldBlock);
    assert!(!s.engine().stream_lines(1, &mut io));
    assert_eq!(
        (
            s.core.next_send_line,
            s.core.inflight_len,
            s.core.error_count,
            s.bridge_sequence
        ),
        (0, 0, 0, 0)
    );
    io.failure = None;
    assert!(s.engine().stream_lines(2, &mut io));
    assert!(!s.engine().stream_lines(3, &mut io));
    assert_eq!(io.output.len(), 1);
}
#[test]
fn bridge_terminal_idle_may_complete_missing_tail_acks_but_uart_may_not() {
    for transport in [SenderTransport::Bridge, SenderTransport::CncUart] {
        let (mut s, mut io) = loaded(&["X"]);
        unit(&mut s, &mut io, Request::SetTransport(transport), 0);
        unit(&mut s, &mut io, Request::StartNoReset, 0);
        s.engine().stream_lines(1, &mut io);
        unit(&mut s, &mut io, Request::InjectResponse("<Idle>"), 2);
        assert_eq!(
            s.core.state(),
            if transport == SenderTransport::Bridge {
                SenderState::Completed
            } else {
                SenderState::Streaming
            }
        );
        if transport == SenderTransport::CncUart {
            unit(&mut s, &mut io, Request::InjectResponse("ok"), 3);
            assert_eq!(s.core.state(), SenderState::Completed);
        }
    }
}
#[test]
fn abort_reset_banner_never_restarts_remaining_job_lines() {
    let (mut s, mut io) = loaded(&["X"; 40]);
    unit(&mut s, &mut io, Request::StartNoReset, 0);
    s.engine().stream_lines(1, &mut io);
    assert!(s.core.next_send_line < 40);
    unit(&mut s, &mut io, Request::Abort, 2);
    unit(&mut s, &mut io, Request::InjectResponse("<Hold:0>"), 3);
    unit(&mut s, &mut io, Request::InjectResponse("<Hold:0>"), 4);
    assert!(s.engine().finalize_abort(4, &mut io));
    assert!(s.core.abort_reset_sent);
    unit(&mut s, &mut io, Request::InjectResponse("Grbl 1.1h"), 5);
    assert_eq!(s.core.state(), SenderState::Idle);
    assert_eq!(s.core.inflight_len, 0);
    let before = io.output.len();
    assert!(!s.engine().stream_lines(6, &mut io));
    assert_eq!(io.output.len(), before);
    assert_eq!(s.job.job_lines, 40);
}
#[test]
fn abort_before_initial_banner_returns_idle_without_a_second_reset() {
    let (mut s, mut io) = loaded(&["X"]);
    unit(&mut s, &mut io, Request::Start, 0);
    unit(&mut s, &mut io, Request::Abort, 1);
    unit(&mut s, &mut io, Request::InjectResponse("Grbl 1.1h"), 2);
    assert_eq!(s.core.state(), SenderState::Idle);
    assert_eq!(io.output.len(), 1);
}
#[test]
fn timeouts_and_abort_fallback_use_wrapping_elapsed_time() {
    let (mut s, mut io) = loaded(&["X"]);
    let start = u32::MAX - 100;
    unit(&mut s, &mut io, Request::Start, start);
    assert!(!s.engine().handle_timeouts(start.wrapping_add(1999)));
    assert!(s.engine().handle_timeouts(start.wrapping_add(2000)));
    assert_eq!(s.core.last_error_code, 9001);
    unit(&mut s, &mut io, Request::Abort, start.wrapping_add(2001));
    assert!(!s.engine().finalize_abort(start.wrapping_add(3000), &mut io));
    assert!(s.engine().finalize_abort(start.wrapping_add(3001), &mut io));
    assert!(s.engine().handle_timeouts(start.wrapping_add(5001)));
    assert_eq!(s.core.last_error_code, 9002);
}
#[test]
fn rx_overflow_invalid_utf8_and_non_ascii_prefix_never_panic_or_ack() {
    let (mut s, mut io) = loaded(&["X"]);
    unit(&mut s, &mut io, Request::StartNoReset, 0);
    s.engine().stream_lines(1, &mut io);
    for byte in [b'x'; 97].into_iter().chain([b'\n']) {
        s.engine().receive_byte(byte, 2);
    }
    assert_eq!(s.core.acked_lines, 0);
    unit(&mut s, &mut io, Request::InjectResponse("aéé"), 3);
    for byte in [0xFF, b'\n'] {
        s.engine().receive_byte(byte, 4);
    }
    assert_eq!(s.core.acked_lines, 0);
    for byte in b"ok\r\n" {
        s.engine().receive_byte(*byte, 5);
    }
    assert_eq!(s.core.acked_lines, 1);
}
#[test]
fn normalized_line_count_and_byte_pool_capacities_do_not_shrink() {
    assert_eq!(
        (cnc_gcode::MAX_JOB_LINES, cnc_gcode::JOB_ARENA_BYTES),
        (128, 8192)
    );
    let (mut s, mut io) = loaded(&[]);
    unit(&mut s, &mut io, Request::BeginLoad, 0);
    for _ in 0..128 {
        assert_eq!(
            call(&mut s, &mut io, Request::LoadLine("X"), 0),
            Response::Load(LoadLineOutcome::Stored)
        );
    }
    assert_eq!(
        call(&mut s, &mut io, Request::LoadLine("X"), 0),
        rejected(Error::JobFull)
    );
    unit(&mut s, &mut io, Request::BeginLoad, 0);
    let line = "X".repeat(120);
    for _ in 0..68 {
        assert_eq!(
            call(&mut s, &mut io, Request::LoadLine(&line), 0),
            Response::Load(LoadLineOutcome::Stored)
        );
    }
    assert_eq!(
        call(&mut s, &mut io, Request::LoadLine(&"X".repeat(32)), 0),
        Response::Load(LoadLineOutcome::Stored)
    );
    assert_eq!(s.job.arena_used, 8192);
    assert_eq!(
        call(&mut s, &mut io, Request::LoadLine("X"), 0),
        rejected(Error::JobArenaFull)
    );
    assert_eq!(s.job.arena_used, 8192);
}
#[test]
fn inflight_count_and_byte_windows_preserve_original_limits() {
    let (mut s, mut io) = loaded(&["X"; 40]);
    unit(&mut s, &mut io, Request::StartNoReset, 0);
    s.engine().stream_lines(1, &mut io);
    assert_eq!(s.core.inflight_len, 32);
    let long = "X".repeat(120);
    let (mut s, mut io) = loaded(&[&long, &long]);
    unit(&mut s, &mut io, Request::StartNoReset, 0);
    s.engine().stream_lines(1, &mut io);
    assert_eq!((s.core.inflight_len, s.core.inflight_total_bytes), (1, 121));
}
#[test]
fn coherent_snapshot_wire_clears_old_response_tail_and_rejects_corruption() {
    let (mut s, mut io) = loaded(&["X"]);
    unit(&mut s, &mut io, Request::InjectResponse(&"a".repeat(96)), 0);
    unit(&mut s, &mut io, Request::InjectResponse("ok"), 0);
    let mut out = [0xCC; 192];
    let len = cnc_rpc::dispatch(&mut s, 12, &[], 0, &mut io, &mut out);
    assert_eq!(len, 140);
    assert_eq!(&out[44..46], b"ok");
    assert!(out[46..].iter().all(|b| *b == 0));
    let Response::Snapshot(snapshot) = Response::decode(&out[..len]).unwrap() else {
        panic!()
    };
    assert!(snapshot.runtime_online && snapshot.link_ready);
    assert_eq!(snapshot.sender.job_lines, 1);
    for (index, value) in [
        (0, 2),
        (2, 99),
        (3, 1),
        (8, 8),
        (9, 10),
        (10, 2),
        (11, 2),
        (12, 2),
        (13, 2),
        (14, 97),
        (42, 1),
        (139, 1),
    ] {
        let mut bad = out;
        bad[index] = value;
        assert!(Response::decode(&bad[..len]).is_err());
    }
    for len in 0..140 {
        assert!(Response::decode(&out[..len]).is_err());
    }
}
#[test]
fn realtime_poll_backpressure_and_sequence_exhaustion_never_claim_output_commit() {
    let (mut s, mut io) = loaded(&["X"]);
    unit(&mut s, &mut io, Request::StartNoReset, 0);
    io.failure = Some(SendError::WouldBlock);
    assert!(!s.engine().poll_status(1000, &mut io));
    assert_eq!(s.core.poll_due_ms, 0);
    io.failure = None;
    assert!(s.engine().poll_status(1000, &mut io));
    assert_eq!(s.bridge_sequence, 1);
    assert!(!s.engine().poll_status(1999, &mut io));
    s.bridge_sequence = u32::MAX;
    let before = io.output.len();
    assert_eq!(
        call(&mut s, &mut io, Request::Pause, 2000),
        rejected(Error::UartUnavailable)
    );
    assert_eq!(s.core.state(), SenderState::Streaming);
    assert_eq!(io.output.len(), before);
}
