// Production TX run loop and CNC formatter, real Sender RPC, controlled UART sink.
use crate::{
    app_state::{CommandPrivate, HealthPrivate, TxPrivate},
    cnc_engine::{SendError, SenderIo},
    cnc_rpc::{self, Request, Response, Snapshot},
    cnc_state::{SenderPrivate, SenderTransport},
    output::services::ServiceTx,
    task::{
        domain::{Domain, F411_DOMAINS},
        image::BootImage,
        protection as gate,
        rpc::RpcSpec,
        service_policy::{Handle, MAX_SERVICE_OBJECTS, ObjectKind, Operation, PolicyBuilder},
        syscall_abi::ErrorCode as E,
        wait::Wait,
    },
    tx_worker::{self, services::ServiceIo},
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
const READY: Handle = Handle::from_raw(0xC001_0108);
const STAT:&[u8]=b"CNC state=idle machine=unknown loading=0 runtime=online link=bridge\r\nCNC lines=2 sent=0 acked=0 inflight=0 inflight_lines=0\r\nCNC errors=0 last_error=0 last_resp_len=0\r\n";
const FIRST: usize = 1024 + 512 + 7 * 4 + 4 + STAT.len() + 4;
const TOTAL: usize = FIRST + 8 * 4 + 4 + 4;
struct Capture {
    bytes: [u8; 4096],
    len: usize,
    requested: bool,
    first_space: Option<u32>,
    drain_started: Option<u32>,
    idle_seen: bool,
    diagnostic_ack_requested: bool,
    diagnostic_idle_seen: bool,
}
static CAPTURE: Mutex<RefCell<Capture>> = Mutex::new(RefCell::new(Capture {
    bytes: [0; 4096],
    len: 0,
    requested: false,
    first_space: None,
    drain_started: None,
    idle_seen: false,
    diagnostic_ack_requested: false,
    diagnostic_idle_seen: false,
}));
pub fn observe_byte(byte: u8) {
    free(|cs| {
        let mut c = CAPTURE.borrow(cs).borrow_mut();
        let i = c.len;
        assert!(i < c.bytes.len());
        c.bytes[i] = byte;
        c.len += 1;
    });
}
pub fn on_tick(now: u32) {
    let (drain, ack) = free(|cs| {
        let mut c = CAPTURE.borrow(cs).borrow_mut();
        if let Some(control) = uart_io::control() {
            match control {
                1 => c.requested = true,
                2 => c.diagnostic_ack_requested = true,
                _ => panic!("bad TX fixture control"),
            }
        }
        let waiting = gate::uart_probe_tx_ready_waiting();
        if c.requested && waiting {
            let start = *c.first_space.get_or_insert(now);
            if now.wrapping_sub(start) >= 25 && c.drain_started.is_none() {
                c.drain_started = Some(now);
            }
        }
        if c.len == TOTAL && gate::queue_probe_waiting(4, 0) {
            c.idle_seen = true;
        }
        let ack = c.diagnostic_ack_requested
            && !c.diagnostic_idle_seen
            && gate::queue_probe_waiting(4, 1);
        if ack {
            c.diagnostic_idle_seen = true;
        }
        (c.drain_started.is_some(), ack)
    });
    // Release the capture borrow before the sink calls observe_byte.
    if drain {
        uart_io::transmit();
    }
    if ack {
        uart_io::receive_control(&[2]);
        gate::uart_irq(UartRole::CncUart);
    }
    gate::uart_irq(UartRole::AppUart);
}
pub fn verified() -> bool {
    free(|cs| {
        let c = CAPTURE.borrow(cs).borrow();
        if c.len != TOTAL
            || !c.idle_seen
            || !c.diagnostic_idle_seen
            || !gate::queue_probe_waiting(4, 0)
            || !matches!((c.first_space,c.drain_started),(Some(a),Some(b)) if b.wrapping_sub(a)>=25)
        {
            return false;
        }
        if !c.bytes[..1024].iter().all(|b| *b == 0x5a)
            || !c.bytes[1024..1536].iter().all(|b| *b == 0x33)
        {
            return false;
        }
        let mut at = 1536;
        for n in 0..7 {
            if c.bytes[at..at + 4] != [b'R', b'0' + n, b'\r', b'\n'] {
                return false;
            }
            at += 4;
        }
        if &c.bytes[at..at + 4] != b"D1\r\n" {
            return false;
        }
        at += 4;
        if &c.bytes[at..at + STAT.len()] != STAT {
            return false;
        }
        at += STAT.len();
        if &c.bytes[at..at + 4] != b"D2\r\n" {
            return false;
        }
        at += 4;
        for n in 0..8 {
            if c.bytes[at..at + 4] != [b'A', b'0' + n, b'\r', b'\n'] {
                return false;
            }
            at += 4;
        }
        &c.bytes[at..at + 8] == b"D3\r\nR8\r\n"
    })
}
pub fn receipt() -> (usize, bool, bool, u32, u32) {
    free(|cs| {
        let c = CAPTURE.borrow(cs).borrow();
        (
            c.len,
            c.idle_seen,
            c.diagnostic_idle_seen,
            c.first_space.unwrap_or(0),
            c.drain_started.unwrap_or(0),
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
    ] {
        b.define(slot, kind).unwrap();
    }
    for pid in 1..=4 {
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
        b.grant(3, HEALTH, op).unwrap();
    }
    b.grant(2, REL, Operation::QueueSend).unwrap();
    b.grant(4, REL, Operation::QueueReceive).unwrap();
    b.grant(2, DIAG, Operation::LogSubmit).unwrap();
    b.grant(4, DIAG, Operation::LogDrain).unwrap();
    for op in [Operation::UartWrite, Operation::UartWaitTx] {
        b.grant(4, APP, op).unwrap();
    }
    b.grant(2, APP, Operation::UartWrite).unwrap();
    b.grant(3, APP, Operation::UartStats).unwrap();
    b.grant(3, CNC, Operation::UartWrite).unwrap();
    b.grant(3, CNC, Operation::UartRead).unwrap();
    b.grant(3, CNC, Operation::UartWaitRx).unwrap();
    b.grant(3, REL, Operation::QueueSend).unwrap();
    b.grant(3, DIAG, Operation::LogSubmit).unwrap();
    b.grant(1, REQUEST, Operation::RpcAccept).unwrap();
    b.grant(1, REPLY, Operation::RpcReply).unwrap();
    b.grant(2, REQUEST, Operation::RpcSubmit).unwrap();
    b.grant(2, REPLY, Operation::RpcWait).unwrap();
    b.grant(2, READY, Operation::SignalGive).unwrap();
    b.grant(3, READY, Operation::SignalWait).unwrap();
    b.finish()
}
pub fn register() {
    let mut domains = [
        F411_DOMAINS[0],
        F411_DOMAINS[1],
        F411_DOMAINS[2],
        F411_DOMAINS[4],
    ];
    for d in &mut domains {
        d.permissions = Domain::PROBE | Domain::CLOCK | Domain::SIGNAL;
    }
    let images = [
        unsafe { BootImage::zeroed(domains[0], 5, server).unwrap() },
        unsafe { BootImage::zeroed(domains[1], 1, command).unwrap() },
        unsafe { BootImage::zeroed(domains[2], 4, controller).unwrap() },
        unsafe { BootImage::zeroed(domains[3], 3, transmitter).unwrap() },
    ];
    let ids = crate::task::scheduler::preview_boot_images(&images).unwrap();
    assert_eq!(ids, [1, 2, 3, 4]);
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
            members: 30,
            manager: 3,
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
struct DryIo;
impl SenderIo for DryIo {
    fn ready(&self, _: SenderTransport) -> bool {
        true
    }
    fn line(&mut self, _: SenderTransport, _: u32, _: &[u8]) -> Result<(), SendError> {
        Err(SendError::Unavailable)
    }
    fn realtime(&mut self, _: SenderTransport, _: u32, _: u8) -> Result<(), SendError> {
        Err(SendError::Unavailable)
    }
}
fn server(state: &'static mut SenderPrivate) -> ! {
    protected();
    state.runtime_online = true;
    let mut packet = [0; 204];
    let mut response = [0; 192];
    loop {
        gate::heartbeat_own(HEALTH).unwrap();
        match gate::rpc_accept(REQUEST, &mut packet, Wait::Poll) {
            Ok(r) => {
                let now = gate::clock_now(CLOCK).unwrap();
                let n = cnc_rpc::dispatch(
                    state,
                    r.opcode,
                    r.payload(&packet).unwrap(),
                    now,
                    &mut DryIo,
                    &mut response,
                );
                gate::rpc_reply(REPLY, r.id, &response[..n]).unwrap();
            }
            Err(e) => assert_eq!(e.code, E::TimedOut),
        }
        gate::clock_sleep(CLOCK, 20).unwrap();
    }
}
#[inline(never)]
fn request(state: &mut CommandPrivate, request: Request<'_>) -> Response {
    gate::heartbeat_own(HEALTH).unwrap();
    let (op, n) = request.encode(&mut state.line).unwrap();
    let id = gate::rpc_submit(REQUEST, op, &state.line[..n], Wait::For(200)).unwrap();
    let r = gate::rpc_wait_reply(REPLY, id, &mut state.incoming, Wait::For(200)).unwrap();
    gate::heartbeat_own(HEALTH).unwrap();
    Response::decode(r.payload(&state.incoming).unwrap()).unwrap()
}
#[inline(never)]
fn unit(state: &mut CommandPrivate, command: Request<'_>) {
    assert!(matches!(request(state, command), Response::Unit));
}
#[inline(never)]
fn load_line(state: &mut CommandPrivate, line: &str) {
    assert!(matches!(
        request(state, Request::LoadLine(line)),
        Response::Load(_)
    ));
}
#[inline(never)]
fn snapshot(state: &mut CommandPrivate) -> Snapshot {
    let Response::Snapshot(s) = request(state, Request::Snapshot) else {
        panic!("missing snapshot");
    };
    s
}
fn command(state: &'static mut CommandPrivate) -> ! {
    protected();
    assert_eq!(gate::call(gate::PROBE_START, 0, 0, 0), 0);
    gate::heartbeat_own(HEALTH).unwrap();
    state.output.fill(0x5a);
    for _ in 0..2 {
        assert_eq!(
            gate::uart_write(APP, &state.output, Wait::Poll).unwrap(),
            512
        );
    }
    state.output.fill(0x33);
    gate::queue_send(REL, 0, &state.output, Wait::Poll).unwrap();
    for n in 0..7 {
        state.output[..4].copy_from_slice(&[b'R', b'0' + n, b'\r', b'\n']);
        gate::queue_send(REL, 0, &state.output[..4], Wait::Poll).unwrap();
    }
    assert!(gate::log_submit(DIAG, b"D1\r\n").unwrap());
    assert!(gate::log_submit(DIAG, b"D2\r\n").unwrap());
    unit(state, Request::BeginLoad);
    for line in ["G1 X1", "G1 X2"] {
        load_line(state, line);
    }
    unit(state, Request::EndLoad);
    unit(state, Request::SetTransport(SenderTransport::Bridge));
    let s = snapshot(state);
    assert_eq!(s.sender.job_lines, 2);
    unit(state, Request::Clear);
    publish(state, &s);
    gate::give_signal(READY).unwrap();
    loop {
        gate::heartbeat_own(HEALTH).unwrap();
        gate::clock_sleep(CLOCK, 100).unwrap();
    }
}
#[inline(never)]
fn publish(state: &mut CommandPrivate, snapshot: &Snapshot) {
    let record = crate::cnc_output::stat(&mut state.output, snapshot).unwrap();
    assert_eq!(record, STAT);
    gate::queue_send(REL, 0, record, Wait::For(200)).unwrap();
    state.output.fill(0xCC);
}
fn transmitter(state: &'static mut TxPrivate) -> ! {
    protected();
    tx_worker::run(
        &mut state.record,
        &mut ServiceIo {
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
fn controller(state: &'static mut HealthPrivate) -> ! {
    protected();
    loop {
        gate::heartbeat_own(HEALTH).unwrap();
        match gate::wait_signal(READY, Wait::For(100)) {
            Ok(()) => break,
            Err(e) => assert_eq!(e.code, E::TimedOut),
        }
    }
    gate::uart_write(CNC, &[1], Wait::Poll).unwrap();
    loop {
        gate::heartbeat_own(HEALTH).unwrap();
        let s = gate::uart_stats(APP).unwrap();
        if s.tx_bytes as usize == FIRST && s.tx_pending == 0 {
            break;
        }
        gate::clock_sleep(CLOCK, 100).unwrap();
    }
    late_diagnostic(state);
    loop {
        gate::heartbeat_own(HEALTH).unwrap();
        let s = gate::uart_stats(APP).unwrap();
        if s.tx_bytes as usize == TOTAL && s.tx_pending == 0 {
            break;
        }
        gate::clock_sleep(CLOCK, 100).unwrap();
    }
    for _ in 0..12 {
        gate::heartbeat_own(HEALTH).unwrap();
        gate::clock_sleep(CLOCK, 100).unwrap();
    }
    let task = gate::health_task_info(HEALTH, 4).unwrap();
    assert!(task.heartbeat_registered && task.heartbeat_age_ticks < 1000);
    let mut complete = false;
    for _ in 0..32 {
        if gate::health_sample_stack(HEALTH, 4).unwrap().complete() {
            complete = true;
            break;
        }
    }
    assert!(complete);
    let task = gate::health_task_info(HEALTH, 4).unwrap();
    assert!(task.stack_free_low_water_words > 0);
    assert_eq!(gate::call(gate::PROBE_WAIT_STATS, 4, 0, 0), 1);
    let _ = gate::call(gate::PROBE_RESULT, 0, 0, 0);
    loop {
        core::hint::spin_loop();
    }
}
#[inline(never)]
fn late_diagnostic(state: &mut HealthPrivate) {
    for n in 0..8 {
        state.output[..4].copy_from_slice(&[b'A', b'0' + n, b'\r', b'\n']);
        gate::queue_send(REL, 0, &state.output[..4], Wait::For(100)).unwrap();
    }
    gate::uart_write(CNC, &[2], Wait::Poll).unwrap();
    // The fixed IRQ only acknowledges after observing the actual Log wait.
    assert_eq!(
        gate::uart_read(CNC, &mut state.output[..1], Wait::For(200)),
        Ok(1)
    );
    assert_eq!(state.output[0], 2);
    assert!(gate::log_submit(DIAG, b"D3\r\n").unwrap());
    gate::queue_send(REL, 0, b"R8\r\n", Wait::For(100)).unwrap();
}
