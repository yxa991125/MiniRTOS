#[path = "../../src/task/domain.rs"]
mod domain;
#[path = "../../src/task/fault.rs"]
mod fault;
#[path = "../../src/task/fault_text.rs"]
mod fault_text;
#[path = "../../src/bsp/f411_fault_uart.rs"]
mod uart;

use domain::{Domain, Region, TaskPrivilege};
use fault::{Record, Registers};

fn sample(value: u32) -> Record {
    Record::new(Registers { exception: value, cfsr: value, hfsr: value,
        mmfar: value, bfar: value, ..Default::default() }, value, 0,
        Some(value), Some([0x20010000, 32768, 0]), Some(value))
}

fn reference(record: &Record, privilege: Option<TaskPrivilege>) -> String {
    let option = |flag, value| if record.valid & flag != 0 { Some(value) } else { None };
    let r = &record.registers;
    format!("MPU_FAULT pid={:?} domain={:?} exception={} cfsr={:#x} hfsr={:#x} exc_return={:#x} address={:?} bus_address={:?} pc={:?}\r\n",
        option(fault::PID, record.pid), privilege, r.exception, r.cfsr, r.hfsr, record.exc_return,
        option(fault::ADDRESS, r.mmfar), option(fault::BUS_ADDRESS, r.bfar), option(fault::PC, record.pc))
}

#[derive(Default)]
struct Capture { bytes: Vec<u8>, calls: usize, reject: Option<usize>, largest: usize }
impl fault_text::Sink for Capture {
    fn write_bytes(&mut self, bytes: &[u8]) -> bool {
        self.calls += 1;
        self.largest = self.largest.max(bytes.len());
        if self.reject == Some(self.calls) { return false; }
        self.bytes.extend_from_slice(bytes);
        true
    }
}

#[test]
fn fixed_text_is_byte_identical_to_the_old_format_for_numeric_and_privilege_edges() {
    let values = [0, 1, 9, 10, 15, 16, 99, 100, 0x80, 0x8000, 0x10000,
        0x1234abcd, 0x80000000, 0xffffffed, 0xfffffffd, u32::MAX];
    for value in values {
        for privilege in [None, Some(TaskPrivilege::Trusted), Some(TaskPrivilege::Protected(domain::F411_DOMAINS[0]))] {
            let record = sample(value);
            let mut sink = Capture::default();
            assert!(fault_text::write_with(&mut sink, &record, privilege));
            assert_eq!(sink.bytes, reference(&record, privilege).as_bytes());
            assert!(sink.bytes.is_ascii());
            assert_eq!(sink.bytes.iter().filter(|&&b| b == b'\n').count(), 1);
            assert!(sink.bytes.ends_with(b"\r\n"));
        }
    }
}

#[test]
fn full_domain_fields_preserve_debug_shape_and_do_not_truncate_usize() {
    for value in [0, 1, 9, 10, u32::MAX as usize, usize::MAX] {
        let privilege = Some(TaskPrivilege::Protected(Domain {
            arena: Region { start: value, size: value }, stack: Region { start: value, size: value },
            permissions: u32::MAX,
        }));
        let record = sample(u32::MAX);
        let mut sink = Capture::default();
        assert!(fault_text::write_with(&mut sink, &record, privilege));
        assert_eq!(sink.bytes, reference(&record, privilege).as_bytes());
        assert!(sink.calls < 64 && sink.largest <= 32 && sink.bytes.len() <= 512);
    }
    for domain in domain::F411_DOMAINS {
        let record = sample(0);
        let privilege = Some(TaskPrivilege::Protected(domain));
        let mut sink = Capture::default();
        assert!(fault_text::write_with(&mut sink, &record, privilege));
        assert_eq!(sink.bytes, reference(&record, privilege).as_bytes());
    }
}

#[test]
fn every_validity_mask_distinguishes_unknown_from_valid_zero_and_maximum_values() {
    for value in [0, u32::MAX] {
        for valid in 0..32 {
            let mut record = sample(value);
            record.valid = valid;
            // Text uses validity, not a sentinel value or a stale register payload.
            record.registers.mmfar = value;
            record.registers.bfar = value;
            for privilege in [None, Some(TaskPrivilege::Trusted)] {
                let mut sink = Capture::default();
                assert!(fault_text::write_with(&mut sink, &record, privilege));
                assert_eq!(sink.bytes, reference(&record, privilege).as_bytes());
            }
        }
    }
}

#[test]
fn every_fragment_failure_stops_immediately_without_retry_or_reordering() {
    let record = sample(u32::MAX);
    for privilege in [None, Some(TaskPrivilege::Trusted), Some(TaskPrivilege::Protected(domain::F411_DOMAINS[0]))] {
        let mut full = Capture::default();
        assert!(fault_text::write_with(&mut full, &record, privilege));
        for reject in 1..=full.calls {
            let mut sink = Capture { reject: Some(reject), ..Default::default() };
            assert!(!fault_text::write_with(&mut sink, &record, privilege));
            assert_eq!(sink.calls, reject);
            assert!(full.bytes.starts_with(&sink.bytes));
            assert!(sink.bytes.len() < full.bytes.len());
        }
    }
}

struct Port { enabled: bool, status: u32, reads: u32, bytes: Vec<u8> }
impl uart::Registers for Port {
    fn enabled(&mut self) -> bool { self.enabled }
    fn status(&mut self) -> u32 { self.reads += 1; self.status }
    fn write(&mut self, byte: u8) { self.bytes.push(byte); }
}
struct Bounded { port: Port, remaining: u32, calls: usize }
impl fault_text::Sink for Bounded {
    fn write_bytes(&mut self, bytes: &[u8]) -> bool {
        self.calls += 1;
        let result = uart::write_with(&mut self.port, bytes, &mut self.remaining);
        if !result { self.remaining = 0; }
        result
    }
}

#[test]
fn encoder_and_uart_share_one_budget_even_at_every_partial_transmission_boundary() {
    let record = sample(u32::MAX);
    let privilege = Some(TaskPrivilege::Protected(domain::F411_DOMAINS[0]));
    let mut full = Capture::default();
    assert!(fault_text::write_with(&mut full, &record, privilege));
    let complete_polls = full.bytes.len() + full.calls;
    for budget in 0..=complete_polls as u32 {
        let mut sink = Bounded { port: Port { enabled: true, status: 0xc0, reads: 0, bytes: vec![] },
            remaining: budget, calls: 0 };
        let result = fault_text::write_with(&mut sink, &record, privilege);
        assert_eq!(result, budget == complete_polls as u32);
        assert!(sink.port.reads <= budget);
        assert!(full.bytes.starts_with(&sink.port.bytes));
        assert_eq!(sink.remaining, 0);
    }
}

#[test]
fn disabled_txe_busy_and_tc_busy_sinks_return_without_resetting_the_poll_limit() {
    for (enabled, status, expected_reads, expected_writes) in [
        (false, 0xc0, 0, 0), (true, 0, 37, 0), (true, 0x80, 37, b"MPU_FAULT pid=".len()),
    ] {
        let mut sink = Bounded { port: Port { enabled, status, reads: 0, bytes: vec![] },
            remaining: 37, calls: 0 };
        assert!(!fault_text::write_with(&mut sink, &sample(0), None));
        assert_eq!((sink.calls, sink.remaining, sink.port.reads, sink.port.bytes.len()),
            (1, 0, expected_reads, expected_writes));
    }
}
