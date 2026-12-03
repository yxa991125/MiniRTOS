use crate::{
    app_state::{CommandPrivate, TxPrivate},
    output::{Progress, Stream, TxState, services},
    task::{
        domain::{Domain, F411_DOMAINS},
        image::BootImage,
        protection as gate,
        service_policy::{Handle, MAX_SERVICE_OBJECTS, ObjectKind, Operation, PolicyBuilder},
        syscall_abi::ErrorCode as E,
        wait::Wait,
    },
    uart_io::{self, UartRole},
};
use core::cell::Cell;
use cortex_m::interrupt::{Mutex, free};
const REL: Handle = Handle::from_raw(0xC001_0200);
const DIAG: Handle = Handle::from_raw(0xC001_0601);
const APP: Handle = Handle::from_raw(0xC001_0302);
const CNC: Handle = Handle::from_raw(0xC001_0303);
const DONE: Handle = Handle::from_raw(0xC001_0104);
const CLOCK: Handle = Handle::from_raw(0xC001_0705);
static DRAIN: Mutex<Cell<u8>> = Mutex::new(Cell::new(0));
const CHANNELS: [gate::ChannelSpec; 2] = [
    gate::ChannelSpec {
        slot: 0,
        depth: 8,
        max_payload: 512,
    },
    gate::ChannelSpec {
        slot: 1,
        depth: 8,
        max_payload: 512,
    },
];
const UARTS: [gate::UartSpec; 2] = [
    gate::UartSpec {
        slot: 2,
        port: gate::UartPort::App,
    },
    gate::UartSpec {
        slot: 3,
        port: gate::UartPort::Cnc,
    },
];
fn policy() -> gate::ServicePolicy {
    let mut b = PolicyBuilder::<MAX_SERVICE_OBJECTS, 8>::new();
    for (slot, kind) in [
        (0, ObjectKind::MessageQueue),
        (1, ObjectKind::Log),
        (2, ObjectKind::Uart),
        (3, ObjectKind::Uart),
        (4, ObjectKind::Signal),
        (5, ObjectKind::Clock),
    ] {
        b.define(slot, kind).unwrap();
    }
    for pid in [1, 2] {
        for op in [Operation::ClockNow, Operation::ClockSleep] {
            b.grant(pid, CLOCK, op).unwrap();
        }
        b.grant(pid, DIAG, Operation::LogInspect).unwrap();
        b.grant(pid, REL, Operation::QueueInspect).unwrap();
        b.grant(pid, APP, Operation::UartStats).unwrap();
    }
    b.grant(1, REL, Operation::QueueSend).unwrap();
    b.grant(1, DIAG, Operation::LogSubmit).unwrap();
    b.grant(1, DONE, Operation::SignalWait).unwrap();
    b.grant(2, REL, Operation::QueueReceive).unwrap();
    b.grant(2, DIAG, Operation::LogDrain).unwrap();
    b.grant(2, DONE, Operation::SignalGive).unwrap();
    for (handle, op) in [
        (APP, Operation::UartWrite),
        (APP, Operation::UartWaitTx),
        (CNC, Operation::UartWrite),
    ] {
        b.grant(2, handle, op).unwrap();
    }
    b.finish()
}
pub fn register() {
    assert!(!crate::task::scheduler::has_trace_hook());
    let mut command = F411_DOMAINS[1];
    let mut tx = F411_DOMAINS[4];
    command.permissions = Domain::PROBE | Domain::SIGNAL | Domain::CLOCK;
    tx.permissions = command.permissions;
    let images = [
        unsafe { BootImage::zeroed(command, 1, producer).unwrap() },
        unsafe { BootImage::zeroed(tx, 3, consumer).unwrap() },
    ];
    let pids = crate::task::scheduler::preview_boot_images(&images).unwrap();
    assert_eq!(pids, [1, 2]);
    let header = images[0].layout().header.start as *mut u32;
    unsafe {
        header.write_volatile(0xD1A60000);
    }
    for case in 0..3 {
        reject(&images, &pids, case);
        assert_eq!(unsafe { header.read_volatile() }, 0xD1A60000);
        let mut ids = [0; 8];
        assert_eq!(crate::task::scheduler::list_tasks(&mut ids), 1);
    }
    gate::create_boot_system_with_devices(&images, &pids, policy(), &CHANNELS, &[], &UARTS)
        .unwrap();
}
#[inline(never)]
fn reject(images: &[BootImage; 2], pids: &[usize; 2], case: usize) {
    let mut channels = CHANNELS;
    let count = if case == 0 { 1 } else { 2 };
    if case == 1 {
        channels[1].depth = 7;
    }
    if case == 2 {
        channels[1].max_payload = 511;
    }
    assert_eq!(
        gate::create_boot_system_with_devices(
            images,
            pids,
            policy(),
            &channels[..count],
            &[],
            &UARTS
        ),
        Err(gate::BootError::Services(
            gate::InstallError::InvalidResource
        ))
    );
}
pub fn on_tick() {
    assert!(!crate::task::scheduler::has_trace_hook());
    free(|cs| {
        if let Some(command) = uart_io::control() {
            assert_eq!(command, 1);
            DRAIN.borrow(cs).set(1);
        }
        if DRAIN.borrow(cs).get() == 1 && gate::uart_probe_tx_ready_waiting() {
            DRAIN.borrow(cs).set(2);
        }
        if DRAIN.borrow(cs).get() == 2 {
            uart_io::transmit();
        }
    });
    gate::uart_irq(UartRole::AppUart);
}
pub fn verified() -> bool {
    assert!(!crate::task::scheduler::has_trace_hook());
    uart_io::checksum() == (9 * 0x52 + 8 * 0x44) * 512
}
fn producer(state: &'static mut CommandPrivate) -> ! {
    assert!(
        cortex_m::register::control::read()
            .npriv()
            .is_unprivileged()
    );
    assert_eq!(gate::call(gate::PROBE_START, 0, 0, 0), 0);
    state.output.fill(0x52);
    for _ in 0..8 {
        gate::queue_send(REL, 0, &state.output, Wait::Poll).unwrap();
    }
    assert_eq!(
        gate::queue_send(REL, 0, &state.output, Wait::Poll)
            .unwrap_err()
            .code,
        E::TimeoutNotSubmitted
    );
    state.output.fill(0x44);
    for _ in 0..8 {
        assert_eq!(gate::log_submit(DIAG, &state.output), Ok(true));
    }
    assert_eq!(gate::log_submit(DIAG, &state.output), Ok(false));
    let before = gate::log_inspect(DIAG).unwrap();
    assert_eq!(
        (before.queued, before.sent, before.received, before.dropped),
        (8, 8, 0, 1)
    );
    assert_eq!(
        gate::log_submit(REL, &state.output).unwrap_err().code,
        E::WrongType
    );
    assert_eq!(
        gate::log_drain(DIAG, &mut state.output, Wait::Poll)
            .unwrap_err()
            .code,
        E::Denied
    );
    assert_eq!(
        gate::queue_receive_bytes(DIAG, &mut state.output, Wait::Poll)
            .unwrap_err()
            .code,
        E::WrongType
    );
    let span = crate::task::syscall_abi::encode_receive(0x20000000, 1, Wait::Poll).unwrap();
    assert_eq!(
        gate::call_versioned(
            crate::task::syscall_abi::Operation::LogSubmit.selector(),
            DIAG.raw(),
            span.as_ptr() as usize,
            8
        )
        .decode()
        .unwrap_err()
        .code,
        E::BadAddress
    );
    let span =
        crate::task::syscall_abi::encode_receive(state.output.as_ptr() as usize, 513, Wait::Poll)
            .unwrap();
    assert_eq!(
        gate::call_versioned(
            crate::task::syscall_abi::Operation::LogSubmit.selector(),
            DIAG.raw(),
            span.as_ptr() as usize,
            8
        )
        .decode()
        .unwrap_err()
        .code,
        E::InvalidArgument
    );
    assert_eq!(gate::log_inspect(DIAG).unwrap(), before);
    assert!(matches!(
        services::reliable_line(
            REL,
            &mut state.output,
            format_args!("{:0512}", 1),
            Wait::Poll
        ),
        Err(services::OutputError::Format(_))
    ));
    assert_eq!(gate::queue_inspect(REL), Ok(8));
    state.output.fill(0x52);
    gate::queue_send(REL, 0, &state.output, Wait::For(50)).unwrap();
    state.output.fill(0xEE);
    gate::wait_signal(DONE, Wait::For(500)).unwrap();
    assert_eq!(gate::queue_inspect(REL), Ok(0));
    let s = gate::log_inspect(DIAG).unwrap();
    assert_eq!((s.queued, s.sent, s.received, s.dropped), (0, 8, 8, 1));
    gate::clock_sleep(CLOCK, 2).unwrap();
    services::reliable_line(REL, &mut state.output, format_args!("PONG"), Wait::Poll).unwrap();
    gate::clock_sleep(CLOCK, 2).unwrap();
    assert_eq!(
        services::diagnostic_line(DIAG, &mut state.output, format_args!("done")),
        Ok(true)
    );
    gate::wait_signal(DONE, Wait::For(50)).unwrap();
    while gate::uart_stats(APP).unwrap().tx_pending != 0 {
        gate::clock_sleep(CLOCK, 1).unwrap();
    }
    let s = gate::log_inspect(DIAG).unwrap();
    assert_eq!((s.queued, s.sent, s.received, s.dropped), (0, 9, 9, 1));
    assert_eq!(gate::call(gate::PROBE_WAIT_STATS, 2, 0, 0), 0);
    assert_eq!(gate::call(gate::PROBE_WAIT_STATS, 4, 0, 0), 0);
    let _ = gate::call(gate::PROBE_RESULT, 0, 0, 0);
    loop {
        core::hint::spin_loop();
    }
}
fn consumer(state: &'static mut TxPrivate) -> ! {
    assert!(
        cortex_m::register::control::read()
            .npriv()
            .is_unprivileged()
    );
    short_reads(state);
    bulk_output(state);
    formatted_copies(state);
    loop {
        gate::clock_sleep(CLOCK, 1000).unwrap();
    }
}
#[inline(never)]
fn short_reads(state: &mut TxPrivate) {
    state.record.fill(0xCC);
    let error = gate::queue_receive_bytes(REL, &mut state.record[..511], Wait::Poll).unwrap_err();
    assert_eq!((error.code, error.detail), (E::BufferTooSmall, 512));
    assert!(state.record.iter().all(|b| *b == 0xCC));
    assert_eq!(
        gate::log_drain(DIAG, &mut state.record[..511], Wait::Poll)
            .unwrap_err()
            .detail,
        512
    );
    assert_eq!(gate::queue_inspect(REL), Ok(8));
    assert_eq!(gate::log_inspect(DIAG).unwrap().queued, 8);
    assert_eq!(gate::log_submit(DIAG, b"x").unwrap_err().code, E::Denied);
}
#[inline(never)]
fn bulk_output(state: &mut TxPrivate) {
    let mut tx = TxState::new();
    let mut io = services::ServiceTx {
        reliable: REL,
        diagnostic: DIAG,
        uart: APP,
    };
    assert_eq!(
        tx.step(&mut state.record, &mut io),
        Ok(Progress::Committed(Stream::Reliable))
    );
    assert_eq!(
        tx.step(&mut state.record, &mut io),
        Ok(Progress::Committed(Stream::Reliable))
    );
    for _ in 0..20 {
        assert_eq!(tx.step(&mut state.record, &mut io), Ok(Progress::Pending));
    }
    assert_eq!(gate::queue_inspect(REL), Ok(6));
    assert_eq!(gate::uart_stats(APP).unwrap().tx_pending, 1024);
    gate::uart_write(CNC, &[1], Wait::Poll).unwrap();
    gate::uart_wait_tx(APP, 512, Wait::For(50)).unwrap();
    for index in 2..17 {
        loop {
            match tx.step(&mut state.record, &mut io).unwrap() {
                Progress::Pending => gate::uart_wait_tx(APP, 512, Wait::For(50)).unwrap(),
                Progress::Committed(stream) => {
                    let expected = if index < 8 || index == 9 {
                        Stream::Reliable
                    } else {
                        Stream::Diagnostic
                    };
                    assert_eq!(stream, expected);
                    break;
                }
                Progress::Idle => panic!("lost output record"),
            }
        }
    }
    assert_eq!(tx.step(&mut state.record, &mut io), Ok(Progress::Idle));
    gate::give_signal(DONE).unwrap();
}
#[inline(never)]
fn formatted_copies(state: &mut TxPrivate) {
    let n = gate::queue_receive_bytes(REL, &mut state.record, Wait::For(50)).unwrap();
    assert_eq!(&state.record[..n], b"PONG\r\n");
    let n = gate::log_drain(DIAG, &mut state.record, Wait::For(50)).unwrap();
    assert_eq!(&state.record[..n], b"done\r\n");
    gate::give_signal(DONE).unwrap();
}
