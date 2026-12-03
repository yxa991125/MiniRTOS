#![forbid(unsafe_code)]
use super::{channels, hardware, scheduler, user_buffer};
use crate::{
    monitor, platform,
    task::{
        diagnostics::ResetReason,
        domain::{Domain, Region, TaskPrivilege},
        health::{self, HealthSnapshot, HealthSpec, TaskInfo},
        service_policy::ObjectKind,
        syscall_abi::{Error, ErrorCode},
        tcb::TaskState,
    },
};
use core::cell::RefCell;
use cortex_m::interrupt::Mutex;
use crate::task::critical::free;
static SPEC: Mutex<RefCell<Option<HealthSpec>>> = Mutex::new(RefCell::new(None));

pub(super) fn preflight(
    policy: &super::ServicePolicy,
    spec: Option<HealthSpec>,
    planned: &[usize],
) -> Result<(), super::InstallError> {
    let mut protected = 0;
    for pid in 0..scheduler::MAX_TASKS {
        if planned.contains(&pid)
            || matches!(
                scheduler::task_privilege(pid),
                Some(TaskPrivilege::Protected(_))
            )
        {
            protected |= 1 << pid;
        }
    }
    let has_health = (0..crate::task::service_policy::MAX_SERVICE_OBJECTS)
        .any(|slot| policy.kind_at(slot) == Some(ObjectKind::Health));
    if !health::validate_controls(
        policy,
        platform::controls::led_available(),
        platform::controls::pwm_available(),
    ) {
        return Err(super::InstallError::InvalidResource);
    }
    if has_health != spec.is_some()
        || spec.is_some_and(|s| !s.validate(policy, protected))
        || (spec.is_some() && monitor::watchdog_enabled())
        || spec.is_some_and(|s| s.watchdog_ms.is_some() && !platform::watchdog::kernel::ready())
    {
        return Err(super::InstallError::InvalidResource);
    }
    Ok(())
}
pub(super) fn install(spec: Option<HealthSpec>) {
    let Some(spec) = spec else {
        return;
    };
    free(|cs| {
        assert!(SPEC.borrow(cs).borrow().is_none());
        for pid in 0..scheduler::MAX_TASKS {
            if spec.members & (1 << pid) != 0 {
                assert!(scheduler::register_task_heartbeat(pid, spec.heartbeat_ms));
            }
        }
        *SPEC.borrow(cs).borrow_mut() = Some(spec);
        if let Some(ms) = spec.watchdog_ms {
            assert!(
                monitor::enable_watchdog(ms),
                "watchdog backend start failed after validated boot"
            );
        }
    });
}
fn configured(slot: usize) -> Result<HealthSpec, Error> {
    free(|cs| {
        SPEC.borrow(cs)
            .borrow()
            .filter(|s| s.slot == slot)
            .ok_or(Error::new(ErrorCode::NotConfigured))
    })
}
pub(super) fn heartbeat(slot: usize) -> Result<u32, Error> {
    let spec = configured(slot)?;
    let pid = scheduler::current_pid().ok_or(Error::new(ErrorCode::WrongContext))?;
    if spec.members & (1 << pid) == 0 {
        return Err(Error::new(ErrorCode::Denied));
    }
    if !scheduler::task_heartbeat() {
        return Err(Error::new(ErrorCode::NotConfigured));
    }
    Ok(0)
}
pub(super) fn feed(slot: usize) -> Result<u32, Error> {
    let spec = configured(slot)?;
    if scheduler::current_pid() != Some(spec.manager) {
        return Err(Error::new(ErrorCode::Denied));
    }
    // The trusted monitor checks every required heartbeat and feeds in one
    // critical section without scanning task stacks or formatting diagnostics.
    Ok(monitor::feed_for_members(spec.members) as u32)
}
fn output(address: usize, bytes: &[u8], domain: Domain, live: Region) -> Result<(), Error> {
    user_buffer::validate(
        domain,
        hardware::FLASH,
        live,
        address,
        bytes.len(),
        user_buffer::Access::Write,
        1,
    )?;
    channels::copy_packet(
        scheduler::current_pid().unwrap(),
        live,
        address,
        bytes.len(),
        &[],
        bytes,
    );
    Ok(())
}
pub(super) fn read(
    slot: usize,
    kind: u32,
    address: usize,
    domain: Domain,
    live: Region,
) -> Result<u32, Error> {
    configured(slot)?;
    let len = match kind {
        0 => health::HEALTH_BYTES,
        1 => health::TRACE_BYTES,
        #[cfg(feature = "mpu-lse-prepared")]
        2 => crate::timing_window_witness::WIRE_BYTES,
        _ => return Err(Error::new(ErrorCode::InvalidArgument)),
    };
    user_buffer::validate(
        domain,
        hardware::FLASH,
        live,
        address,
        len,
        user_buffer::Access::Write,
        1,
    )?;
    free(|_| match kind {
        0 => {
            let h = monitor::protected_health().ok_or(Error::new(ErrorCode::NotReady))?;
            let reset_reason = match h.reset_reason {
                ResetReason::Unknown => 0,
                ResetReason::PowerOn => 1,
                ResetReason::PinReset => 2,
                ResetReason::Software => 3,
                ResetReason::IndependentWatchdog => 4,
                ResetReason::WindowWatchdog => 5,
                ResetReason::Brownout => 6,
                ResetReason::LowPower => 7,
            };
            let bytes = HealthSnapshot {
                uptime_ticks: h.uptime_ticks,
                live_tasks: h.live_tasks,
                registered_heartbeats: h.registered_heartbeats,
                stale_tasks: h.stale_tasks,
                stack_warning_tasks: h.stack_warning_tasks,
                reset_reason,
                watchdog_enabled: h.watchdog_enabled,
                watchdog_feeds: h.watchdog_feeds,
                uart_rx_bytes: h.uart_rx_bytes,
                uart_tx_bytes: h.uart_tx_bytes,
                uart_rx_overflows: h.uart_rx_overflows,
                uart_tx_overflows: h.uart_tx_overflows,
                uart_rx_errors: h.uart_rx_errors,
            }
            .encode();
            output(address, &bytes, domain, live)?;
            Ok(bytes.len() as u32)
        }
        1 => {
            let c = scheduler::trace_counters();
            let bytes = health::encode::<{ health::TRACE_BYTES }>(&[
                c.task_creates,
                c.context_switches,
                c.task_sleeps,
                c.task_blocks,
                c.task_unblocks,
                c.task_deletes,
                c.timeout_expirations,
                c.priority_updates,
                c.pendsv_requests,
            ]);
            output(address, &bytes, domain, live)?;
            Ok(bytes.len() as u32)
        }
        #[cfg(feature = "mpu-lse-prepared")]
        2 => window_read(address, domain, live),
        _ => Err(Error::new(ErrorCode::InvalidArgument)),
    })
}
#[cfg(feature = "mpu-lse-prepared")]
#[inline(never)]
fn window_read(address: usize, domain: Domain, live: Region) -> Result<u32, Error> {
    let words = cortexos_timing_runtime::window_observation(
        platform::diagnostics::timing_witness_clock_valid());
    let bytes = health::encode::<{ crate::timing_window_witness::WIRE_BYTES }>(&words);
    output(address, &bytes, domain, live)?;
    Ok(bytes.len() as u32)
}
pub(super) fn task(
    slot: usize,
    pid: u32,
    address: usize,
    domain: Domain,
    live: Region,
) -> Result<u32, Error> {
    configured(slot)?;
    user_buffer::validate(
        domain,
        hardware::FLASH,
        live,
        address,
        if pid == health::LIST_TASKS {
            health::LIST_BYTES
        } else {
            health::TASK_BYTES
        },
        user_buffer::Access::Write,
        1,
    )?;
    free(|_| {
        if pid == health::LIST_TASKS {
            let mut ids = [usize::MAX; scheduler::MAX_TASKS];
            let count = scheduler::list_tasks(&mut ids);
            let words: [u32; 8] = core::array::from_fn(|i| ids[i] as u32);
            output(
                address,
                &health::encode::<{ health::LIST_BYTES }>(&words),
                domain,
                live,
            )?;
            return Ok(count as u32);
        }
        if scheduler::task_privilege(pid as usize).is_none() {
            return Err(Error::new(ErrorCode::InvalidArgument));
        }
        let t = scheduler::task_diagnostics_cached(pid as usize)
            .ok_or(Error::new(ErrorCode::NotReady))?;
        let bytes = TaskInfo {
            pid: t.pid as u32,
            state: match t.state {
                TaskState::Ready => 0,
                TaskState::Running => 1,
                TaskState::Blocked => 2,
                TaskState::Sleeping => 3,
            },
            protected: matches!(t.privilege, TaskPrivilege::Protected(_)),
            base_priority: t.base_priority as u32,
            priority: t.priority as u32,
            remaining_slice: t.remaining_slice,
            wake_tick: t.wake_tick,
            has_timeout: t.has_timeout,
            runtime_ticks: t.runtime_ticks,
            stack_size_words: t.stack_size_words as u32,
            stack_free_low_water_words: t.stack_free_low_water_words as u32,
            stack_used_high_water_words: t.stack_used_high_water_words as u32,
            heartbeat_registered: t.heartbeat_registered,
            heartbeat_timeout_ticks: t.heartbeat_timeout_ticks,
            heartbeat_age_ticks: t.heartbeat_age_ticks,
            heartbeat_stale: t.heartbeat_stale,
        }
        .encode();
        output(address, &bytes, domain, live)?;
        Ok(bytes.len() as u32)
    })
}
pub(super) fn led(mode: u32) -> Result<u32, Error> {
    let done = match mode {
        0 => platform::controls::set_led(false),
        1 => platform::controls::set_led(true),
        2 => platform::controls::toggle_led(),
        _ => return Err(Error::new(ErrorCode::InvalidArgument)),
    };
    if done {
        Ok(0)
    } else {
        Err(Error::new(ErrorCode::DeviceUnavailable))
    }
}
pub(super) fn pwm(percent: u32) -> Result<u32, Error> {
    if percent > 100 {
        return Err(Error::new(ErrorCode::InvalidArgument));
    }
    if platform::controls::set_pwm_percent(percent as u8) {
        Ok(0)
    } else {
        Err(Error::new(ErrorCode::DeviceUnavailable))
    }
}

pub(super) fn scan(
    slot: usize,
    pid: u32,
    address: usize,
    domain: Domain,
    live: Region,
) -> Result<u32, Error> {
    configured(slot)?;
    user_buffer::validate(
        domain,
        hardware::FLASH,
        live,
        address,
        crate::task::stack_sample::WIRE_BYTES,
        user_buffer::Access::Write,
        1,
    )?;
    free(|_| {
        let status = scheduler::sample_task_stack(pid as usize)
            .ok_or(Error::new(ErrorCode::InvalidArgument))?;
        output(address, &status.encode(), domain, live)?;
        Ok(crate::task::stack_sample::WIRE_BYTES as u32)
    })
}
