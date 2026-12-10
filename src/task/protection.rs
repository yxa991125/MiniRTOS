// Protected task gate and a bounded strict-deadline signal service.
use super::{
    domain::{Domain, Region, TaskPrivilege},
    scheduler,
    service_policy::{Handle, MAX_SERVICE_OBJECTS, Operation, Policy, PolicyError},
    syscall_abi::{self as abi, Error, ErrorCode, Reply, Request},
    user_buffer,
    wait::{Completion, Outcome, Wait, WaitError, WaitKey, WaitKind, WaitTable},
};
use core::cell::RefCell;
use cortex_m::interrupt::Mutex;
use crate::task::critical::{free, CriticalSection};
#[cfg(feature = "mpu-svc-stages")]
use cortexos_timing_runtime::stages::{self, Point};
#[path = "channel.rs"]
mod channels;
#[cfg(feature = "mpu-probe")]
#[path = "deadline_probe.rs"]
mod deadline_probe;
#[path = "health_runtime.rs"]
mod health;
#[path = "uart_runtime.rs"]
mod uarts;
pub use super::health::{HealthSnapshot, HealthSpec, LedAction, TaskInfo};
pub use super::message::{ChannelSpec, Received};
pub use super::rpc::{RequestId, RpcRequest, RpcSpec};
pub use super::stack_sample::Status as StackSample;
pub use super::uart::{Port as UartPort, UartSnapshot, UartSpec};

#[path = "../arch/cortex_m/mpu.rs"]
mod hardware;
pub use hardware::{available, init};
pub fn flash() -> Region {
    hardware::FLASH
}
pub fn user_ram() -> Region {
    hardware::USER_RAM
}
#[inline]
pub fn is_unprivileged_thread() -> bool {
    let exception: u32;
    unsafe { core::arch::asm!("mrs {0}, ipsr", out(reg) exception, options(nostack)); }
    exception == 0 && cortex_m::register::control::read().npriv().is_unprivileged()
}
pub fn activate(privilege: TaskPrivilege) {
    hardware::activate(privilege);
}
#[cfg(feature = "mpu-bench")]
pub(crate) fn activate_production_3region(privilege: TaskPrivilege) {
    hardware::activate_production_3region(privilege);
}

pub const DENIED: u32 = 0xFFFF_FFFF;
pub const BAD_ADDRESS: u32 = 0xFFFF_FFFE;
pub const TIMEOUT: u32 = 0xFFFF_FFFD;
pub const INVALID: u32 = 0xFFFF_FFFC;
pub const BUSY: u32 = 0xFFFF_FFFB;
pub const CAPACITY: u32 = 0xFFFF_FFFA;
pub const CANCELLED: u32 = 0xFFFF_FFF9;
pub const YIELD: u32 = 1;
pub const SLEEP: u32 = 2;
pub const NOW: u32 = 3;
pub const ECHO: u32 = 4;
pub const SIGNAL_WAIT: u32 = 5;
pub const SIGNAL_GIVE: u32 = 6;
pub const PROBE_RESULT: u32 = 7;
pub const PROBE_START: u32 = 8;
pub const PROBE_WAIT_STATS: u32 = 9;
pub const PROBE_DEADLINE_ARM: u32 = 10;
pub const PROBE_DEADLINE_INFO: u32 = 11;
pub const PROBE_DEADLINE_FINISH: u32 = 12;

