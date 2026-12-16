//! Protected service bindings and task-side SVC clients.
use cortexos_core::scheduler;
use cortexos_isolation::gate::{
    self, COPIES, VERSIONED_CONTEXT, WAITS, authorize, deliver, native_wait_error,
};
use cortexos_types::{
    backend::{ConsoleBackend, ControlsBackend, UartBackend, WatchdogBackend},
    domain::Region,
    service_policy::{Handle, MAX_SERVICE_OBJECTS, Operation},
    syscall_abi::{self as abi, Error, ErrorCode, Reply, Request},
    wait::{Completion, Outcome, Wait, WaitError, WaitKey, WaitKind, WaitTable},
};
#[cfg(any(feature = "mpu-probe-fixture", feature = "uart-fixture"))]
pub use gate::probe_services_installed;
pub use gate::{
    BAD_ADDRESS, BUSY, BasicFrame, BootError, CANCELLED, CAPACITY, DENIED, ECHO, INVALID,
    InstallError, NOW, PROBE_DEADLINE_ARM, PROBE_DEADLINE_FINISH, PROBE_DEADLINE_INFO,
    PROBE_RESULT, PROBE_START, PROBE_WAIT_STATS, SIGNAL_GIVE, SIGNAL_WAIT, SLEEP, ServicePolicy,
    SignalError, TIMEOUT, YIELD, activate, available, call, call_versioned, flash, init,
    is_unprivileged_thread, now, sleep, user_ram, yield_now,
};
#[cfg(feature = "mpu-bench")]
pub use gate::{activate_production_3region, bench_signal_give_from_irq};

use core::cell::RefCell;
use cortex_m::interrupt::Mutex;
use cortexos_arch_cm::critical::{CriticalSection, free};
#[path = "channel.rs"]
mod channels;
#[path = "health_runtime.rs"]
mod health;
#[path = "uart_runtime.rs"]
mod uarts;
pub use cortexos_types::health::{HealthSnapshot, HealthSpec, LedAction, TaskInfo};
pub use cortexos_types::message::{ChannelSpec, Received};
pub use cortexos_types::rpc::{RequestId, RpcRequest, RpcSpec};
pub use cortexos_types::stack_sample::Status as StackSample;
pub use cortexos_types::uart::{Port as UartPort, UartSnapshot, UartSpec};

/// A platform selects fixed operations at compile time, never via a stored callback.
pub trait PlatformBackend:
    UartBackend + ControlsBackend + WatchdogBackend + ConsoleBackend
{
    #[cfg(all(feature = "uart-fixture", feature = "mpu-reference"))]
    fn probe_fast_irq_in_svc();
    #[cfg(feature = "mpu-probe-fixture")]
    fn probe(cs: &CriticalSection, operation: u32, argument: u32) -> u32;
    #[cfg(feature = "mpu-probe-fixture")]
    fn registered(ticket: cortexos_types::wait::Ticket, key: WaitKey, wait: Wait, now: u32);
    #[cfg(feature = "mpu-probe-fixture")]
    fn before_expire(now: u32);
    #[cfg(feature = "mpu-probe-fixture")]
    fn after_expire(now: u32);
}

pub fn install_services<B: PlatformBackend>(policy: ServicePolicy) -> Result<(), InstallError> {
    install_services_with_channels::<B>(policy, &[])
}

pub fn install_services_with_channels<B: PlatformBackend>(
    policy: ServicePolicy,
    specs: &[ChannelSpec],
) -> Result<(), InstallError> {
    let mut policy = Some(policy);
    free(|_| {
        preflight_services::<B>(policy.as_ref().unwrap(), specs, &[], &[], &[], None)?;
        commit_services::<B>(&mut policy, specs, &[], &[]);
        Ok(())
    })
}

fn preflight_services<B: PlatformBackend>(
    policy: &ServicePolicy,
    specs: &[ChannelSpec],
    planned: &[usize],
    rpcs: &[RpcSpec],
    uart_specs: &[UartSpec],
    health_spec: Option<HealthSpec>,
) -> Result<(), InstallError> {
    gate::preflight(policy, planned, || {
        channels::preflight(policy, specs, rpcs)?;
        uarts::preflight::<B>(policy, uart_specs)?;
        if !gate::CopyStaging::fits(policy, specs, uart_specs) {
            return Err(InstallError::ResourceCapacity);
        }
        health::preflight::<B, B>(policy, health_spec, planned)?;
        Ok(())
    })
}

