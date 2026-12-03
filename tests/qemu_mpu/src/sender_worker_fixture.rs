// Actual Sender/TX loops; fixed UART wire peer, not a physical/Fake Bridge test.
use crate::{
    app_state::{CommandPrivate, TxPrivate},
    cnc_rpc::{Request, Response, Snapshot},
    cnc_state::{SenderPrivate, SenderState, SenderTransport},
    output::services::ServiceTx,
    sender_worker,
    task::{
        domain::{Domain, F411_DOMAINS},
        image::BootImage,
        protection as gate,
        rpc::RpcSpec,
        service_policy::{Handle, MAX_SERVICE_OBJECTS, ObjectKind, Operation, PolicyBuilder},
        syscall_abi::ErrorCode as E,
        wait::Wait,
    },
    tx_worker,
    uart_io::{self, UartRole},
};
use core::cell::RefCell;
use cortex_m::interrupt::{Mutex, free};
const REL: Handle = Handle::from_raw(0xC001_0200);
const DIAG: Handle = Handle::from_raw(0xC001_0601);
const APP: Handle = Handle::from_raw(0xC001_0302);
const CNC: Handle = Handle::from_raw(0xC001_0303);
const CLOCK: Handle = Handle::from_raw(0xC001_0704);
const HEALTH: Handle = Handle::from_raw(0xC001_0505);
const REQUEST: Handle = Handle::from_raw(0xC001_0206);
const REPLY: Handle = Handle::from_raw(0xC001_0207);
const START: Handle = Handle::from_raw(0xC001_0108);
const TXGO: Handle = Handle::from_raw(0xC001_0109);
const EXPECTED: &[u8] =
    b"F0\nF1\nF2\nF3\nF4\nF5\nF6\nF7\nCNCOUT LINE 1 G0 X3\nCNCOUT LINE 2 G0 X4\nCNCOUT RT 3 21\nCNCOUT RT 4 7E\nCNCOUT LINE 5 G0 X5\nCNCOUT RT 6 21\nCNCOUT RT 7 18\n";