pub type ServicePolicy = Policy<MAX_SERVICE_OBJECTS, { scheduler::MAX_TASKS }>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallError {
    PermissionDenied,
    SchedulerStarted,
    AlreadyInstalled,
    InvalidPrincipal,
    InvalidResource,
    ResourceCapacity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootError {
    Images(super::image::ImageError),
    Services(InstallError),
    IdentityChanged,
}

static SERVICES: Mutex<RefCell<Option<ServicePolicy>>> = Mutex::new(RefCell::new(None));
// Per-task send staging, retained only while blocked; shared by queues, RPC and UART.
static COPIES: Mutex<RefCell<[[u8; 512]; scheduler::MAX_TASKS]>> =
    Mutex::new(RefCell::new([[0; 512]; scheduler::MAX_TASKS]));

#[cfg(feature = "mpu-probe")]
pub(crate) fn probe_services_installed() -> bool {
    free(|cs| SERVICES.borrow(cs).borrow().is_some())
}

pub fn install_services(policy: ServicePolicy) -> Result<(), InstallError> {
    install_services_with_channels(policy, &[])
}

pub fn install_services_with_channels(
    policy: ServicePolicy,
    specs: &[ChannelSpec],
) -> Result<(), InstallError> {
    let mut policy = Some(policy);
    free(|_| {
        preflight_services(policy.as_ref().unwrap(), specs, &[], &[], &[], None)?;
        commit_services(&mut policy, specs, &[], &[]);
        Ok(())
    })
}

fn preflight_services(
    policy: &ServicePolicy,
    specs: &[ChannelSpec],
    planned: &[usize],
    rpcs: &[RpcSpec],
    uart_specs: &[UartSpec],
    health_spec: Option<HealthSpec>,
) -> Result<(), InstallError> {
    let exception: u32;
    unsafe {
        core::arch::asm!("mrs {0}, ipsr", out(reg) exception, options(nostack));
    }
    if exception != 0
        || cortex_m::register::control::read()
            .npriv()
            .is_unprivileged()
    {
        return Err(InstallError::PermissionDenied);
    }
    free(|cs| {
        if scheduler::current_pid().is_some() {
            return Err(InstallError::SchedulerStarted);
        }
        if SERVICES.borrow(cs).borrow().is_some() {
            return Err(InstallError::AlreadyInstalled);
        }
        for pid in 0..scheduler::MAX_TASKS {
            if policy.has_grants(pid)
                && !planned.contains(&pid)
                && !matches!(
                    scheduler::task_privilege_in(cs, pid),
                    Some(TaskPrivilege::Protected(_))
                )
            {
                return Err(InstallError::InvalidPrincipal);
            }
        }
        channels::preflight(policy, specs, rpcs)?;
        uarts::preflight(policy, uart_specs)?;
        health::preflight(policy, health_spec, planned)?;
        Ok(())
    })
}

fn commit_services(
    policy: &mut Option<ServicePolicy>,
    specs: &[ChannelSpec],
    rpcs: &[RpcSpec],
    uart_specs: &[UartSpec],
) {
    free(|cs| {
        let mut installed = SERVICES.borrow(cs).borrow_mut();
        assert!(installed.is_none(), "preflighted service installation");
        assert!(policy.is_some(), "preflighted policy ownership");
        channels::install(specs, rpcs);
        uarts::install(uart_specs);
        *installed = policy.take();
    });
}

/// Trusted boot transaction: all recoverable configuration errors precede any
/// arena initialization, task publication, service binding or trace callback.
pub fn create_boot_system<const N: usize>(
    images: &[super::image::BootImage; N],
    expected_pids: &[usize; N],
    policy: ServicePolicy,
    specs: &[ChannelSpec],
) -> Result<[usize; N], BootError> {
    create_boot_system_with_rpc(images, expected_pids, policy, specs, &[])
}

pub fn create_boot_system_with_rpc<const N: usize>(
    images: &[super::image::BootImage; N],
    expected_pids: &[usize; N],
    policy: ServicePolicy,
    specs: &[ChannelSpec],
    rpcs: &[RpcSpec],
) -> Result<[usize; N], BootError> {
    create_boot_system_with_devices(images, expected_pids, policy, specs, rpcs, &[])
}

pub fn create_boot_system_with_devices<const N: usize>(
    images: &[super::image::BootImage; N],
    expected_pids: &[usize; N],
    policy: ServicePolicy,
    specs: &[ChannelSpec],
    rpcs: &[RpcSpec],
    uart_specs: &[UartSpec],
) -> Result<[usize; N], BootError> {
    create_boot_system_with_health(images, expected_pids, policy, specs, rpcs, uart_specs, None)
}

pub fn create_boot_system_with_health<const N: usize>(
    images: &[super::image::BootImage; N],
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
        preflight_services(policy.as_ref().unwrap(), specs, &pids, rpcs, uart_specs, health_spec)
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
        commit_services(&mut policy, specs, rpcs, uart_specs);
        health::install(health_spec);
        Ok(created)
    })?;
    scheduler::trace_boot_images(images, &pids);
    Ok(pids)
}

fn signal_slot(cs: &CriticalSection, raw: u32, operation: Operation) -> Result<usize, u32> {
    authorize(cs, raw, operation).map_err(|_| DENIED)
}

fn authorize(cs: &CriticalSection, raw: u32, operation: Operation) -> Result<usize, Error> {
    let caller = scheduler::current_pid().ok_or(Error::new(ErrorCode::WrongContext))?;
    {
        SERVICES
            .borrow(cs)
            .borrow()
            .as_ref()
            .ok_or(Error::new(ErrorCode::Denied))?
            .authorize(caller, Handle::from_raw(raw), operation)
            .map_err(|error| {
                Error::new(match error {
                    PolicyError::InvalidHandle => ErrorCode::InvalidHandle,
                    PolicyError::WrongType => ErrorCode::WrongType,
                    PolicyError::Capacity => ErrorCode::Capacity,
                    _ => ErrorCode::Denied,
                })
            })
    }
}

#[repr(C)]
pub struct BasicFrame {
    pub r0: u32,
    pub r1: u32,
    pub r2: u32,
    pub r3: u32,
    pub r12: u32,
    pub lr: u32,
    pub pc: u32,
    pub xpsr: u32,
}

struct Signals {
    tokens: [bool; MAX_SERVICE_OBJECTS],
}
static SIGNALS: Mutex<RefCell<Signals>> = Mutex::new(RefCell::new(Signals {
    tokens: [false; MAX_SERVICE_OBJECTS],
}));
// One table for protected service waits, not one independently reusable task
// slot per object/service. Queue and device gates will share this same owner.
static WAITS: Mutex<RefCell<WaitTable<{ scheduler::MAX_TASKS }>>> =
    Mutex::new(RefCell::new(WaitTable::new()));

/// All scalar and buffer arguments cross the same gate; closures never do.
pub fn call(operation: u32, argument: u32, pointer: usize, len: usize) -> u32 {
    let exception: u32;
    unsafe {
        core::arch::asm!("mrs {0}, ipsr", out(reg) exception, options(nostack));
    }
    if exception != 0 {
        return DENIED;
    }
    let result: u32;
    unsafe {
        core::arch::asm!("svc 1", inout("r0") operation => result,
            inout("r1") argument => _, in("r2") pointer, in("r3") len,
            lateout("r12") _, options(nostack));
    }
    result
}

pub fn sleep(ms: u32) {
    assert_eq!(call(SLEEP, ms, 0, 0), 0);
}
pub fn yield_now() {
    assert_eq!(call(YIELD, 0, 0, 0), 0);
}
pub fn now() -> u32 {
    call(NOW, 0, 0, 0)
}