fn commit_services<B: PlatformBackend>(
    policy: &mut Option<ServicePolicy>,
    specs: &[ChannelSpec],
    rpcs: &[RpcSpec],
    uart_specs: &[UartSpec],
) {
    gate::commit(policy, || {
        channels::install(specs, rpcs);
        uarts::install::<B>(uart_specs);
    });
}

/// Trusted boot transaction: all recoverable configuration errors precede any
/// arena initialization, task publication, service binding or trace callback.
pub fn create_boot_system<B: PlatformBackend, const N: usize>(
    images: &[cortexos_isolation::image::BootImage; N],
    expected_pids: &[usize; N],
    policy: ServicePolicy,
    specs: &[ChannelSpec],
) -> Result<[usize; N], BootError> {
    create_boot_system_with_rpc::<B, N>(images, expected_pids, policy, specs, &[])
}

pub fn create_boot_system_with_rpc<B: PlatformBackend, const N: usize>(
    images: &[cortexos_isolation::image::BootImage; N],
    expected_pids: &[usize; N],
    policy: ServicePolicy,
    specs: &[ChannelSpec],
    rpcs: &[RpcSpec],
) -> Result<[usize; N], BootError> {
    create_boot_system_with_devices::<B, N>(images, expected_pids, policy, specs, rpcs, &[])
}

pub fn create_boot_system_with_devices<B: PlatformBackend, const N: usize>(
    images: &[cortexos_isolation::image::BootImage; N],
    expected_pids: &[usize; N],
    policy: ServicePolicy,
    specs: &[ChannelSpec],
    rpcs: &[RpcSpec],
    uart_specs: &[UartSpec],
) -> Result<[usize; N], BootError> {
    create_boot_system_with_health::<B, N>(
        images,
        expected_pids,
        policy,
        specs,
        rpcs,
        uart_specs,
        None,
    )
}

pub fn create_boot_system_with_health<B: PlatformBackend, const N: usize>(
    images: &[cortexos_isolation::image::BootImage; N],
    expected_pids: &[usize; N],
    policy: ServicePolicy,
    specs: &[ChannelSpec],
    rpcs: &[RpcSpec],
    uart_specs: &[UartSpec],
    health_spec: Option<HealthSpec>,
) -> Result<[usize; N], BootError> {
    // Borrow the large policy through preflight/sampling, rather than moving
    // an owned capture through each nested critical-section closure.
    let mut policy = Some(policy);
    let pids = free(|_| {
        let pids = scheduler::preview_boot_images(images).map_err(BootError::Images)?;
        if &pids != expected_pids {
            return Err(BootError::IdentityChanged);
        }
        preflight_services::<B>(
            policy.as_ref().unwrap(),
            specs,
            &pids,
            rpcs,
            uart_specs,
            health_spec,
        )
        .map_err(BootError::Services)?;
        // Preflight and commit cannot be interrupted or invoke external hooks.
        // A violated internal invariant halts rather than returning half a boot.
        let created =
            scheduler::create_boot_images_untraced(images).expect("preflighted boot images");
        assert_eq!(created, pids, "preflighted boot identities");
        // Keep deep sampling and watchdog setup outside owned-policy install
        // frames, but inside this transaction and before any trace or task runs.
        if health_spec.is_some() {
            scheduler::prime_stack_samples();
        }
        commit_services::<B>(&mut policy, specs, rpcs, uart_specs);
        health::install::<B>(health_spec);
        Ok(created)
    })?;
    scheduler::trace_boot_images(images, &pids);
    Ok(pids)
}

