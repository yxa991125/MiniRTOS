// Protected UART transfer owner. Driver calls are fixed, bounded operations.
use super::*;
use cortexos_types::slot::Slot;
use cortexos_types::uart::UartRole;
use cortexos_types::uart::{self as model, Bindings, Port};
use cortexos_types::wait::Ticket;

#[derive(Clone, Copy)]
enum Action {
    Read {
        address: usize,
        capacity: usize,
        live: Region,
    },
    Write {
        len: usize,
    },
    RxReady,
    TxReady {
        space: usize,
    },
}
impl Action {
    fn kind(self) -> WaitKind {
        match self {
            Self::Read { .. } | Self::RxReady => WaitKind::UartRx,
            _ => WaitKind::UartTx,
        }
    }
}
#[derive(Clone, Copy)]
struct Pending {
    ticket: Ticket,
    action: Action,
}
struct Runtime {
    bindings: Bindings,
    pending: [Slot<Pending>; scheduler::MAX_TASKS],
}
static STATE: Mutex<RefCell<Runtime>> = Mutex::new(RefCell::new(Runtime {
    bindings: Bindings::new(),
    pending: [Slot::Empty; scheduler::MAX_TASKS],
}));

#[cfg(feature = "uart-fixture")]
static IRQ_SKIPPED: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
#[cfg(feature = "uart-fixture")]
static IRQ_SERVICED: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

#[cfg(feature = "uart-fixture")]
pub(super) fn probe_irq_work() -> (u32, u32) {
    use core::sync::atomic::Ordering;
    (
        IRQ_SKIPPED.load(Ordering::Relaxed),
        IRQ_SERVICED.load(Ordering::Relaxed),
    )
}

#[cfg(feature = "uart-fixture")]
pub(super) fn probe_idle_irq_preserves<U: UartBackend>() -> bool {
    free(|cs| {
        if STATE.borrow(cs).borrow().pending.iter().any(Slot::is_some) {
            return false;
        }
        let before = (
            WAITS.borrow(cs).borrow().stats(),
            WAITS.borrow(cs).borrow().pending_count(),
        );
        cortex_m::peripheral::SCB::set_pendsv();
        on_irq::<U>(UartRole::AppUart);
        #[cfg(feature = "aux-uart-fixture")]
        on_irq::<U>(UartRole::AuxUart);
        before
            == (
                WAITS.borrow(cs).borrow().stats(),
                WAITS.borrow(cs).borrow().pending_count(),
            )
            && cortex_m::peripheral::SCB::is_pendsv_pending()
    })
}

#[cfg(feature = "uart-fixture")]
pub(super) fn probe_pending(write: bool) -> bool {
    free(|cs| {
        STATE
            .borrow(cs)
            .borrow()
            .pending
            .iter()
            .filter_map(Slot::as_ref)
            .any(|p| {
                if write {
                    matches!(p.action, Action::Write { .. })
                } else {
                    matches!(p.action, Action::Read { .. })
                }
            })
    })
}

#[cfg(feature = "uart-fixture")]
pub(super) fn probe_tx_ready_waiting() -> bool {
    free(|cs| {
        STATE
            .borrow(cs)
            .borrow()
            .pending
            .iter()
            .filter_map(Slot::as_ref)
            .any(|p| matches!(p.action, Action::TxReady { .. }))
    })
}
fn role(port: Port) -> UartRole {
    match port {
        Port::App => UartRole::AppUart,
        #[cfg(feature = "aux-uart-fixture")]
        Port::Aux => UartRole::AuxUart,
    }
}
fn key(slot: usize, action: Action) -> WaitKey {
    WaitKey {
        object: slot,
        kind: action.kind(),
    }
}
fn port(state: &Runtime, slot: usize) -> Result<Port, Error> {
    state
        .bindings
        .get(slot)
        .ok_or(Error::new(ErrorCode::NotConfigured))
}
fn ready<U: UartBackend>(port: Port) -> Result<(), Error> {
    if U::ready(role(port)) {
        Ok(())
    } else {
        Err(Error::new(ErrorCode::DeviceUnavailable))
    }
}