pub type SignalError = Error;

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
    let mut bytes = [0; super::health::HEALTH_BYTES];
    if health_copy(abi::Operation::HealthRead, handle, 0, &mut bytes)? != bytes.len() as u32 {
        return Err(Error::new(ErrorCode::Protocol));
    }
    HealthSnapshot::decode(&bytes).ok_or(Error::new(ErrorCode::Protocol))
}
pub fn health_trace(handle: Handle) -> Result<[u32; 9], Error> {
    let mut bytes = [0; super::health::TRACE_BYTES];
    if health_copy(abi::Operation::HealthRead, handle, 1, &mut bytes)? != bytes.len() as u32 {
        return Err(Error::new(ErrorCode::Protocol));
    }
    super::health::decode(&bytes).ok_or(Error::new(ErrorCode::Protocol))
}
#[cfg(feature = "mpu-lse-prepared")]
#[inline(never)]
pub fn timing_window_snapshot(handle: Handle) -> Result<crate::timing_window_witness::Snapshot, Error> {
    use crate::timing_window_witness::{Snapshot, WIRE_BYTES};
    let mut bytes = [0; WIRE_BYTES];
    if health_copy(abi::Operation::HealthRead, handle, 2, &mut bytes)? != WIRE_BYTES as u32 {
        return Err(Error::new(ErrorCode::Protocol));
    }
    super::health::decode(&bytes).and_then(Snapshot::from_words)
        .ok_or(Error::new(ErrorCode::Protocol))
}
pub fn health_task_info(handle: Handle, pid: u32) -> Result<TaskInfo, Error> {
    if pid == super::health::LIST_TASKS {
        return Err(Error::new(ErrorCode::InvalidArgument));
    }
    let mut bytes = [0; super::health::TASK_BYTES];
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
    let mut bytes = [0; super::stack_sample::WIRE_BYTES];
    if health_copy(abi::Operation::StackSample, handle, pid, &mut bytes)? != bytes.len() as u32 {
        return Err(Error::new(ErrorCode::Protocol));
    }
    StackSample::decode(&bytes)
        .filter(|s| s.pid == pid)
        .ok_or(Error::new(ErrorCode::Protocol))
}
pub fn health_list_tasks(handle: Handle, out: &mut [u32; 8]) -> Result<usize, Error> {
    let mut bytes = [0; super::health::LIST_BYTES];
    let count = health_copy(
        abi::Operation::TaskDiagnostics,
        handle,
        super::health::LIST_TASKS,
        &mut bytes,
    )? as usize;
    let words = super::health::decode::<8>(&bytes).ok_or(Error::new(ErrorCode::Protocol))?;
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

/// Low-level task-side ABI entry. No request memory is read in a Handler or a
/// trusted/MSP thread; trusted callers use explicit kernel-internal services.
pub fn call_versioned(selector: u32, handle: u32, pointer: usize, len: usize) -> Reply {
    let exception: u32;
    unsafe {
        core::arch::asm!("mrs {0}, ipsr", out(reg) exception, options(nostack));
    }
    if exception != 0
        || !cortex_m::register::control::read()
            .npriv()
            .is_unprivileged()
    {
        return Reply::error(Error::new(ErrorCode::WrongContext));
    }
    #[cfg(feature = "mpu-svc-envelope")]
    return envelope::call(selector, handle, pointer, len);
    #[cfg(not(feature = "mpu-svc-envelope"))]
    {
    let (status, value): (u32, u32);
    unsafe {
        core::arch::asm!("svc 1", inout("r0") selector => status,
            inout("r1") handle => value, in("r2") pointer, in("r3") len,
            lateout("r12") _, options(nostack));
    }
    Reply { status, value }
    }
}

#[cfg(feature = "mpu-svc-envelope")]
#[path = "timing_envelope.rs"]
mod envelope;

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

pub(crate) fn uart_irq(role: crate::platform::uart::UartRole) {
    uarts::on_irq(role);
}

#[cfg(cortexos_uart_fixture)]
pub(crate) fn uart_probe_pending(write: bool) -> bool {
    uarts::probe_pending(write)
}

#[cfg(cortexos_uart_fixture)]
pub(crate) fn uart_probe_irq_work() -> (u32, u32) {
    uarts::probe_irq_work()
}

#[cfg(cortexos_uart_fixture)]
pub(crate) fn uart_probe_idle_irq_preserves() -> bool {
    uarts::probe_idle_irq_preserves()
}

#[cfg(cortexos_uart_fixture)]
pub(crate) fn uart_probe_tx_ready_waiting() -> bool {
    uarts::probe_tx_ready_waiting()
}

#[cfg(cortexos_uart_fixture)]
pub(crate) fn queue_probe_waiting(pid:usize,slot:usize)->bool {
    free(|cs|{
        let waits=WAITS.borrow(cs).borrow();
        waits.ticket(pid).is_some_and(|ticket|waits.eligible(ticket,WaitKey{object:slot,kind:WaitKind::QueueReceive},crate::timer::systick::now()))
    })
}
#[cfg(cortexos_uart_fixture)]
pub(crate) fn queue_probe_only_or_idle(pid: usize, slot: usize) -> bool {
    free(|cs| {
        let waits = WAITS.borrow(cs).borrow();
        waits.pending_count() == 0 || (waits.pending_count() == 1 &&
            waits.ticket(pid).is_some_and(|ticket| waits.eligible(ticket,
                WaitKey { object: slot, kind: WaitKind::QueueReceive },
                crate::timer::systick::now())))
    })
}
#[cfg(cortexos_uart_fixture)]
pub(crate) fn probe_wait_snapshot()->(super::wait::WaitStats,usize){free(|cs|{let waits=WAITS.borrow(cs).borrow();(waits.stats(),waits.pending_count())})}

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
    let mut bytes = [0; super::uart::SNAPSHOT_BYTES];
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
        .filter(|r| r.tag == id.raw() && r.len <= super::rpc::MAX_PAYLOAD)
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

pub use super::message::ChannelStats as LogStats;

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
    let mut bytes = [0; super::message::STATS_BYTES];
    let span = abi::encode_receive(bytes.as_mut_ptr() as usize, bytes.len(), Wait::Poll)?;
    if invoke(abi::Operation::LogInspect, handle, &span[..8])? != bytes.len() as u32 {
        return Err(Error::new(ErrorCode::Protocol));
    }
    LogStats::decode(&bytes).ok_or(Error::new(ErrorCode::Protocol))
}