pub fn heartbeat_own(handle: Handle) -> Result<(), Error> {
    invoke(abi::Operation::HeartbeatOwn, handle, &[]).map(|_| ())
}
pub fn watchdog_feed(handle: Handle) -> Result<bool, Error> {
    match invoke(abi::Operation::WatchdogFeed, handle, &[])? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(Error::new(ErrorCode::Protocol)),
    }
}
fn health_copy(
    operation: abi::Operation,
    handle: Handle,
    parameter: u32,
    bytes: &mut [u8],
) -> Result<u32, Error> {
    let mut request = [0; 8];
    request[..4].copy_from_slice(&parameter.to_le_bytes());
    let address = u32::try_from(bytes.as_mut_ptr() as usize)
        .map_err(|_| Error::new(ErrorCode::InvalidArgument))?;
    request[4..].copy_from_slice(&address.to_le_bytes());
    invoke(operation, handle, &request)
}
pub fn health_snapshot(handle: Handle) -> Result<HealthSnapshot, Error> {
    let mut bytes = [0; cortexos_types::health::HEALTH_BYTES];
    if health_copy(abi::Operation::HealthRead, handle, 0, &mut bytes)? != bytes.len() as u32 {
        return Err(Error::new(ErrorCode::Protocol));
    }
    HealthSnapshot::decode(&bytes).ok_or(Error::new(ErrorCode::Protocol))
}
pub fn health_trace(handle: Handle) -> Result<[u32; 9], Error> {
    let mut bytes = [0; cortexos_types::health::TRACE_BYTES];
    if health_copy(abi::Operation::HealthRead, handle, 1, &mut bytes)? != bytes.len() as u32 {
        return Err(Error::new(ErrorCode::Protocol));
    }
    cortexos_types::health::decode(&bytes).ok_or(Error::new(ErrorCode::Protocol))
}
#[cfg(all(feature = "mpu-bench", feature = "trace-counters"))]
pub fn bench_trace(handle: Handle) -> Result<cortexos_types::trace::TraceSnapshot, Error> {
    use cortexos_types::trace::TraceSnapshot;
    let mut bytes = [0; TraceSnapshot::WIRE_BYTES];
    if health_copy(
        abi::Operation::HealthRead,
        handle,
        health::BENCH_TRACE,
        &mut bytes,
    )? != bytes.len() as u32
    {
        return Err(Error::new(ErrorCode::Protocol));
    }
    TraceSnapshot::decode(&bytes).ok_or(Error::new(ErrorCode::Protocol))
}

pub fn health_task_info(handle: Handle, pid: u32) -> Result<TaskInfo, Error> {
    if pid == cortexos_types::health::LIST_TASKS {
        return Err(Error::new(ErrorCode::InvalidArgument));
    }
    let mut bytes = [0; cortexos_types::health::TASK_BYTES];
    if health_copy(abi::Operation::TaskDiagnostics, handle, pid, &mut bytes)? != bytes.len() as u32
    {
        return Err(Error::new(ErrorCode::Protocol));
    }
    TaskInfo::decode(&bytes)
        .filter(|t| t.pid == pid)
        .ok_or(Error::new(ErrorCode::Protocol))
}
pub fn health_sample_stack(handle: Handle, pid: u32) -> Result<StackSample, Error> {
    if pid >= scheduler::MAX_TASKS as u32 {
        return Err(Error::new(ErrorCode::InvalidArgument));
    }
    let mut bytes = [0; cortexos_types::stack_sample::WIRE_BYTES];
    if health_copy(abi::Operation::StackSample, handle, pid, &mut bytes)? != bytes.len() as u32 {
        return Err(Error::new(ErrorCode::Protocol));
    }
    StackSample::decode(&bytes)
        .filter(|s| s.pid == pid)
        .ok_or(Error::new(ErrorCode::Protocol))
}
pub fn health_list_tasks(handle: Handle, out: &mut [u32; 8]) -> Result<usize, Error> {
    let mut bytes = [0; cortexos_types::health::LIST_BYTES];
    let count = health_copy(
        abi::Operation::TaskDiagnostics,
        handle,
        cortexos_types::health::LIST_TASKS,
        &mut bytes,
    )? as usize;
    let words =
        cortexos_types::health::decode::<8>(&bytes).ok_or(Error::new(ErrorCode::Protocol))?;
    if count > 8
        || words[..count]
            .iter()
            .enumerate()
            .any(|(i, &p)| p >= 8 || words[..i].contains(&p))
        || words[count..].iter().any(|&p| p != u32::MAX)
    {
        return Err(Error::new(ErrorCode::Protocol));
    }
    *out = words;
    Ok(count)
}
pub fn control_led(handle: Handle, action: LedAction) -> Result<(), Error> {
    invoke(
        abi::Operation::LedSet,
        handle,
        &(action as u32).to_le_bytes(),
    )
    .map(|_| ())
}
pub fn control_pwm(handle: Handle, percent: u32) -> Result<(), Error> {
    invoke(abi::Operation::PwmSet, handle, &percent.to_le_bytes()).map(|_| ())
}

