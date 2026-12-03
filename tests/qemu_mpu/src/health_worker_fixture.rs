// Production health run loop; peer tasks provide controlled I/O and observation.
use crate::{
    app_state::{CommandPrivate, HealthPrivate, RxPrivate, TxPrivate},
    health_worker::{self, services::ServiceIo},
    rx_stats::services::{self as rx_service, Completion},
    task::{
        domain::{Domain, F411_DOMAINS},
        image::BootImage,
        protection as gate,
        rpc::RpcSpec,
        service_policy::{Handle, MAX_SERVICE_OBJECTS, ObjectKind, Operation, PolicyBuilder},
        syscall_abi::ErrorCode as E,
        wait::Wait,
    },
};
const HEALTH: Handle = Handle::from_raw(0xC001_0500);
const CLOCK: Handle = Handle::from_raw(0xC001_0701);
const LOG: Handle = Handle::from_raw(0xC001_0602);
const UART: Handle = Handle::from_raw(0xC001_0303);
const COMMANDS: Handle = Handle::from_raw(0xC001_0204);
const REQUEST: Handle = Handle::from_raw(0xC001_0205);
const REPLY: Handle = Handle::from_raw(0xC001_0206);
const PAUSE: Handle = Handle::from_raw(0xC001_0107);
const RESUME: Handle = Handle::from_raw(0xC001_0108);
const DRAIN: Handle = Handle::from_raw(0xC001_0109);
const CHANNELS: [gate::ChannelSpec; 4] = [
    gate::ChannelSpec {
        slot: 2,
        depth: 8,
        max_payload: 512,
    },
    gate::ChannelSpec {
        slot: 4,
        depth: 8,
        max_payload: 192,
    },
    gate::ChannelSpec {
        slot: 5,
        depth: 2,
        max_payload: 16,
    },
    gate::ChannelSpec {
        slot: 6,
        depth: 2,
        max_payload: 32,
    },
];
pub fn register() {
    let mut command = F411_DOMAINS[1];
    command.permissions = Domain::PROBE | Domain::CLOCK | Domain::SIGNAL;
    let mut rx = F411_DOMAINS[3];
    rx.permissions = command.permissions;
    let mut tx = F411_DOMAINS[4];
    tx.permissions = command.permissions;
    let mut health = F411_DOMAINS[2];
    health.permissions = command.permissions;
    let images = [
        unsafe { BootImage::zeroed(command, 1, command_task).unwrap() },
        unsafe { BootImage::zeroed(rx, 2, rx_task).unwrap() },
        unsafe { BootImage::zeroed(tx, 3, observer).unwrap() },
        unsafe { BootImage::zeroed(health, 4, manager).unwrap() },
    ];
    let ids = crate::task::scheduler::preview_boot_images(&images).unwrap();
    assert_eq!(ids, [1, 2, 3, 4]);
    gate::create_boot_system_with_health(
        &images,
        &ids,
        policy(),
        &CHANNELS,
        &[RpcSpec {
            request: 5,
            reply: 6,
            server: 2,
            clients: (1 << 1) | (1 << 4),
        }],
        &[gate::UartSpec {
            slot: 3,
            port: gate::UartPort::App,
        }],
        Some(gate::HealthSpec {
            slot: 0,
            members: 30,
            manager: 4,
            heartbeat_ms: 1000,
            watchdog_ms: Some(1500),
        }),
    )
    .unwrap();
}
#[inline(never)]
fn policy() -> gate::ServicePolicy {
    let mut b = PolicyBuilder::<MAX_SERVICE_OBJECTS, 8>::new();
    for (slot, kind) in [
        (0, ObjectKind::Health),
        (1, ObjectKind::Clock),
        (2, ObjectKind::Log),
        (3, ObjectKind::Uart),
        (4, ObjectKind::MessageQueue),
        (5, ObjectKind::MessageQueue),
        (6, ObjectKind::MessageQueue),
        (7, ObjectKind::Signal),
        (8, ObjectKind::Signal),
        (9, ObjectKind::Signal),
    ] {
        b.define(slot, kind).unwrap();
    }
    for pid in [1, 2, 3, 4] {
        b.grant(pid, HEALTH, Operation::HeartbeatOwn).unwrap();
        for op in [Operation::ClockNow, Operation::ClockSleep] {
            b.grant(pid, CLOCK, op).unwrap();
        }
    }
    for op in [
        Operation::WatchdogFeed,
        Operation::HealthRead,
        Operation::TaskDiagnostics,
    ] {
        b.grant(4, HEALTH, op).unwrap();
    }
    b.grant(3, HEALTH, Operation::HealthRead).unwrap();
    b.grant(1, LOG, Operation::LogSubmit).unwrap();
    b.grant(4, LOG, Operation::LogSubmit).unwrap();
    b.grant(3, LOG, Operation::LogDrain).unwrap();
    b.grant(3, LOG, Operation::LogInspect).unwrap();
    b.grant(4, UART, Operation::UartStats).unwrap();
    b.grant(1, COMMANDS, Operation::QueueSend).unwrap();
    b.grant(4, COMMANDS, Operation::QueueInspect).unwrap();
    b.grant(2, REQUEST, Operation::RpcAccept).unwrap();
    b.grant(2, REPLY, Operation::RpcReply).unwrap();
    b.grant(4, REQUEST, Operation::RpcSubmit).unwrap();
    b.grant(4, REPLY, Operation::RpcWait).unwrap();
    // The second reply slot is the real command client, unused by this fixture.
    b.grant(1, REQUEST, Operation::RpcSubmit).unwrap();
    b.grant(1, REPLY, Operation::RpcWait).unwrap();
    for handle in [PAUSE, RESUME] {
        b.grant(3, handle, Operation::SignalGive).unwrap();
        b.grant(2, handle, Operation::SignalWait).unwrap();
    }
    b.grant(1, DRAIN, Operation::SignalGive).unwrap();
    b.grant(3, DRAIN, Operation::SignalWait).unwrap();
    b.finish()
}
fn protected() {
    assert!(
        cortex_m::register::control::read()
            .npriv()
            .is_unprivileged()
    );
}
fn signaled(handle: Handle) -> bool {
    match gate::wait_signal(handle, Wait::Poll) {
        Ok(()) => true,
        Err(e) => {
            assert_eq!(e.code, E::TimedOut);
            false
        }
    }
}
fn command_task(_: &'static mut CommandPrivate) -> ! {
    protected();
    assert_eq!(gate::call(gate::PROBE_START, 0, 0, 0), 0);
    // Controlled canary marker, not a genuine measured stack peak.
    unsafe {
        ((F411_DOMAINS[1].stack.start + Domain::GUARD_BYTES + 16 * 4) as *mut u32)
            .write_volatile(0x12345678);
    }
    for _ in 0..8 {
        assert!(gate::log_submit(LOG, b"pressure").unwrap());
    }
    gate::queue_send(COMMANDS, 0, b"PING", Wait::Poll).unwrap();
    let start = gate::clock_now(CLOCK).unwrap();
    let mut draining = false;
    loop {
        let age = gate::clock_now(CLOCK).unwrap().wrapping_sub(start);
        if age < 22000 {
            gate::heartbeat_own(HEALTH).unwrap();
        }
        if age >= 6000 && !draining {
            gate::give_signal(DRAIN).unwrap();
            draining = true;
        }
        gate::clock_sleep(CLOCK, 250).unwrap();
    }
}
fn rx_task(state: &'static mut RxPrivate) -> ! {
    protected();
    for _ in 0..3 {
        state.record_line_drop();
    }
    for _ in 0..2 {
        state.record_command_drop();
    }
    let mut paused = false;
    let mut abandoned = 0;
    loop {
        gate::heartbeat_own(HEALTH).unwrap();
        if signaled(PAUSE) {
            paused = true;
        }
        if signaled(RESUME) {
            paused = false;
        }
        if !paused {
            match rx_service::serve_one(state, REQUEST, REPLY, Wait::Poll) {
                Ok(Completion::Abandoned) => {
                    abandoned += 1;
                    assert_eq!(abandoned, 1);
                }
                Ok(Completion::Replied) => {}
                Err(e) => assert_eq!(e.code, E::TimedOut),
            }
        }
        gate::clock_sleep(CLOCK, 20).unwrap();
    }
}
fn manager(state: &'static mut HealthPrivate) -> ! {
    protected();
    health_worker::run(
        state,
        &mut ServiceIo {
            clock: CLOCK,
            health: HEALTH,
            uart: UART,
            commands: COMMANDS,
            rx_request: REQUEST,
            rx_reply: REPLY,
            log: LOG,
        },
    )
}
#[inline(never)]
fn finish() -> ! {
    let before = gate::health_snapshot(HEALTH).unwrap();
    assert!(before.stale_tasks >= 1 && before.watchdog_feeds > 10);
    gate::heartbeat_own(HEALTH).unwrap();
    gate::clock_sleep(CLOCK, 750).unwrap();
    gate::heartbeat_own(HEALTH).unwrap();
    let after = gate::health_snapshot(HEALTH).unwrap();
    assert_eq!(after.watchdog_feeds, before.watchdog_feeds);
    assert!(gate::log_inspect(LOG).unwrap().dropped >= 2);
    assert_eq!(gate::call(gate::PROBE_WAIT_STATS, 7, 0, 0), 1);
    assert_eq!(gate::call(gate::PROBE_WAIT_STATS, 4, 0, 0), 0);
    let _ = gate::call(gate::PROBE_RESULT, 0, 0, 0);
    loop {
        core::hint::spin_loop();
    }
}
fn observer(state: &'static mut TxPrivate) -> ! {
    protected();
    let mut drain = false;
    let mut fillers = 0;
    let mut valid = 0;
    let mut unknown = false;
    let mut trace = false;
    let mut task = false;
    let mut brief = false;
    let mut sample = false;
    loop {
        gate::heartbeat_own(HEALTH).unwrap();
        if !drain {
            drain = signaled(DRAIN);
        }
        if drain {
            for _ in 0..8 {
                let n = match gate::log_drain(LOG, &mut state.record, Wait::Poll) {
                    Ok(n) => n,
                    Err(e) => {
                        assert_eq!(e.code, E::TimedOut);
                        break;
                    }
                };
                if &state.record[..n] == b"pressure" {
                    fillers += 1;
                    continue;
                }
                let text = core::str::from_utf8(&state.record[..n]).unwrap();
                assert!(text.ends_with("\r\n"));
                trace |= text.starts_with("diag: trace ");
                task |= text.starts_with("diag: task ") && text.contains("sample_tick=");
                brief |= text.starts_with("health_task ");
                sample |= text.starts_with("health_sample:")
                    && text.contains("known=5 unknown=0 stale=0");
                if text.starts_with("health: uptime=") {
                    if text.contains("line_drop=3 cmd_drop=2") {
                        valid += 1;
                        if valid == 1 {
                            gate::give_signal(PAUSE).unwrap();
                        }
                    } else if text.contains("line_drop=unknown cmd_drop=unknown") {
                        assert!(!unknown);
                        unknown = true;
                        gate::give_signal(RESUME).unwrap();
                    } else {
                        panic!("invalid RX stats presentation");
                    }
                    if text.contains("stale=1 ") {
                        assert!(
                            fillers == 8
                                && valid >= 2
                                && unknown
                                && trace
                                && task
                                && brief
                                && sample
                        );
                        finish();
                    }
                }
            }
        }
        gate::clock_sleep(CLOCK, 100).unwrap();
    }
}