fn signal_key(object: usize) -> WaitKey {
    WaitKey {
        object,
        kind: WaitKind::Signal,
    }
}

fn legacy_error(error: Error) -> u32 {
    match error.code {
        ErrorCode::InvalidArgument => INVALID,
        ErrorCode::TimedOut => TIMEOUT,
        ErrorCode::Busy => BUSY,
        ErrorCode::Capacity => CAPACITY,
        ErrorCode::Cancelled => CANCELLED,
        _ => DENIED,
    }
}

fn native_wait_error(error: WaitError) -> Error {
    Error::new(match error {
        WaitError::InvalidTask | WaitError::InvalidTimeout => ErrorCode::InvalidArgument,
        WaitError::WouldBlock => ErrorCode::TimedOut,
        WaitError::Busy => ErrorCode::Busy,
        WaitError::SequenceExhausted => ErrorCode::Capacity,
    })
}

// Bit zero is kernel-owned delivery format metadata; frames are 8-byte aligned.
const VERSIONED_CONTEXT: usize = 1;

fn complete(cs: &CriticalSection, completion: Completion) {
    let override_reply = if matches!(
        completion.key().kind,
        WaitKind::QueueSend | WaitKind::QueueReceive | WaitKind::RpcAccept | WaitKind::Reply
    ) {
        channels::discard(cs, &completion)
    } else if matches!(completion.key().kind, WaitKind::UartRx | WaitKind::UartTx) {
        uarts::discard(cs, &completion)
    } else {
        None
    };
    deliver(cs, completion, override_reply);
}

fn deliver(cs: &CriticalSection, completion: Completion, reply_override: Option<Reply>) {
    let pid = completion.ticket().pid();
    let context = completion.context();
    let frame = context & !VERSIONED_CONTEXT;
    let value = match completion.outcome() {
        Outcome::Granted => 0,
        Outcome::TimedOut => TIMEOUT,
        Outcome::Cancelled => CANCELLED,
        Outcome::Failed => INVALID,
    };
    // Task domains are immutable and protected tasks cannot be deleted/reused.
    assert!(
        matches!(scheduler::task_privilege_in(cs, pid), Some(TaskPrivilege::Protected(domain))
        if domain.stack_contains(frame, core::mem::size_of::<BasicFrame>()) && frame & 7 == 0),
        "invalid wait delivery frame"
    );
    unsafe {
        if context & VERSIONED_CONTEXT != 0 {
            let reply = reply_override.unwrap_or_else(|| match completion.outcome() {
                Outcome::Granted => Reply::success(0),
                Outcome::TimedOut => Reply::error(Error::new(
                    if completion.key().kind == WaitKind::QueueSend {
                        ErrorCode::TimeoutNotSubmitted
                    } else {
                        ErrorCode::TimedOut
                    },
                )),
                Outcome::Cancelled => Reply::error(Error::new(ErrorCode::Cancelled)),
                Outcome::Failed => Reply::error(Error::new(ErrorCode::InvalidArgument)),
            });
            (frame as *mut u32).write(reply.status);
            (frame as *mut u32).add(1).write(reply.value);
        } else {
            (frame as *mut u32).write(value);
        }
    }
    scheduler::unblock_deferred_in(cs, pid);
}

fn expire(cs: &CriticalSection, waits: &mut WaitTable<{ scheduler::MAX_TASKS }>, now: u32) -> bool {
    const _: () = assert!(MAX_SERVICE_OBJECTS <= u32::BITS as usize);
    let mut changed = false;
    let mut uart_slots = 0u32;
    if !waits.has_pending() { return false; }
    let mut mask = waits.pending_mask();
    while mask != 0 {
        let pid = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        if let Some(completion) = waits.expire(pid, now) {
            #[cfg(feature = "mpu-queue-cost")]
            crate::queue_cost_fixture::work(true);
            #[cfg(feature = "mpu-svc-stages")]
            stages::work(0);
            if matches!(completion.key().kind, WaitKind::UartRx | WaitKind::UartTx) {
                uart_slots |= 1 << completion.key().object;
            }
            complete(cs, completion);
            changed = true;
        }
    }
    // Retire every expired owner before an exposed UART successor can consume.
    if uart_slots != 0 {
        uarts::after_expire(cs, waits, now, uart_slots);
    }
    changed
}

pub fn on_tick(now: u32) {
    #[cfg(feature = "mpu-queue-cost")]
    if queue_cost_tick(now) { return; }
    #[cfg(feature = "mpu-probe")]
    assert_eq!(call(NOW, 0, 0, 0), DENIED);
    #[cfg(feature = "mpu-probe")]
    assert_eq!(
        call_versioned(abi::Operation::ClockNow.selector(), 0, 0, 0).decode(),
        Err(Error::new(ErrorCode::WrongContext))
    );
    #[cfg(feature = "mpu-probe")]
    deadline_probe::before_expire(now);
    free(|cs| {
        expire(cs, &mut WAITS.borrow(cs).borrow_mut(), now);
    });
    #[cfg(feature = "mpu-probe")]
    deadline_probe::after_expire(now);
}

