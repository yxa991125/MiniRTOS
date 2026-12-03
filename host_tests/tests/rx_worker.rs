#![allow(dead_code)]
#[path = "../../src/app_protocol.rs"]
mod app_protocol;
#[path = "../../src/app_state.rs"]
mod app_state;
#[path = "../../src/task/domain.rs"]
mod domain;
#[path = "../../src/rx_stats.rs"]
mod rx_stats;
#[path = "../../src/task/service_policy.rs"]
mod service_policy;
#[path = "../../src/task/syscall_abi.rs"]
mod syscall_abi;
#[path = "../../src/task/wait.rs"]
mod wait;
mod kernel {
    pub use crate::syscall_abi::{Error as ServiceError, ErrorCode as ServiceErrorCode};
}
#[path = "../../src/rx_worker.rs"]
mod rx_worker;
#[path = "../../src/ipc/rx_stream.rs"]
mod rx_stream;
use app_protocol::{BorrowedLineEvent, LineAssembler, LineAssemblerEvent};
use app_state::RxPrivate;
use kernel::{ServiceError, ServiceErrorCode as E};
struct Io {
    input: rx_stream::RxStream<4096>,
    commands: Vec<Vec<u8>>,
    capacity: usize,
    stats: usize,
    snapshots: Vec<rx_stats::Snapshot>,
    logs: usize,
    sleeps: Vec<u32>,
    heartbeats: usize,
    denied: bool,
    read_addresses: Vec<usize>,
    read_report: Option<usize>,
}
impl Io {
    fn new() -> Self {
        Self {
            input: rx_stream::RxStream::new(),
            commands: vec![],
            capacity: usize::MAX,
            stats: 0,
            snapshots: vec![],
            logs: 0,
            sleeps: vec![],
            heartbeats: 0,
            denied: false,
            read_addresses: vec![],
            read_report: None,
        }
    }
    fn feed(&mut self, b: &[u8]) {
        for &byte in b { assert!(self.input.push(byte)); }
    }
    fn run(&mut self, s: &mut RxPrivate) {
        while self.input.has_event() {
            rx_worker::cycle(s, self).unwrap();
        }
    }
}
impl rx_worker::Io for Io {
    fn heartbeat(&mut self) -> Result<(), ServiceError> {
        if self.denied {
            return Err(ServiceError::new(E::Denied));
        }
        self.heartbeats += 1;
        Ok(())
    }
    fn sleep(&mut self, ms: u32) -> Result<(), ServiceError> {
        self.sleeps.push(ms);
        Ok(())
    }
    fn read(&mut self, b: &mut [u8; 64]) -> Result<usize, ServiceError> {
        self.read_addresses.push(b.as_ptr() as usize);
        match self.input.read(b) {
            rx_stream::Read::Bytes(n) => Ok(self.read_report.take().unwrap_or(n)),
            rx_stream::Read::Gap => Err(ServiceError::new(E::RxDiscontinuity)),
        }
    }
    fn command(&mut self, b: &[u8]) -> Result<bool, ServiceError> {
        if self.commands.len() == self.capacity {
            return Ok(false);
        }
        self.commands.push(b.to_vec());
        Ok(true)
    }
    fn line_drop(&mut self) -> Result<(), ServiceError> {
        self.logs += 1;
        Ok(())
    }
    fn stats(&mut self, s: &RxPrivate) -> Result<(), ServiceError> {
        if self.stats == 0 {
            return Ok(());
        }
        self.stats -= 1;
        let bytes = rx_stats::respond(s, 1, &rx_stats::Request.encode()).encode();
        let rx_stats::Response::Snapshot(v) = rx_stats::Response::decode(&bytes).unwrap() else {
            panic!()
        };
        self.snapshots.push(v);
        Ok(())
    }
}
fn state() -> RxPrivate {
    RxPrivate {
        assembler: LineAssembler::new(),
        input: [0; app_state::RX_INPUT_BYTES],
        rx_gap_events: 0,
        line_drops: 0,
        command_drops: 0,
    }
}
#[test]
fn private_scratch_is_reused_without_replaying_short_or_empty_read_tail() {
    let mut s = state();
    let mut io = Io::new();
    let address = s.input.as_ptr() as usize;
    let mut first = [b'\n'; 64];
    first[..5].copy_from_slice(b"PING\n");
    io.feed(&first);
    rx_worker::cycle(&mut s, &mut io).unwrap();
    io.feed(b"E\n");
    rx_worker::cycle(&mut s, &mut io).unwrap();
    assert_eq!(&s.input[2..5], b"NG\n");
    rx_worker::cycle(&mut s, &mut io).unwrap();
    assert_eq!(io.read_addresses, [address; 3]);
    assert_eq!(io.commands, [b"PING".to_vec(), b"E".to_vec()]);
    assert_eq!(io.sleeps, [1, 1, rx_worker::IDLE_MS]);
    assert_eq!((s.line_drops, s.command_drops), (0, 0));
}
#[test]
fn oversized_read_report_rejects_before_private_scratch_is_parsed() {
    let mut s = state();
    s.input.fill(b'X');
    let mut io = Io::new();
    io.read_report = Some(65);
    assert_eq!(rx_worker::cycle(&mut s, &mut io), Err(ServiceError::new(E::Protocol)));
    assert!(io.commands.is_empty());
    assert_eq!(s.input, [b'X'; 64]);
    assert_eq!((s.line_drops, s.command_drops), (0, 0));
}
#[test]
fn borrowed_and_owned_parser_events_match_with_noise_overlong_and_recovery() {
    let mut a = LineAssembler::<17>::new();
    let mut b = LineAssembler::<17>::new();
    let mut seed = 0x1234abcdu32;
    for _ in 0..10000 {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let byte = match seed % 11 {
            0 => b'\n',
            1 => b'\r',
            _ => seed as u8,
        };
        let owned = match a.push_byte(byte) {
            LineAssemblerEvent::None => (0, vec![]),
            LineAssemblerEvent::Dropped => (1, vec![]),
            LineAssemblerEvent::Line(v) => (2, v.as_bytes().to_vec()),
        };
        let borrowed = match b.push_byte_borrowed(byte) {
            BorrowedLineEvent::None => (0, vec![]),
            BorrowedLineEvent::Dropped => (1, vec![]),
            BorrowedLineEvent::Line(v) => (2, v.to_vec()),
        };
        assert_eq!(owned, borrowed);
    }
}
#[test]
fn zero_capacity_parser_and_mixed_owned_borrowed_calls_keep_compatibility() {
    let mut z = LineAssembler::<0>::new();
    assert_eq!(z.push_byte_borrowed(b'x'), BorrowedLineEvent::Dropped);
    assert_eq!(z.push_byte(b'\n'), LineAssemblerEvent::None);
    let mut a = LineAssembler::<8>::new();
    a.push_byte(b'A');
    assert_eq!(a.push_byte_borrowed(b'B'), BorrowedLineEvent::None);
    let LineAssemblerEvent::Line(l) = a.push_byte(b'\n') else {
        panic!()
    };
    assert_eq!(l.as_bytes(), b"AB");
    a.push_byte(b'C');
    assert_eq!(a.push_byte_borrowed(b'\n'), BorrowedLineEvent::Line(b"C"));
}
#[test]
fn fragmented_and_concatenated_commands_are_whole_copies_not_pool_indices() {
    let mut s = state();
    let mut io = Io::new();
    io.feed(b"PI");
    io.run(&mut s);
    assert!(io.commands.is_empty());
    io.feed(b"NG\r\nECHO one\n\n\x01PING\n");
    io.run(&mut s);
    assert_eq!(
        io.commands,
        [b"PING".to_vec(), b"ECHO one".to_vec(), b"PING".to_vec()]
    );
    io.feed(b"xxxx");
    io.run(&mut s);
    assert_eq!(io.commands[0], b"PING");
}
#[test]
fn exact_192_bytes_survive_but_193_drops_once_then_next_line_recovers() {
    let mut s = state();
    let mut io = Io::new();
    io.feed(&[b'A'; 192]);
    io.feed(b"\n");
    io.feed(&[b'B'; 193]);
    io.feed(b"discard\nPING\n");
    io.run(&mut s);
    assert_eq!(io.commands, [vec![b'A'; 192], b"PING".to_vec()]);
    assert_eq!((s.line_drops, s.command_drops, io.logs), (1, 0, 1));
}
#[test]
fn queue_full_drops_whole_commands_and_counts_without_blocking_input() {
    let mut s = state();
    let mut io = Io::new();
    io.capacity = 8;
    for _ in 0..10 {
        io.feed(b"PING\n")
    }
    io.run(&mut s);
    assert_eq!(io.commands.len(), 8);
    assert_eq!(s.command_drops, 2);
    assert_eq!(s.line_drops, 0);
    assert_eq!(io.sleeps, [1]);
}
#[test]
fn pending_statistics_are_served_before_and_after_every_bounded_chunk() {
    let mut s = state();
    let mut io = Io::new();
    io.stats = 20;
    io.feed(&[b'\r'; 512]);
    rx_worker::cycle(&mut s, &mut io).unwrap();
    assert_eq!(io.snapshots.len(), 2);
    assert_eq!(io.input.len(), 448);
    assert_eq!((io.sleeps[0], io.heartbeats), (1, 2));
    io.run(&mut s);
    assert_eq!(io.snapshots.len(), 16);
    assert_eq!(io.stats, 4);
}
#[test]
fn ordered_gap_discards_partial_line_and_recovers_at_clean_lf() {
    let mut s = state();
    let mut io = Io::new();
    io.feed(b"ECHO damaged");
    io.run(&mut s);
    io.input.mark_gap();
    io.feed(b" ignored\nPING\n");
    io.run(&mut s);
    assert_eq!(io.commands, [b"PING".to_vec()]);
    assert_eq!((s.line_drops, io.logs), (1, 1));
}
#[test]
fn gap_before_first_read_with_empty_assembler_rejects_damaged_line() {
    let mut s = state();
    let mut io = Io::new();
    io.input.mark_gap();
    io.feed(b"damaged\nPING\n");
    io.run(&mut s);
    assert_eq!(io.commands, [b"PING".to_vec()]);
    assert_eq!(s.line_drops, 1);
    assert_eq!(s.rx_gap_events, 1);
}