fn invoke(operation: abi::Operation, handle: Handle, request: &[u8]) -> Result<u32, Error> {
    let pointer = if request.is_empty() {
        0
    } else {
        request.as_ptr() as usize
    };
    call_versioned(operation.selector(), handle.raw(), pointer, request.len()).decode()
}

pub fn clock_now(handle: Handle) -> Result<u32, Error> {
    invoke(abi::Operation::ClockNow, handle, &[])
}
pub fn clock_sleep(handle: Handle, ms: u32) -> Result<(), Error> {
    invoke(abi::Operation::ClockSleep, handle, &ms.to_le_bytes()).map(|_| ())
}
pub fn clock_yield(handle: Handle) -> Result<(), Error> {
    invoke(abi::Operation::ClockYield, handle, &[]).map(|_| ())
}
pub fn wait_signal(handle: Handle, wait: Wait) -> Result<(), SignalError> {
    invoke(abi::Operation::SignalWait, handle, &abi::encode_wait(wait)?).map(|_| ())
}

pub fn give_signal(handle: Handle) -> Result<(), SignalError> {
    invoke(abi::Operation::SignalGive, handle, &[]).map(|_| ())
}

pub fn uart_irq<B: PlatformBackend>(role: cortexos_types::uart::UartRole) {
    uarts::on_irq::<B>(role);
}

#[cfg(feature = "uart-fixture")]
pub fn uart_probe_pending(write: bool) -> bool {
    uarts::probe_pending(write)
}

#[cfg(feature = "uart-fixture")]
pub fn uart_probe_irq_work() -> (u32, u32) {
    uarts::probe_irq_work()
}

#[cfg(feature = "uart-fixture")]
pub fn uart_probe_idle_irq_preserves<B: PlatformBackend>() -> bool {
    uarts::probe_idle_irq_preserves::<B>()
}

#[cfg(feature = "uart-fixture")]
pub fn uart_probe_tx_ready_waiting() -> bool {
    uarts::probe_tx_ready_waiting()
}

#[cfg(feature = "uart-fixture")]
pub fn queue_probe_waiting(pid: usize, slot: usize) -> bool {
    free(|cs| {
        let waits = WAITS.borrow(cs).borrow();
        waits.ticket(pid).is_some_and(|ticket| {
            waits.eligible(
                ticket,
                WaitKey {
                    object: slot,
                    kind: WaitKind::QueueReceive,
                },
                cortexos_core::timer::systick::now(),
            )
        })
    })
}
#[cfg(feature = "uart-fixture")]
pub fn queue_probe_only_or_idle(pid: usize, slot: usize) -> bool {
    free(|cs| {
        let waits = WAITS.borrow(cs).borrow();
        waits.pending_count() == 0
            || (waits.pending_count() == 1
                && waits.ticket(pid).is_some_and(|ticket| {
                    waits.eligible(
                        ticket,
                        WaitKey {
                            object: slot,
                            kind: WaitKind::QueueReceive,
                        },
                        cortexos_core::timer::systick::now(),
                    )
                }))
    })
}
#[cfg(feature = "uart-fixture")]
pub fn probe_wait_snapshot() -> (cortexos_types::wait::WaitStats, usize) {
    free(|cs| {
        let waits = WAITS.borrow(cs).borrow();
        (waits.stats(), waits.pending_count())
    })
}

