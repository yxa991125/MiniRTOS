// Deliberately isolated acceptance tasks. Never substituted for the default APP.
use super::{
    domain::{CreateError, Domain, F411_DOMAINS, Region, TaskSpec},
    image::{BootImage, ImageError},
    protection as gate, scheduler,
    service_policy::{Handle, MAX_SERVICE_OBJECTS, ObjectKind, Operation, PolicyBuilder},
    syscall_abi::{self as abi, Error, ErrorCode, Operation as Call},
    wait::Wait,
};
use crate::{
    app_state::{CommandPrivate, HealthPrivate, RxPrivate, TxPrivate},
    cnc_state::SenderPrivate,
};
#[path = "rpc_probe.rs"]
mod rpc_probe;
#[path = "sender_probe.rs"]
mod sender_probe;

const SIGNAL: Handle = Handle::from_raw(0xC001_0100);
const PRIVATE_SIGNAL: Handle = Handle::from_raw(0xC001_0101);
const CLOCK_OBJECT: Handle = Handle::from_raw(0xC001_0702);
const NOISE_SIGNAL: Handle = Handle::from_raw(0xC001_0103);
const STRESS_SIGNAL: Handle = Handle::from_raw(0xC001_0107);
const STRESS_ACK: Handle = Handle::from_raw(0xC001_0108);
const STRESS_ROUNDS: usize = 10_000;
const COMMAND_QUEUE: Handle = Handle::from_raw(0xC001_0209);
const SECOND_QUEUE: Handle = Handle::from_raw(0xC001_020A);
const RX_GO: Handle = Handle::from_raw(0xC001_010B);
const MESSAGE_DONE: Handle = Handle::from_raw(0xC001_010C);
const CONSUME_GO: Handle = Handle::from_raw(0xC001_010D);
const DRAIN_GO: Handle = Handle::from_raw(0xC001_010E);
const IRQ_BLOCK: Handle = Handle::from_raw(0xC001_010F);
const CHANNEL_SPECS: [gate::ChannelSpec; 2] = [
    gate::ChannelSpec {
        slot: 9,
        depth: 8,
        max_payload: 192,
    },
    gate::ChannelSpec {
        slot: 10,
        depth: 1,
        max_payload: 192,
    },
];
const READY_SIGNALS: [Handle; 3] = [
    Handle::from_raw(0xC001_0104),
    Handle::from_raw(0xC001_0105),
    Handle::from_raw(0xC001_0106),
];

pub const CASE: &str = match option_env!("CORTEXOS_MPU_CASE") {
    Some(value) => value,
    None => "core",
};

#[repr(align(8))]
struct RejectedStack([u32; 64]);
static mut REJECTED_STACK: RejectedStack = RejectedStack([0; 64]);

fn rejected_stack(words: usize) -> &'static mut [u32] {
    // Every caller consumes the reference in a creation request which MUST fail.
    unsafe {
        core::slice::from_raw_parts_mut(core::ptr::addr_of_mut!(REJECTED_STACK.0).cast(), words)
    }
}

fn report(code: u32) -> ! {
    let _ = gate::call(gate::PROBE_RESULT, code, 0, 0);
    loop {
        core::hint::spin_loop();
    }
}

fn check(value: bool, code: u32) {
    if !value {
        report(code);
    }
}

fn rejected_entry(_: usize) -> ! {
    report(51)
}

pub fn register() {
    assert_eq!(
        gate::call_versioned(Call::ClockNow.selector(), 0, 0, 0).decode(),
        Err(Error::new(ErrorCode::WrongContext))
    );
    reject_legacy_creation();
    register_images();
    reject_legacy_overlaps();
}

#[inline(never)]
fn register_images() {
    let images = boot_images();
    reject_image_batches(&images);
    let pids = scheduler::preview_boot_images(&images).unwrap();
    assert_eq!(pids, [1, 2, 3, 4, 5]);
    reject_boot_services(&images, &pids);
    install_image_system(&images, &pids);
    reject_service_reinstallation();
    let header = unsafe { (F411_DOMAINS[0].arena.start as *const u32).read_volatile() };
    assert_eq!(
        scheduler::create_boot_images(&[images[0]]),
        Err(ImageError::Overlap)
    );
    assert_eq!(
        unsafe { (F411_DOMAINS[0].arena.start as *const u32).read_volatile() },
        header
    );
    for (index, image) in images.iter().enumerate() {
        let layout = image.layout();
        crate::log::emergency_write_fmt(format_args!(
            "MPU_IMAGE domain={} state={} data_capacity={} stack={}\r\n",
            index, layout.state.size, layout.data_capacity, layout.stack.size
        ));
    }
}

#[inline(never)]
fn install_image_system(images: &[BootImage; 5], pids: &[usize; 5]) {
    scheduler::set_trace_hook(Some(verify_boot_trace));
    if matches!(CASE, "rpc" | "sender") {
        rpc_probe::reject_config(images, pids);
        assert_eq!(
            gate::create_boot_system_with_rpc(
                images,
                pids,
                rpc_probe::policy(),
                &rpc_probe::CHANNELS,
                &rpc_probe::RPCS
            ),
            Ok(*pids)
        );
    } else {
        assert_eq!(
            gate::create_boot_system(images, pids, boot_policy(), &CHANNEL_SPECS),
            Ok(*pids)
        );
    }
    scheduler::set_trace_hook(None);
    assert_eq!(BOOT_TRACES.load(core::sync::atomic::Ordering::Relaxed), 5);
    crate::log::emergency_write_str(
        "MPU_BOOT_TRANSACTION rejected=10 published=5 traces_after_commit=5\r\n",
    );
}

#[inline(never)]
fn reject_service_reinstallation() {
    assert_eq!(
        gate::install_services(PolicyBuilder::new().finish()),
        Err(gate::InstallError::AlreadyInstalled)
    );
}

#[inline(never)]
pub fn reject_before_protection_init() {
    assert_eq!(
        scheduler::create_task_spec(TaskSpec::protected(
            rejected_entry,
            0,
            rejected_stack(64),
            1,
            F411_DOMAINS[0]
        )),
        Err(CreateError::UnsupportedProtection)
    );
}

#[inline(never)]
fn reject_legacy_creation() {
    assert!(gate::available(), "trusted boot must initialize the MPU");
    assert_eq!(
        scheduler::create_task_spec(TaskSpec::trusted(
            rejected_entry,
            0,
            rejected_stack(64),
            scheduler::MAX_PRIORITY as u8
        )),
        Err(CreateError::InvalidPriority)
    );
    assert_eq!(
        scheduler::create_task_spec(TaskSpec::trusted(rejected_entry, 0, rejected_stack(16), 1)),
        Err(CreateError::InvalidMemory)
    );
    assert_eq!(
        scheduler::create_task_spec(TaskSpec::protected(
            rejected_entry,
            0,
            rejected_stack(64),
            1,
            F411_DOMAINS[0]
        )),
        Err(CreateError::InvalidMemory)
    );
}