pub(super) fn preflight<U: UartBackend>(
    policy: &ServicePolicy,
    specs: &[UartSpec],
) -> Result<(), InstallError> {
    free(|cs| {
        if !STATE.borrow(cs).borrow().bindings.validate(specs, policy)
            || !specs.is_empty() && !U::supported()
            || specs.iter().any(|s| !U::ready(role(s.port)))
        {
            return Err(InstallError::InvalidResource);
        }
        Ok(())
    })
}
pub(super) fn install<U: UartBackend>(specs: &[UartSpec]) {
    free(|cs| {
        STATE.borrow(cs).borrow_mut().bindings.install(specs);
        for spec in specs {
            U::claim(role(spec.port));
        }
    });
}

pub(super) fn discard(cs: &CriticalSection, completion: &Completion) -> Option<Reply> {
    {
        let mut state = STATE.borrow(cs).borrow_mut();
        let pid = completion.ticket().pid();
        let pending = state.pending[pid].take().expect("UART completion owner");
        assert_eq!(pending.ticket, completion.ticket());
        if let Action::Write { len } = pending.action {
            COPIES.borrow(cs).borrow_mut().clear(pid, len);
            return Some(Reply::error(Error::new(
                if completion.outcome() == Outcome::TimedOut {
                    ErrorCode::TimeoutNotSubmitted
                } else {
                    ErrorCode::Cancelled
                },
            )));
        }
        None
    }
}

fn attempt<U: UartBackend>(
    cs: &CriticalSection,
    pid: usize,
    port: Port,
    action: Action,
    immediate: Option<channels::Output>,
) -> Result<Option<u32>, Error> {
    ready::<U>(port)?;
    let role = role(port);
    match action {
        Action::Read {
            address,
            capacity,
            live,
        } => {
            let mut bytes = [0; model::READ_BYTES];
            let count = U::read(role, &mut bytes[..capacity])
                .map_err(|()| Error::new(ErrorCode::RxDiscontinuity))?;
            if count == 0 {
                return Ok(None);
            }
            assert!(count <= capacity);
            if let Some(destination) = immediate {
                destination.copy(&[], &bytes[..count]);
            } else {
                channels::copy_packet_in(cs, pid, live, address, capacity, &[], &bytes[..count]);
            }
            Ok(Some(count as u32))
        }
        Action::Write { len } => {
            let copies = COPIES.borrow(cs).borrow();
            let bytes = copies
                .slice(pid, len)
                .ok_or(Error::new(ErrorCode::Capacity))?;
            let committed = U::write(role, bytes);
            Ok(committed.then_some(len as u32))
        }
        Action::RxReady => Ok((U::stats(role).rx_pending != 0).then_some(0)),
        Action::TxReady { space } => Ok((U::stats(role).tx_pending <= 1024 - space).then_some(0)),
    }
}

fn pump<U: UartBackend>(
    cs: &CriticalSection,
    state: &mut Runtime,
    waits: &mut WaitTable<{ scheduler::MAX_TASKS }>,
    slot: usize,
    now: u32,
) {
    if state.pending.iter().all(Slot::is_none) {
        return;
    }
    let port = port(state, slot).unwrap();
    let priorities = scheduler::task_priorities_in(cs);
    for kind in [WaitKind::UartRx, WaitKind::UartTx] {
        for _ in 0..scheduler::MAX_TASKS {
            let key = WaitKey { object: slot, kind };
            let Some(ticket) = waits.select(key, now, &priorities) else {
                break;
            };
            let pending = state.pending[ticket.pid()].get().unwrap();
            assert_eq!(ticket, pending.ticket);
            let result = attempt::<U>(cs, ticket.pid(), port, pending.action, None);
            if result == Ok(None) {
                break;
            }
            let completion = waits
                .finish(
                    ticket,
                    key,
                    if result.is_ok() {
                        Outcome::Granted
                    } else {
                        Outcome::Failed
                    },
                    now,
                )
                .unwrap();
            state.pending[ticket.pid()] = Slot::Empty;
            if let Action::Write { len } = pending.action {
                COPIES.borrow(cs).borrow_mut().clear(ticket.pid(), len);
            }
            deliver(
                cs,
                completion,
                Some(match result {
                    Ok(Some(n)) => Reply::success(n),
                    Err(e) => Reply::error(e),
                    _ => unreachable!(),
                }),
            );
        }
    }
}