pub fn uart_read(handle: Handle, bytes: &mut [u8], wait: Wait) -> Result<usize, Error> {
    invoke(
        abi::Operation::UartRead,
        handle,
        &abi::encode_receive(bytes.as_mut_ptr() as usize, bytes.len(), wait)?,
    )
    .and_then(|n| {
        if n as usize <= bytes.len() {
            Ok(n as usize)
        } else {
            Err(Error::new(ErrorCode::Protocol))
        }
    })
}
pub fn uart_write(handle: Handle, bytes: &[u8], wait: Wait) -> Result<usize, Error> {
    invoke(
        abi::Operation::UartWrite,
        handle,
        &abi::encode_receive(
            if bytes.is_empty() {
                0
            } else {
                bytes.as_ptr() as usize
            },
            bytes.len(),
            wait,
        )?,
    )
    .and_then(|n| {
        if n as usize == bytes.len() {
            Ok(n as usize)
        } else {
            Err(Error::new(ErrorCode::Protocol))
        }
    })
}
pub fn uart_wait_rx(handle: Handle, wait: Wait) -> Result<(), Error> {
    invoke(abi::Operation::UartWaitRx, handle, &abi::encode_wait(wait)?).map(|_| ())
}
pub fn uart_wait_tx(handle: Handle, space: usize, wait: Wait) -> Result<(), Error> {
    let mut bytes = [0; 12];
    bytes[..4].copy_from_slice(
        &u32::try_from(space)
            .map_err(|_| Error::new(ErrorCode::InvalidArgument))?
            .to_le_bytes(),
    );
    bytes[4..].copy_from_slice(&abi::encode_wait(wait)?);
    invoke(abi::Operation::UartWaitTx, handle, &bytes).map(|_| ())
}
pub fn uart_stats(handle: Handle) -> Result<UartSnapshot, Error> {
    let mut bytes = [0; cortexos_types::uart::SNAPSHOT_BYTES];
    let span = abi::encode_receive(bytes.as_mut_ptr() as usize, bytes.len(), Wait::Poll)?;
    if invoke(abi::Operation::UartStats, handle, &span[..8])? != bytes.len() as u32 {
        return Err(Error::new(ErrorCode::Protocol));
    }
    UartSnapshot::decode(&bytes).ok_or(Error::new(ErrorCode::Protocol))
}
pub fn uart_drain(handle: Handle, budget: usize) -> Result<usize, Error> {
    let budget = u32::try_from(budget).map_err(|_| Error::new(ErrorCode::InvalidArgument))?;
    invoke(abi::Operation::UartDrain, handle, &budget.to_le_bytes()).and_then(|n| {
        if n <= budget {
            Ok(n as usize)
        } else {
            Err(Error::new(ErrorCode::Protocol))
        }
    })
}

pub fn rpc_submit(
    handle: Handle,
    opcode: u32,
    bytes: &[u8],
    wait: Wait,
) -> Result<RequestId, Error> {
    let value = invoke(
        abi::Operation::RpcSubmit,
        handle,
        &abi::encode_send(
            if bytes.is_empty() {
                0
            } else {
                bytes.as_ptr() as usize
            },
            bytes.len(),
            opcode,
            wait,
        )?,
    )?;
    RequestId::from_raw(value).ok_or(Error::new(ErrorCode::Protocol))
}
pub fn rpc_accept(handle: Handle, packet: &mut [u8], wait: Wait) -> Result<RpcRequest, Error> {
    let len = invoke(
        abi::Operation::RpcAccept,
        handle,
        &abi::encode_receive(packet.as_mut_ptr() as usize, packet.len(), wait)?,
    )?;
    RpcRequest::decode(packet, len).ok_or(Error::new(ErrorCode::Protocol))
}
pub fn rpc_reply(handle: Handle, id: RequestId, bytes: &[u8]) -> Result<(), Error> {
    invoke(
        abi::Operation::RpcReply,
        handle,
        &abi::encode_rpc_reply(
            id.raw(),
            if bytes.is_empty() {
                0
            } else {
                bytes.as_ptr() as usize
            },
            bytes.len(),
        )?,
    )
    .map(|_| ())
}
pub fn rpc_wait_reply(
    handle: Handle,
    id: RequestId,
    packet: &mut [u8],
    wait: Wait,
) -> Result<Received, Error> {
    let len = invoke(
        abi::Operation::RpcWait,
        handle,
        &abi::encode_rpc_wait(id.raw(), packet.as_mut_ptr() as usize, packet.len(), wait)?,
    )?;
    let received = Received::decode(packet, len)
        .filter(|r| r.tag == id.raw() && r.len <= cortexos_types::rpc::MAX_PAYLOAD)
        .ok_or(Error::new(ErrorCode::Protocol))?;
    Ok(received)
}

pub fn queue_send(handle: Handle, tag: u32, bytes: &[u8], wait: Wait) -> Result<(), Error> {
    let address = if bytes.is_empty() {
        0
    } else {
        bytes.as_ptr() as usize
    };
    invoke(
        abi::Operation::QueueSend,
        handle,
        &abi::encode_send(address, bytes.len(), tag, wait)?,
    )
    .map(|_| ())
}
pub fn queue_receive(handle: Handle, packet: &mut [u8], wait: Wait) -> Result<Received, Error> {
    let len = invoke(
        abi::Operation::QueueReceive,
        handle,
        &abi::encode_receive(packet.as_mut_ptr() as usize, packet.len(), wait)?,
    )?;
    Received::decode(packet, len).ok_or(Error::new(ErrorCode::Protocol))
}
pub fn queue_inspect(handle: Handle) -> Result<u32, Error> {
    invoke(abi::Operation::QueueInspect, handle, &[])
}