fn probe_domains() -> [Domain; 5] {
    let mut domains = F411_DOMAINS;
    for domain in &mut domains {
        domain.permissions = Domain::CLOCK | Domain::SIGNAL | Domain::PROBE;
    }
    domains[0].permissions |= Domain::ECHO;
    // These actors contain inline FP tests: their compiler prologues also use
    // VPUSH before the negative-case branches, so those fixtures need the grant.
    if !matches!(CASE, "rpc" | "sender") {
        domains[0].permissions |= Domain::FPU;
        domains[1].permissions |= Domain::FPU;
    }
    domains
}

#[inline(never)]
fn boot_images() -> [BootImage; 5] {
    let domains = probe_domains();
    // These real business layouts recursively contain only zero-valid integers,
    // byte arrays and bools. No large Sender temporary is constructed on MSP.
    unsafe {
        if CASE == "sender" {
            return [
                BootImage::zeroed(domains[0], 2, sender_probe::server).unwrap(),
                BootImage::zeroed(domains[1], 1, sender_probe::client).unwrap(),
                BootImage::zeroed(domains[2], 3, rpc_probe::parked::<HealthPrivate>).unwrap(),
                BootImage::zeroed(domains[3], 4, rpc_probe::parked::<RxPrivate>).unwrap(),
                BootImage::zeroed(domains[4], 5, rpc_probe::parked::<TxPrivate>).unwrap(),
            ];
        }
        if CASE == "rpc" {
            return [
                BootImage::zeroed(domains[0], 2, rpc_probe::server).unwrap(),
                BootImage::zeroed(domains[1], 1, rpc_probe::client).unwrap(),
                BootImage::zeroed(domains[2], 3, rpc_probe::peer).unwrap(),
                BootImage::zeroed(domains[3], 4, rpc_probe::parked::<RxPrivate>).unwrap(),
                BootImage::zeroed(domains[4], 5, rpc_probe::parked::<TxPrivate>).unwrap(),
            ];
        }
        [
            BootImage::zeroed(domains[0], 1, sender_entry).unwrap(),
            BootImage::zeroed(domains[1], 2, command_entry).unwrap(),
            BootImage::zeroed(domains[2], 3, health_entry).unwrap(),
            BootImage::zeroed(domains[3], 4, rx_entry).unwrap(),
            BootImage::zeroed(domains[4], 5, tx_entry).unwrap(),
        ]
    }
}

#[inline(never)]
fn reject_image_batches(images: &[BootImage; 5]) {
    let domains = probe_domains();
    let mut pids = [usize::MAX; scheduler::MAX_TASKS];
    let creates = scheduler::trace_counters().task_creates;
    assert_eq!(scheduler::list_tasks(&mut pids), 1);
    for domain in domains {
        unsafe {
            (domain.arena.start as *mut u32).write_volatile(0x1234_ABCD);
        }
    }
    let mut invalid = *images;
    invalid[4] =
        unsafe { BootImage::zeroed(domains[4], scheduler::MAX_PRIORITY as u8, tx_entry).unwrap() };
    assert_eq!(
        scheduler::create_boot_images(&invalid),
        Err(ImageError::InvalidPriority)
    );
    invalid[4] = images[0];
    assert_eq!(
        scheduler::create_boot_images(&invalid),
        Err(ImageError::Overlap)
    );
    invalid[4] = unsafe {
        BootImage::zeroed(
            Domain {
                arena: Region {
                    start: 0x2002_0000,
                    size: 4096,
                },
                stack: Region {
                    start: 0x2002_0800,
                    size: 2048,
                },
                permissions: 0,
            },
            1,
            tx_entry,
        )
        .unwrap()
    };
    assert_eq!(
        scheduler::create_boot_images(&invalid),
        Err(ImageError::InvalidDomain)
    );
    assert_eq!(
        scheduler::create_boot_images(&[images[0]; scheduler::MAX_TASKS]),
        Err(ImageError::TaskCapacity)
    );
    assert_eq!(scheduler::list_tasks(&mut pids), 1);
    assert_eq!(scheduler::trace_counters().task_creates, creates);
    for domain in domains {
        assert_eq!(
            unsafe { (domain.arena.start as *const u32).read_volatile() },
            0x1234_ABCD
        );
    }
}

#[inline(never)]
fn reject_legacy_overlaps() {
    let domains = probe_domains();
    // These slices are disjoint from live task data/stacks. The arena policy,
    // not Rust reference aliasing, must reject the overlapping assignments.
    let overlapping = Domain {
        stack: Region {
            start: domains[0].arena.start + 16 * 1024,
            size: 4096,
        },
        ..domains[0]
    };
    let stack = unsafe {
        core::slice::from_raw_parts_mut(
            (overlapping.stack.start + 32) as *mut u32,
            (overlapping.stack.size - 32) / 4,
        )
    };
    assert_eq!(
        scheduler::create_task_spec(TaskSpec::protected(
            rejected_entry,
            0,
            stack,
            1,
            overlapping
        )),
        Err(CreateError::OverlappingMemory)
    );
    let stack = unsafe { core::slice::from_raw_parts_mut(overlapping.stack.start as *mut u32, 64) };
    assert_eq!(
        scheduler::create_task_spec(TaskSpec::trusted(rejected_entry, 0, stack, 1)),
        Err(CreateError::OverlappingMemory)
    );
    // Validate a rejected descriptor without allocating another stack reference.
    assert!(
        !Domain {
            arena: Region {
                start: 0x2001_0001,
                size: 32768
            },
            ..domains[0]
        }
        .valid()
    );
}

static BOOT_TRACES: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

fn verify_boot_trace(event: super::diagnostics::TraceEvent) {
    assert_eq!(event.kind, super::diagnostics::TraceEventKind::TaskCreate);
    let mut tasks = [0; scheduler::MAX_TASKS];
    assert_eq!(scheduler::list_tasks(&mut tasks), 6);
    assert!(gate::probe_services_installed());
    BOOT_TRACES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
}

#[inline(never)]
fn queue_fixture_policy(pid: usize) -> gate::ServicePolicy {
    let mut policy = PolicyBuilder::<MAX_SERVICE_OBJECTS, { scheduler::MAX_TASKS }>::new();
    for slot in [9, 10] {
        let queue = policy.define(slot, ObjectKind::MessageQueue).unwrap();
        policy.grant(pid, queue, Operation::QueueSend).unwrap();
    }
    policy.finish()
}

#[inline(never)]
fn reject_boot_services(images: &[BootImage; 5], pids: &[usize; 5]) {
    let creates = scheduler::trace_counters().task_creates;
    let mut tasks = [0; scheduler::MAX_TASKS];
    let idle = scheduler::task_diagnostics(0).unwrap().state;
    for case in 0..10 {
        if case < 8 {
            reject_one_boot_service(images, pids, case);
        } else {
            reject_boot_budget(images, pids, case == 8);
        }
        assert_eq!(scheduler::list_tasks(&mut tasks), 1);
        assert_eq!(scheduler::task_diagnostics(0).unwrap().state, idle);
        assert_eq!(scheduler::trace_counters().task_creates, creates);
        assert_eq!(scheduler::preview_boot_images(images), Ok(*pids));
        for domain in probe_domains() {
            assert_eq!(
                unsafe { (domain.arena.start as *const u32).read_volatile() },
                0x1234_ABCD
            );
        }
    }
}

