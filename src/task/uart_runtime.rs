// Protected UART transfer owner. Driver calls are fixed, bounded operations.
use super::*;
use crate::platform::uart::{UartRole, kernel as driver};
use crate::task::uart::{self as model, Bindings, Port};
use crate::task::wait::Ticket;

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
    pending: [Option<Pending>; scheduler::MAX_TASKS],
}
static STATE: Mutex<RefCell<Runtime>> = Mutex::new(RefCell::new(Runtime {
    bindings: Bindings::new(),
    pending: [None; scheduler::MAX_TASKS],
}));

#[cfg(cortexos_uart_fixture)]
static IRQ_SKIPPED: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
#[cfg(cortexos_uart_fixture)]
static IRQ_SERVICED: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

#[cfg(cortexos_uart_fixture)]
pub(super) fn probe_irq_work() -> (u32, u32) {
    use core::sync::atomic::Ordering;
    (IRQ_SKIPPED.load(Ordering::Relaxed), IRQ_SERVICED.load(Ordering::Relaxed))
}

#[cfg(cortexos_uart_fixture)]
pub(super) fn probe_idle_irq_preserves() -> bool {
    free(|cs| {
        if STATE.borrow(cs).borrow().pending.iter().any(Option::is_some) {
            return false;
        }
        let before = (WAITS.borrow(cs).borrow().stats(), WAITS.borrow(cs).borrow().pending_count());
        cortex_m::peripheral::SCB::set_pendsv();
        on_irq(UartRole::AppUart);
        #[cfg(not(feature = "board-f411-nucleo"))]
        on_irq(UartRole::AuxUart);
        before == (WAITS.borrow(cs).borrow().stats(), WAITS.borrow(cs).borrow().pending_count())
            && cortex_m::peripheral::SCB::is_pendsv_pending()
    })
}

#[cfg(cortexos_uart_fixture)]
pub(super) fn probe_pending(write: bool) -> bool {
    free(|cs| {
        STATE.borrow(cs).borrow().pending.iter().flatten().any(|p| {
            if write {
                matches!(p.action, Action::Write { .. })
            } else {
                matches!(p.action, Action::Read { .. })
            }
        })
    })
}