struct Capture {
    app: [u8; 256],
    len: usize,
    line: [u8; 120],
    line_len: usize,
    lines: usize,
    resets: usize,
    polls: usize,
    idle_seen: bool,
}
static CAPTURE: Mutex<RefCell<Capture>> = Mutex::new(RefCell::new(Capture {
    app: [0; 256],
    len: 0,
    line: [0; 120],
    line_len: 0,
    lines: 0,
    resets: 0,
    polls: 0,
    idle_seen: false,
}));
pub fn observe_byte(b: u8) {
    free(|cs| {
        let mut c = CAPTURE.borrow(cs).borrow_mut();
        let i = c.len;
        assert!(i < c.app.len());
        c.app[i] = b;
        c.len += 1;
    });
}
pub fn on_tick() {
    if gate::queue_probe_waiting(3, 1) {
        free(|cs| CAPTURE.borrow(cs).borrow_mut().idle_seen = true);
    }
    for _ in 0..64 {
        let Some(b) = uart_io::sender_transmit_cnc() else {
            break;
        };
        let reply = free(|cs| {
            let mut c = CAPTURE.borrow(cs).borrow_mut();
            match b {
                0x18 => {
                    c.resets += 1;
                    assert_eq!(c.resets, 1);
                    1
                }
                b'?' => {
                    c.polls += 1;
                    0
                }
                b'\r' => {
                    assert_eq!(
                        &c.line[..c.line_len],
                        if c.lines == 0 { b"G1 X1" } else { b"G1 X2" }
                    );
                    c.lines += 1;
                    assert!(c.lines <= 2);
                    c.line_len = 0;
                    if c.lines == 2 { 3 } else { 2 }
                }
                _ => {
                    let i = c.line_len;
                    assert!(i < c.line.len());
                    c.line[i] = b;
                    c.line_len += 1;
                    0
                }
            }
        });
        match reply {
            1 => uart_io::receive_control(b"Grbl 1.1h\n"),
            2 => uart_io::receive_control(b"ok\n"),
            3 => uart_io::receive_control(b"ok\n<Idle|MPos:0,0,0>\n"),
            _ => {}
        }
    }
    gate::uart_irq(UartRole::CncUart);
    uart_io::transmit();
    gate::uart_irq(UartRole::AppUart);
}
pub fn verified() -> bool {
    free(|cs| {
        let c = CAPTURE.borrow(cs).borrow();
        c.idle_seen
            && c.lines == 2
            && c.resets == 1
            && c.line_len == 0
            && c.len == EXPECTED.len()
            && c.app[..c.len] == *EXPECTED
            && gate::queue_probe_only_or_idle(3, 1)
    })
}
pub fn receipt() -> (usize, usize, usize, usize, bool, bool) {
    free(|cs| {
        let c = CAPTURE.borrow(cs).borrow();
        (
            c.len,
            c.lines,
            c.resets,
            c.polls,
            c.idle_seen,
            c.len == EXPECTED.len() && c.app[..c.len] == *EXPECTED,
        )
    })
}
#[inline(never)]
fn policy() -> gate::ServicePolicy {
    let mut b = PolicyBuilder::<MAX_SERVICE_OBJECTS, 8>::new();
    for (slot, kind) in [
        (0, ObjectKind::MessageQueue),
        (1, ObjectKind::Log),
        (2, ObjectKind::Uart),
        (3, ObjectKind::Uart),
        (4, ObjectKind::Clock),
        (5, ObjectKind::Health),
        (6, ObjectKind::MessageQueue),
        (7, ObjectKind::MessageQueue),
        (8, ObjectKind::Signal),
        (9, ObjectKind::Signal),
    ] {
        b.define(slot, kind).unwrap();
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
    b.grant(2, REQUEST, Operation::RpcSubmit).unwrap();
    b.grant(2, REPLY, Operation::RpcWait).unwrap();
    for pid in [1, 2] {
        b.grant(pid, REL, Operation::QueueSend).unwrap();
    }
    b.grant(3, REL, Operation::QueueReceive).unwrap();
    b.grant(3, DIAG, Operation::LogDrain).unwrap();
    for pid in [1, 2] {
        for h in [APP, CNC] {
            b.grant(pid, h, Operation::UartStats).unwrap();
        }
    }
    for op in [Operation::UartRead, Operation::UartWrite] {
        b.grant(1, CNC, op).unwrap();
    }
    for op in [Operation::UartWrite, Operation::UartWaitTx] {
        b.grant(3, APP, op).unwrap();
    }
    b.grant(1, START, Operation::SignalWait).unwrap();
    b.grant(2, START, Operation::SignalGive).unwrap();
    b.grant(3, TXGO, Operation::SignalWait).unwrap();
    b.grant(2, TXGO, Operation::SignalGive).unwrap();
    b.finish()
}
pub fn register() {
    let mut domains = [F411_DOMAINS[0], F411_DOMAINS[1], F411_DOMAINS[4]];
    for d in &mut domains {
        d.permissions = Domain::PROBE | Domain::CLOCK | Domain::SIGNAL;
    }
    let images = [
        unsafe { BootImage::zeroed(domains[0], 5, sender).unwrap() },
        unsafe { BootImage::zeroed(domains[1], 1, command).unwrap() },
        unsafe { BootImage::zeroed(domains[2], 3, transmitter).unwrap() },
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
                max_payload: 512,
            },
            gate::ChannelSpec {
                slot: 1,
                depth: 8,
                max_payload: 512,
            },
            gate::ChannelSpec {
                slot: 6,
                depth: 8,
                max_payload: 192,
            },
            gate::ChannelSpec {
                slot: 7,
                depth: 1,
                max_payload: 192,
            },
        ],
        &[RpcSpec {
            request: 6,
            reply: 7,
            server: 1,
            clients: 1 << 2,
        }],
        &[
            gate::UartSpec {
                slot: 2,
                port: gate::UartPort::App,
            },
            gate::UartSpec {
                slot: 3,
                port: gate::UartPort::Cnc,
            },
        ],
        Some(gate::HealthSpec {
            slot: 5,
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
fn sender(state: &'static mut SenderPrivate) -> ! {
    protected();
    gate::wait_signal(START, Wait::Forever).unwrap();
    sender_worker::run(
        state,
        &mut sender_worker::services::ServiceIo::new(REQUEST, REPLY, REL, APP, CNC, CLOCK, HEALTH),
    )
}
fn transmitter(state: &'static mut TxPrivate) -> ! {
    protected();
    gate::wait_signal(TXGO, Wait::Forever).unwrap();
    tx_worker::run(
        &mut state.record,
        &mut tx_worker::services::ServiceIo {
            tx: ServiceTx {
                reliable: REL,
                diagnostic: DIAG,
                uart: APP,
            },
            clock: CLOCK,
            health: HEALTH,
        },
    )
}
#[inline(never)]
fn call(state: &mut CommandPrivate, r: Request<'_>) -> Response {
    gate::heartbeat_own(HEALTH).unwrap();
    let (op, n) = r.encode(&mut state.line).unwrap();
    let id = gate::rpc_submit(REQUEST, op, &state.line[..n], Wait::For(1000)).unwrap();
    let got = gate::rpc_wait_reply(REPLY, id, &mut state.incoming, Wait::For(1000)).unwrap();
    Response::decode(got.payload(&state.incoming).unwrap()).unwrap()
}
#[inline(never)]
fn unit(state: &mut CommandPrivate, r: Request<'_>) {
    assert!(matches!(call(state, r), Response::Unit));
}
#[inline(never)]
fn load_line(state: &mut CommandPrivate, line: &str) {
    assert!(matches!(
        call(state, Request::LoadLine(line)),
        Response::Load(_)
    ));
}
#[inline(never)]
fn snapshot(state: &mut CommandPrivate) -> Snapshot {
    let Response::Snapshot(s) = call(state, Request::Snapshot) else {
        panic!("snapshot")
    };
    s
}
#[inline(never)]
fn uart_phase(state: &mut CommandPrivate) {
    let id = gate::rpc_submit(REQUEST, 1, &[], Wait::For(1000)).unwrap();
    assert_eq!(
        gate::rpc_wait_reply(REPLY, id, &mut state.incoming, Wait::For(2))
            .unwrap_err()
            .code,
        E::OutcomeUnknown
    );
    gate::give_signal(START).unwrap();
    assert!(snapshot(state).sender.loading);
    load_line(state, "G1 X1");
    load_line(state, "G1 X2");
    unit(state, Request::EndLoad);
    unit(state, Request::Start);
    loop {
        let s = snapshot(state);
        if s.sender.state == SenderState::Completed {
            assert_eq!((s.sender.sent_lines, s.sender.acked_lines), (2, 2));
            break;
        }
        gate::clock_sleep(CLOCK, 10).unwrap();
    }
}
#[inline(never)]
fn bridge_phase(state: &mut CommandPrivate) {
    unit(state, Request::Clear);
    unit(state, Request::SetTransport(SenderTransport::Bridge));
    unit(state, Request::BeginLoad);
    for text in ["G0 X3", "G0 X4"] {
        load_line(state, text);
    }
    unit(state, Request::EndLoad);
    for n in 0..8 {
        state.output[..3].copy_from_slice(&[b'F', b'0' + n, b'\n']);
        gate::queue_send(REL, 0, &state.output[..3], Wait::Poll).unwrap();
    }
    unit(state, Request::StartNoReset);
    for _ in 0..2 {
        let s = snapshot(state);
        assert_eq!((s.sender.sent_lines, s.sender.inflight_lines), (0, 0));
        assert_eq!(s.sender.state, SenderState::Streaming);
        gate::clock_sleep(CLOCK, 10).unwrap();
    }
    gate::give_signal(TXGO).unwrap();
    loop {
        let s = snapshot(state);
        if s.sender.sent_lines == 2 {
            break;
        }
        gate::clock_sleep(CLOCK, 10).unwrap();
    }
    unit(state, Request::InjectResponse("ok"));
    unit(state, Request::Pause);
    unit(state, Request::Resume);
    unit(state, Request::InjectResponse("ok"));
    unit(state, Request::InjectResponse("<Idle>"));
    let s = snapshot(state);
    assert_eq!(s.sender.state, SenderState::Completed);
    assert_eq!((s.sender.job_lines, s.sender.acked_lines), (2, 2));
}
#[inline(never)]
fn abort_phase(state: &mut CommandPrivate) {
    unit(state, Request::Clear);
    unit(state, Request::BeginLoad);
    load_line(state, "G0 X5");
    unit(state, Request::EndLoad);
    unit(state, Request::StartNoReset);
    loop {
        if snapshot(state).sender.sent_lines == 1 {
            break;
        }
        gate::clock_sleep(CLOCK, 10).unwrap();
    }
    unit(state, Request::Abort);
    unit(state, Request::InjectResponse("<Hold>"));
    unit(state, Request::InjectResponse("<Hold>"));
    unit(state, Request::InjectResponse("Grbl 1.1h"));
    let s = snapshot(state);
    assert_eq!(s.sender.state, SenderState::Idle);
    assert_eq!((s.sender.job_lines, s.sender.sent_lines), (1, 0));
}
#[inline(never)]
fn finish() -> ! {
    for _ in 0..12 {
        gate::heartbeat_own(HEALTH).unwrap();
        gate::clock_sleep(CLOCK, 100).unwrap();
    }
    for _ in 0..64 {
        if gate::health_sample_stack(HEALTH, 1).unwrap().complete() {
            break;
        }
    }
    let t = gate::health_task_info(HEALTH, 1).unwrap();
    assert!(
        t.heartbeat_registered && t.heartbeat_age_ticks < 1000 && t.stack_free_low_water_words > 0
    );
    let tx = gate::health_task_info(HEALTH, 3).unwrap();
    assert!(tx.heartbeat_registered && tx.heartbeat_age_ticks < 1000);
    // High-priority sampling can outlast TX's finite wait; IRQ has recorded
    // its eligible identity. A second leaked wait is never acceptable.
    assert!(gate::call(gate::PROBE_WAIT_STATS, 4, 0, 0) <= 1);
    let _ = gate::call(gate::PROBE_RESULT, 0, 0, 0);
    loop {
        core::hint::spin_loop();
    }
}
fn command(state: &'static mut CommandPrivate) -> ! {
    protected();
    assert_eq!(gate::call(gate::PROBE_START, 0, 0, 0), 0);
    uart_phase(state);
    bridge_phase(state);
    abort_phase(state);
    finish()
}
