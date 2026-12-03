//! Dedicated protected queue workload. Nothing here is part of the reference APP.
use crate::{kernel as k, task::scheduler};
#[path = "task/queue_cost_state.rs"]
pub(crate) mod model;
use model::{Case, Record, SAMPLES, TARGET_TAG};
use core::{cell::UnsafeCell, sync::atomic::{AtomicU32, Ordering}};

pub const CLOCK: k::Handle = k::Handle::from_raw(0xC001_0700);
pub const READY: k::Handle = k::Handle::from_raw(0xC001_0102);
pub const HEALTH: k::Handle = k::Handle::from_raw(0xC001_0504);
pub const TARGET: k::Handle = k::Handle::from_raw(0xC001_0208);
pub const AUX: k::Handle = k::Handle::from_raw(0xC001_0209);
pub const ACK: k::Handle = k::Handle::from_raw(0xC001_020D);
const fn control(peer: usize) -> k::Handle {
    k::Handle::from_raw(0xC001_020A + peer as u32)
}

#[repr(C)]
struct Private<const ROLE: usize> {
    case: u32,
    payload: [u8; 512],
    packet: [u8; 520],
}
impl<const ROLE: usize> k::StaticTask for Private<ROLE> {
    const ENTRY: fn(&'static mut Self) -> ! = actor::<ROLE>;
}

#[repr(C)]
pub struct Store {
    pub selection: AtomicU32,
    pub status: AtomicU32,
    pub completed: AtomicU32,
    pub deferred: AtomicU32,
    active: UnsafeCell<u32>,
    start_switches: UnsafeCell<u32>,
    pids: UnsafeCell<[usize; 5]>,
    records: UnsafeCell<[Record; SAMPLES]>,
    returned: UnsafeCell<[u32; SAMPLES]>,
}
// Startup and halted debugger configure it; SVC and masked SysTick serialize
// runtime access. Priority-zero UART/TIM5 handlers never access this bank.
unsafe impl Sync for Store {}
#[used]
#[unsafe(no_mangle)]
pub static CORTEXOS_QUEUE_COST: Store = Store {
    selection: AtomicU32::new(u32::MAX), status: AtomicU32::new(0),
    completed: AtomicU32::new(0), deferred: AtomicU32::new(0),
    active: UnsafeCell::new(0), start_switches: UnsafeCell::new(0),
    pids: UnsafeCell::new([0; 5]), records: UnsafeCell::new([Record::new(); SAMPLES]),
    returned: UnsafeCell::new([u32::MAX; SAMPLES]),
};
const _: () = assert!(core::mem::size_of::<Store>() == 1100);

pub(crate) fn case() -> Case {
    Case::decode(CORTEXOS_QUEUE_COST.selection.load(Ordering::Acquire))
        .expect("explicit queue-cost case 0..31 required before startup")
}
pub(crate) fn caller() -> usize { unsafe { (*CORTEXOS_QUEUE_COST.pids.get())[0] } }
pub(crate) fn auxiliary_wait(pid: usize, deadline: u32, len: usize, wait: k::Wait, now: u32) -> k::Wait {
    let c = case();
    assert!(c.expired > 0 && len == 512);
    let pids = unsafe { &*CORTEXOS_QUEUE_COST.pids.get() };
    let peers = &pids[1..=c.expired as usize];
    assert!(peers.contains(&pid));
    let k::Wait::For(sampled_ticks) = wait else { panic!("auxiliary wait must be finite"); };
    k::Wait::For(model::auxiliary_remaining(deadline, now, sampled_ticks)
        .expect("auxiliary deadline missed before registration"))
}
pub(crate) fn selected(slot: usize, tag: u32) -> bool {
    scheduler::current_pid() == Some(caller()) && slot == model::TARGET
        && tag & 0xffff_0000 == TARGET_TAG && (1..=8).contains(&(tag & 0xffff))
}
pub(crate) fn with_record(f: impl FnOnce(&mut Record)) {
    if scheduler::current_pid() != Some(caller()) { return; }
    let active = unsafe { *CORTEXOS_QUEUE_COST.active.get() };
    if (1..=8).contains(&active) {
        f(unsafe { &mut (*CORTEXOS_QUEUE_COST.records.get())[(active - 1) as usize] });
    }
}
pub(crate) fn start_marker(arena: usize, switches: u32) {
    if arena == k::F411_DOMAINS[1].arena.start {
        unsafe { CORTEXOS_QUEUE_COST.start_switches.get().write(switches); }
    }
}
pub(crate) fn begin_target(slot: usize, tag: u32, payload: usize, wait: k::Wait) {
    #[cfg(feature = "mpu-svc-stages")]
    if !selected(slot, tag) { cortexos_timing_runtime::stages::discard(); }
    if !selected(slot, tag) { return; }
    let sequence = tag & 0xffff;
    assert_eq!(CORTEXOS_QUEUE_COST.completed.load(Ordering::Acquire) + 1, sequence);
    assert_eq!(unsafe { *CORTEXOS_QUEUE_COST.active.get() }, 0);
    unsafe { CORTEXOS_QUEUE_COST.active.get().write(sequence); }
    with_record(|r| {
        *r = Record::new(); r.case = case().id; r.sequence = sequence;
        r.pid = caller() as u32; r.slot = slot as u32; r.tag = tag;
        r.payload = payload as u32;
        (r.wait_kind, r.wait_ticks) = match wait {
            k::Wait::Poll => (0, 0), k::Wait::For(t) => (1, t), k::Wait::Forever => (2, 0),
        };
        r.start_switches = unsafe { *CORTEXOS_QUEUE_COST.start_switches.get() };
        r.phase = cortexos_timing_runtime::envelope_phase();
        let (occupied, receivers, senders, due) = crate::task::protection::queue_cost_snapshot();
        r.occupied = occupied; r.receivers = receivers; r.senders = senders; r.due = due;
        assert!(r.state_matches(case()));
    });
}
#[inline(always)]
pub(crate) fn q(point: usize) {
    #[cfg(feature = "mpu-queue-cost-fine")]
    {
        core::sync::atomic::compiler_fence(Ordering::SeqCst);
        let cycles = cortex_m::peripheral::DWT::cycle_count();
        with_record(|r| r.stamp(point, cycles));
        core::sync::atomic::compiler_fence(Ordering::SeqCst);
    }
    #[cfg(not(feature = "mpu-queue-cost-fine"))]
    let _ = point;
}
pub(crate) fn outcome(status: u32, outcome: u32) {
    with_record(|r| { r.status = status; r.outcome = outcome; });
}
pub(crate) fn work(expired: bool) {
    with_record(|r| if r.handler_cycles == 0 {
        if expired { r.expired += 1; } else { r.pumps += 1; }
    });
}
pub(crate) fn thread_return(sequence: u32, status: u32) {
    if scheduler::current_pid() != Some(caller()) { return; }
    assert!((1..=8).contains(&sequence));
    assert_eq!(CORTEXOS_QUEUE_COST.completed.load(Ordering::Acquire), sequence);
    let index = (sequence - 1) as usize;
    unsafe {
        assert_eq!((*CORTEXOS_QUEUE_COST.returned.get())[index], u32::MAX);
        (*CORTEXOS_QUEUE_COST.returned.get())[index] = status;
    }
    if sequence == 8 { CORTEXOS_QUEUE_COST.status.store(2, Ordering::Release); }
}
pub(crate) fn thread_done(bytes: &[u8]) {
    assert_eq!(scheduler::current_pid(), Some(caller()));
    assert_eq!(bytes, b"done");
    assert_eq!(CORTEXOS_QUEUE_COST.status.load(Ordering::Acquire), 2);
    assert_eq!(CORTEXOS_QUEUE_COST.completed.load(Ordering::Acquire), 8);
    CORTEXOS_QUEUE_COST.status.store(3, Ordering::Release);
}
pub(crate) fn verify_complete() {
    assert_eq!(CORTEXOS_QUEUE_COST.status.load(Ordering::Acquire), 3);
    assert_eq!(CORTEXOS_QUEUE_COST.completed.load(Ordering::Acquire), 8);
    assert_eq!(unsafe { *CORTEXOS_QUEUE_COST.active.get() }, 0);
    assert!(!scheduler::has_trace_hook());
    let c = case();
    assert_eq!(CORTEXOS_QUEUE_COST.deferred.load(Ordering::Acquire), if c.expired > 0 { 8 } else { 0 });
    for (index, r) in unsafe { &*CORTEXOS_QUEUE_COST.records.get() }.iter().enumerate() {
        assert_eq!(r.sequence, index as u32 + 1);
        assert_eq!(r.valid, 1); assert!(r.state_matches(c));
        assert_eq!(r.outcome, c.expected_outcome()); assert_eq!(r.expired, c.expired);
        let expected = if c.occupied == 8 { 15 } else { 0 };
        assert_eq!(unsafe { (*CORTEXOS_QUEUE_COST.returned.get())[index] }, expected);
    }
}
pub(crate) fn record(index: usize) -> Record {
    assert!(index < SAMPLES);
    unsafe { (*CORTEXOS_QUEUE_COST.records.get())[index] }
}
pub(crate) fn returned(index: usize) -> u32 {
    assert!(index < SAMPLES);
    unsafe { (*CORTEXOS_QUEUE_COST.returned.get())[index] }
}
pub(crate) extern "C" fn handler(cycles: u32) {
    with_record(|r| { if r.handler_cycles == 0 { r.handler_cycles = cycles; } });
}
pub(crate) fn end_marker(arena: usize, cycles: u32, ticks: u32, flags: u32, switches: u32) {
    if arena != k::F411_DOMAINS[1].arena.start { return; }
    with_record(|r| {
        assert_eq!(r.valid, 0); r.envelope_cycles = cycles; r.envelope_ticks = ticks;
        r.envelope_flags = flags; r.end_switches = switches;
        assert!(r.state_matches(case())); assert_eq!(r.phase, 2);
        assert_eq!(r.outcome, case().expected_outcome());
        assert_eq!(r.expired, case().expired);
        assert_ne!(r.handler_cycles, 0);
        #[cfg(feature = "mpu-queue-cost-fine")]
        assert!(r.q_deltas().is_some());
        r.valid = 1;
    });
    let active = unsafe { *CORTEXOS_QUEUE_COST.active.get() };
    if active != 0 {
        CORTEXOS_QUEUE_COST.completed.store(active, Ordering::Release);
        unsafe { CORTEXOS_QUEUE_COST.active.get().write(0); }
    }
}

#[inline(never)]
fn images() -> [k::BootImage; 5] {
    // All private types consist only of integers and byte arrays.
    unsafe { [
        k::BootImage::zeroed_static::<Private<0>>(k::F411_DOMAINS[1], 1).unwrap(),
        k::BootImage::zeroed_static::<Private<1>>(k::F411_DOMAINS[0], 2).unwrap(),
        k::BootImage::zeroed_static::<Private<2>>(k::F411_DOMAINS[3], 3).unwrap(),
        k::BootImage::zeroed_static::<Private<3>>(k::F411_DOMAINS[4], 4).unwrap(),
        k::BootImage::zeroed_static::<Private<4>>(k::F411_DOMAINS[2], 5).unwrap(),
    ] }
}

#[inline(never)]
pub(crate) fn register() -> Result<(), k::BootError> {
    let c = case();
    #[cfg(feature = "mpu-svc-stages")]
    cortexos_timing_runtime::stages::boot_filter(6);
    let images = images();
    let pids = k::plan_protected_images(&images).unwrap();
    commit(&images, &pids)?;
    // The image transaction has exclusively initialized and validated each range;
    // tasks have not started. Copy the boot selection into each private arena.
    for image in images {
        unsafe { (image.layout().state.start as *mut u32).write(c.id); }
    }
    unsafe { CORTEXOS_QUEUE_COST.pids.get().write(pids); }
    CORTEXOS_QUEUE_COST.status.store(1, Ordering::Release);
    Ok(())
}

#[inline(never)]
fn populate(b: &mut k::ServicePolicyBuilder<{k::MAX_SERVICE_OBJECTS}, {k::MAX_TASKS}>, pids: &[usize; 5]) {
    use k::{ServiceObjectKind as Kind, ServiceOperation as Op};
    for (slot, kind) in [(0, Kind::Clock), (2, Kind::Signal), (4, Kind::Health),
        (8, Kind::MessageQueue), (9, Kind::MessageQueue), (10, Kind::MessageQueue),
        (11, Kind::MessageQueue), (12, Kind::MessageQueue), (13, Kind::MessageQueue)] {
        b.define(slot, kind).unwrap();
    }
    for &pid in pids {
        for op in [Op::ClockNow, Op::ClockSleep] { b.grant(pid, CLOCK, op).unwrap(); }
        b.grant(pid, HEALTH, Op::HeartbeatOwn).unwrap();
    }
    b.grant(pids[4], HEALTH, Op::WatchdogFeed).unwrap();
    b.grant(pids[0], READY, Op::SignalWait).unwrap();
    for h in [TARGET, AUX, ACK, control(0), control(1), control(2)] {
        for op in [Op::QueueSend, Op::QueueReceive, Op::QueueInspect] {
            b.grant(pids[0], h, op).unwrap();
        }
    }
    for peer in 0..3 {
        b.grant(pids[peer + 1], control(peer), Op::QueueReceive).unwrap();
        b.grant(pids[peer + 1], ACK, Op::QueueSend).unwrap();
        b.grant(pids[peer + 1], TARGET, Op::QueueReceive).unwrap();
        b.grant(pids[peer + 1], TARGET, Op::QueueSend).unwrap();
        b.grant(pids[peer + 1], AUX, Op::QueueSend).unwrap();
    }
}

const CHANNELS: [k::ChannelSpec; 6] = [
        k::ChannelSpec { slot: 8, depth: 8, max_payload: 512 },
        k::ChannelSpec { slot: 9, depth: 8, max_payload: 512 },
        k::ChannelSpec { slot: 10, depth: 2, max_payload: 16 },
        k::ChannelSpec { slot: 11, depth: 2, max_payload: 16 },
        k::ChannelSpec { slot: 12, depth: 2, max_payload: 16 },
        k::ChannelSpec { slot: 13, depth: 8, max_payload: 16 },
];

#[inline(never)]
fn commit(images: &[k::BootImage; 5], pids: &[usize; 5]) -> Result<(), k::BootError> {
    let mut b = const { k::ServicePolicyBuilder::<{k::MAX_SERVICE_OBJECTS}, {k::MAX_TASKS}>::new() };
    populate(&mut b, pids);
    k::create_protected_health_system(images, pids, b.finish(), &CHANNELS, &[], &[],
        k::HealthSpec { slot: 4, members: pids.iter().fold(0, |m, p| m | (1 << p)),
            manager: pids[4], heartbeat_ms: 1000, watchdog_ms: Some(1500) })?;
    Ok(())
}

fn heartbeat() { k::heartbeat_own(HEALTH).unwrap(); }
fn pause(ticks: u32) { k::clock_sleep(CLOCK, ticks).unwrap(); }
fn drain(queue: k::Handle, packet: &mut [u8]) {
    while k::queue_receive(queue, packet, k::Wait::Poll).is_ok() {}
    assert_eq!(k::queue_inspect(queue).unwrap(), 0);
}
fn actor<const ROLE: usize>(s: &'static mut Private<ROLE>) -> ! {
    assert!(k::is_unprivileged_thread());
    s.payload.fill(0x5a);
    if ROLE == 0 { caller_task(s); }
    else if ROLE < 4 { peer_task(s); }
    loop { heartbeat(); let _ = k::watchdog_feed(HEALTH); pause(100); }
}
fn caller_task<const ROLE: usize>(s: &mut Private<ROLE>) {
    let c = Case::decode(s.case).unwrap();
    pause(200);
    for sequence in 1..=SAMPLES as u32 {
        heartbeat();
        drain(TARGET, &mut s.packet); drain(AUX, &mut s.packet);
        for _ in 0..c.occupied { k::queue_send(TARGET, 1, &s.payload[..130], k::Wait::Poll).unwrap(); }
        if c.expired > 0 {
            for _ in 0..8 { k::queue_send(AUX, 1, &s.payload, k::Wait::Poll).unwrap(); }
        }
        let deadline = k::clock_now(CLOCK).unwrap().wrapping_add(50);
        let action: u32 = if c.receivers > 0 { 1 } else if c.senders > 0 { 2 } else { 3 };
        let mut command = [0u8; 16];
        for (i, n) in [action, deadline, sequence, c.payload].into_iter().enumerate() {
            command[i * 4..i * 4 + 4].copy_from_slice(&n.to_le_bytes());
        }
        for peer in 0..c.peers() as usize { k::queue_send(control(peer), sequence, &command, k::Wait::Poll).unwrap(); }
        if c.peers() > 0 { k::wait_signal(READY, k::Wait::For(200)).unwrap(); }
        let result = k::queue_send(TARGET, TARGET_TAG | sequence, &s.payload[..c.payload as usize],
            if c.timed { k::Wait::For(100) } else { k::Wait::Poll });
        if c.occupied == 8 { assert!(result.is_err()); } else { result.unwrap(); }
        // Carry the actual Thread result through a bounded, validated service.
        let status = result.err().map_or(0, |e| e.code as u32);
        k::queue_send(ACK, 0x4341_0000 | sequence, &status.to_le_bytes(), k::Wait::Poll).unwrap();
        pause(120);
        let mut acknowledged = 0u32;
        for _ in 0..c.peers() + 1 {
            let reply = k::queue_receive(ACK, &mut s.packet, k::Wait::Poll).unwrap();
            assert_eq!(reply.len, 4);
            let value = u32::from_le_bytes(s.packet[8..12].try_into().unwrap());
            let bit = if reply.tag == 0x4341_0000 | sequence {
                assert_eq!(value, status); 1
            } else {
                assert!((1..=c.peers()).contains(&reply.tag));
                assert_eq!(value, sequence); 1 << reply.tag
            };
            assert_eq!(acknowledged & bit, 0); acknowledged |= bit;
        }
        assert_eq!(acknowledged, (1 << (c.peers() + 1)) - 1);
        assert_eq!(k::queue_inspect(ACK).unwrap(), 0);
    }
    k::queue_send(ACK, 0x444f_0008, b"done", k::Wait::Poll).unwrap();
    loop { heartbeat(); pause(100); }
}
fn peer_task<const ROLE: usize>(s: &mut Private<ROLE>) -> ! {
    loop {
        heartbeat();
        // Idle peers must not leave control-channel deadlines in the shared
        // wait table: those could expire in the target's one deferred scan.
        let message = match k::queue_receive(control(ROLE - 1), &mut s.packet, k::Wait::Poll) {
            Ok(message) => message,
            Err(error) => {
                assert_eq!(error.code, k::ServiceErrorCode::TimedOut);
                pause(5);
                continue;
            }
        };
        assert_eq!(message.len, 16);
        let mut words = [0; 4];
        for (i, word) in words.iter_mut().enumerate() {
            *word = u32::from_le_bytes(s.packet[8 + i * 4..12 + i * 4].try_into().unwrap());
        }
        let now = k::clock_now(CLOCK).unwrap();
        let ticks = words[1].wrapping_sub(now);
        assert!(ticks > 0 && ticks <= 50);
        match words[0] {
            1 => {
                match k::queue_receive(TARGET, &mut s.packet, k::Wait::For(ticks)) {
                    Ok(received) => {
                        assert_eq!(received.tag, TARGET_TAG | words[2]);
                        assert_eq!(received.len, words[3] as usize);
                        assert!(s.packet[8..8 + received.len].iter().all(|b| *b == 0x5a));
                    }
                    Err(error) => assert_eq!(error.code, k::ServiceErrorCode::TimedOut),
                }
            }
            2 | 3 => {
                // Only the dedicated auxiliary queue interprets this opaque tag
                // as a common deadline at actual wait registration.
                let tag = if words[0] == 3 { words[1] } else { 0x5045_0000 | words[2] };
                let error = k::queue_send(if words[0] == 2 { TARGET } else { AUX },
                    tag, &s.payload, k::Wait::For(ticks)).unwrap_err();
                assert_eq!(error.code, k::ServiceErrorCode::TimeoutNotSubmitted);
            }
            _ => panic!("invalid peer command"),
        }
        k::queue_send(ACK, ROLE as u32, &words[2].to_le_bytes(), k::Wait::Poll).unwrap();
    }
}