#[inline(never)]
fn reject_boot_budget(images: &[BootImage; 5], pids: &[usize; 5], bytes_first: bool) {
    let mut builder = PolicyBuilder::<MAX_SERVICE_OBJECTS, { scheduler::MAX_TASKS }>::new();
    let mut specs = [gate::ChannelSpec {
        slot: 0,
        depth: 8,
        max_payload: 32,
    }; 5];
    let count = if bytes_first { 3 } else { 5 };
    for (slot, spec) in specs[..count].iter_mut().enumerate() {
        let handle = builder.define(slot, ObjectKind::MessageQueue).unwrap();
        builder
            .grant(pids[0], handle, Operation::QueueSend)
            .unwrap();
        spec.slot = slot;
        if bytes_first {
            spec.max_payload = 512;
        }
    }
    assert_eq!(
        gate::create_boot_system(images, pids, builder.finish(), &specs[..count]),
        Err(gate::BootError::Services(
            gate::InstallError::ResourceCapacity
        ))
    );
}

#[inline(never)]
fn reject_one_boot_service(images: &[BootImage; 5], pids: &[usize; 5], case: usize) {
    use gate::{BootError, InstallError};
    let mut images = *images;
    let mut expected_pids = *pids;
    let mut bad = CHANNEL_SPECS;
    let mut count = 2;
    let mut principal = pids[0];
    let expected = match case {
        0 | 1 => {
            principal = if case == 0 {
                0
            } else {
                scheduler::MAX_TASKS - 1
            };
            BootError::Services(InstallError::InvalidPrincipal)
        }
        2 => {
            bad[1].depth = 9;
            BootError::Services(InstallError::ResourceCapacity)
        }
        3 => {
            bad[1] = bad[0];
            BootError::Services(InstallError::InvalidResource)
        }
        4 => {
            count = 1;
            BootError::Services(InstallError::InvalidResource)
        }
        5 => {
            bad[1].slot = 2;
            BootError::Services(InstallError::InvalidResource)
        }
        6 => {
            expected_pids[4] = pids[0];
            BootError::IdentityChanged
        }
        7 => {
            images[4].priority = scheduler::MAX_PRIORITY as u8;
            BootError::Images(ImageError::InvalidPriority)
        }
        _ => unreachable!(),
    };
    assert_eq!(
        gate::create_boot_system(
            &images,
            &expected_pids,
            queue_fixture_policy(principal),
            &bad[..count]
        ),
        Err(expected)
    );
}

#[inline(never)]
fn boot_policy() -> gate::ServicePolicy {
    reject_missing_principal();
    let mut services = PolicyBuilder::<MAX_SERVICE_OBJECTS, { scheduler::MAX_TASKS }>::new();
    populate_policy(&mut services);
    services.finish()
}

#[inline(never)]
fn reject_missing_principal() {
    let mut invalid = PolicyBuilder::<MAX_SERVICE_OBJECTS, { scheduler::MAX_TASKS }>::new();
    let handle = invalid.define(0, ObjectKind::Signal).unwrap();
    invalid
        .grant(scheduler::MAX_TASKS - 1, handle, Operation::SignalWait)
        .unwrap();
    assert_eq!(
        gate::install_services(invalid.finish()),
        Err(gate::InstallError::InvalidPrincipal)
    );
}

#[inline(never)]
fn populate_policy(services: &mut PolicyBuilder<MAX_SERVICE_OBJECTS, { scheduler::MAX_TASKS }>) {
    assert_eq!(services.define(0, ObjectKind::Signal), Ok(SIGNAL));
    assert_eq!(services.define(1, ObjectKind::Signal), Ok(PRIVATE_SIGNAL));
    assert_eq!(services.define(2, ObjectKind::Clock), Ok(CLOCK_OBJECT));
    assert_eq!(services.define(3, ObjectKind::Signal), Ok(NOISE_SIGNAL));
    services.grant(1, SIGNAL, Operation::SignalWait).unwrap();
    services.grant(2, SIGNAL, Operation::SignalGive).unwrap();
    services
        .grant(1, PRIVATE_SIGNAL, Operation::SignalWait)
        .unwrap();
    services
        .grant(1, PRIVATE_SIGNAL, Operation::SignalGive)
        .unwrap();
    services
        .grant(1, CLOCK_OBJECT, Operation::ClockNow)
        .unwrap();
    services
        .grant(1, CLOCK_OBJECT, Operation::ClockSleep)
        .unwrap();
    services
        .grant(1, CLOCK_OBJECT, Operation::ClockYield)
        .unwrap();
    services
        .grant(1, NOISE_SIGNAL, Operation::SignalWait)
        .unwrap();
    services
        .grant(2, NOISE_SIGNAL, Operation::SignalGive)
        .unwrap();
    for (index, handle) in READY_SIGNALS.into_iter().enumerate() {
        assert_eq!(services.define(4 + index, ObjectKind::Signal), Ok(handle));
        services.grant(1, handle, Operation::SignalWait).unwrap();
        services
            .grant(3 + index, handle, Operation::SignalGive)
            .unwrap();
    }
    assert_eq!(services.define(7, ObjectKind::Signal), Ok(STRESS_SIGNAL));
    assert_eq!(services.define(8, ObjectKind::Signal), Ok(STRESS_ACK));
    services
        .grant(1, STRESS_SIGNAL, Operation::SignalWait)
        .unwrap();
    services
        .grant(2, STRESS_SIGNAL, Operation::SignalGive)
        .unwrap();
    services
        .grant(2, STRESS_ACK, Operation::SignalWait)
        .unwrap();
    services
        .grant(1, STRESS_ACK, Operation::SignalGive)
        .unwrap();
    for (slot, handle) in [(9, COMMAND_QUEUE), (10, SECOND_QUEUE)] {
        assert_eq!(services.define(slot, ObjectKind::MessageQueue), Ok(handle));
        for operation in [
            Operation::QueueSend,
            Operation::QueueReceive,
            Operation::QueueInspect,
        ] {
            services.grant(1, handle, operation).unwrap();
        }
    }
    services
        .grant(2, COMMAND_QUEUE, Operation::QueueReceive)
        .unwrap();
    services
        .grant(2, SECOND_QUEUE, Operation::QueueSend)
        .unwrap();
    services
        .grant(4, COMMAND_QUEUE, Operation::QueueSend)
        .unwrap();
    for (slot, handle, producer, consumer) in [
        (11, RX_GO, 1, 4),
        (12, MESSAGE_DONE, 2, 1),
        (13, CONSUME_GO, 1, 2),
        (14, DRAIN_GO, 1, 2),
    ] {
        assert_eq!(services.define(slot, ObjectKind::Signal), Ok(handle));
        services
            .grant(producer, handle, Operation::SignalGive)
            .unwrap();
        services
            .grant(consumer, handle, Operation::SignalWait)
            .unwrap();
    }
    assert_eq!(services.define(15, ObjectKind::Signal), Ok(IRQ_BLOCK));
    services.grant(3, IRQ_BLOCK, Operation::SignalWait).unwrap();
    services
        .grant(3, CLOCK_OBJECT, Operation::ClockNow)
        .unwrap();
}