#[test]
fn multiple_lines_and_gaps_in_one_queue_preserve_only_known_clean_lines() {
    let mut s = state();
    let mut io = Io::new();
    io.feed(b"PING\nECHO par");
    io.input.mark_gap();
    io.feed(b"tial\nECHO clean\nLED O");
    io.input.mark_gap();
    io.feed(b"N\nPING\n");
    io.run(&mut s);
    assert_eq!(io.commands, [b"PING".to_vec(), b"ECHO clean".to_vec(), b"PING".to_vec()]);
    assert_eq!((s.rx_gap_events, s.line_drops, io.logs), (2, 2, 2));
}

#[test]
fn repeated_gaps_before_a_clean_lf_drop_once_and_cannot_dispatch_a_suffix() {
    let mut s = state();
    let mut io = Io::new();
    io.feed(b"LED ");
    io.input.mark_gap();
    io.feed(b"ON");
    io.input.mark_gap();
    io.feed(b"\nPING\n");
    io.run(&mut s);
    assert_eq!(io.commands, [b"PING".to_vec()]);
    assert_eq!((s.rx_gap_events, s.line_drops, io.logs), (2, 1, 1));
}

#[test]
fn gap_with_no_following_byte_cancels_partial_state_before_a_later_line() {
    let mut s = state();
    let mut io = Io::new();
    io.feed(b"LED O");
    io.run(&mut s);
    io.input.mark_gap();
    io.run(&mut s);
    io.feed(b"N\nPING\n");
    io.run(&mut s);
    assert_eq!(io.commands, [b"PING".to_vec()]);
    assert_eq!(s.line_drops, 1);
}

