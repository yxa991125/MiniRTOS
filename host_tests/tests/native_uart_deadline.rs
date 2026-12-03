#[path = "../../src/task/domain.rs"]
mod domain;
#[path = "../../tests/fixtures/uart_deadline_probe/src/output.rs"]
mod output;
#[path = "../../tests/fixtures/uart_deadline_probe/src/contract.rs"]
mod plan;
#[path = "../../src/task/service_policy.rs"]
mod service_policy;
#[path = "../../src/task/stack_sample.rs"]
mod stack_sample;
#[path = "../../src/task/syscall_abi.rs"]
mod syscall_abi;
#[path = "../../src/task/wait.rs"]
mod wait;

#[test]
fn cached_diagnostics_have_no_watermark_until_boot_priming_completes() {
    const SENTINEL: u32 = 0xA5A5_A5A5;
    struct Stack(Vec<u32>);
    impl stack_sample::ReadWords for Stack {
        fn len(&self) -> usize {
            self.0.len()
        }
        fn word(&mut self, index: usize) -> u32 {
            self.0[index]
        }
    }
    for words in [128, 512, 1016] {
        for free in [0, words - 20, words] {
            let mut storage = Stack(vec![SENTINEL; words]);
            storage.0[free..].fill(0);
            let mut sample = stack_sample::Sample::new();
            assert_eq!(sample.free(), None);
            // This is the bounded stepping contract used by boot-only priming.
            let limit = words.div_ceil(stack_sample::WORDS_PER_STEP) + 1;
            let mut complete = false;
            for _ in 0..limit {
                let status = sample.step(&mut storage, SENTINEL, 0).unwrap();
                assert!(status.words_read <= stack_sample::WORDS_PER_STEP as u32);
                if status.complete() {
                    complete = true;
                    break;
                }
            }
            assert!(complete);
            assert_eq!(sample.free(), Some(free));
        }
    }
}

#[test]
fn native_fixture_primes_before_scheduling_and_keeps_the_blocked_state_assertion() {
    let source = include_str!("../../tests/fixtures/uart_deadline_probe/src/main.rs");
    let prime = source.find("scheduler::prime_stack_samples();").unwrap();
    let trace = source.find("scheduler::set_trace_hook(Some(trace));").unwrap();
    let start = source.find("kernel::start_prepared(").unwrap();
    assert!(prime < trace && trace < start);
    assert_eq!(source.matches("scheduler::prime_stack_samples();").count(), 1);
    assert!(source.contains("scheduler::task_diagnostics_cached(1).unwrap().state"));
    assert!(source.contains("task::tcb::TaskState::Blocked"));
}

#[derive(Default)]
struct Capture {
    bytes: Vec<u8>,
    calls: usize,
    fail_at: Option<usize>,
}
impl output::Sink for Capture {
    fn write(&mut self, bytes: &[u8]) -> bool {
        self.calls += 1;
        if self.fail_at == Some(self.calls) {
            return false;
        }
        self.bytes.extend_from_slice(bytes);
        true
    }
}

#[test]
fn native_records_preserve_exact_wire_bytes_without_formatter_callbacks() {
    for variant in 1..=12 {
        let c = plan::decode(variant).unwrap();
        let mut capture = Capture::default();
        let input = if c.tx() { 0 } else { plan::INPUT as u32 };
        assert!(output::armed(
            &mut capture,
            variant,
            plan::operation(c),
            input
        ));
        let values = [
            variant,
            c.status(),
            c.value(),
            100,
            120,
            c.event(120),
            if c.success() { 119 } else { 120 },
            125,
            plan::expected_wire(c),
            u32::from(!c.tx()),
        ];
        assert!(output::result(&mut capture, &values));
        assert_eq!(
            String::from_utf8(capture.bytes).unwrap(),
            format!(
                "UART_DEADLINE_ARMED variant={variant} operation={} rx_input={input} watchdog=false\r\n\
             UART_DEADLINE_RESULT variant={variant} status={} value={} registered=100 deadline=120 event={} delivered={} selected=125 tx_bytes={} rx_bytes={} valid=true\r\n",
                plan::operation(c),
                c.status(),
                c.value(),
                c.event(120),
                values[6],
                values[8],
                values[9]
            )
        );
    }
    let mut capture = Capture::default();
    assert!(output::result(&mut capture, &[u32::MAX; 10]));
    assert_eq!(
        String::from_utf8(capture.bytes).unwrap(),
        "UART_DEADLINE_RESULT variant=4294967295 status=4294967295 value=4294967295 registered=4294967295 deadline=4294967295 event=4294967295 delivered=4294967295 selected=4294967295 tx_bytes=4294967295 rx_bytes=4294967295 valid=true\r\n"
    );
    let mut capture = Capture::default();
    assert!(output::failure(&mut capture, 0));
    assert_eq!(capture.bytes, b"UART_DEADLINE_FAIL line=0\r\n");
}

#[test]
fn native_record_failure_stops_without_further_sink_calls() {
    for operation in 0..3 {
        let write = |sink: &mut Capture| match operation {
            0 => output::armed(sink, 1, 13, 211),
            1 => output::result(sink, &[u32::MAX; 10]),
            _ => output::failure(sink, u32::MAX),
        };
        let mut complete = Capture::default();
        assert!(write(&mut complete));
        for call in 1..=complete.calls {
            let mut failing = Capture {
                fail_at: Some(call),
                ..Capture::default()
            };
            assert!(!write(&mut failing));
            assert_eq!(failing.calls, call);
            assert!(complete.bytes.starts_with(&failing.bytes));
        }
    }
}

#[test]
fn physical_uart_cases_share_cpu_deadline_contract_not_a_second_wait_algorithm() {
    assert_eq!(plan::CASES.len(), plan::shared::COUNT);
    assert_eq!((plan::WAIT_TICKS, plan::WORDS, plan::INPUT), (20, 64, 0xD3));
    for (index, name) in plan::CASES.iter().enumerate() {
        let c = plan::named(name).unwrap();
        assert_eq!(c.0, index);
        assert_eq!(plan::decode(index as u32 + 1).unwrap().0, index);
        let operation = match c.kind() {
            plan::Kind::Read => syscall_abi::Operation::UartRead,
            plan::Kind::Write => syscall_abi::Operation::UartWrite,
            plan::Kind::RxReady => syscall_abi::Operation::UartWaitRx,
            plan::Kind::TxReady => syscall_abi::Operation::UartWaitTx,
        };
        assert_eq!(plan::operation(c), operation as u32);
        let status = if c.success() {
            0
        } else if c.kind() == plan::Kind::Write {
            syscall_abi::ErrorCode::TimeoutNotSubmitted as u32
        } else {
            syscall_abi::ErrorCode::TimedOut as u32
        };
        assert_eq!(c.status(), status);
        assert_eq!(c.event(0), c.edge() as u32);
        assert_eq!(c.event(u32::MAX), u32::MAX.wrapping_add(c.edge() as u32));
        assert_eq!(
            plan::expected_wire(c),
            if c.tx() {
                1024 + u32::from(c.kind() == plan::Kind::Write && c.success()) * 4
            } else {
                0
            }
        );
    }
    for variant in [0, 13, u32::MAX] {
        assert!(plan::decode(variant).is_none());
    }
    for name in ["read", "read-before ", "uart-wrap 0", "read-before\0", ""] {
        assert!(plan::named(name).is_none());
    }
}
