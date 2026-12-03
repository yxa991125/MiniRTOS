#![allow(dead_code)]
#[path = "../../src/output.rs"]
mod output;
use core::fmt::{self, Write};
use output::*;
use std::collections::VecDeque;

#[test]
fn formatting_includes_terminator_in_the_limit_and_never_exposes_a_failed_prefix() {
    let mut buffer = [0; 600];
    assert_eq!(
        line(&mut buffer, format_args!("{}", "a".repeat(510)))
            .unwrap()
            .len(),
        512
    );
    assert_eq!(
        line(&mut buffer, format_args!("{}", "a".repeat(511))),
        Err(RecordError::Format)
    );
    let mut record = Record::new(&mut buffer[..5]);
    record.write_str("hello").unwrap();
    assert!(record.write_str("!").is_err());
    assert_eq!(record.bytes(), Err(RecordError::Format));
    record.clear();
    record.write_str("ok").unwrap();
    assert_eq!(record.bytes(), Ok(b"ok".as_slice()));
}

#[test]
fn ignored_display_errors_poison_the_whole_record() {
    struct Bad;
    impl fmt::Display for Bad {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("partial")?;
            Err(fmt::Error)
        }
    }
    let mut bytes = [0; 512];
    let mut record = Record::new(&mut bytes);
    let _ = write!(record, "{}", Bad);
    assert_eq!(record.bytes(), Err(RecordError::Format));
}

#[test]
fn empty_small_and_multibyte_records_are_bounded_by_bytes() {
    assert_eq!(line(&mut [], format_args!("")), Err(RecordError::Format));
    assert_eq!(line(&mut [0; 2], format_args!("")), Ok(b"\r\n".as_slice()));
    let mut bytes = [0; 512];
    assert_eq!(
        line(&mut bytes, format_args!("{}", "\u{00e9}".repeat(255)))
            .unwrap()
            .len(),
        512
    );
    assert_eq!(
        line(&mut bytes, format_args!("{}", "\u{00e9}".repeat(256))),
        Err(RecordError::Format)
    );
}

#[test]
fn bridge_wire_text_keeps_sequence_hex_and_lf_without_line_injection() {
    let mut bytes = [0; 512];
    assert_eq!(
        bridge_line(&mut bytes, u32::MAX, b"G1 X10").unwrap(),
        b"CNCOUT LINE 4294967295 G1 X10\n"
    );
    assert_eq!(
        bridge_realtime(&mut bytes, 7, 0x8a).unwrap(),
        b"CNCOUT RT 7 8A\n"
    );
    for bad in [b"a\nb".as_slice(), b"a\rb", &[0xff]] {
        assert_eq!(
            bridge_line(&mut bytes, 1, bad),
            Err(RecordError::InvalidText)
        );
    }
}

#[derive(Default)]
struct Io {
    reliable: VecDeque<Vec<u8>>,
    diagnostic: VecDeque<Vec<u8>>,
    sent: Vec<Vec<u8>>,
    received: usize,
    blocked: bool,
    unavailable: bool,
}
impl TxTransport for Io {
    fn receive(
        &mut self,
        stream: Stream,
        out: &mut [u8; RECORD_BYTES],
    ) -> Result<usize, PortError> {
        let queue = match stream {
            Stream::Reliable => &mut self.reliable,
            Stream::Diagnostic => &mut self.diagnostic,
        };
        let bytes = queue.pop_front().ok_or(PortError::WouldBlock)?;
        out[..bytes.len()].copy_from_slice(&bytes);
        self.received += 1;
        Ok(bytes.len())
    }
    fn submit(&mut self, bytes: &[u8]) -> Result<(), PortError> {
        if self.unavailable {
            return Err(PortError::Unavailable);
        }
        if self.blocked {
            return Err(PortError::WouldBlock);
        }
        self.sent.push(bytes.to_vec());
        Ok(())
    }
}

#[test]
fn tx_backpressure_keeps_one_private_record_without_prefetch_or_duplicates() {
    let mut tx = TxState::new();
    let mut bytes = [0; 512];
    let mut io = Io {
        blocked: true,
        ..Io::default()
    };
    io.reliable.extend([vec![0x55; 512], b"next".to_vec()]);
    for _ in 0..20 {
        assert_eq!(tx.step(&mut bytes, &mut io), Ok(Progress::Pending));
    }
    assert!(tx.pending());
    assert_eq!(io.received, 1);
    io.blocked = false;
    assert_eq!(
        tx.step(&mut bytes, &mut io),
        Ok(Progress::Committed(Stream::Reliable))
    );
    assert_eq!(
        tx.step(&mut bytes, &mut io),
        Ok(Progress::Committed(Stream::Reliable))
    );
    assert_eq!(io.sent, [vec![0x55; 512], b"next".to_vec()]);
    assert_eq!(tx.step(&mut bytes, &mut io), Ok(Progress::Idle));
}

#[test]
fn tx_serves_diagnostic_after_eight_reliable_commits_not_after_retries() {
    let mut tx = TxState::new();
    let mut bytes = [0; 512];
    let mut io = Io::default();
    io.reliable.extend((0..17).map(|i| vec![i]));
    io.diagnostic.extend([b"d1".to_vec(), b"d2".to_vec()]);
    let mut streams = Vec::new();
    for _ in 0..19 {
        let Ok(Progress::Committed(stream)) = tx.step(&mut bytes, &mut io) else {
            panic!()
        };
        streams.push(stream);
    }
    assert_eq!(streams[8], Stream::Diagnostic);
    assert_eq!(streams[17], Stream::Diagnostic);
    assert_eq!(
        streams.iter().filter(|&&s| s == Stream::Reliable).count(),
        17
    );
}

#[test]
fn tx_can_drain_either_stream_alone_and_detect_new_diagnostics_after_the_budget() {
    let mut tx = TxState::new();
    let mut bytes = [0; 512];
    let mut io = Io::default();
    io.reliable.extend((0..20).map(|_| vec![1]));
    for _ in 0..20 {
        assert_eq!(
            tx.step(&mut bytes, &mut io),
            Ok(Progress::Committed(Stream::Reliable))
        );
    }
    io.diagnostic.push_back(vec![2]);
    assert_eq!(
        tx.step(&mut bytes, &mut io),
        Ok(Progress::Committed(Stream::Diagnostic))
    );
    io.diagnostic.push_back(vec![3]);
    assert_eq!(
        tx.step(&mut bytes, &mut io),
        Ok(Progress::Committed(Stream::Diagnostic))
    );
}

#[test]
fn zero_length_record_is_not_idle_and_unavailable_keeps_the_pending_copy() {
    let mut tx = TxState::new();
    let mut bytes = [0; 512];
    let mut io = Io {
        unavailable: true,
        ..Io::default()
    };
    io.reliable.push_back(vec![]);
    assert_eq!(tx.step(&mut bytes, &mut io), Err(PortError::Unavailable));
    assert!(tx.pending());
    io.unavailable = false;
    assert_eq!(
        tx.step(&mut bytes, &mut io),
        Ok(Progress::Committed(Stream::Reliable))
    );
    assert_eq!(io.received, 1);
    assert_eq!(io.sent, [Vec::<u8>::new()]);
}
