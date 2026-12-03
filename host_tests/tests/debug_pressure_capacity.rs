#![allow(dead_code)]

#[path = "../../src/ipc/rx_stream.rs"]
mod rx_stream;
#[path = "../../src/ipc/rx_spsc.rs"]
mod rx_spsc;
#[path = "../../src/app_protocol.rs"]
mod app_protocol;
#[path = "../../src/app_state.rs"]
mod app_state;
#[path = "../../src/task/domain.rs"]
mod domain;
#[path = "../../src/task/service_policy.rs"]
mod service_policy;
#[path = "../../src/task/wait.rs"]
mod wait;
#[path = "../../src/task/syscall_abi.rs"]
mod syscall_abi;
mod kernel {
    pub use crate::syscall_abi::{Error as ServiceError, ErrorCode as ServiceErrorCode};
}
#[path = "../../src/rx_worker.rs"]
mod rx_worker;

use rx_spsc::RxSpsc;
use rx_stream::Read;

#[test]
fn lossless_512_byte_burst_is_not_guaranteed_by_256_byte_ring() {
    let queue = RxSpsc::<256>::new();
    let payload: Vec<u8> = b"?\n".iter().copied().cycle().take(512).collect();
    let accepted = payload.iter().filter(|&&b| queue.push_sample(b, false)).count();
    assert_eq!(accepted, 256);
    assert_eq!(queue.len(), 256);
    let mut out = [0u8; 512];
    assert_eq!(queue.read(&mut out), Read::Bytes(256));
    assert_eq!(&out[..256], &payload[..256]);
    assert_eq!(queue.read(&mut out), Read::Gap);
    assert_eq!(queue.read(&mut out), Read::Bytes(0));
}

#[test]
fn streaming_512_bytes_can_be_lossless_when_a_consumer_service_bound_is_supplied() {
    let queue = RxSpsc::<256>::new();
    let payload: Vec<u8> = b"?\n".iter().copied().cycle().take(512).collect();
    let mut received = Vec::new();
    for chunk in payload.chunks(64) {
        for &byte in chunk {
            assert!(queue.push_sample(byte, false));
        }
        let mut out = [0u8; 64];
        assert_eq!(queue.read(&mut out), Read::Bytes(64));
        received.extend_from_slice(&out);
    }
    assert_eq!(received, payload);
    assert_eq!(queue.len(), 0);
}

#[test]
fn one_capacity_fits_without_proving_any_command_queue_or_tx_backpressure_claim() {
    let queue = RxSpsc::<256>::new();
    for byte in b"?\n".iter().copied().cycle().take(256) {
        assert!(queue.push_sample(byte, false));
    }
    assert_eq!(queue.len(), 256);
}

struct WorkerIo {
    input: RxSpsc<256>,
    commands: Vec<Vec<u8>>,
    capacity: usize,
    logs: usize,
}

impl WorkerIo {
    fn new(capacity: usize) -> Self {
        Self { input: RxSpsc::new(), commands: Vec::new(), capacity, logs: 0 }
    }

    fn feed(&self, bytes: &[u8]) -> usize {
        bytes.iter().filter(|&&byte| self.input.push_sample(byte, false)).count()
    }
}

impl rx_worker::Io for WorkerIo {
    fn heartbeat(&mut self) -> Result<(), kernel::ServiceError> { Ok(()) }
    fn sleep(&mut self, _: u32) -> Result<(), kernel::ServiceError> { Ok(()) }
    fn read(&mut self, bytes: &mut [u8; rx_worker::CHUNK_BYTES]) -> Result<usize, kernel::ServiceError> {
        match self.input.read(bytes) {
            Read::Bytes(n) => Ok(n),
            Read::Gap => Err(kernel::ServiceError::new(kernel::ServiceErrorCode::RxDiscontinuity)),
        }
    }
    fn command(&mut self, bytes: &[u8]) -> Result<bool, kernel::ServiceError> {
        if self.commands.len() == self.capacity { return Ok(false); }
        self.commands.push(bytes.to_vec());
        Ok(true)
    }
    fn line_drop(&mut self) -> Result<(), kernel::ServiceError> {
        self.logs += 1;
        Ok(())
    }
    fn stats(&mut self, _: &app_state::RxPrivate) -> Result<(), kernel::ServiceError> { Ok(()) }
}

fn state() -> app_state::RxPrivate {
    app_state::RxPrivate {
        assembler: app_protocol::LineAssembler::new(),
        input: [0; app_state::RX_INPUT_BYTES],
        rx_gap_events: 0,
        line_drops: 0,
        command_drops: 0,
    }
}

#[test]
fn production_worker_reports_ring_overflow_and_recovers_without_replaying_a_tail() {
    let mut io = WorkerIo::new(usize::MAX);
    let mut state = state();
    let payload = b"?\n".repeat(256);
    assert_eq!(io.feed(&payload), 256);
    // No consumer service during arrival is a counterexample, not an MCU timing model.
    for _ in 0..5 { rx_worker::cycle(&mut state, &mut io).unwrap(); }
    assert_eq!(io.commands, vec![b"?".to_vec(); 128]);
    assert_eq!((state.rx_gap_events, state.line_drops, state.command_drops, io.logs), (1, 1, 0, 1));
    assert_eq!(io.feed(b"discard-until-lf\nPING\n"), 22);
    rx_worker::cycle(&mut state, &mut io).unwrap();
    rx_worker::cycle(&mut state, &mut io).unwrap();
    assert_eq!(io.commands.len(), 129);
    assert_eq!(io.commands.last().unwrap(), b"PING");
    assert_eq!((state.rx_gap_events, state.line_drops, io.logs), (1, 1, 1));
}

#[test]
fn fitting_rx_capacity_does_not_guarantee_lossless_command_queue_admission() {
    let mut io = WorkerIo::new(8);
    let mut state = state();
    assert_eq!(io.feed(&b"?\n".repeat(128)), 256);
    for _ in 0..5 { rx_worker::cycle(&mut state, &mut io).unwrap(); }
    assert_eq!(io.commands, vec![b"?".to_vec(); 8]);
    assert_eq!((state.rx_gap_events, state.line_drops, state.command_drops, io.logs), (0, 0, 120, 0));
}

#[test]
fn damaged_byte_also_reports_line_drop_without_any_ring_overflow() {
    let mut io = WorkerIo::new(8);
    let mut state = state();
    assert_eq!(io.feed(b"ECHO partial"), 12);
    rx_worker::cycle(&mut state, &mut io).unwrap();
    assert!(io.input.push_sample(b'X', true));
    assert_eq!(io.feed(b"tail\nPING\n"), 10);
    for _ in 0..3 { rx_worker::cycle(&mut state, &mut io).unwrap(); }
    assert_eq!(io.commands, [b"PING".to_vec()]);
    assert_eq!((state.rx_gap_events, state.line_drops, state.command_drops, io.logs), (1, 1, 0, 1));
}

#[test]
fn eight_stat_commands_fit_even_without_any_concurrent_ring_or_command_consumer() {
    let mut io = WorkerIo::new(8);
    let mut state = state();
    let payload = b"STAT\n".repeat(8);
    assert_eq!(payload.len(), 40);
    assert_eq!(io.feed(&payload), 40);
    rx_worker::cycle(&mut state, &mut io).unwrap();
    assert_eq!(io.commands, vec![b"STAT".to_vec(); 8]);
    assert_eq!(io.input.len(), 0);
    assert_eq!((state.rx_gap_events, state.line_drops, state.command_drops, io.logs), (0, 0, 0, 0));
    // This proves admission from empty buffers, not response deadlines or TX saturation.
}