pub(super) fn after_expire<U: UartBackend>(
    cs: &CriticalSection,
    waits: &mut WaitTable<{ scheduler::MAX_TASKS }>,
    now: u32,
    slots: u32,
) {
    {
        let mut state = STATE.borrow(cs).borrow_mut();
        for slot in 0..MAX_SERVICE_OBJECTS {
            if slots & (1 << slot) != 0 {
                pump::<U>(cs, &mut state, waits, slot, now);
            }
        }
    }
}

pub(super) fn on_irq<U: UartBackend>(role: UartRole) {
    free(|cs| on_irq_in::<U>(cs, role));
}

fn on_irq_in<U: UartBackend>(cs: &CriticalSection, role: UartRole) {
    let port = match role {
        UartRole::AppUart => Port::App,
        #[cfg(feature = "aux-uart-fixture")]
        UartRole::AuxUart => Port::Aux,
        _ => return,
    };
    // No UART owner means there is no condition to grant here. SysTick still
    // expires all services; a later caller checks the level before registering.
    let slot = {
        let state = STATE.borrow(cs).borrow();
        if state.pending.iter().all(Slot::is_none) {
            None
        } else {
            state.bindings.slot(port)
        }
    };
    let Some(slot) = slot else {
        #[cfg(feature = "uart-fixture")]
        IRQ_SKIPPED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        return;
    };
    #[cfg(feature = "uart-fixture")]
    IRQ_SERVICED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    with_waits(cs, |waits| {
        let now = cortexos_core::timer::systick::now();
        gate::expire::<Services<U>>(cs, waits, now);
        pump::<U>(cs, &mut STATE.borrow(cs).borrow_mut(), waits, slot, now);
    });
}

fn begin<U: UartBackend>(
    cs: &CriticalSection,
    slot: usize,
    action: Action,
    wait: Wait,
    live: Region,
    immediate: Option<channels::Output>,
) -> Result<u32, Error> {
    wait.validate().map_err(native_wait_error)?;
    with_waits(cs, |waits| {
        let now = cortexos_core::timer::systick::now();
        gate::expire::<Services<U>>(cs, waits, now);
        let mut state = STATE.borrow(cs).borrow_mut();
        let port = port(&state, slot)?;
        let pid = scheduler::current_pid().unwrap();
        if waits.ticket(pid).is_some() {
            return Err(Error::new(ErrorCode::Busy));
        }
        pump::<U>(cs, &mut state, waits, slot, now);
        if let Some(n) = attempt::<U>(cs, pid, port, action, immediate)? {
            return Ok(n);
        }
        let ticket = gate::begin_wait(
            waits,
            pid,
            key(slot, action),
            wait,
            now,
            live.start | VERSIONED_CONTEXT,
        )
        .map_err(native_wait_error)?;
        state.pending[pid] = Slot::Occupied(Pending { ticket, action });
        scheduler::block_current_in(cs, None);
        Ok(0)
    })
}