fn signal_wait(handle: Handle, ticks: u32) -> u32 {
    gate::call(gate::SIGNAL_WAIT, handle.raw(), ticks as usize, 0)
}

fn signal_give(handle: Handle) -> u32 {
    gate::call(gate::SIGNAL_GIVE, handle.raw(), 0, 0)
}

fn state_in_domain<T>(state: &T, index: usize) -> bool {
    let domain = F411_DOMAINS[index];
    domain
        .arena
        .contains(state as *const T as usize, core::mem::size_of::<T>())
        && !domain.stack.overlaps(Region {
            start: state as *const T as usize,
            size: core::mem::size_of::<T>(),
        })
        && cortex_m::register::control::read()
            .npriv()
            .is_unprivileged()
}

fn sender_entry(state: &'static mut SenderPrivate) -> ! {
    check(state_in_domain(state, 0), 40);
    check(
        state.job.job_lines == 0
            && state.job.arena_used == 0
            && state.job.arena.iter().all(|&v| v == 0)
            && !state.job.loading
            && state.core.state_code == 0
            && state.core.inflight_len == 0
            && state.core.last_response.iter().all(|&v| v == 0)
            && !state.runtime_online
            && state.transport_code == 0
            && state.bridge_sequence == 0,
        41,
    );
    check(state.job.push_line(b"G1X1").is_ok(), 42);
    let mut line = [0; crate::cnc_gcode::MAX_GCODE_LINE_LEN];
    check(
        state.job.copy_line(0, &mut line) == Some(4) && &line[..4] == b"G1X1",
        43,
    );
    state.bridge_sequence = 0x1122_3344;
    high(0);
    check(
        state.bridge_sequence == 0x1122_3344
            && state.job.job_lines == 1
            && state.job.copy_line(0, &mut line) == Some(4)
            && &line[..4] == b"G1X1",
        52,
    );
    report(0)
}

fn command_entry(state: &'static mut CommandPrivate) -> ! {
    check(
        state_in_domain(state, 1)
            && state.request_sequence == 0
            && state.line.iter().all(|&v| v == 0)
            && state.incoming.iter().all(|&v| v == 0)
            && state.output.iter().all(|&v| v == 0),
        44,
    );
    state.request_sequence = 0x2233_4455;
    state.line[..4].copy_from_slice(b"PING");
    low(1, state)
}

fn idle_image(handle: Handle) -> ! {
    check(signal_give(handle) == 0, 48);
    loop {
        gate::sleep(100);
    }
}

fn health_entry(state: &'static mut HealthPrivate) -> ! {
    check(
        state_in_domain(state, 2)
            && state.last_report == 0
            && state.last_diagnostics == 0
            && state.output.iter().all(|&v| v == 0),
        45,
    );
    state.last_report = 0x3344_5566;
    gate::sleep(1);
    check(state.last_report == 0x3344_5566, 53);
    check(signal_give(READY_SIGNALS[0]) == 0, 48);
    deadline_blocker()
}

#[inline(never)]
fn deadline_blocker() -> ! {
    check(
        gate::call(gate::PROBE_DEADLINE_ARM, 0, 0, 0) == gate::DENIED,
        212,
    );
    for _ in 0..6 {
        check(gate::wait_signal(IRQ_BLOCK, Wait::Forever).is_ok(), 210);
        let release = gate::call(gate::PROBE_DEADLINE_INFO, 1, 0, 0);
        check(release != gate::INVALID, 211);
        // A real higher-priority unprivileged task, not a Handler busy wait,
        // delays the completed caller while SysTick continues to advance.
        while !super::domain::reached(gate::clock_now(CLOCK_OBJECT).unwrap(), release) {
            core::hint::spin_loop();
        }
    }
    loop {
        gate::sleep(100);
    }
}

fn rx_entry(state: &'static mut RxPrivate) -> ! {
    check(
        state_in_domain(state, 3)
            && !state.assembler.has_partial_line()
            && state.rx_gap_events == 0
            && state.line_drops == 0
            && state.command_drops == 0,
        46,
    );
    let _ = state.assembler.push_byte(b'P');
    check(state.assembler.has_partial_line(), 49);
    state.line_drops = 0x4455_6677;
    gate::sleep(1);
    check(
        state.line_drops == 0x4455_6677 && state.assembler.has_partial_line(),
        54,
    );
    check(signal_give(READY_SIGNALS[1]) == 0, 48);
    rx_messages(state)
}

fn tx_entry(state: &'static mut TxPrivate) -> ! {
    check(
        state_in_domain(state, 4)
            && state.len == 0
            && state.sent == 0
            && state.record.iter().all(|&v| v == 0),
        47,
    );
    state.record[..4].copy_from_slice(b"PONG");
    state.len = 4;
    gate::sleep(1);
    check(state.len == 4 && &state.record[..4] == b"PONG", 55);
    idle_image(READY_SIGNALS[2])
}