#[test]
fn damaged_lf_cannot_end_discard_mode_or_authorize_its_following_suffix() {
    let mut s = state();
    let mut io = Io::new();
    io.feed(b"LED ");
    assert!(io.input.push_sample(b'\n', true));
    io.feed(b"ON\nPING\n");
    io.run(&mut s);
    assert_eq!(io.commands, [b"PING".to_vec()]);
    assert_eq!((s.rx_gap_events, s.line_drops), (1, 1));
}
#[test]
fn idle_statistics_still_progress_and_use_finite_backoff_not_forever_rx_wait() {
    let mut s = state();
    let mut io = Io::new();
    io.stats = 1;
    rx_worker::cycle(&mut s, &mut io).unwrap();
    assert_eq!(io.snapshots.len(), 1);
    assert_eq!(io.sleeps, [20]);
    assert_eq!(io.heartbeats, 2);
}
#[test]
fn repeated_gap_and_drop_saturation_remain_task_owned() {
    let mut s = state();
    let mut io = Io::new();
    s.rx_gap_events = u32::MAX;
    s.line_drops = u32::MAX;
    s.command_drops = u32::MAX;
    io.input.mark_gap();
    io.capacity = 0;
    io.feed(b"x");
    io.run(&mut s);
    io.input.mark_gap();
    io.feed(b"junk\nPING\n");
    io.stats = 2;
    io.run(&mut s);
    assert_eq!((s.line_drops, s.command_drops), (u32::MAX, u32::MAX));
    assert_eq!(io.snapshots.last().unwrap().line_drops, u32::MAX);
}
#[test]
fn missing_heartbeat_authorization_has_no_input_or_queue_side_effects() {
    let mut s = state();
    let mut io = Io::new();
    io.denied = true;
    io.feed(b"PING\n");
    assert_eq!(
        rx_worker::cycle(&mut s, &mut io),
        Err(ServiceError::new(E::Denied))
    );
    assert_eq!(io.input.len(), 5);
    assert!(io.commands.is_empty());
    assert!(io.sleeps.is_empty());
}