pub(super) fn read<U: UartBackend>(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    capacity: usize,
    wait: Wait,
    domain: gate::TaskDomain,
    live: Region,
) -> Result<u32, Error> {
    if capacity == 0 || capacity > model::READ_BYTES {
        return Err(Error::detail(
            ErrorCode::InvalidArgument,
            model::READ_BYTES as u32,
        ));
    }
    let destination = channels::Output::new(domain, live, address, capacity)?;
    begin::<U>(
        cs,
        slot,
        Action::Read {
            address,
            capacity,
            live,
        },
        wait,
        live,
        Some(destination),
    )
}
pub(super) fn write<U: UartBackend>(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    len: usize,
    wait: Wait,
    domain: gate::TaskDomain,
    live: Region,
) -> Result<u32, Error> {
    wait.validate().map_err(native_wait_error)?;
    let port = port(&STATE.borrow(cs).borrow(), slot)?;
    if len > port.write_limit() {
        return Err(Error::detail(
            ErrorCode::InvalidArgument,
            port.write_limit() as u32,
        ));
    }
    domain.input(live, address, len)?;
    let pid = scheduler::current_pid().unwrap();
    with_waits(cs, |waits| {
        if waits.ticket(pid).is_some() {
            return Err(Error::new(ErrorCode::Busy));
        }
        let now = cortexos_core::timer::systick::now();
        gate::expire::<Services<U>>(cs, waits, now);
        let mut state = STATE.borrow(cs).borrow_mut();
        pump::<U>(cs, &mut state, waits, slot, now);
        ready::<U>(port)?;
        // Validated caller memory cannot alias kernel RAM or change under cs.
        let user_bytes = if len == 0 {
            &[]
        } else {
            unsafe { core::slice::from_raw_parts(address as *const u8, len) }
        };
        if U::write(role(port), user_bytes) {
            return Ok(len as u32);
        }
        let action = Action::Write { len };
        if pid >= scheduler::MAX_TASKS || len > gate::CopyStaging::cap(pid) {
            return Err(Error::new(ErrorCode::Capacity));
        }
        let ticket = gate::begin_wait(
            waits,
            pid,
            key(slot, action),
            wait,
            now,
            live.start | VERSIONED_CONTEXT,
        )
        .map_err(|e| {
            if e == WaitError::WouldBlock {
                Error::new(ErrorCode::TimeoutNotSubmitted)
            } else {
                native_wait_error(e)
            }
        })?;
        COPIES
            .borrow(cs)
            .borrow_mut()
            .slice_mut(pid, len)
            .expect("validated staging capacity")
            .copy_from_slice(user_bytes);
        state.pending[pid] = Slot::Occupied(Pending { ticket, action });
        scheduler::block_current_in(cs, None);
        Ok(0)
    })
}
pub(super) fn wait_rx<U: UartBackend>(
    cs: &CriticalSection,
    slot: usize,
    wait: Wait,
    live: Region,
) -> Result<u32, Error> {
    begin::<U>(cs, slot, Action::RxReady, wait, live, None)
}
pub(super) fn wait_tx<U: UartBackend>(
    cs: &CriticalSection,
    slot: usize,
    space: usize,
    wait: Wait,
    live: Region,
) -> Result<u32, Error> {
    let port = port(&STATE.borrow(cs).borrow(), slot)?;
    if space == 0 || space > port.write_limit() {
        return Err(Error::detail(
            ErrorCode::InvalidArgument,
            port.write_limit() as u32,
        ));
    }
    begin::<U>(cs, slot, Action::TxReady { space }, wait, live, None)
}
pub(super) fn stats<U: UartBackend>(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    capacity: usize,
    domain: gate::TaskDomain,
    live: Region,
) -> Result<u32, Error> {
    if capacity != model::SNAPSHOT_BYTES {
        return Err(Error::detail(
            ErrorCode::InvalidArgument,
            model::SNAPSHOT_BYTES as u32,
        ));
    }
    let destination = channels::Output::new(domain, live, address, capacity)?;
    {
        let port = port(&STATE.borrow(cs).borrow(), slot)?;
        let role = role(port);
        let s = U::stats(role);
        let bytes = UartSnapshot {
            ready: U::ready(role),
            rx_bytes: s.rx_bytes,
            tx_bytes: s.tx_bytes,
            rx_overflows: s.rx_overflows,
            tx_overflows: s.tx_overflows,
            rx_errors: s.rx_errors,
            tx_errors: s.tx_errors,
            tx_recovers: s.tx_recovers,
            rx_pending: s.rx_pending as u32,
            tx_pending: s.tx_pending as u32,
        }
        .encode();
        destination.copy(&[], &bytes);
        Ok(capacity as u32)
    }
}
pub(super) fn drain<U: UartBackend>(
    cs: &CriticalSection,
    slot: usize,
    budget: usize,
) -> Result<u32, Error> {
    if budget == 0 || budget > model::DRAIN_BYTES {
        return Err(Error::detail(
            ErrorCode::InvalidArgument,
            model::DRAIN_BYTES as u32,
        ));
    }
    let port = port(&STATE.borrow(cs).borrow(), slot)?;
    ready::<U>(port)?;
    let count = U::drain(role(port), budget);
    on_irq_in::<U>(cs, role(port));
    Ok(count as u32)
}