fn high(arg: usize) {
    check(
        arg == 0
            && cortex_m::register::control::read()
                .npriv()
                .is_unprivileged(),
        1,
    );
    check(
        scheduler::create_boot_images::<0>(&[]) == Err(ImageError::PermissionDenied),
        57,
    );
    denied_boot_transaction();
    let mut bytes = *b"AbC";
    check(
        gate::call(gate::ECHO, 0, bytes.as_mut_ptr() as usize, bytes.len()) == 3
            && bytes == *b"aBc",
        2,
    );
    check(
        gate::call(gate::ECHO, 0, 0x2000_0000, 4) == gate::BAD_ADDRESS,
        3,
    );
    check(
        gate::call(gate::ECHO, 0, bytes.as_mut_ptr() as usize, 129) == gate::INVALID,
        4,
    );
    check(gate::call(999, 0, 0, 0) == gate::DENIED, 5);
    let boot_result: u32;
    unsafe {
        core::arch::asm!("svc 0", lateout("r0") boot_result, lateout("r1") _, lateout("r2") _, lateout("r3") _, lateout("r12") _, options(nostack));
    }
    check(boot_result == gate::DENIED, 6);
    check(
        gate::install_services(PolicyBuilder::new().finish())
            == Err(gate::InstallError::PermissionDenied),
        25,
    );
    check(signal_give(SIGNAL) == gate::DENIED, 26);
    for handle in [
        Handle::from_raw(0),
        Handle::from_raw(SIGNAL.raw() ^ 0x10000),
        Handle::from_raw(SIGNAL.raw() | 15),
        Handle::from_raw(SIGNAL.raw() ^ 0x300),
        CLOCK_OBJECT,
    ] {
        check(signal_wait(handle, 0) == gate::DENIED, 27);
    }
    check(signal_give(PRIVATE_SIGNAL) == 0, 28);
    check(
        signal_wait(PRIVATE_SIGNAL, 0x8000_0000) == gate::INVALID,
        29,
    );
    check(signal_wait(SIGNAL, 0) == gate::TIMEOUT, 30);
    check(signal_wait(PRIVATE_SIGNAL, 0) == 0, 31);
    check(signal_wait(PRIVATE_SIGNAL, 0) == gate::TIMEOUT, 32);
    native_request_tests();
    queue_boundary_tests();
    queue_address_tests();
    match CASE {
        "kernel" => unsafe {
            (0x2000_0000 as *mut u32).write_volatile(1);
        },
        "cross-domain" => unsafe {
            (0x2001_8000 as *mut u32).write_volatile(1);
        },
        "peripheral" => unsafe {
            (0x4000_0000 as *mut u32).write_volatile(1);
        },
        "guard" => unsafe {
            (0x2001_6000 as *mut u32).write_volatile(1);
        },
        "execute" => unsafe {
            let mut code = [0x4770u16; 4];
            let function: fn() = core::mem::transmute(code.as_mut_ptr() as usize | 1);
            function();
        },
        _ => {}
    }
    if !matches!(CASE, "core" | "stale-region") {
        report(7);
    }
    check(gate::call(gate::PROBE_START, 0, 0, 0) == 0, 15);
    if CASE == "stale-region" {
        // Keep the source blocked until the target actually executes; a one-tick
        // sleep can expire before PendSV under a slow/debug emulator.
        let _ = gate::wait_signal(SIGNAL, Wait::Forever);
        report(8);
    }
    check(signal_wait(SIGNAL, 0) == gate::TIMEOUT, 9);
    // Floating state must survive a switch to a different task using the FPU.
    unsafe {
        core::arch::asm!("vmov s16, {0}", in(reg) 0x1357_2468u32, out("s16") _, options(nostack));
    }
    let (result, saved_low, saved_fpscr): (u32, u32, u32);
    unsafe {
        // Keep the caller-saved FP register live across the SVC itself, not an
        // ordinary Rust call which is allowed to clobber S0 under AAPCS.
        core::arch::asm!(
            "vmov s0, {pattern}", "vmsr fpscr, {fpscr}", "svc 1",
            "vmov {low}, s0", "vmrs {status}, fpscr",
            pattern = in(reg) 0x2468_1357u32, fpscr = in(reg) 1u32 << 22,
            low = lateout(reg) saved_low, status = lateout(reg) saved_fpscr,
            inout("r0") gate::SIGNAL_WAIT => result, in("r1") SIGNAL.raw(),
            in("r2") 1usize, in("r3") 0usize, lateout("r12") _,
            out("s0") _, options(nostack));
    }
    check(result == gate::TIMEOUT, 10);
    check(saved_low == 0x2468_1357 && saved_fpscr == 1 << 22, 16);
    let mut saved: u32;
    unsafe {
        core::arch::asm!("vmov {0}, s16", out(reg) saved, options(nostack));
    }
    check(saved == 0x1357_2468, 11);
    // Synchronize by grants rather than assuming a particular CPU execution speed.
    check(signal_wait(SIGNAL, 10) == 0, 12);
    unsafe {
        core::arch::asm!("vmov {0}, s16", out(reg) saved, options(nostack));
    }
    check(saved == 0x1357_2468, 17);
    check(signal_wait(SIGNAL, 0) == gate::TIMEOUT, 13);
    check(signal_wait(SIGNAL, 10) == 0, 14);
    check(signal_wait(PRIVATE_SIGNAL, 0) == gate::TIMEOUT, 35);
    check(signal_wait(NOISE_SIGNAL, 0) == 0, 36);
    check(signal_wait(NOISE_SIGNAL, 0) == gate::TIMEOUT, 37);
    for handle in READY_SIGNALS {
        check(signal_wait(handle, 20) == 0, 50);
    }
    check(gate::clock_sleep(CLOCK_OBJECT, 0).is_ok(), 90);
    check(
        gate::wait_signal(PRIVATE_SIGNAL, Wait::For(1)).map_err(|e| e.code)
            == Err(ErrorCode::TimedOut),
        91,
    );
    irq_deadline_tests();
    queue_interleaving_tests();
    stress_waits();
}

#[inline(never)]
fn denied_boot_transaction() {
    check(
        gate::create_boot_system::<0>(&[], &[], PolicyBuilder::new().finish(), &[])
            == Err(gate::BootError::Images(ImageError::PermissionDenied)),
        191,
    );
}

static SCALARS: [u32; 6] = [
    u32::MAX,
    u32::MAX - 1,
    u32::MAX - 2,
    u32::MAX - 3,
    0x8000_0000,
    0,
];

#[inline(never)]
fn native_request_tests() {
    check(gate::clock_now(CLOCK_OBJECT).is_ok(), 80);
    check(
        gate::clock_now(SIGNAL).map_err(|e| e.code) == Err(ErrorCode::WrongType),
        81,
    );
    check(
        gate::clock_now(Handle::from_raw(0)).map_err(|e| e.code) == Err(ErrorCode::InvalidHandle),
        82,
    );
    check(
        gate::give_signal(SIGNAL).map_err(|e| e.code) == Err(ErrorCode::Denied),
        83,
    );
    check(gate::clock_yield(CLOCK_OBJECT).is_ok(), 84);
    check(
        gate::clock_sleep(CLOCK_OBJECT, u32::MAX).map_err(|e| e.code)
            == Err(ErrorCode::InvalidArgument),
        100,
    );
    for scalar in &SCALARS {
        check(
            gate::call_versioned(
                Call::ProbeScalar.selector(),
                0,
                scalar as *const u32 as usize,
                4,
            )
            .decode()
                == Ok(*scalar),
            85,
        );
    }
    for pointer in [
        0usize,
        0x2000_0000,
        0x2001_8000,
        0x2001_6000,
        0x2001_7FFE,
        0x0807_FFFE,
        usize::MAX - 1,
    ] {
        check(
            gate::call_versioned(Call::ProbeScalar.selector(), 0, pointer, 4)
                .decode()
                .map_err(|e| e.code)
                == Err(ErrorCode::BadAddress),
            86,
        );
    }
    check(
        gate::call_versioned(
            Call::ProbeScalar.selector(),
            0,
            SCALARS.as_ptr() as usize,
            3,
        )
        .decode()
            == Err(Error::detail(ErrorCode::InvalidArgument, 4)),
        87,
    );
    check(
        gate::call_versioned(abi::MAGIC | 2 << 8 | 1, CLOCK_OBJECT.raw(), 0, 0).decode()
            == Err(Error::detail(ErrorCode::UnsupportedVersion, 2)),
        88,
    );
    check(
        gate::call_versioned(abi::MAGIC | abi::VERSION << 8 | 239, 0, 0, 0).decode()
            == Err(Error::new(ErrorCode::UnsupportedOperation)),
        89,
    );
    check(
        gate::call_versioned(Call::ClockNow.selector(), CLOCK_OBJECT.raw(), 1, 0).decode()
            == Err(Error::new(ErrorCode::InvalidArgument)),
        92,
    );
    let bytes = [0u8, 0x78, 0x56, 0x34, 0x12];
    check(
        gate::call_versioned(
            Call::ProbeScalar.selector(),
            0,
            bytes[1..].as_ptr() as usize,
            4,
        )
        .decode()
            == Ok(0x1234_5678),
        93,
    );
    let (status, value): (u32, u32);
    unsafe {
        // R13 is the active Thread stack; unprivileged MRS PSP reads zero.
        core::arch::asm!("mov r2, sp", "sub r2, #8", "svc 1",
            inout("r0") Call::ProbeScalar.selector() => status, inout("r1") 0u32 => value,
            lateout("r2") _, in("r3") 4usize, lateout("r12") _, options(nostack));
    }
    check(
        (abi::Reply { status, value }).decode() == Err(Error::new(ErrorCode::BadAddress)),
        94,
    );
    check(gate::give_signal(PRIVATE_SIGNAL).is_ok(), 95);
    let invalid_wait = [3u32.to_le_bytes(), 0u32.to_le_bytes()];
    check(
        gate::call_versioned(
            Call::SignalWait.selector(),
            PRIVATE_SIGNAL.raw(),
            invalid_wait.as_ptr() as usize,
            8,
        )
        .decode()
            == Err(Error::new(ErrorCode::InvalidArgument)),
        96,
    );
    check(gate::wait_signal(PRIVATE_SIGNAL, Wait::Poll).is_ok(), 97);
    check(
        gate::wait_signal(PRIVATE_SIGNAL, Wait::Poll).map_err(|e| e.code)
            == Err(ErrorCode::TimedOut),
        98,
    );
}