#[cfg(feature = "mpu-queue-cost")]
pub(crate) fn queue_cost_snapshot() -> (u32, u32, u32, u32) {
    free(|cs| {
        let waits = WAITS.borrow(cs).borrow();
        let now = crate::timer::systick::now();
        let (receivers, _) = waits.cost_counts(WaitKey { object: 8, kind: WaitKind::QueueReceive }, now);
        let (senders, _) = waits.cost_counts(WaitKey { object: 8, kind: WaitKind::QueueSend }, now);
        let (_, due) = waits.cost_counts(WaitKey { object: 9, kind: WaitKind::QueueSend }, now);
        (channels::cost_occupied(cs, 8), receivers, senders, due)
    })
}

#[cfg(feature = "mpu-queue-cost")]
fn queue_cost_tick(now: u32) -> bool {
    use crate::queue_cost_fixture as fixture;
    free(|cs| {
        let mut waits = WAITS.borrow(cs).borrow_mut();
        let Some(ticket) = waits.ticket(fixture::caller()) else { return false; };
        let ready = signal_key(2);
        if !waits.eligible(ticket, ready, now) { return false; }
        let c = fixture::case();
        let receive = WaitKey { object: 8, kind: WaitKind::QueueReceive };
        let send = WaitKey { object: 8, kind: WaitKind::QueueSend };
        let aux = WaitKey { object: 9, kind: WaitKind::QueueSend };
        let (receivers, _) = waits.cost_counts(receive, now);
        let (senders, _) = waits.cost_counts(send, now);
        let (_, due) = waits.cost_counts(aux, now);
        if receivers != c.receivers || senders != c.senders || due != c.expired
            || channels::cost_occupied(cs, 8) != c.occupied { return false; }
        // The exact registered signal wait is completed through the normal
        // single-winner protocol. Only this one SysTick expiry pass is deferred.
        let completion = waits.finish(ticket, ready, Outcome::Granted, now).unwrap();
        deliver(cs, completion, None);
        if c.expired > 0 {
            fixture::CORTEXOS_QUEUE_COST.deferred.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            true
        } else { false }
    })
}

fn wait_on_signal(cs: &CriticalSection, slot: usize, wait: Wait, context: usize) -> Result<(), Error> {
    wait.validate().map_err(native_wait_error)?;
    {
        let mut signals = SIGNALS.borrow(cs).borrow_mut();
        let mut waits = WAITS.borrow(cs).borrow_mut();
        let now = crate::timer::systick::now();
        if expire(cs, &mut waits, now) {
            scheduler::request_preemption_if_needed_in(cs);
        }
        let pid = scheduler::current_pid().ok_or(Error::new(ErrorCode::WrongContext))?;
        if waits.ticket(pid).is_some() {
            return Err(Error::new(ErrorCode::Busy));
        }
        if signals.tokens[slot] {
            signals.tokens[slot] = false;
            return Ok(());
        }
        waits
            .begin(pid, signal_key(slot), wait, now, context)
            .map_err(native_wait_error)?;
        scheduler::block_current_in(cs, None);
        Ok(())
    }
}

#[cfg(feature = "mpu-probe")]
fn give_to_signal(slot: usize) {
    free(|cs| give_to_signal_in(cs, slot));
}

#[cfg(feature = "mpu-bench")]
pub(crate) fn bench_signal_give_from_irq(slot: usize) -> bool {
    free(|cs| {
        let mut waits = WAITS.borrow(cs).borrow_mut();
        let now = crate::timer::systick::now();
        let priorities = scheduler::task_priorities_in(cs);
        let key = signal_key(slot);
        let Some(ticket) = waits.select(key, now, &priorities) else {
            return false;
        };
        let completion = waits.finish(ticket, key, Outcome::Granted, now).unwrap();
        assert_eq!(completion.outcome(), Outcome::Granted);
        complete(cs, completion);
        scheduler::request_preemption_if_needed_in(cs);
        true
    })
}

fn give_to_signal_in(cs: &CriticalSection, slot: usize) {
    {
        let mut signals = SIGNALS.borrow(cs).borrow_mut();
        let mut waits = WAITS.borrow(cs).borrow_mut();
        let now = crate::timer::systick::now();
        expire(cs, &mut waits, now);
        let priorities = scheduler::task_priorities_in(cs);
        let key = signal_key(slot);
        if let Some(ticket) = waits.select(key, now, &priorities) {
            let completion = waits.finish(ticket, key, Outcome::Granted, now).unwrap();
            assert_eq!(completion.outcome(), Outcome::Granted);
            complete(cs, completion);
        } else {
            signals.tokens[slot] = true;
        }
        scheduler::request_preemption_if_needed_in(cs);
    }
}

