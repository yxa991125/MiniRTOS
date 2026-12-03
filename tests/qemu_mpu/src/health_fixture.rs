use crate::{
    app_state::{CommandPrivate, HealthPrivate},
    task::{
        domain::{Domain, F411_DOMAINS},
        image::BootImage,
        protection as gate,
        service_policy::{Handle, MAX_SERVICE_OBJECTS, ObjectKind, Operation, PolicyBuilder},
        syscall_abi::{ErrorCode as E, Operation as Op},
        wait::Wait,
    },
};
const HEALTH: Handle = Handle::from_raw(0xC001_0500);
const CONTROL: Handle = Handle::from_raw(0xC001_0401);
const CLOCK: Handle = Handle::from_raw(0xC001_0702);
const READY: Handle = Handle::from_raw(0xC001_0103);
const NEXT: Handle = Handle::from_raw(0xC001_0104);
const SPEC: gate::HealthSpec = gate::HealthSpec {
    slot: 0,
    members: 6,
    manager: 2,
    heartbeat_ms: 1000,
    watchdog_ms: Some(1500),
};
#[repr(align(8))]
struct ReuseStack([u32; 128]);
static mut REUSE_STACK: ReuseStack = ReuseStack([0; 128]);
fn unused_task(_: usize) -> ! {
    loop {
        cortex_m::asm::wfi();
    }
}
#[inline(never)]
fn reuse_samples() {
    use crate::task::{domain::TaskSpec, scheduler};
    for _ in 0..2 {
        let stack = unsafe {
            core::slice::from_raw_parts_mut(
                core::ptr::addr_of_mut!(REUSE_STACK.0).cast::<u32>(),
                128,
            )
        };
        let pid = scheduler::create_task_spec(TaskSpec::trusted(unused_task, 0, stack, 6)).unwrap();
        assert_eq!(pid, 1);
        assert!(scheduler::task_diagnostics_cached(pid).is_none());
        for _ in 0..8 {
            if scheduler::sample_task_stack(pid).unwrap().complete() {
                break;
            }
        }
        let cached = scheduler::task_diagnostics_cached(pid).unwrap();
        let legacy = scheduler::task_diagnostics(pid).unwrap();
        assert_eq!(
            cached.stack_free_low_water_words,
            legacy.stack_free_low_water_words
        );
        assert!(scheduler::delete_task(pid));
        assert!(scheduler::sample_task_stack(pid).is_none());
        assert!(scheduler::task_diagnostics_cached(pid).is_none());
    }
    assert_eq!(crate::task::scheduler::probe_full_stack_scans(), 2);
}