#[inline(never)]
fn queue_boundary_tests() {
    let mut packet = [0xDD; 200];
    check(
        gate::queue_receive(COMMAND_QUEUE, &mut packet, Wait::Poll).map_err(|e| e.code)
            == Err(ErrorCode::TimedOut),
        110,
    );
    let mut bytes = [b'x'; 192];
    bytes[..5].copy_from_slice(b"ECHO ");
    for tag in 0..8 {
        check(
            gate::queue_send(COMMAND_QUEUE, tag, &bytes, Wait::Poll).is_ok(),
            111,
        );
    }
    bytes.fill(b'y');
    check(gate::queue_inspect(COMMAND_QUEUE) == Ok(8), 112);
    check(
        gate::queue_send(COMMAND_QUEUE, 99, b"full", Wait::Poll).map_err(|e| e.code)
            == Err(ErrorCode::TimeoutNotSubmitted),
        113,
    );
    check(
        gate::queue_send(COMMAND_QUEUE, 0, &[0; 193], Wait::Poll)
            == Err(Error::detail(ErrorCode::InvalidArgument, 192)),
        114,
    );
    let mut short = [0xCC; 16];
    check(
        gate::queue_receive(COMMAND_QUEUE, &mut short, Wait::Poll)
            == Err(Error::detail(ErrorCode::BufferTooSmall, 200))
            && short == [0xCC; 16],
        115,
    );
    let bad = abi::encode_receive(0x0800_0000, 200, Wait::Poll).unwrap();
    check(
        gate::call_versioned(
            Call::QueueReceive.selector(),
            COMMAND_QUEUE.raw(),
            bad.as_ptr() as usize,
            bad.len(),
        )
        .decode()
        .map_err(|e| e.code)
            == Err(ErrorCode::BadAddress),
        116,
    );
    check(gate::queue_inspect(COMMAND_QUEUE) == Ok(8), 117);
    for tag in 0..8 {
        let message = gate::queue_receive(COMMAND_QUEUE, &mut packet, Wait::Poll).unwrap();
        check(
            message.tag == tag
                && message.len == 192
                && &packet[8..13] == b"ECHO "
                && packet[13..].iter().all(|&v| v == b'x'),
            118,
        );
    }
    check(gate::queue_inspect(COMMAND_QUEUE) == Ok(0), 119);
    check(
        gate::queue_send(SECOND_QUEUE, 7, b"other", Wait::Poll).is_ok(),
        120,
    );
    check(
        gate::queue_receive(COMMAND_QUEUE, &mut packet, Wait::Poll).map_err(|e| e.code)
            == Err(ErrorCode::TimedOut),
        121,
    );
    check(
        gate::queue_receive(SECOND_QUEUE, &mut packet, Wait::Poll)
            .unwrap()
            .payload(&packet)
            == Some(&b"other"[..]),
        122,
    );
    check(
        gate::queue_send(CLOCK_OBJECT, 0, b"bad", Wait::Poll).map_err(|e| e.code)
            == Err(ErrorCode::WrongType),
        123,
    );
}

#[inline(never)]
fn queue_address_tests() {
    let mut packet = [0xDD; 200];
    check(
        gate::queue_send(SECOND_QUEUE, 700, b"FLASH", Wait::Poll).is_ok(),
        180,
    );
    for address in [
        0,
        0x2000_0000,
        0x2001_8000,
        0x4000_0000,
        0x2001_6000,
        0x2001_7FFF,
        usize::MAX - 3,
    ] {
        let send = abi::encode_send(address, 8, 701, Wait::Poll).unwrap();
        check(
            gate::call_versioned(
                Call::QueueSend.selector(),
                SECOND_QUEUE.raw(),
                send.as_ptr() as usize,
                send.len(),
            )
            .decode()
                == Err(Error::new(ErrorCode::BadAddress)),
            181,
        );
        let receive = abi::encode_receive(address, 8, Wait::Poll).unwrap();
        check(
            gate::call_versioned(
                Call::QueueReceive.selector(),
                SECOND_QUEUE.raw(),
                receive.as_ptr() as usize,
                receive.len(),
            )
            .decode()
                == Err(Error::new(ErrorCode::BadAddress)),
            182,
        );
        check(gate::queue_inspect(SECOND_QUEUE) == Ok(1), 183);
    }
    let mut request = abi::encode_receive(0, 200, Wait::Poll).unwrap();
    let (status, value): (u32, u32);
    // Form the forbidden address at the SVC instruction, not in an earlier
    // wrapper frame. R13 is the active Thread stack; unprivileged MRS PSP
    // reads zero. SP-8 lies in the newly stacked hardware frame.
    unsafe {
        core::arch::asm!("mov r12, sp", "sub r12, #8", "str r12, [r2]", "svc 1",
            inout("r0") Call::QueueReceive.selector() => status,
            inout("r1") SECOND_QUEUE.raw() => value,
            in("r2") request.as_mut_ptr(), in("r3") request.len(), lateout("r12") _, options(nostack));
    }
    check(
        (abi::Reply { status, value }).decode() == Err(Error::new(ErrorCode::BadAddress)),
        184,
    );
    let mut request = abi::encode_send(0, 4, 702, Wait::Poll).unwrap();
    let (status, value): (u32, u32);
    unsafe {
        core::arch::asm!("mov r12, sp", "sub r12, #8", "str r12, [r2]", "svc 1",
            inout("r0") Call::QueueSend.selector() => status,
            inout("r1") SECOND_QUEUE.raw() => value,
            in("r2") request.as_mut_ptr(), in("r3") request.len(), lateout("r12") _, options(nostack));
    }
    check(
        (abi::Reply { status, value }).decode() == Err(Error::new(ErrorCode::BadAddress)),
        185,
    );
    let over = abi::encode_receive(packet.as_mut_ptr() as usize, 521, Wait::Poll).unwrap();
    check(
        gate::call_versioned(
            Call::QueueReceive.selector(),
            SECOND_QUEUE.raw(),
            over.as_ptr() as usize,
            over.len(),
        )
        .decode()
            == Err(Error::detail(ErrorCode::InvalidArgument, 520)),
        186,
    );
    check(
        packet.iter().all(|&v| v == 0xDD) && gate::queue_inspect(SECOND_QUEUE) == Ok(1),
        187,
    );
    let received = gate::queue_receive(SECOND_QUEUE, &mut packet, Wait::Poll).unwrap();
    check(
        received.tag == 700
            && received.payload(&packet) == Some(&b"FLASH"[..])
            && packet[13..].iter().all(|&v| v == 0xDD),
        188,
    );
    check(
        gate::queue_send(SECOND_QUEUE, 703, &[], Wait::Poll).is_ok(),
        189,
    );
    let received = gate::queue_receive(SECOND_QUEUE, &mut packet, Wait::Poll).unwrap();
    check(
        received.tag == 703
            && received.len == 0
            && received.payload(&packet) == Some(&[][..])
            && gate::queue_inspect(SECOND_QUEUE) == Ok(0),
        190,
    );
}

