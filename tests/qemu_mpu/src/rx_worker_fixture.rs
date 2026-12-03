// Real RX run and two copied-statistics clients; fixed bounded UART stimulus.
use crate::{
    app_state::{CommandPrivate, HealthPrivate, RxPrivate},
    rx_stats::{self, services},
    rx_worker,
    task::{
        domain::{Domain, F411_DOMAINS},
        image::BootImage,
        protection as gate,
        rpc::RpcSpec,
        service_policy::{Handle, MAX_SERVICE_OBJECTS, ObjectKind, Operation, PolicyBuilder},
        syscall_abi::ErrorCode as E,
        wait::Wait,
    },
    uart_io::{self, UartRole},
};
use core::cell::RefCell;
use cortex_m::interrupt::{Mutex, free};
const COMMANDS: Handle = Handle::from_raw(0xC001_0200);
const REQUEST: Handle = Handle::from_raw(0xC001_0201);
const REPLY: Handle = Handle::from_raw(0xC001_0202);
const APP: Handle = Handle::from_raw(0xC001_0303);
const CNC: Handle = Handle::from_raw(0xC001_0304);
const CLOCK: Handle = Handle::from_raw(0xC001_0705);
const HEALTH: Handle = Handle::from_raw(0xC001_0506);
const GO: Handle = Handle::from_raw(0xC001_0107);
const DONE: Handle = Handle::from_raw(0xC001_0108);
const START: Handle = Handle::from_raw(0xC001_0109);
const LOG: Handle = Handle::from_raw(0xC001_060A);
struct Stimulus {
    phase: u8,
    at: usize,
    since: Option<u32>,
    damaged: bool,
    continuous: u32,
}
static INPUT: Mutex<RefCell<Stimulus>> = Mutex::new(RefCell::new(Stimulus {
    phase: 0,
    at: 0,
    since: None,
    damaged: false,
    continuous: 0,
}));
fn byte(phase: u8, damaged: bool, mut at: usize) -> Option<u8> {
    let parts: &[&[u8]] = match phase {
        1 => &[
            b"PING\nECHO one\r\n",
            &[b'A'; 192],
            b"\n",
            &[b'B'; 193],
            b"\nPING\n",
        ],
        2 => &[b"PING\nPING\nPING\nPING\nPING\nPING\nPING\nPING\nPING\nPING\n"],
        3 if !damaged => &[b"ECHO damaged"],
        3 => &[b" ignored\nPING\n"],
        _ => return None,
    };
    for part in parts {
        if at < part.len() {
            return Some(part[at]);
        }
        at -= part.len();
    }
    None
}
pub fn on_tick(now: u32) {
    if let Some(phase) = uart_io::control() {
        assert!((1..=5).contains(&phase));
        free(|cs| {
            let mut s = INPUT.borrow(cs).borrow_mut();
            s.phase = phase;
            s.at = 0;
            s.since = None;
            s.damaged = false;
        });
    }
    let mut bytes = [0; 32];
    let (n, ack, error) = free(|cs| {
        let mut s = INPUT.borrow(cs).borrow_mut();
        let mut n = 0;
        let mut ack = None;
        let mut error = false;
        let pending = uart_io::kernel::stats(UartRole::AppUart).rx_pending;
        if s.phase == 4 && pending < 64 {
            bytes.fill(b'\r');
            n = 32;
            s.continuous += 32;
        } else if (1..=3).contains(&s.phase) && pending < 64 {
            while n < bytes.len() {
                let Some(b) = byte(s.phase, s.damaged, s.at) else {
                    break;
                };
                bytes[n] = b;
                s.at += 1;
                n += 1;
            }
            if n == 0 && pending == 0 {
                let since = *s.since.get_or_insert(now);
                if now.wrapping_sub(since) >= 20 {
                    if s.phase == 3 && !s.damaged {
                        s.damaged = true;
                        s.at = 0;
                        s.since = None;
                        error = true;
                    } else {
                        ack = Some(s.phase);
                        s.phase = 0;
                    }
                }
            } else {
                s.since = None;
            }
        }
        (n, ack, error)
    });
    if error {
        uart_io::receive_error();
    }
    if n != 0 {
        uart_io::receive(&bytes[..n]);
    }
    if let Some(b) = ack {
        uart_io::receive_control(&[b]);
        gate::uart_irq(UartRole::CncUart);
    }
    gate::uart_irq(UartRole::AppUart);
}
pub fn verified() -> bool {
    free(|cs| {
        let s = INPUT.borrow(cs).borrow();
        s.phase == 5 && s.continuous >= 256
    })
}
pub fn continuous() -> u32 {
    free(|cs| INPUT.borrow(cs).borrow().continuous)
}
#[inline(never)]
fn policy() -> gate::ServicePolicy {
    let mut b = PolicyBuilder::<MAX_SERVICE_OBJECTS, 8>::new();
    for (s, k) in [
        (0, ObjectKind::MessageQueue),
        (1, ObjectKind::MessageQueue),
        (2, ObjectKind::MessageQueue),
        (3, ObjectKind::Uart),
        (4, ObjectKind::Uart),
        (5, ObjectKind::Clock),
        (6, ObjectKind::Health),
        (7, ObjectKind::Signal),
        (8, ObjectKind::Signal),
        (9, ObjectKind::Signal),
        (10, ObjectKind::Log),
    ] {
        b.define(s, k).unwrap();
    }
    for pid in 1..=3 {
        b.grant(pid, HEALTH, Operation::HeartbeatOwn).unwrap();
        for op in [Operation::ClockNow, Operation::ClockSleep] {
            b.grant(pid, CLOCK, op).unwrap();
        }
    }
    for op in [
        Operation::HealthRead,
        Operation::TaskDiagnostics,
        Operation::WatchdogFeed,
    ] {
        b.grant(2, HEALTH, op).unwrap();
    }
    b.grant(1, REQUEST, Operation::RpcAccept).unwrap();
    b.grant(1, REPLY, Operation::RpcReply).unwrap();
    for p in [2, 3] {
        b.grant(p, REQUEST, Operation::RpcSubmit).unwrap();
        b.grant(p, REPLY, Operation::RpcWait).unwrap();
    }
    for op in [Operation::UartStats, Operation::UartRead] {
        b.grant(1, APP, op).unwrap();
    }
    b.grant(2, APP, Operation::UartStats).unwrap();
    for op in [Operation::UartWrite, Operation::UartRead, Operation::UartWaitRx] {
        b.grant(2, CNC, op).unwrap();
    }
    b.grant(1, COMMANDS, Operation::QueueSend).unwrap();
    for op in [Operation::QueueReceive, Operation::QueueInspect] {
        b.grant(2, COMMANDS, op).unwrap();
    }
    b.grant(1, LOG, Operation::LogSubmit).unwrap();
    b.grant(2, LOG, Operation::LogDrain).unwrap();
    for (give, wait, h) in [(2, 3, GO), (3, 2, DONE), (2, 1, START)] {
        b.grant(give, h, Operation::SignalGive).unwrap();
        b.grant(wait, h, Operation::SignalWait).unwrap();
    }
    b.finish()
}
pub fn register() {
    let mut d = [F411_DOMAINS[3], F411_DOMAINS[1], F411_DOMAINS[2]];
    for x in &mut d {
        x.permissions = Domain::PROBE | Domain::CLOCK | Domain::SIGNAL;
    }
    let images = [
        unsafe { BootImage::zeroed(d[0], 2, receiver).unwrap() },
        unsafe { BootImage::zeroed(d[1], 1, command).unwrap() },
        unsafe { BootImage::zeroed(d[2], 4, health).unwrap() },
    ];
    let ids = crate::task::scheduler::preview_boot_images(&images).unwrap();
    assert_eq!(ids, [1, 2, 3]);
    gate::create_boot_system_with_health(
        &images,
        &ids,
        policy(),
        &[
            gate::ChannelSpec {
                slot: 0,
                depth: 8,
                max_payload: 192,
            },
            gate::ChannelSpec {
                slot: 1,
                depth: 2,
                max_payload: 16,
            },
            gate::ChannelSpec {
                slot: 2,
                depth: 2,
                max_payload: 32,
            },
            gate::ChannelSpec {
                slot: 10,
                depth: 8,
                max_payload: 512,
            },
        ],
        &[RpcSpec {
            request: 1,
            reply: 2,
            server: 1,
            clients: (1 << 2) | (1 << 3),
        }],
        &[
            gate::UartSpec {
                slot: 3,
                port: gate::UartPort::App,
            },
            gate::UartSpec {
                slot: 4,
                port: gate::UartPort::Cnc,
            },
        ],
        Some(gate::HealthSpec {
            slot: 6,
            members: 14,
            manager: 2,
            heartbeat_ms: 1000,
            watchdog_ms: None,
        }),
    )
    .unwrap();
}
fn protected() {
    assert!(
        cortex_m::register::control::read()
            .npriv()
            .is_unprivileged()
    );
}
fn receiver(state: &'static mut RxPrivate) -> ! {
    protected();
    gate::wait_signal(START, Wait::Forever).unwrap();
    rx_worker::run(
        state,
        &mut rx_worker::services::ServiceIo {
            uart: APP,
            commands: COMMANDS,
            clock: CLOCK,
            health: HEALTH,
            request: REQUEST,
            reply: REPLY,
            log: LOG,
        },
    )
}
fn snapshot() -> rx_stats::Snapshot {
    gate::heartbeat_own(HEALTH).unwrap();
    let id = services::submit(REQUEST, Wait::For(1000)).unwrap();
    services::receive(REPLY, id, Wait::For(1000)).unwrap()
}
fn phase(state: &mut CommandPrivate, p: u8) {
    gate::uart_write(CNC, &[p], Wait::Poll).unwrap();
    assert_eq!(
        gate::uart_read(CNC, &mut state.output[..1], Wait::For(2000)).unwrap(),
        1
    );
    assert_eq!(state.output[0], p);
}
#[inline(never)]
fn message(state: &mut CommandPrivate, expected: &[u8]) {
    let got = gate::queue_receive(COMMANDS, &mut state.incoming, Wait::For(1000)).unwrap();
    assert_eq!(got.tag, 0);
    assert_eq!(got.payload(&state.incoming).unwrap(), expected);
}
fn command(state: &'static mut CommandPrivate) -> ! {
    protected();
    assert_eq!(gate::call(gate::PROBE_START, 0, 0, 0), 0);
    let id = services::submit(REQUEST, Wait::Poll).unwrap();
    assert!(
        matches!(services::receive(REPLY,id,Wait::For(2)),Err(services::ClientError::Service(e)) if e.code==E::OutcomeUnknown)
    );
    gate::give_signal(START).unwrap();
    assert_eq!(snapshot().line_drops, 0);
    phase(state, 1);
    message(state, b"PING");
    message(state, b"ECHO one");
    message(state, &[b'A'; 192]);
    message(state, b"PING");
    let s = snapshot();
    assert_eq!((s.line_drops, s.command_drops), (1, 0));
    phase(state, 2);
    let s = snapshot();
    assert_eq!((s.line_drops, s.command_drops), (1, 2));
    assert_eq!(gate::queue_inspect(COMMANDS).unwrap(), 8);
    for _ in 0..8 {
        message(state, b"PING");
    }
    phase(state, 3);
    message(state, b"PING");
    let s = snapshot();
    assert_eq!((s.line_drops, s.command_drops), (2, 2));
    for _ in 0..2 {
        let n = gate::log_drain(LOG, &mut state.output, Wait::Poll).unwrap();
        assert_eq!(&state.output[..n], b"ERR line_drop\r\n");
    }
    gate::uart_write(CNC, &[4], Wait::Poll).unwrap();
    gate::give_signal(GO).unwrap();
    for _ in 0..8 {
        let s = snapshot();
        assert_eq!((s.line_drops, s.command_drops), (2, 2));
    }
    gate::wait_signal(DONE, Wait::For(1000)).unwrap();
    gate::uart_write(CNC, &[5], Wait::Poll).unwrap();
    for _ in 0..12 {
        gate::heartbeat_own(HEALTH).unwrap();
        gate::clock_sleep(CLOCK, 100).unwrap();
    }
    for _ in 0..32 {
        if gate::health_sample_stack(HEALTH, 1).unwrap().complete() {
            break;
        }
    }
    let t = gate::health_task_info(HEALTH, 1).unwrap();
    assert!(
        t.heartbeat_registered && t.heartbeat_age_ticks < 1000 && t.stack_free_low_water_words > 0
    );
    let u = gate::uart_stats(APP).unwrap();
    assert!(u.rx_bytes > 1000 && u.rx_overflows == 0 && u.rx_errors == 1);
    assert_eq!(gate::call(gate::PROBE_WAIT_STATS, 4, 0, 0), 0);
    let _ = gate::call(gate::PROBE_RESULT, 0, 0, 0);
    loop {
        core::hint::spin_loop();
    }
}
fn health(_state: &'static mut HealthPrivate) -> ! {
    protected();
    gate::wait_signal(GO, Wait::Forever).unwrap();
    for _ in 0..8 {
        let s = snapshot();
        assert_eq!((s.line_drops, s.command_drops), (2, 2));
        gate::clock_sleep(CLOCK, 1).unwrap();
    }
    gate::give_signal(DONE).unwrap();
    loop {
        gate::heartbeat_own(HEALTH).unwrap();
        gate::clock_sleep(CLOCK, 100).unwrap();
    }
}