#[cfg(cortexos_uart_fixture)]
pub(super) fn probe_tx_ready_waiting() -> bool {
    free(|cs| {
        STATE
            .borrow(cs)
            .borrow()
            .pending
            .iter()
            .flatten()
            .any(|p| matches!(p.action, Action::TxReady { .. }))
    })
}
fn role(port: Port) -> UartRole {
    match port {
        Port::App => UartRole::AppUart,
        #[cfg(all(cortexos_uart_fixture, not(feature = "board-f411-nucleo")))]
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
fn ready(port: Port) -> Result<(), Error> {
    if driver::ready(role(port)) {
        Ok(())
    } else {
        Err(Error::new(ErrorCode::DeviceUnavailable))
    }
}

pub(super) fn preflight(policy: &ServicePolicy, specs: &[UartSpec]) -> Result<(), InstallError> {
    free(|cs| {
        if !STATE.borrow(cs).borrow().bindings.validate(specs, policy)
            || !specs.is_empty() && !driver::supported()
            || specs.iter().any(|s| !driver::ready(role(s.port)))
        {
            return Err(InstallError::InvalidResource);
        }
        Ok(())
    })
}
pub(super) fn install(specs: &[UartSpec]) {
    free(|cs| {
        STATE.borrow(cs).borrow_mut().bindings.install(specs);
        for spec in specs {
            driver::claim(role(spec.port));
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
            COPIES.borrow(cs).borrow_mut()[pid][..len].fill(0);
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

fn attempt(cs: &CriticalSection, pid: usize, port: Port, action: Action) -> Result<Option<u32>, Error> {
    ready(port)?;
    let role = role(port);
    match action {
        Action::Read {
            address,
            capacity,
            live,
        } => {
            let mut bytes = [0; model::READ_BYTES];
            let count = driver::read(role, &mut bytes[..capacity])
                .map_err(|()| Error::new(ErrorCode::RxDiscontinuity))?;
            if count == 0 {
                return Ok(None);
            }
            assert!(count <= capacity);
            channels::copy_packet_in(cs, pid, live, address, capacity, &[], &bytes[..count]);
            Ok(Some(count as u32))
        }
        Action::Write { len } => {
            let committed = driver::write(role, &COPIES.borrow(cs).borrow()[pid][..len]);
            Ok(committed.then_some(len as u32))
        }
        Action::RxReady => Ok((driver::stats(role).rx_pending != 0).then_some(0)),
        Action::TxReady { space } => {
            Ok((driver::stats(role).tx_pending <= 1024 - space).then_some(0))
        }
    }
}

fn pump(
    cs: &CriticalSection,
    state: &mut Runtime,
    waits: &mut WaitTable<{ scheduler::MAX_TASKS }>,
    slot: usize,
    now: u32,
) {
    if state.pending.iter().all(Option::is_none) {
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
            let pending = state.pending[ticket.pid()].unwrap();
            assert_eq!(ticket, pending.ticket);
            let result = attempt(cs, ticket.pid(), port, pending.action);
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
            state.pending[ticket.pid()] = None;
            if let Action::Write { len } = pending.action {
                COPIES.borrow(cs).borrow_mut()[ticket.pid()][..len].fill(0);
            }
            deliver(cs,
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

pub(super) fn after_expire(
    cs: &CriticalSection,
    waits: &mut WaitTable<{ scheduler::MAX_TASKS }>,
    now: u32,
    slots: u32,
) {
    {
        let mut state = STATE.borrow(cs).borrow_mut();
        for slot in 0..MAX_SERVICE_OBJECTS {
            if slots & (1 << slot) != 0 {
                pump(cs, &mut state, waits, slot, now);
            }
        }
    }
}

pub(super) fn on_irq(role: UartRole) {
    free(|cs| on_irq_in(cs, role));
}

fn on_irq_in(cs: &CriticalSection, role: UartRole) {
    let port = match role {
        UartRole::AppUart => Port::App,
        #[cfg(all(cortexos_uart_fixture, not(feature = "board-f411-nucleo")))]
        UartRole::AuxUart => Port::Aux,
        _ => return,
    };
    // No UART owner means there is no condition to grant here. SysTick still
    // expires all services; a later caller checks the level before registering.
    let slot = {
        let state = STATE.borrow(cs).borrow();
        if state.pending.iter().all(Option::is_none) {
            None
        } else {
            state.bindings.slot(port)
        }
    };
    let Some(slot) = slot else {
        #[cfg(cortexos_uart_fixture)]
        IRQ_SKIPPED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        return;
    };
    #[cfg(cortexos_uart_fixture)]
    IRQ_SERVICED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    {
        let mut waits = WAITS.borrow(cs).borrow_mut();
        let now = crate::timer::systick::now();
        expire(cs, &mut waits, now);
        pump(cs, &mut STATE.borrow(cs).borrow_mut(), &mut waits, slot, now);
        scheduler::request_preemption_if_needed_in(cs);
    }
}

fn begin(cs: &CriticalSection, slot: usize, action: Action, wait: Wait, live: Region) -> Result<u32, Error> {
    wait.validate().map_err(native_wait_error)?;
    let result = (|| {
        let mut waits = WAITS.borrow(cs).borrow_mut();
        let now = crate::timer::systick::now();
        expire(cs, &mut waits, now);
        let mut state = STATE.borrow(cs).borrow_mut();
        let port = port(&state, slot)?;
        let pid = scheduler::current_pid().unwrap();
        if waits.ticket(pid).is_some() {
            return Err(Error::new(ErrorCode::Busy));
        }
        pump(cs, &mut state, &mut waits, slot, now);
        if let Some(n) = attempt(cs, pid, port, action)? {
            return Ok(n);
        }
        let ticket = waits
            .begin(
                pid,
                key(slot, action),
                wait,
                now,
                live.start | VERSIONED_CONTEXT,
            )
            .map_err(native_wait_error)?;
        state.pending[pid] = Some(Pending { ticket, action });
        scheduler::block_current_in(cs, None);
        Ok(0)
    })();
    scheduler::request_preemption_if_needed_in(cs);
    result
}

pub(super) fn read(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    capacity: usize,
    wait: Wait,
    domain: Domain,
    live: Region,
) -> Result<u32, Error> {
    if capacity == 0 || capacity > model::READ_BYTES {
        return Err(Error::detail(
            ErrorCode::InvalidArgument,
            model::READ_BYTES as u32,
        ));
    }
    user_buffer::validate(
        domain,
        hardware::FLASH,
        live,
        address,
        capacity,
        user_buffer::Access::Write,
        1,
    )?;
    begin(cs,
        slot,
        Action::Read {
            address,
            capacity,
            live,
        },
        wait,
        live,
    )
}
pub(super) fn write(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    len: usize,
    wait: Wait,
    domain: Domain,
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
    user_buffer::validate(
        domain,
        hardware::FLASH,
        live,
        address,
        len,
        user_buffer::Access::Read,
        1,
    )?;
    let pid = scheduler::current_pid().unwrap();
    let result = (|| {
        let mut waits = WAITS.borrow(cs).borrow_mut();
        if waits.ticket(pid).is_some() {
            return Err(Error::new(ErrorCode::Busy));
        }
        let now = crate::timer::systick::now();
        expire(cs, &mut waits, now);
        let mut state = STATE.borrow(cs).borrow_mut();
        pump(cs, &mut state, &mut waits, slot, now);
        ready(port)?;
        // Validated caller memory cannot alias kernel RAM or change under cs.
        let user_bytes = if len == 0 { &[] } else {
            unsafe { core::slice::from_raw_parts(address as *const u8, len) }
        };
        if driver::write(role(port), user_bytes) {
            return Ok(len as u32);
        }
        let action = Action::Write { len };
        let ticket = waits.begin(pid, key(slot, action), wait, now, live.start | VERSIONED_CONTEXT)
            .map_err(|e| if e == WaitError::WouldBlock {
                Error::new(ErrorCode::TimeoutNotSubmitted)
            } else { native_wait_error(e) })?;
        COPIES.borrow(cs).borrow_mut()[pid][..len].copy_from_slice(user_bytes);
        state.pending[pid] = Some(Pending { ticket, action });
        scheduler::block_current_in(cs, None);
        Ok(0)
    })();
    scheduler::request_preemption_if_needed_in(cs);
    result
}
pub(super) fn wait_rx(cs: &CriticalSection, slot: usize, wait: Wait, live: Region) -> Result<u32, Error> {
    begin(cs, slot, Action::RxReady, wait, live)
}
pub(super) fn wait_tx(cs: &CriticalSection, slot: usize, space: usize, wait: Wait, live: Region) -> Result<u32, Error> {
    let port = port(&STATE.borrow(cs).borrow(), slot)?;
    if space == 0 || space > port.write_limit() {
        return Err(Error::detail(
            ErrorCode::InvalidArgument,
            port.write_limit() as u32,
        ));
    }
    begin(cs, slot, Action::TxReady { space }, wait, live)
}
pub(super) fn stats(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    capacity: usize,
    domain: Domain,
    live: Region,
) -> Result<u32, Error> {
    if capacity != model::SNAPSHOT_BYTES {
        return Err(Error::detail(
            ErrorCode::InvalidArgument,
            model::SNAPSHOT_BYTES as u32,
        ));
    }
    user_buffer::validate(
        domain,
        hardware::FLASH,
        live,
        address,
        capacity,
        user_buffer::Access::Write,
        1,
    )?;
    {
        let port = port(&STATE.borrow(cs).borrow(), slot)?;
        let role = role(port);
        let s = driver::stats(role);
        let bytes = UartSnapshot {
            ready: driver::ready(role),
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
        channels::copy_packet_in(cs,
            scheduler::current_pid().unwrap(),
            live,
            address,
            capacity,
            &[],
            &bytes,
        );
        Ok(capacity as u32)
    }
}
pub(super) fn drain(cs: &CriticalSection, slot: usize, budget: usize) -> Result<u32, Error> {
    if budget == 0 || budget > model::DRAIN_BYTES {
        return Err(Error::detail(
            ErrorCode::InvalidArgument,
            model::DRAIN_BYTES as u32,
        ));
    }
    let port = port(&STATE.borrow(cs).borrow(), slot)?;
    ready(port)?;
    let count = driver::drain(role(port), budget);
    on_irq_in(cs, role(port));
    Ok(count as u32)
}
