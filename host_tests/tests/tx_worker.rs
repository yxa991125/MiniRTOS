#![allow(dead_code)]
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
#[path = "../../src/output.rs"]
mod output;
#[path = "../../src/tx_worker.rs"]
mod tx_worker;
use output::*;
use std::collections::VecDeque;
use tx_worker::{Error, Io, Step, Worker};
struct TestIo {
    reliable: VecDeque<Vec<u8>>,
    diag: VecDeque<Vec<u8>>,
    racing: Option<Vec<u8>>,
    racing_diag: Option<Vec<u8>>,
    written: Vec<Vec<u8>>,
    blocked: bool,
    unavailable: bool,
    denied: bool,
    waits: Vec<usize>,
    idle_waits: u32,
    sleeps: Vec<u32>,
    heartbeats: u32,
}
impl TestIo {
    fn new() -> Self {
        Self {
            reliable: VecDeque::new(),
            diag: VecDeque::new(),
            racing: None,
            racing_diag: None,
            written: vec![],
            blocked: false,
            unavailable: false,
            denied: false,
            waits: vec![],
            idle_waits: 0,
            sleeps: vec![],
            heartbeats: 0,
        }
    }
}
impl TxTransport for TestIo {
    fn receive(&mut self, s: Stream, out: &mut [u8; 512]) -> Result<usize, PortError> {
        let q = if s == Stream::Reliable {
            &mut self.reliable
        } else {
            &mut self.diag
        };
        let bytes = q.pop_front().ok_or(PortError::WouldBlock)?;
        out[..bytes.len()].copy_from_slice(&bytes);
        Ok(bytes.len())
    }
    fn submit(&mut self, bytes: &[u8]) -> Result<(), PortError> {
        if self.unavailable {
            return Err(PortError::Unavailable);
        }
        if self.blocked {
            return Err(PortError::WouldBlock);
        }
        self.written.push(bytes.to_vec());
        Ok(())
    }
}
impl Io for TestIo {
    fn heartbeat(&mut self) -> Result<(), kernel::ServiceError> {
        if self.denied {
            return Err(kernel::ServiceError::new(kernel::ServiceErrorCode::Denied));
        }
        self.heartbeats += 1;
        Ok(())
    }
    fn sleep(&mut self, ms: u32) -> Result<(), kernel::ServiceError> {
        self.sleeps.push(ms);
        Ok(())
    }
    fn wait_record(&mut self, stream: Stream, out: &mut [u8; 512]) -> Result<usize, PortError> {
        self.idle_waits += 1;
        if let Some(bytes) = self.racing_diag.take() {
            self.diag.push_back(bytes);
        }
        if let Some(bytes) = self.racing.take() {
            self.reliable.push_back(bytes);
        }
        self.receive(stream, out)
    }
    fn wait_space(&mut self, bytes: usize) -> Result<(), PortError> {
        self.waits.push(bytes);
        if self.unavailable {
            Err(PortError::Unavailable)
        } else {
            Ok(())
        }
    }
}
#[test]
fn empty_worker_uses_one_finite_receive_not_repeated_busy_polling() {
    let mut w = Worker::new();
    let mut io = TestIo::new();
    let mut bytes = [0; 512];
    assert_eq!(w.cycle(&mut bytes, &mut io), Ok(Step::IdleWait));
    assert_eq!((io.idle_waits, io.heartbeats), (1, 2));
    assert!(io.sleeps.is_empty());
}
#[test]
fn idle_receive_race_stages_one_copy_and_commits_it_next_cycle() {
    let mut w = Worker::new();
    let mut io = TestIo::new();
    let mut bytes = [0; 512];
    io.racing = Some(b"PONG\r\n".to_vec());
    assert_eq!(w.cycle(&mut bytes, &mut io), Ok(Step::Staged));
    assert_eq!(w.pending_len(), Some(6));
    io.reliable.push_back(b"next".to_vec());
    assert_eq!(
        w.cycle(&mut bytes, &mut io),
        Ok(Step::Committed(Stream::Reliable))
    );
    assert_eq!(io.written, [b"PONG\r\n".to_vec()]);
    assert_eq!(io.reliable.len(), 1);
}
#[test]
fn full_uart_waits_for_exact_record_and_does_not_overwrite_or_repeat() {
    let mut w = Worker::new();
    let mut io = TestIo::new();
    let mut bytes = [0; 512];
    io.reliable.push_back(vec![0x33; 512]);
    io.reliable.push_back(b"next".to_vec());
    io.blocked = true;
    for _ in 0..3 {
        assert_eq!(w.cycle(&mut bytes, &mut io), Ok(Step::SpaceWait));
    }
    assert_eq!(io.waits, [512; 3]);
    assert_eq!(io.reliable.len(), 1);
    assert_eq!(bytes, [0x33; 512]);
    io.blocked = false;
    w.cycle(&mut bytes, &mut io).unwrap();
    w.cycle(&mut bytes, &mut io).unwrap();
    assert_eq!(io.written, [vec![0x33; 512], b"next".to_vec()]);
}
#[test]
fn unavailable_uart_backs_off_and_keeps_the_private_record() {
    let mut w = Worker::new();
    let mut io = TestIo::new();
    let mut bytes = [0; 512];
    io.unavailable = true;
    io.reliable.push_back(b"first".to_vec());
    io.diag.push_back(b"second".to_vec());
    assert_eq!(w.cycle(&mut bytes, &mut io), Ok(Step::Backoff));
    assert_eq!(w.pending_len(), Some(5));
    assert_eq!(io.sleeps, [tx_worker::WAIT_MS]);
    assert_eq!(io.diag.len(), 1);
    io.unavailable = false;
    w.cycle(&mut bytes, &mut io).unwrap();
    assert_eq!(io.written, [b"first".to_vec()]);
}
#[test]
fn four_commits_sleep_even_when_readiness_hints_never_actually_block() {
    let mut w = Worker::new();
    let mut io = TestIo::new();
    let mut bytes = [0; 512];
    for _ in 0..4 {
        io.reliable.push_back(vec![1]);
        io.blocked = true;
        w.cycle(&mut bytes, &mut io).unwrap();
        io.blocked = false;
        w.cycle(&mut bytes, &mut io).unwrap();
    }
    assert_eq!(io.waits, [1; 4]);
    assert_eq!(io.sleeps, [tx_worker::BATCH_SLEEP_MS]);
}
#[test]
fn staged_receive_and_batch_sleep_preserve_eight_to_one_record_fairness() {
    let mut w = Worker::new();
    let mut io = TestIo::new();
    let mut bytes = [0; 512];
    io.racing = Some(vec![0]);
    assert_eq!(w.cycle(&mut bytes, &mut io), Ok(Step::Staged));
    for n in 1..9 {
        io.reliable.push_back(vec![n]);
    }
    for n in 100..102 {
        io.diag.push_back(vec![n]);
    }
    for _ in 0..11 {
        assert!(matches!(
            w.cycle(&mut bytes, &mut io),
            Ok(Step::Committed(_))
        ));
    }
    assert_eq!(
        io.written.iter().map(|b| b[0]).collect::<Vec<_>>(),
        [0, 1, 2, 3, 4, 5, 6, 7, 100, 8, 101]
    );
    assert_eq!(io.sleeps, [1, 1]);
}
#[test]
fn zero_length_staged_record_is_not_an_idle_result() {
    let mut w = Worker::new();
    let mut io = TestIo::new();
    let mut bytes = [0; 512];
    io.racing = Some(vec![]);
    assert_eq!(w.cycle(&mut bytes, &mut io), Ok(Step::Staged));
    assert_eq!(w.pending_len(), Some(0));
    assert_eq!(
        w.cycle(&mut bytes, &mut io),
        Ok(Step::Committed(Stream::Reliable))
    );
    assert_eq!(io.written, [vec![]]);
}
#[test]
fn stage_rejects_overlong_or_busy_without_changing_active_metadata() {
    let mut state = TxState::new();
    assert_eq!(state.stage(Stream::Reliable, 513), Err(PortError::Protocol));
    assert_eq!(state.pending_len(), None);
    state.stage(Stream::Diagnostic, 4).unwrap();
    assert_eq!(state.stage(Stream::Reliable, 1), Err(PortError::Protocol));
    assert_eq!(state.pending_len(), Some(4));
}
#[test]
fn heartbeat_authorization_failure_has_no_transport_side_effect() {
    let mut w = Worker::new();
    let mut io = TestIo::new();
    let mut bytes = [0; 512];
    io.denied = true;
    io.reliable.push_back(vec![1]);
    assert_eq!(
        w.cycle(&mut bytes, &mut io),
        Err(Error::Service(kernel::ServiceError::new(
            kernel::ServiceErrorCode::Denied
        )))
    );
    assert_eq!(io.reliable.len(), 1);
    assert_eq!(io.idle_waits, 0);
    assert!(io.written.is_empty());
}

#[test]
fn late_diagnostic_during_idle_wait_cannot_be_overtaken_by_ninth_reliable() {
    let mut w = Worker::new();
    let mut io = TestIo::new();
    let mut bytes = [0; 512];
    for _ in 0..8 {
        io.reliable.push_back(vec![1]);
        w.cycle(&mut bytes, &mut io).unwrap();
    }
    io.racing_diag = Some(vec![100]);
    io.racing = Some(vec![9]);
    assert_eq!(w.cycle(&mut bytes, &mut io), Ok(Step::Staged));
    assert_eq!(
        w.cycle(&mut bytes, &mut io),
        Ok(Step::Committed(Stream::Diagnostic))
    );
    assert_eq!(io.written.last(), Some(&vec![100]));
    assert_eq!(
        w.cycle(&mut bytes, &mut io),
        Ok(Step::Committed(Stream::Reliable))
    );
    assert_eq!(io.written.last(), Some(&vec![9]));
}