pub use cortexos_types::message::ChannelStats as LogStats;

pub fn log_submit(handle: Handle, bytes: &[u8]) -> Result<bool, Error> {
    let span = abi::encode_receive(
        if bytes.is_empty() {
            0
        } else {
            bytes.as_ptr() as usize
        },
        bytes.len(),
        Wait::Poll,
    )?;
    match invoke(abi::Operation::LogSubmit, handle, &span[..8])? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(Error::new(ErrorCode::Protocol)),
    }
}

fn receive_record(
    operation: abi::Operation,
    handle: Handle,
    bytes: &mut [u8],
    wait: Wait,
) -> Result<usize, Error> {
    let pointer = if bytes.is_empty() {
        0
    } else {
        bytes.as_mut_ptr() as usize
    };
    let n = invoke(
        operation,
        handle,
        &abi::encode_receive(pointer, bytes.len(), wait)?,
    )? as usize;
    if n <= bytes.len() {
        Ok(n)
    } else {
        Err(Error::new(ErrorCode::Protocol))
    }
}

pub fn log_drain(handle: Handle, bytes: &mut [u8], wait: Wait) -> Result<usize, Error> {
    receive_record(abi::Operation::LogDrain, handle, bytes, wait)
}

pub fn queue_receive_bytes(handle: Handle, bytes: &mut [u8], wait: Wait) -> Result<usize, Error> {
    receive_record(abi::Operation::QueueReceiveBytes, handle, bytes, wait)
}

pub fn log_inspect(handle: Handle) -> Result<LogStats, Error> {
    let mut bytes = [0; cortexos_types::message::STATS_BYTES];
    let span = abi::encode_receive(bytes.as_mut_ptr() as usize, bytes.len(), Wait::Poll)?;
    if invoke(abi::Operation::LogInspect, handle, &span[..8])? != bytes.len() as u32 {
        return Err(Error::new(ErrorCode::Protocol));
    }
    LogStats::decode(&bytes).ok_or(Error::new(ErrorCode::Protocol))
}

// Only the caller may enroll during this transaction. Every removed owner
// has had its completion delivered, including expiry and short-buffer errors.
#[inline]
fn with_waits<R>(cs: &CriticalSection, f: impl FnOnce(&mut gate::Waits) -> R) -> R {
    let mut waits = WAITS.borrow(cs).borrow_mut();
    let before = waits.pending_mask();
    let result = f(&mut waits);
    let woke = before & !waits.pending_mask() != 0;
    drop(waits);
    if woke {
        scheduler::request_preemption_if_needed_in(cs);
    }
    result
}

struct Services<B>(core::marker::PhantomData<B>);

impl<U: UartBackend> gate::WaitServices for Services<U> {
    fn discard(cs: &CriticalSection, completion: &Completion) -> Option<Reply> {
        if matches!(
            completion.key().kind,
            WaitKind::QueueSend | WaitKind::QueueReceive | WaitKind::RpcAccept | WaitKind::Reply
        ) {
            channels::discard(cs, completion)
        } else if matches!(completion.key().kind, WaitKind::UartRx | WaitKind::UartTx) {
            uarts::discard(cs, completion)
        } else {
            None
        }
    }

    fn after_expire(cs: &CriticalSection, waits: &mut gate::Waits, now: u32, slots: u32) {
        uarts::after_expire::<U>(cs, waits, now, slots);
    }
}

impl<B: PlatformBackend> gate::Handler for Services<B> {
    #[cfg(all(feature = "uart-fixture", feature = "mpu-reference"))]
    fn probe_fast_irq_in_svc() {
        B::probe_fast_irq_in_svc();
    }
    #[cfg(feature = "mpu-probe-fixture")]
    fn probe(cs: &CriticalSection, operation: u32, argument: u32) -> u32 {
        B::probe(cs, operation, argument)
    }
    #[cfg(feature = "mpu-probe-fixture")]
    fn before_expire(now: u32) {
        B::before_expire(now);
    }
    #[cfg(feature = "mpu-probe-fixture")]
    fn after_tick(now: u32) {
        B::after_expire(now);
    }