fn dispatch_versioned(cs: &CriticalSection, operation: Result<abi::Operation, Error>, frame: &BasicFrame, domain: Domain, live: Region) -> Reply {
    let result = (|| {
        let operation = operation?;
        let slot = if let Some(permission) = operation.permission() {
            authorize(cs, frame.r1, permission)?
        } else {
            if !cfg!(feature = "mpu-probe") {
                return Err(Error::new(ErrorCode::UnsupportedOperation));
            }
            if domain.permissions & Domain::PROBE == 0 {
                return Err(Error::new(ErrorCode::Denied));
            }
            if frame.r1 != 0 {
                return Err(Error::new(ErrorCode::InvalidArgument));
            }
            0
        };
        #[cfg(feature = "mpu-svc-stages")]
        stages::point(Point::P3);
        let len = frame.r3 as usize;
        if len != operation.request_bytes() || len == 0 && frame.r2 != 0 {
            return Err(Error::detail(
                ErrorCode::InvalidArgument,
                operation.request_bytes() as u32,
            ));
        }
        let mut request = [0u8; abi::MAX_REQUEST_BYTES];
        if len != 0 {
            user_buffer::validate(
                domain,
                hardware::FLASH,
                live,
                frame.r2 as usize,
                len,
                user_buffer::Access::Read,
                1,
            )?;
            unsafe {
                core::ptr::copy_nonoverlapping(frame.r2 as *const u8, request.as_mut_ptr(), len);
            }
        }
        // Parse only the kernel copy. No enum/bool/struct is read through a user pointer.
        let decoded = Request::decode(operation, &request[..len])?;
        #[cfg(feature = "mpu-svc-stages")]
        {
            let (payload, wait) = match decoded {
                Request::QueueSend { len, wait, .. } | Request::UartWrite { len, wait, .. }
                    | Request::RpcSubmit { len, wait, .. } => (len as u32, Some(wait)),
                Request::QueueReceive { capacity, wait, .. } | Request::UartRead { capacity, wait, .. }
                    | Request::QueueReceiveBytes { capacity, wait, .. }
                    | Request::LogDrain { capacity, wait, .. } => (capacity as u32, Some(wait)),
                Request::SignalWait(wait) | Request::UartWaitRx(wait) => (0, Some(wait)),
                Request::UartWaitTx { space, wait } => (space as u32, Some(wait)),
                Request::LogSubmit { len, .. } | Request::RpcReply { len, .. } => (len as u32, None),
                _ => (0, None),
            };
            let (kind, ticks) = match wait {
                None => (0, 0), Some(Wait::Poll) => (1, 0),
                Some(Wait::For(ticks)) => (2, ticks), Some(Wait::Forever) => (3, 0),
            };
            stages::request(payload, kind, ticks);
            stages::point(Point::P4);
        }
        match decoded {
            Request::StackSample { pid, address } => health::scan(slot, pid, address, domain, live),
            Request::HeartbeatOwn => health::heartbeat(slot),
            Request::WatchdogFeed => health::feed(slot),
            Request::HealthRead { kind, address } => {
                health::read(slot, kind, address, domain, live)
            }
            Request::TaskDiagnostics { pid, address } => {
                health::task(slot, pid, address, domain, live)
            }
            Request::LedSet(mode) => health::led(mode),
            Request::PwmSet(percent) => health::pwm(percent),
            Request::ClockNow => Ok(crate::timer::systick::now()),
            Request::ClockSleep(ms) => {
                if crate::timer::systick::ms_to_ticks(ms) > i32::MAX as u32 {
                    return Err(Error::new(ErrorCode::InvalidArgument));
                }
                scheduler::sleep_ms(ms);
                Ok(0)
            }
            Request::ClockYield => {
                scheduler::request_context_switch();
                Ok(0)
            }
            Request::SignalWait(wait) => {
                wait_on_signal(cs, slot, wait, live.start | VERSIONED_CONTEXT)?;
                Ok(0)
            }
            Request::SignalGive => {
                give_to_signal_in(cs, slot);
                Ok(0)
            }
            Request::ProbeScalar(value) => Ok(value),
            Request::QueueSend {
                address,
                len,
                tag,
                wait,
            } => channels::send_in(cs, slot, address, len, tag, wait, domain, live),
            Request::QueueReceive {
                address,
                capacity,
                wait,
            } => channels::receive(cs, slot, address, capacity, wait, domain, live),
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
            } => channels::receive_bytes(cs, slot, address, capacity, wait, domain, live),
            Request::LogSubmit { address, len } => {
                channels::log_submit(cs, slot, address, len, domain, live)
            }
            Request::LogInspect { address, capacity } => {
                channels::log_inspect(cs, slot, address, capacity, domain, live)
            }
            Request::RpcSubmit {
                address,
                len,
                opcode,
                wait,
            } => channels::rpc::submit(cs, slot, address, len, opcode, wait, domain, live),
            Request::RpcAccept {
                address,
                capacity,
                wait,
            } => channels::rpc::accept(cs, slot, address, capacity, wait, domain, live),
            Request::RpcReply { id, address, len } => {
                channels::rpc::reply(cs, slot, id, address, len, domain, live)
            }
            Request::RpcWait {
                id,
                address,
                capacity,
                wait,
            } => channels::rpc::wait_reply(cs, slot, id, address, capacity, wait, domain, live),
            Request::UartRead {
                address,
                capacity,
                wait,
            } => {
                if !matches!(wait, Wait::Poll | Wait::For(0)) {
                    authorize(cs, frame.r1, Operation::UartWaitRx)?;
                }
                uarts::read(cs, slot, address, capacity, wait, domain, live)
            }
            Request::UartWrite { address, len, wait } => {
                if !matches!(wait, Wait::Poll | Wait::For(0)) {
                    authorize(cs, frame.r1, Operation::UartWaitTx)?;
                }
                uarts::write(cs, slot, address, len, wait, domain, live)
            }
            Request::UartWaitRx(wait) => uarts::wait_rx(cs, slot, wait, live),
            Request::UartWaitTx { space, wait } => uarts::wait_tx(cs, slot, space, wait, live),
            Request::UartStats { address, capacity } => {
                uarts::stats(cs, slot, address, capacity, domain, live)
            }
            Request::UartDrain(budget) => uarts::drain(cs, slot, budget),
        }
    })();
    match result {
        Ok(value) => Reply::success(value),
        Err(error) => Reply::error(error),
    }
}

