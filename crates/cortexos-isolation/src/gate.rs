// Protected task gate and a bounded strict-deadline signal service.
pub use crate::copy_staging::CopyStaging;
use crate::mpu as hardware;
use core::cell::RefCell;
use cortex_m::interrupt::Mutex;
use cortexos_arch_cm::critical::{CriticalSection, free};
use cortexos_core::scheduler;
use cortexos_types::policy::IsolationPolicy;
use cortexos_types::{
    domain::{Domain, Region, TaskPrivilege},
    service_policy::{Handle, MAX_SERVICE_OBJECTS, Operation, Policy, PolicyError},
    slot::Slot,
    syscall_abi::{self as abi, Error, ErrorCode, Reply, Request},
    trace::{ActiveTrace, TraceSink, WaitTraceKind},
    user_buffer,
    wait::{Completion, Outcome, Ticket, Wait, WaitError, WaitKey, WaitKind, WaitTable},
};
pub use hardware::{available, flash, init, user_ram};
#[inline]
pub fn is_unprivileged_thread() -> bool {
    hardware::StaticMpuPolicy::is_unprivileged_thread()
}
pub fn activate(privilege: TaskPrivilege) {
    hardware::StaticMpuPolicy::activate(privilege);
}
#[cfg(feature = "mpu-bench")]
pub fn activate_production_3region(privilege: TaskPrivilege) {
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
    Images(crate::image::ImageError),
    Services(InstallError),
    IdentityChanged,
}

static SERVICES: Mutex<RefCell<Slot<ServicePolicy>>> = Mutex::new(RefCell::new(Slot::Empty));
// Per-task send staging, retained only while blocked; shared by queues, RPC and UART.
pub static COPIES: Mutex<RefCell<CopyStaging>> = Mutex::new(RefCell::new(CopyStaging::new()));

#[cfg(any(feature = "mpu-probe-fixture", feature = "uart-fixture"))]
pub fn probe_services_installed() -> bool {
    free(|cs| SERVICES.borrow(cs).borrow().is_some())
}

#[inline]
fn in_handler() -> bool {
    let exception: u32;
    unsafe {
        core::arch::asm!("mrs {0}, ipsr", out(reg) exception, options(nostack));
    }
    exception != 0
}

/// Called under the boot transaction mask, before touching any service state.
pub fn preflight(
    policy: &ServicePolicy,
    planned: &[usize],
    check: impl FnOnce() -> Result<(), InstallError>,
) -> Result<(), InstallError> {
    if in_handler()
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
        check()
    })
}

pub fn commit(policy: &mut Option<ServicePolicy>, install: impl FnOnce()) {
    free(|cs| {
        let mut installed = SERVICES.borrow(cs).borrow_mut();
        assert!(installed.is_none(), "preflighted service installation");
        assert!(policy.is_some(), "preflighted policy ownership");
        install();
        *installed = Slot::Occupied(policy.take().unwrap());
    });
}

/// Only the gate can reuse a creation-time domain check for an installed task.
#[derive(Clone, Copy)]
pub struct TaskDomain(Domain);

impl TaskDomain {
    pub fn checked(domain: Domain) -> Result<Self, Error> {
        if domain.valid() {
            Ok(Self(domain))
        } else {
            Err(Error::new(ErrorCode::BadAddress))
        }
    }

    pub fn for_receiver(cs: &CriticalSection, pid: usize) -> Self {
        let Some(TaskPrivilege::Protected(domain)) = scheduler::task_privilege_in(cs, pid) else {
            panic!("message receiver disappeared");
        };
        Self(domain)
    }

    #[inline]
    pub fn input(self, live: Region, address: usize, len: usize) -> Result<(), Error> {
        user_buffer::validate_for_task(
            self.0,
            flash(),
            live,
            address,
            len,
            user_buffer::Access::Read,
            1,
        )
    }

    #[inline]
    pub fn output(self, live: Region, address: usize, len: usize) -> Result<(), Error> {
        user_buffer::validate_for_task(
            self.0,
            flash(),
            live,
            address,
            len,
            user_buffer::Access::Write,
            1,
        )
    }
}

#[inline]
pub fn input(domain: Domain, live: Region, address: usize, len: usize) -> Result<(), Error> {
    TaskDomain::checked(domain)?.input(live, address, len)
}