    #[inline(never)]
    fn handle(call: gate::Call<'_>) -> Result<u32, Error> {
        let domain = call.task_domain();
        let (cs, decoded, slot, handle, _, live) = call.into_parts();
        match decoded {
            Request::StackSample { pid, address } => health::scan(slot, pid, address, domain, live),
            Request::HeartbeatOwn => health::heartbeat(slot),
            Request::WatchdogFeed => health::feed::<B>(slot),
            Request::HealthRead { kind, address } => {
                health::read::<B>(slot, kind, address, domain, live)
            }
            Request::TaskDiagnostics { pid, address } => {
                health::task(slot, pid, address, domain, live)
            }
            Request::LedSet(mode) => health::led::<B>(mode),
            Request::PwmSet(percent) => health::pwm::<B>(percent),
            Request::ClockNow
            | Request::ClockSleep(_)
            | Request::ClockYield
            | Request::SignalWait(_)
            | Request::SignalGive => unreachable!("core SVC handled by gate"),
            Request::ProbeScalar(value) => Ok(value),
            Request::QueueSend {
                address,
                len,
                tag,
                wait,
            } => channels::send_in::<B>(cs, slot, address, len, tag, wait, domain, live),
            Request::QueueReceive {
                address,
                capacity,
                wait,
            } => channels::receive::<B>(cs, slot, address, capacity, wait, domain, live),
            Request::QueueInspect => channels::inspect_in(cs, slot),
            Request::QueueReceiveBytes {
                address,
                capacity,
                wait,
            }
            | Request::LogDrain {
                address,
                capacity,
                wait,
            } => channels::receive_bytes::<B>(cs, slot, address, capacity, wait, domain, live),
            Request::LogSubmit { address, len } => {
                channels::log_submit::<B>(cs, slot, address, len, domain, live)
            }
            Request::LogInspect { address, capacity } => {
                channels::log_inspect(cs, slot, address, capacity, domain, live)
            }
            Request::RpcSubmit {
                address,
                len,
                opcode,
                wait,
            } => channels::rpc::submit::<B>(cs, slot, address, len, opcode, wait, domain, live),
            Request::RpcAccept {
                address,
                capacity,
                wait,
            } => channels::rpc::accept::<B>(cs, slot, address, capacity, wait, domain, live),
            Request::RpcReply { id, address, len } => {
                channels::rpc::reply::<B>(cs, slot, id, address, len, domain, live)
            }
            Request::RpcWait {
                id,
                address,
                capacity,
                wait,
            } => {
                channels::rpc::wait_reply::<B>(cs, slot, id, address, capacity, wait, domain, live)
            }
            Request::UartRead {
                address,
                capacity,
                wait,
            } => {
                if !matches!(wait, Wait::Poll | Wait::For(0)) {
                    authorize(cs, handle, Operation::UartWaitRx)?;
                }
                uarts::read::<B>(cs, slot, address, capacity, wait, domain, live)
            }
            Request::UartWrite { address, len, wait } => {
                if !matches!(wait, Wait::Poll | Wait::For(0)) {
                    authorize(cs, handle, Operation::UartWaitTx)?;
                }
                uarts::write::<B>(cs, slot, address, len, wait, domain, live)
            }
            Request::UartWaitRx(wait) => uarts::wait_rx::<B>(cs, slot, wait, live),
            Request::UartWaitTx { space, wait } => uarts::wait_tx::<B>(cs, slot, space, wait, live),
            Request::UartStats { address, capacity } => {
                uarts::stats::<B>(cs, slot, address, capacity, domain, live)
            }
            Request::UartDrain(budget) => uarts::drain::<B>(cs, slot, budget),
        }
    }
}

#[inline]
pub fn on_tick<B: PlatformBackend>(now: u32) {
    gate::on_tick::<Services<B>>(now);
}

/// # Safety
/// Only the assembly SVC entry may supply the live hardware exception frame.
#[inline]
pub unsafe extern "C" fn dispatch<B: PlatformBackend>(sp: *mut u32, exc_return: u32) {
    unsafe { gate::dispatch_with::<Services<B>>(sp, exc_return) }
}

#[cfg(feature = "mpu-probe-fixture")]
pub fn give_to_signal<B: PlatformBackend>(slot: usize) {
    gate::give_to_signal::<Services<B>>(slot)
}

#[cfg(feature = "uart-fixture")]
pub mod fixture {
    pub use super::channels::{
        inspect,
        rpc::{stale_reply_count, stale_reply_count_in},
    };
    #[cfg(feature = "mpu-probe-fixture")]
    pub use super::channels::{probe_irq_io, send};
}