#[inline(never)]
fn irq_deadline_tests() {
    check(
        gate::call(gate::PROBE_DEADLINE_ARM, 6, 0, 0) == gate::INVALID,
        235,
    );
    check(
        gate::call(gate::PROBE_DEADLINE_INFO, 99, 0, 0) == gate::INVALID,
        236,
    );
    check(
        gate::call(gate::PROBE_DEADLINE_FINISH, 0, 0, 0) == gate::INVALID,
        237,
    );
    for index in 0..6 {
        let receive = index < 3;
        let success = index % 3 == 0;
        if !receive {
            check(
                gate::queue_send(SECOND_QUEUE, 801, b"base", Wait::Poll).is_ok(),
                220,
            );
        }
        loop {
            let arm = gate::call(gate::PROBE_DEADLINE_ARM, index, 0, 0);
            if arm == 0 {
                break;
            }
            check(arm == gate::BUSY, 221);
            gate::sleep(1);
        }
        let mut packet = [0xCC; 200];
        if receive {
            let result = gate::queue_receive(SECOND_QUEUE, &mut packet, Wait::For(4));
            if success {
                let message = result.unwrap();
                check(
                    message.tag == 800 && message.payload(&packet) == Some(&b"irq"[..]),
                    222,
                );
                check(gate::queue_inspect(SECOND_QUEUE) == Ok(0), 223);
            } else {
                check(
                    result == Err(Error::new(ErrorCode::TimedOut)) && packet == [0xCC; 200],
                    224,
                );
                check(gate::queue_inspect(SECOND_QUEUE) == Ok(1), 225);
                let message = gate::queue_receive(SECOND_QUEUE, &mut packet, Wait::Poll).unwrap();
                check(
                    message.tag == 800 && message.payload(&packet) == Some(&b"irq"[..]),
                    226,
                );
            }
        } else {
            let result = gate::queue_send(SECOND_QUEUE, 802, b"pending", Wait::For(4));
            if success {
                check(
                    result.is_ok() && gate::queue_inspect(SECOND_QUEUE) == Ok(1),
                    227,
                );
                let message = gate::queue_receive(SECOND_QUEUE, &mut packet, Wait::Poll).unwrap();
                check(
                    message.tag == 802 && message.payload(&packet) == Some(&b"pending"[..]),
                    228,
                );
            } else {
                check(
                    result == Err(Error::new(ErrorCode::TimeoutNotSubmitted))
                        && gate::queue_inspect(SECOND_QUEUE) == Ok(0),
                    229,
                );
            }
        }
        let deadline = gate::call(gate::PROBE_DEADLINE_INFO, 0, 0, 0);
        let event = gate::call(gate::PROBE_DEADLINE_INFO, 2, 0, 0);
        check(
            event == deadline.wrapping_add((index % 3).wrapping_sub(1)),
            230,
        );
        check(
            super::domain::reached(
                gate::clock_now(CLOCK_OBJECT).unwrap(),
                deadline.wrapping_add(5),
            ),
            231,
        );
        check(
            gate::call(gate::PROBE_DEADLINE_INFO, 3, 0, 0) == (index % 3 != 2) as u32,
            232,
        );
        check(
            gate::call(gate::PROBE_DEADLINE_FINISH, index, 0, 0) == 0,
            233,
        );
    }
    for (field, expected) in [(4, 6), (5, 6), (6, 5)] {
        check(
            gate::call(gate::PROBE_DEADLINE_INFO, field, 0, 0) == expected,
            234,
        );
    }
}

#[inline(never)]
fn queue_interleaving_tests() {
    check(gate::give_signal(RX_GO).is_ok(), 130);
    check(gate::wait_signal(MESSAGE_DONE, Wait::Forever).is_ok(), 131);
    check(gate::queue_inspect(COMMAND_QUEUE) == Ok(0), 132);
    let mut packet = [0; 200];
    check(
        gate::queue_receive(COMMAND_QUEUE, &mut packet, Wait::Poll).map_err(|e| e.code)
            == Err(ErrorCode::TimedOut),
        133,
    );
    let mut source = [b's'; 192];
    for tag in 21..29 {
        check(
            gate::queue_send(COMMAND_QUEUE, tag, &source, Wait::Poll).is_ok(),
            134,
        );
    }
    check(
        gate::queue_send(COMMAND_QUEUE, 100, &source, Wait::For(1)).map_err(|e| e.code)
            == Err(ErrorCode::TimeoutNotSubmitted),
        135,
    );
    check(gate::queue_inspect(COMMAND_QUEUE) == Ok(8), 136);
    check(gate::give_signal(CONSUME_GO).is_ok(), 137);
    check(
        gate::queue_send(COMMAND_QUEUE, 99, &source, Wait::Forever).is_ok(),
        138,
    );
    source.fill(b'z');
    check(gate::queue_inspect(COMMAND_QUEUE) == Ok(8), 139);
    check(gate::give_signal(DRAIN_GO).is_ok(), 140);
    check(gate::wait_signal(MESSAGE_DONE, Wait::Forever).is_ok(), 141);
    check(gate::queue_inspect(COMMAND_QUEUE) == Ok(0), 142);
    let mut short = [0xCC; 8];
    check(
        gate::queue_receive(SECOND_QUEUE, &mut short, Wait::Forever)
            == Err(Error::detail(ErrorCode::BufferTooSmall, 13))
            && short == [0xCC; 8],
        143,
    );
    check(gate::queue_inspect(SECOND_QUEUE) == Ok(1), 144);
    let received = gate::queue_receive(SECOND_QUEUE, &mut packet, Wait::Poll).unwrap();
    check(
        received.tag == 999 && received.payload(&packet) == Some(&b"short"[..]),
        145,
    );
    check(gate::queue_inspect(SECOND_QUEUE) == Ok(0), 146);
    check(
        gate::call(gate::PROBE_WAIT_STATS, 4, 0, 0) == 0
            && gate::call(gate::PROBE_WAIT_STATS, 6, 0, 0) == 1,
        147,
    );
}