#[inline]
pub fn output(domain: Domain, live: Region, address: usize, len: usize) -> Result<(), Error> {
    TaskDomain::checked(domain)?.output(live, address, len)
}

#[cfg(feature = "mpu-probe-fixture")]
fn signal_slot(cs: &CriticalSection, raw: u32, operation: Operation) -> Result<usize, u32> {
    authorize(cs, raw, operation).map_err(|_| DENIED)
}

pub fn authorize(cs: &CriticalSection, raw: u32, operation: Operation) -> Result<usize, Error> {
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
pub static WAITS: Mutex<RefCell<WaitTable<{ scheduler::MAX_TASKS }>>> =
    Mutex::new(RefCell::new(WaitTable::new()));

#[cfg(feature = "uart-fixture")]
pub fn signal_tokens(cs: &CriticalSection) -> [bool; MAX_SERVICE_OBJECTS] {
    SIGNALS.borrow(cs).borrow().tokens
}

/// All scalar and buffer arguments cross the same gate; closures never do.
pub fn call(operation: u32, argument: u32, pointer: usize, len: usize) -> u32 {
    if in_handler() {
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

/// Low-level task-side ABI entry. No request memory is read in a Handler or a
/// trusted/MSP thread; trusted callers use explicit kernel-internal services.
pub fn call_versioned(selector: u32, handle: u32, pointer: usize, len: usize) -> Reply {
    if in_handler()
        || !cortex_m::register::control::read()
            .npriv()
            .is_unprivileged()
    {
        return Reply::error(Error::new(ErrorCode::WrongContext));
    }
    let (status, value): (u32, u32);
    unsafe {
        core::arch::asm!("svc 1", inout("r0") selector => status,
            inout("r1") handle => value, in("r2") pointer, in("r3") len,
            lateout("r12") _, options(nostack));
    }
    Reply { status, value }
}

fn signal_key(object: usize) -> WaitKey {
    WaitKey {
        object,
        kind: WaitKind::Signal,
    }
}

#[cfg(feature = "mpu-probe-fixture")]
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

pub fn native_wait_error(error: WaitError) -> Error {
    Error::new(match error {
        WaitError::InvalidTask | WaitError::InvalidTimeout => ErrorCode::InvalidArgument,
        WaitError::WouldBlock => ErrorCode::TimedOut,
        WaitError::Busy => ErrorCode::Busy,
        WaitError::SequenceExhausted => ErrorCode::Capacity,
    })
}

// Bit zero is kernel-owned delivery format metadata; frames are 8-byte aligned.
pub const VERSIONED_CONTEXT: usize = 1;

pub type Waits = WaitTable<{ scheduler::MAX_TASKS }>;

/// Only successful registrations have a matching delivery; polls never enter the table.
#[inline(always)]
pub fn begin_wait(
    waits: &mut Waits,
    pid: usize,
    key: WaitKey,
    wait: Wait,
    now: u32,
    context: usize,
) -> Result<Ticket, WaitError> {
    let result = waits.begin(pid, key, wait, now, context);
    if result.is_ok() {
        ActiveTrace::on_wait_event(pid, key, WaitTraceKind::Begin);
    }
    result
}

/// Called synchronously with the existing wait-table mask held.
pub trait WaitServices {
    fn discard(cs: &CriticalSection, completion: &Completion) -> Option<Reply>;
    fn after_expire(cs: &CriticalSection, waits: &mut Waits, now: u32, slots: u32);
}

/// Only the gate can construct this after validating the live frame and
/// decoding an authorized request from a kernel-owned copy.
pub struct Call<'a> {
    cs: &'a CriticalSection,
    request: Request,
    slot: usize,
    handle: u32,
    domain: Domain,
    live: Region,
}
impl<'a> Call<'a> {
    #[inline]
    pub fn task_domain(&self) -> TaskDomain {
        TaskDomain(self.domain)
    }

    #[inline]
    pub fn into_parts(self) -> (&'a CriticalSection, Request, usize, u32, Domain, Region) {
        (
            self.cs,
            self.request,
            self.slot,
            self.handle,
            self.domain,
            self.live,
        )
    }
}

pub trait Handler: WaitServices {
    fn handle(call: Call<'_>) -> Result<u32, Error>;
    #[cfg(feature = "mpu-probe-fixture")]
    fn probe(_cs: &CriticalSection, _operation: u32, _argument: u32) -> u32 {
        DENIED
    }
    #[cfg(feature = "mpu-probe-fixture")]
    fn before_expire(_now: u32) {}
    #[cfg(feature = "mpu-probe-fixture")]
    fn after_tick(_now: u32) {}
    #[cfg(all(feature = "mpu-reference", feature = "uart-fixture"))]
    fn probe_fast_irq_in_svc() {}
}

#[inline]
pub fn deliver(cs: &CriticalSection, completion: Completion, reply_override: Option<Reply>) {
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
        if domain.task_stack_contains(frame, core::mem::size_of::<BasicFrame>()) && frame & 7 == 0),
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
    ActiveTrace::on_wait_event(
        pid,
        completion.key(),
        WaitTraceKind::Complete(completion.outcome()),
    );
    scheduler::unblock_deferred_in(cs, pid);
}

#[inline]
pub fn expire<H: WaitServices>(cs: &CriticalSection, waits: &mut Waits, now: u32) -> bool {
    let mask = waits.expiry_candidates(now);
    mask != 0 && expire_due::<H>(cs, waits, now, mask)
}

#[inline(never)]
fn expire_due<H: WaitServices>(
    cs: &CriticalSection,
    waits: &mut Waits,
    now: u32,
    mut mask: u32,
) -> bool {
    const _: () = assert!(MAX_SERVICE_OBJECTS <= u32::BITS as usize);
    let mut changed = false;
    let mut uart_slots = 0u32;
    while mask != 0 {
        let pid = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        if let Some(completion) = waits.expire(pid, now) {
            if matches!(completion.key().kind, WaitKind::UartRx | WaitKind::UartTx) {
                uart_slots |= 1 << completion.key().object;
            }
            let reply = H::discard(cs, &completion);
            deliver(cs, completion, reply);
            changed = true;
        }
    }
    // Retire every expired owner before an exposed UART successor can consume.
    if uart_slots != 0 {
        H::after_expire(cs, waits, now, uart_slots);
    }
    changed
}

pub fn on_tick<H: Handler>(now: u32) {
    #[cfg(feature = "mpu-probe-fixture")]
    assert_eq!(call(NOW, 0, 0, 0), DENIED);
    #[cfg(feature = "mpu-probe-fixture")]
    assert_eq!(
        call_versioned(abi::Operation::ClockNow.selector(), 0, 0, 0).decode(),
        Err(Error::new(ErrorCode::WrongContext))
    );
    #[cfg(feature = "mpu-probe-fixture")]
    H::before_expire(now);
    free(|cs| {
        expire::<H>(cs, &mut WAITS.borrow(cs).borrow_mut(), now);
    });
    #[cfg(feature = "mpu-probe-fixture")]
    H::after_tick(now);
}

pub fn wait_on_signal<H: WaitServices>(
    cs: &CriticalSection,
    slot: usize,
    wait: Wait,
    context: usize,
) -> Result<(), Error> {
    wait.validate().map_err(native_wait_error)?;
    {
        let mut signals = SIGNALS.borrow(cs).borrow_mut();
        let mut waits = WAITS.borrow(cs).borrow_mut();
        let now = cortexos_core::timer::systick::now();
        if expire::<H>(cs, &mut waits, now) {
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
        begin_wait(&mut waits, pid, signal_key(slot), wait, now, context)
            .map_err(native_wait_error)?;
        scheduler::block_current_in(cs, None);
        Ok(())
    }
}

#[cfg(feature = "mpu-probe-fixture")]
pub fn give_to_signal<H: WaitServices>(slot: usize) {
    free(|cs| give_to_signal_in::<H>(cs, slot));
}

#[cfg(feature = "mpu-bench")]
pub fn bench_signal_give_from_irq(slot: usize) -> bool {
    free(|cs| {
        let mut waits = WAITS.borrow(cs).borrow_mut();
        let now = cortexos_core::timer::systick::now();
        let priorities = scheduler::task_priorities_in(cs);
        let key = signal_key(slot);
        let Some(ticket) = waits.select(key, now, &priorities) else {
            return false;
        };
        let completion = waits.finish(ticket, key, Outcome::Granted, now).unwrap();
        assert_eq!(completion.outcome(), Outcome::Granted);
        deliver(cs, completion, None);
        scheduler::request_preemption_if_needed_in(cs);
        true
    })
}

pub fn give_to_signal_in<H: WaitServices>(cs: &CriticalSection, slot: usize) {
    {
        let mut signals = SIGNALS.borrow(cs).borrow_mut();
        let mut waits = WAITS.borrow(cs).borrow_mut();
        let now = cortexos_core::timer::systick::now();
        let mut woke = expire::<H>(cs, &mut waits, now);
        let key = signal_key(slot);
        if let Some(ticket) =
            waits.select_with_priorities(key, now, || scheduler::task_priorities_in(cs))
        {
            let completion = waits.finish(ticket, key, Outcome::Granted, now).unwrap();
            assert_eq!(completion.outcome(), Outcome::Granted);
            deliver(cs, completion, None);
            woke = true;
        } else {
            signals.tokens[slot] = true;
        }
        if woke {
            scheduler::request_preemption_if_needed_in(cs);
        }
    }
}

fn dispatch_versioned<H: Handler>(
    cs: &CriticalSection,
    operation: Result<abi::Operation, Error>,
    frame: &BasicFrame,
    domain: Domain,
    live: Region,
) -> Reply {
    let result = (|| {
        let operation = operation?;
        let slot = if let Some(permission) = operation.permission() {
            authorize(cs, frame.r1, permission)?
        } else {
            if !cfg!(feature = "mpu-probe-fixture") {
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
        let len = frame.r3 as usize;
        if len != operation.request_bytes() || len == 0 && frame.r2 != 0 {
            return Err(Error::detail(
                ErrorCode::InvalidArgument,
                operation.request_bytes() as u32,
            ));
        }
        // Zero-argument core calls have already passed selector, handle,
        // exact length and null-pointer checks. No request copy is needed.
        match operation {
            abi::Operation::ClockNow => return Ok(cortexos_core::timer::systick::now()),
            abi::Operation::ClockYield => {
                scheduler::request_context_switch();
                return Ok(0);
            }
            abi::Operation::SignalGive => {
                give_to_signal_in::<H>(cs, slot);
                return Ok(0);
            }
            _ => {}
        }
        let mut request = [0u8; abi::MAX_REQUEST_BYTES];
        if len != 0 {
            TaskDomain(domain).input(live, frame.r2 as usize, len)?;
            unsafe {
                core::ptr::copy_nonoverlapping(frame.r2 as *const u8, request.as_mut_ptr(), len);
            }
        }
        // Parse only the kernel copy. No enum/bool/struct is read through a user pointer.
        let decoded = Request::decode(operation, &request[..len])?;
        match decoded {
            Request::ClockSleep(ms) => {
                if cortexos_core::timer::systick::ms_to_ticks(ms) > i32::MAX as u32 {
                    return Err(Error::new(ErrorCode::InvalidArgument));
                }
                scheduler::sleep_ms(ms);
                Ok(0)
            }
            Request::SignalWait(wait) => {
                wait_on_signal::<H>(cs, slot, wait, live.start | VERSIONED_CONTEXT)?;
                Ok(0)
            }
            request => H::handle(Call {
                cs,
                request,
                slot,
                handle: frame.r1,
                domain,
                live,
            }),
        }
    })();
    match result {
        Ok(value) => Reply::success(value),
        Err(error) => Reply::error(error),
    }
}

/// # Safety
/// Called only by the SVC assembly with a hardware exception frame on PSP.
pub unsafe extern "C" fn dispatch_with<H: Handler>(sp: *mut u32, exc_return: u32) {
    // Keep validation, dispatch and outcome lookup in one mask epoch.
    free(|cs| {
        let bytes = if exc_return & 0x10 == 0 {
            26 * 4
        } else {
            8 * 4
        };
        if sp as usize & 7 != 0 {
            panic!("invalid SVC stack");
        }
        let privilege =
            scheduler::current_frame_privilege(cs, sp as usize, bytes).expect("invalid SVC stack");
        // The integer frame is at the lowest address in BOTH frame formats;
        // S0-S15/FPSCR follow it at higher addresses in an extended frame.
        let frame = unsafe { &mut *sp.cast::<BasicFrame>() };
        let selector = frame.r0;
        ActiveTrace::on_svc_enter(selector);
        let operation = abi::operation(selector);
        let TaskPrivilege::Protected(domain) = privilege else {
            if abi::is_versioned(frame.r0) {
                let reply = Reply::error(Error::new(ErrorCode::WrongContext));
                frame.r0 = reply.status;
                frame.r1 = reply.value;
            } else {
                frame.r0 = DENIED;
            }
            ActiveTrace::on_svc_exit(selector, frame.r0);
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
        if !domain.task_stack_contains(sp as usize, total) {
            panic!("SVC frame outside domain");
        }
        // A forged startup svc is never interpreted as a normal operation.
        let instruction = (frame.pc as usize).checked_sub(2);
        if !instruction.is_some_and(|pc| {
            flash().contains(pc, 2) && pc & 1 == 0 && unsafe { (pc as *const u16).read() } == 0xDF01
        }) {
            frame.r0 = DENIED;
            ActiveTrace::on_svc_exit(selector, frame.r0);
            return;
        }
        if abi::is_versioned(frame.r0) {
            // The outer gate keeps validation, dispatch and reply under one mask.
            #[cfg(all(feature = "mpu-reference", feature = "uart-fixture"))]
            H::probe_fast_irq_in_svc();
            let reply = dispatch_versioned::<H>(
                cs,
                operation,
                frame,
                domain,
                Region {
                    start: sp as usize,
                    size: total,
                },
            );
            frame.r0 = reply.status;
            frame.r1 = reply.value;
            ActiveTrace::on_svc_exit(selector, reply.status);
            return;
        }
        #[cfg(not(feature = "mpu-probe-fixture"))]
        {
            frame.r0 = DENIED;
            frame.r1 = 0;
            ActiveTrace::on_svc_exit(selector, DENIED);
        }
        // Prototype operations are acceptance adapters only, never a second route
        // around the installed object grants in the normal protected runtime.
        #[cfg(feature = "mpu-probe-fixture")]
        {
            frame.r0 = (|| match selector {
                YIELD if domain.permissions & Domain::CLOCK != 0 => {
                    scheduler::request_context_switch();
                    0
                }
                SLEEP if domain.permissions & Domain::CLOCK != 0 => {
                    scheduler::sleep_ms(frame.r1);
                    0
                }
                NOW if domain.permissions & Domain::CLOCK != 0 => {
                    cortexos_core::timer::systick::now()
                }
                ECHO if domain.permissions & Domain::ECHO != 0 => {
                    let address = frame.r2 as usize;
                    let len = frame.r3 as usize;
                    let live_frame = Region {
                        start: sp as usize,
                        size: total,
                    };
                    if len > 128 {
                        INVALID
                    } else if !domain.task_writable(address, len)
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
                        Err(error) => return error,
                    };
                    let wait = match Wait::from_raw(frame.r2) {
                        Ok(wait) => wait,
                        Err(error) => return legacy_error(native_wait_error(error)),
                    };
                    wait_on_signal::<H>(cs, slot, wait, frame as *mut _ as usize)
                        .map_or_else(legacy_error, |_| 0)
                }
                SIGNAL_GIVE if domain.permissions & Domain::SIGNAL != 0 => {
                    let slot = match signal_slot(cs, frame.r1, Operation::SignalGive) {
                        Ok(slot) => slot,
                        Err(error) => return error,
                    };
                    give_to_signal_in::<H>(cs, slot);
                    0
                }
                PROBE_DEADLINE_ARM
                | PROBE_DEADLINE_INFO
                | PROBE_DEADLINE_FINISH
                | PROBE_WAIT_STATS
                | PROBE_RESULT
                    if domain.permissions & Domain::PROBE != 0 =>
                {
                    H::probe(cs, selector, frame.r1)
                }
                #[cfg(feature = "mpu-probe-fixture")]
                PROBE_START if domain.permissions & Domain::PROBE != 0 => {
                    unsafe {
                        (0xE000_E010 as *mut u32).write_volatile(7);
                    }
                    0
                }
                _ => DENIED,
            })();
            // The fixture ABI returns values in R0, with errors encoded as sentinels.
            ActiveTrace::on_svc_exit(selector, if frame.r0 >= CANCELLED { frame.r0 } else { 0 });
        }
    });
}