#[inline(never)]
fn prime_samples() {
    assert!(gate::health_snapshot(HEALTH).is_ok());
    assert!(gate::health_task_info(HEALTH, 1).is_ok());
    assert_eq!(
        gate::health_task_info(HEALTH, u32::MAX).unwrap_err().code,
        E::InvalidArgument
    );
    let mut ids = [0; 8];
    let count = gate::health_list_tasks(HEALTH, &mut ids).unwrap();
    assert_eq!(count, 3);
    for &pid in &ids[..count] {
        let mut finished = false;
        for _ in 0..128 {
            let sample = gate::health_sample_stack(HEALTH, pid).unwrap();
            assert!(sample.words_read <= 32);
            if sample.complete() {
                assert!(sample.valid());
                finished = true;
                break;
            }
        }
        assert!(finished);
    }
}
#[inline(never)]
fn observed_watermark() {
    let t = gate::health_task_info(HEALTH, 1).unwrap();
    assert!(t.stack_free_low_water_words > 16);
    // Controlled task-owned canary mutation, not a real high-water measurement.
    let marker = (F411_DOMAINS[1].stack.start + Domain::GUARD_BYTES + 16 * 4) as *mut u32;
    unsafe {
        marker.write_volatile(0x12345678);
    }
    for _ in 0..128 {
        let sample = gate::health_sample_stack(HEALTH, 1).unwrap();
        assert!(sample.words_read <= 32);
        if sample.free == 16 {
            break;
        }
    }
    assert_eq!(
        gate::health_task_info(HEALTH, 1)
            .unwrap()
            .stack_free_low_water_words,
        16
    );
    assert!(gate::health_snapshot(HEALTH).unwrap().stack_warning_tasks >= 1);
    unsafe {
        marker.write_volatile(0xA5A5_F00D);
    }
    let status = gate::health_sample_stack(HEALTH, 1).unwrap();
    assert_eq!(status.free, 16);
    assert_eq!(
        gate::health_task_info(HEALTH, 1)
            .unwrap()
            .stack_free_low_water_words,
        16
    );
    assert_eq!(
        gate::health_sample_stack(CLOCK, 1).unwrap_err().code,
        E::WrongType
    );
    assert_eq!(
        gate::health_sample_stack(HEALTH, 8).unwrap_err().code,
        E::InvalidArgument
    );
}
fn policy(extra_feed: bool) -> gate::ServicePolicy {
    let mut b = PolicyBuilder::<MAX_SERVICE_OBJECTS, 8>::new();
    for (slot, kind) in [
        (0, ObjectKind::Health),
        (1, ObjectKind::Controls),
        (2, ObjectKind::Clock),
        (3, ObjectKind::Signal),
        (4, ObjectKind::Signal),
    ] {
        b.define(slot, kind).unwrap();
    }
    for pid in [1, 2] {
        for op in [
            Operation::HealthRead,
            Operation::TaskDiagnostics,
            Operation::HeartbeatOwn,
        ] {
            b.grant(pid, HEALTH, op).unwrap();
        }
        for op in [Operation::ClockNow, Operation::ClockSleep] {
            b.grant(pid, CLOCK, op).unwrap();
        }
    }
    b.grant(2, HEALTH, Operation::WatchdogFeed).unwrap();
    if extra_feed {
        b.grant(1, HEALTH, Operation::WatchdogFeed).unwrap();
    }
    for op in [Operation::LedSet, Operation::PwmSet] {
        b.grant(1, CONTROL, op).unwrap();
    }
    b.grant(1, READY, Operation::SignalGive).unwrap();
    b.grant(2, READY, Operation::SignalWait).unwrap();
    b.grant(2, NEXT, Operation::SignalGive).unwrap();
    b.grant(1, NEXT, Operation::SignalWait).unwrap();
    b.finish()
}
pub fn register() {
    reuse_samples();
    crate::monitor::set_reset_reason(crate::task::diagnostics::ResetReason::PinReset);
    let mut command = F411_DOMAINS[1];
    command.permissions = Domain::PROBE | Domain::CLOCK | Domain::SIGNAL;
    let mut manager = F411_DOMAINS[2];
    manager.permissions = command.permissions;
    let images = [
        unsafe { BootImage::zeroed(command, 1, client).unwrap() },
        unsafe { BootImage::zeroed(manager, 4, manager_task).unwrap() },
    ];
    let ids = crate::task::scheduler::preview_boot_images(&images).unwrap();
    assert_eq!(ids, [1, 2]);
    let header = images[0].layout().header.start as *mut u32;
    unsafe {
        header.write_volatile(0xABCDEF01);
    }
    for case in 0..5 {
        reject(&images, &ids, case);
        assert_eq!(unsafe { header.read_volatile() }, 0xABCDEF01);
        assert!(!crate::monitor::watchdog_enabled());
        assert!(crate::task::scheduler::task_diagnostics(1).is_none());
    }
    gate::create_boot_system_with_health(&images, &ids, policy(false), &[], &[], &[], Some(SPEC))
        .unwrap();
}
#[inline(never)]
fn reject(images: &[BootImage; 2], ids: &[usize; 2], case: usize) {
    let mut spec = SPEC;
    if case == 1 {
        spec.members = 2;
    }
    if case == 2 {
        spec.manager = 1;
    }
    if case == 3 {
        spec.heartbeat_ms = 0;
    }
    let spec = if case == 0 { None } else { Some(spec) };
    assert_eq!(
        gate::create_boot_system_with_health(images, ids, policy(case == 4), &[], &[], &[], spec),
        Err(gate::BootError::Services(
            gate::InstallError::InvalidResource
        ))
    );
}
fn raw(op: Op, handle: Handle, bytes: &[u8]) -> Result<u32, crate::task::syscall_abi::Error> {
    gate::call_versioned(
        op.selector(),
        handle.raw(),
        if bytes.is_empty() {
            0
        } else {
            bytes.as_ptr() as usize
        },
        bytes.len(),
    )
    .decode()
}
fn client(state: &'static mut CommandPrivate) -> ! {
    assert!(
        cortex_m::register::control::read()
            .npriv()
            .is_unprivileged()
    );
    prime_samples();
    assert_eq!(gate::call(gate::PROBE_START, 0, 0, 0), 0);
    controls();
    snapshots(state);
    observed_watermark();
    assert_eq!(gate::watchdog_feed(HEALTH).unwrap_err().code, E::Denied);
    gate::heartbeat_own(HEALTH).unwrap();
    gate::give_signal(READY).unwrap();
    gate::wait_signal(NEXT, Wait::For(5000)).unwrap();
    assert!(gate::health_task_info(HEALTH, 1).unwrap().heartbeat_stale);
    gate::heartbeat_own(HEALTH).unwrap();
    gate::give_signal(READY).unwrap();
    gate::wait_signal(NEXT, Wait::For(100)).unwrap();
    let h = gate::health_snapshot(HEALTH).unwrap();
    assert_eq!((h.stale_tasks, h.watchdog_feeds), (0, 2));
    assert_eq!(gate::call(gate::PROBE_WAIT_STATS, 4, 0, 0), 0);
    let _ = gate::call(gate::PROBE_RESULT, 0, 0, 0);
    loop {
        core::hint::spin_loop();
    }
}
#[inline(never)]
fn controls() {
    for action in [
        gate::LedAction::Off,
        gate::LedAction::On,
        gate::LedAction::Toggle,
    ] {
        gate::control_led(CONTROL, action).unwrap();
    }
    gate::control_pwm(CONTROL, 0).unwrap();
    gate::control_pwm(CONTROL, 100).unwrap();
    for percent in [101, 256, u32::MAX] {
        assert_eq!(
            gate::control_pwm(CONTROL, percent).unwrap_err().code,
            E::InvalidArgument
        );
    }
    assert_eq!(
        raw(Op::LedSet, CONTROL, &3u32.to_le_bytes())
            .unwrap_err()
            .code,
        E::InvalidArgument
    );
    assert_eq!(
        raw(Op::HeartbeatOwn, HEALTH, &2u32.to_le_bytes())
            .unwrap_err()
            .code,
        E::InvalidArgument
    );
}
#[inline(never)]
fn snapshots(state: &mut CommandPrivate) {
    let h = gate::health_snapshot(HEALTH).unwrap();
    assert_eq!(
        (
            h.live_tasks,
            h.registered_heartbeats,
            h.stale_tasks,
            h.reset_reason,
            h.watchdog_enabled,
            h.watchdog_feeds
        ),
        (3, 2, 0, 2, true, 0)
    );
    let mut ids = [0; 8];
    assert_eq!(gate::health_list_tasks(HEALTH, &mut ids), Ok(3));
    assert_eq!(&ids[..3], &[0, 1, 2]);
    let t = gate::health_task_info(HEALTH, 1).unwrap();
    assert!(t.protected && t.heartbeat_registered && !t.heartbeat_stale);
    assert_eq!(t.heartbeat_timeout_ticks, 1000);
    assert_eq!(
        gate::health_task_info(HEALTH, 8).unwrap_err().code,
        E::InvalidArgument
    );
    // Idle exists in the task list but is not emitted as an APP creation trace.
    assert_eq!(gate::health_trace(HEALTH).unwrap()[0], 4);
    assert_eq!(gate::health_snapshot(CLOCK).unwrap_err().code, E::WrongType);
    state.output.fill(0xCC);
    let mut request = [0; 8];
    request[4..].copy_from_slice(&(state.output.as_mut_ptr() as u32).to_le_bytes());
    assert_eq!(raw(Op::HealthRead, HEALTH, &request), Ok(52));
    assert!(state.output[52..].iter().all(|&b| b == 0xCC));
    state.output.fill(0xCC);
    request[..4].copy_from_slice(&2u32.to_le_bytes());
    assert_eq!(
        raw(Op::HealthRead, HEALTH, &request).unwrap_err().code,
        E::InvalidArgument
    );
    assert!(state.output.iter().all(|&b| b == 0xCC));
    request[..4].copy_from_slice(&0u32.to_le_bytes());
    request[4..].copy_from_slice(&0x20000000u32.to_le_bytes());
    assert_eq!(
        raw(Op::HealthRead, HEALTH, &request).unwrap_err().code,
        E::BadAddress
    );
}
fn manager_task(_state: &'static mut HealthPrivate) -> ! {
    gate::wait_signal(READY, Wait::Poll).unwrap();
    assert_eq!(
        gate::control_led(CONTROL, gate::LedAction::On)
            .unwrap_err()
            .code,
        E::Denied
    );
    assert_eq!(gate::watchdog_feed(HEALTH), Ok(true));
    gate::clock_sleep(CLOCK, 1001).unwrap();
    gate::heartbeat_own(HEALTH).unwrap();
    assert_eq!(
        raw(Op::HeartbeatOwn, HEALTH, &1u32.to_le_bytes())
            .unwrap_err()
            .code,
        E::InvalidArgument
    );
    assert!(gate::health_task_info(HEALTH, 1).unwrap().heartbeat_stale);
    assert_eq!(gate::watchdog_feed(HEALTH), Ok(false));
    assert_eq!(gate::health_snapshot(HEALTH).unwrap().watchdog_feeds, 1);
    gate::give_signal(NEXT).unwrap();
    gate::wait_signal(READY, Wait::Poll).unwrap();
    gate::heartbeat_own(HEALTH).unwrap();
    assert_eq!(gate::watchdog_feed(HEALTH), Ok(true));
    gate::give_signal(NEXT).unwrap();
    loop {
        gate::clock_sleep(CLOCK, 1000).unwrap();
    }
}