#[inline(never)]
fn rx_messages(state: &mut RxPrivate) -> ! {
    let mut forbidden = [0; 8];
    check(
        gate::queue_receive(COMMAND_QUEUE, &mut forbidden, Wait::Poll).map_err(|e| e.code)
            == Err(ErrorCode::Denied),
        150,
    );
    check(gate::wait_signal(RX_GO, Wait::Forever).is_ok(), 151);
    state.assembler.drop_current_line();
    rx_partial_byte(state, b'\n');
    for &byte in b"ECHO " {
        rx_partial_byte(state, byte);
    }
    for _ in 0..187 {
        rx_partial_byte(state, b'x');
    }
    rx_complete_message(state);
    rx_partial_byte(state, b'z');
    loop {
        gate::sleep(100);
    }
}

// Reuse a short-lived event frame rather than retaining several 192-byte
// return-value temporaries in the debug RX task's long-lived frame.
#[inline(never)]
fn rx_partial_byte(state: &mut RxPrivate, byte: u8) {
    check(
        matches!(
            state.assembler.push_byte(byte),
            crate::app_protocol::LineAssemblerEvent::None
        ),
        155,
    );
}

#[inline(never)]
fn rx_complete_message(state: &mut RxPrivate) {
    match state.assembler.push_byte(b'\n') {
        crate::app_protocol::LineAssemblerEvent::Line(line) => {
            check(line.as_bytes().len() == 192, 152);
            check(
                gate::queue_send(COMMAND_QUEUE, 1, line.as_bytes(), Wait::Forever).is_ok(),
                153,
            );
        }
        _ => report(154),
    }
}

#[inline(never)]
fn command_messages(state: &mut CommandPrivate) {
    let received = gate::queue_receive(COMMAND_QUEUE, &mut state.incoming, Wait::Forever).unwrap();
    check(received.tag == 1 && received.len == 192, 160);
    let text = core::str::from_utf8(received.payload(&state.incoming).unwrap()).unwrap();
    check(
        matches!(crate::app_protocol::parse_command(text),Ok(crate::app_protocol::ParsedCommand::Echo(value)) if value.len()==187 && value.bytes().all(|v|v==b'x')),
        161,
    );
    check(gate::give_signal(MESSAGE_DONE).is_ok(), 162);
    check(gate::wait_signal(CONSUME_GO, Wait::Forever).is_ok(), 163);
    check(
        gate::queue_receive(COMMAND_QUEUE, &mut state.incoming, Wait::Forever)
            .unwrap()
            .tag
            == 21,
        164,
    );
    check(gate::wait_signal(DRAIN_GO, Wait::Forever).is_ok(), 165);
    for expected in [22, 23, 24, 25, 26, 27, 28, 99] {
        let received =
            gate::queue_receive(COMMAND_QUEUE, &mut state.incoming, Wait::Forever).unwrap();
        check(
            received.tag == expected
                && received.len == 192
                && received
                    .payload(&state.incoming)
                    .unwrap()
                    .iter()
                    .all(|&v| v == b's'),
            166,
        );
    }
    check(gate::give_signal(MESSAGE_DONE).is_ok(), 167);
    check(
        gate::queue_send(SECOND_QUEUE, 999, b"short", Wait::Poll).is_ok(),
        168,
    );
}

#[inline(never)]
fn stress_waits() {
    let started = gate::call(gate::PROBE_WAIT_STATS, 0, 0, 0);
    let granted = gate::call(gate::PROBE_WAIT_STATS, 1, 0, 0);
    let switches = gate::call(gate::PROBE_WAIT_STATS, 5, 0, 0);
    check(
        gate::wait_signal(PRIVATE_SIGNAL, Wait::For(0)).map_err(|e| e.code)
            == Err(ErrorCode::TimedOut),
        60,
    );
    check(
        gate::wait_signal(PRIVATE_SIGNAL, Wait::For(0x8000_0000)).map_err(|e| e.code)
            == Err(ErrorCode::InvalidArgument),
        61,
    );
    check(gate::call(gate::PROBE_WAIT_STATS, 0, 0, 0) == started, 62);
    for _ in 0..STRESS_ROUNDS {
        check(gate::give_signal(STRESS_ACK).is_ok(), 63);
        // The lower-priority partner cannot give until this task blocks. Every
        // round uses a real SVC/PendSV suspension, completion and exception return.
        check(gate::wait_signal(STRESS_SIGNAL, Wait::Forever).is_ok(), 64);
    }
    check(
        gate::call(gate::PROBE_WAIT_STATS, 0, 0, 0) >= started + STRESS_ROUNDS as u32,
        65,
    );
    check(
        gate::call(gate::PROBE_WAIT_STATS, 1, 0, 0) >= granted + STRESS_ROUNDS as u32,
        66,
    );
    check(
        gate::call(gate::PROBE_WAIT_STATS, 5, 0, 0) >= switches + 2 * STRESS_ROUNDS as u32,
        72,
    );
    check(gate::call(gate::PROBE_WAIT_STATS, 4, 0, 0) == 0, 67);
    check(
        gate::wait_signal(STRESS_SIGNAL, Wait::Poll).map_err(|e| e.code)
            == Err(ErrorCode::TimedOut),
        68,
    );
    check(
        gate::wait_signal(STRESS_ACK, Wait::Poll).map_err(|e| e.code) == Err(ErrorCode::Denied),
        69,
    );
}

fn low(arg: usize, state: &mut CommandPrivate) -> ! {
    check(
        arg == 1
            && cortex_m::register::control::read()
                .npriv()
                .is_unprivileged(),
        20,
    );
    if CASE == "stale-region" {
        unsafe {
            (0x2001_0000 as *mut u32).write_volatile(1);
        }
        report(21);
    }
    check(gate::call(gate::ECHO, 0, 0, 0) == gate::DENIED, 22);
    check(
        gate::clock_now(CLOCK_OBJECT).map_err(|e| e.code) == Err(ErrorCode::Denied),
        99,
    );
    check(signal_wait(SIGNAL, 0) == gate::DENIED, 33);
    check(signal_give(PRIVATE_SIGNAL) == gate::DENIED, 34);
    check(signal_give(NOISE_SIGNAL) == 0, 38);
    unsafe {
        core::arch::asm!("vmov s16, {0}", "vmov s0, {0}", "vmsr fpscr, {1}",
            in(reg) 0xABCD_4321u32, in(reg) 0u32, out("s16") _, out("s0") _, options(nostack));
    }
    gate::sleep(2);
    check(
        state.request_sequence == 0x2233_4455 && &state.line[..4] == b"PING",
        56,
    );
    check(signal_give(SIGNAL) == 0, 23);
    gate::sleep(3);
    check(signal_give(SIGNAL) == 0, 24);
    command_messages(state);
    for _ in 0..STRESS_ROUNDS {
        check(gate::wait_signal(STRESS_ACK, Wait::Forever).is_ok(), 70);
        check(gate::give_signal(STRESS_SIGNAL).is_ok(), 71);
    }
    loop {
        gate::sleep(100);
    }
}