/// Called only by the SVC assembly with a hardware exception frame on PSP.
pub unsafe extern "C" fn dispatch(sp: *mut u32, exc_return: u32) {
    #[cfg(feature = "mpu-rx-latency")]
    let mut latency = cortexos_timing_runtime::rx_latency::SvcGuard::new();
    // Keep validation, dispatch and outcome lookup in one mask epoch.
    free(|cs| {
        #[cfg(feature = "mpu-svc-stages")]
        { stages::point(Point::P2); stages::mask(false); }
        let bytes = if exc_return & 0x10 == 0 {
            26 * 4
        } else {
            8 * 4
        };
        if sp as usize & 7 != 0 {
            panic!("invalid SVC stack");
        }
        let privilege = scheduler::current_frame_privilege(cs, sp as usize, bytes)
            .expect("invalid SVC stack");
        // The integer frame is at the lowest address in BOTH frame formats;
        // S0-S15/FPSCR follow it at higher addresses in an extended frame.
        let frame = unsafe { &mut *sp.cast::<BasicFrame>() };
        #[cfg(feature = "mpu-svc-envelope")]
        { frame.r12 = 1; }
        let operation = abi::operation(frame.r0);
        #[cfg(feature = "mpu-rx-latency")]
        {
            latency.operation = operation.ok().map_or(0, |op| op as u32);
        }
        let TaskPrivilege::Protected(domain) = privilege else {
            if abi::is_versioned(frame.r0) {
                let reply = Reply::error(Error::new(ErrorCode::WrongContext));
                frame.r0 = reply.status;
                frame.r1 = reply.value;
            } else {
                frame.r0 = DENIED;
            }
            return;
        };
        let expected_return = if domain.allows_fpu() {
            0xFFFF_FFED
        } else {
            0xFFFF_FFFD
        };
        if exc_return != expected_return {
            panic!("SVC frame violates static FP policy");
        }
        let total = bytes + if frame.xpsr & (1 << 9) != 0 { 4 } else { 0 };
        if !domain.stack_contains(sp as usize, total) {
            panic!("SVC frame outside domain");
        }
        // A forged startup svc is never interpreted as a normal operation.
        let instruction = (frame.pc as usize).checked_sub(2);
        if !instruction.is_some_and(|pc| {
            hardware::FLASH.contains(pc, 2)
                && pc & 1 == 0
                && unsafe { (pc as *const u16).read() } == 0xDF01
        }) {
            frame.r0 = DENIED;
            return;
        }
        if abi::is_versioned(frame.r0) {
            #[cfg(feature = "mpu-timing")]
            let timing_operation = operation.ok().map_or(0, |op| op as u32);
            #[cfg(feature = "mpu-svc-stages")]
            stages::identify(timing_operation, domain.arena.start as u32);
            // The outer gate keeps validation, dispatch and reply under one mask.
            #[cfg(all(feature = "mpu-reference", cortexos_uart_fixture, not(feature = "mpu-queue-cost")))]
            crate::reference_fixture::probe_fast_irq_in_svc();
            #[cfg(feature = "mpu-timing")]
            if (1..=29).contains(&timing_operation) {
                super::timing::valid_svc(domain.arena.start);
            }
            let reply = dispatch_versioned(cs, operation,
                frame,
                domain,
                Region {
                    start: sp as usize,
                    size: total,
                },
            );
            #[cfg(feature = "mpu-svc-stages")]
            stages::point(Point::P5);
            frame.r0 = reply.status;
            frame.r1 = reply.value;
            #[cfg(feature = "mpu-timing")]
            {
                let outcome = if frame.r0 != 0 {
                    1
                } else if scheduler::current_waiting_in(cs) {
                    2
                } else {
                    0
                };
                #[cfg(feature = "mpu-svc-stages")]
                stages::result(frame.r0, outcome);
                #[cfg(feature = "mpu-queue-cost")]
                crate::queue_cost_fixture::outcome(frame.r0, outcome);
                #[cfg(feature = "mpu-svc-envelope")]
                {
                    frame.r12 = outcome;
                    if outcome == 2 {
                        cortexos_timing_runtime::envelope_blocked(domain.arena.start);
                    }
                }
                super::timing::svc_report(
                    if timing_operation <= 29 {
                        timing_operation
                    } else {
                        0
                    },
                    outcome,
                );
            }
            #[cfg(feature = "mpu-svc-stages")]
            stages::point(Point::P6a);
            return;
        }
        #[cfg(not(feature = "mpu-probe"))]
        {
            frame.r0 = DENIED;
            frame.r1 = 0;
        }
        // Prototype operations are acceptance adapters only, never a second route
        // around the installed object grants in the normal protected runtime.
        #[cfg(feature = "mpu-probe")]
        {
            let operation = frame.r0;
            frame.r0 = match operation {
                YIELD if domain.permissions & Domain::CLOCK != 0 => {
                    scheduler::request_context_switch();
                    0
                }
                SLEEP if domain.permissions & Domain::CLOCK != 0 => {
                    scheduler::sleep_ms(frame.r1);
                    0
                }
                NOW if domain.permissions & Domain::CLOCK != 0 => crate::timer::systick::now(),
                ECHO if domain.permissions & Domain::ECHO != 0 => {
                    let address = frame.r2 as usize;
                    let len = frame.r3 as usize;
                    let live_frame = Region {
                        start: sp as usize,
                        size: total,
                    };
                    if len > 128 {
                        INVALID
                    } else if !domain.writable(address, len)
                        || (len != 0
                            && live_frame.overlaps(Region {
                                start: address,
                                size: len,
                            }))
                    {
                        BAD_ADDRESS
                    } else {
                        let mut copy = [0u8; 128];
                        // Validation covers the complete range; the domain cannot change during copying.
                        unsafe {
                            core::ptr::copy_nonoverlapping(
                                address as *const u8,
                                copy.as_mut_ptr(),
                                len,
                            );
                            for byte in &mut copy[..len] {
                                *byte ^= 0x20;
                            }
                            core::ptr::copy_nonoverlapping(copy.as_ptr(), address as *mut u8, len);
                        }
                        len as u32
                    }
                }
                SIGNAL_WAIT if domain.permissions & Domain::SIGNAL != 0 => {
                    let slot = match signal_slot(cs, frame.r1, Operation::SignalWait) {
                        Ok(slot) => slot,
                        Err(error) => {
                            frame.r0 = error;
                            return;
                        }
                    };
                    let wait = match Wait::from_raw(frame.r2) {
                        Ok(wait) => wait,
                        Err(error) => {
                            frame.r0 = legacy_error(native_wait_error(error));
                            return;
                        }
                    };
                    wait_on_signal(cs, slot, wait, frame as *mut _ as usize)
                        .map_or_else(legacy_error, |_| 0)
                }
                SIGNAL_GIVE if domain.permissions & Domain::SIGNAL != 0 => {
                    let slot = match signal_slot(cs, frame.r1, Operation::SignalGive) {
                        Ok(slot) => slot,
                        Err(error) => {
                            frame.r0 = error;
                            return;
                        }
                    };
                    give_to_signal_in(cs, slot);
                    0
                }
                #[cfg(feature = "mpu-probe")]
                PROBE_DEADLINE_ARM if domain.permissions & Domain::PROBE != 0 => {
                    deadline_probe::arm(frame.r1)
                }
                #[cfg(feature = "mpu-probe")]
                PROBE_DEADLINE_INFO if domain.permissions & Domain::PROBE != 0 => {
                    deadline_probe::info(frame.r1)
                }
                #[cfg(feature = "mpu-probe")]
                PROBE_DEADLINE_FINISH if domain.permissions & Domain::PROBE != 0 => {
                    deadline_probe::finish(frame.r1)
                }
                #[cfg(feature = "mpu-probe")]
                PROBE_WAIT_STATS if domain.permissions & Domain::PROBE != 0 => {
                    let waits = WAITS.borrow(cs).borrow();
                    let stats = waits.stats();
                    match frame.r1 {
                        0 => stats.started,
                        1 => stats.granted,
                        2 => stats.timed_out,
                        3 => stats.cancelled,
                        4 => waits.pending_count() as u32,
                        5 => scheduler::trace_counters().context_switches,
                        6 => stats.failed,
                        7 => channels::rpc::stale_reply_count_in(cs),
                        _ => INVALID,
                    }
                }
                #[cfg(feature = "mpu-probe")]
                PROBE_RESULT if domain.permissions & Domain::PROBE != 0 => {
                    deadline_probe::report();
                    crate::log::emergency_write_fmt(format_args!(
                        "MPU_RPC_STATS stale_replies={}\r\n",
                        channels::rpc::stale_reply_count_in(cs)
                    ));
                    let (stats, pending) = {
                        let waits = WAITS.borrow(cs).borrow();
                        (waits.stats(), waits.pending_count())
                    };
                    crate::log::emergency_write_fmt(format_args!(
                        "MPU_WAIT_STATS started={} granted={} timed_out={} cancelled={} pending={} table_bytes={} switches={} failed={}\r\n",
                        stats.started,
                        stats.granted,
                        stats.timed_out,
                        stats.cancelled,
                        pending,
                        core::mem::size_of::<WaitTable<{ scheduler::MAX_TASKS }>>(),
                        scheduler::trace_counters().context_switches,
                        stats.failed
                    ));
                    crate::log::probe_result(frame.r1)
                }
                #[cfg(feature = "mpu-probe")]
                PROBE_START if domain.permissions & Domain::PROBE != 0 => {
                    unsafe {
                        (0xE000_E010 as *mut u32).write_volatile(7);
                    }
                    0
                }
                _ => DENIED,
            };
        }
    });
    #[cfg(feature = "mpu-svc-stages")]
    { stages::point(Point::P6b); stages::mask(true); }
}

#[unsafe(no_mangle)]
pub extern "C" fn __cortexos_memory_fault(sp: usize, exc_return: u32) -> ! {
    cortex_m::interrupt::disable();
    let Some(claim) = super::fault::RECORD.claim() else {
        loop { cortex_m::asm::nop(); }
    };
    let registers = hardware::fault_registers();
    let cfsr = registers.cfsr;
    let pc = if sp & 3 == 0 && super::fault::thread_frame_bytes(exc_return, cfsr)
        .is_some_and(|bytes| scheduler::current_stack_contains(sp, bytes)) {
        Some(unsafe { ((sp + 24) as *const u32).read_volatile() })
    } else {
        None
    };
    let pid = scheduler::current_pid();
    let privilege = scheduler::current_privilege();
    let arena = match privilege {
        Some(TaskPrivilege::Protected(domain)) => Some([domain.arena.start as u32,
            domain.arena.size as u32, domain.permissions]),
        _ => None,
    };
    let record = super::fault::Record::new(registers, exc_return, sp as u32,
        pid.map(|pid| pid as u32), arena, pc);
    claim.publish(record);
    crate::log::fault_write_record(&record, privilege);
    loop {
        cortex_m::asm::nop();
    }
}
