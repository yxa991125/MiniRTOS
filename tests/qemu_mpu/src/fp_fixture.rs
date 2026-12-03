//! Raw task entries capture FP state before any Rust prologue can change it.
use crate::task::{
    domain::{Domain, F411_DOMAINS, TaskSpec},
    protection as gate, scheduler,
    service_policy::{Handle, MAX_SERVICE_OBJECTS, ObjectKind, Operation, PolicyBuilder},
};
use core::{arch::naked_asm, ptr};
use cortex_m_semihosting::hprintln;

#[repr(C)]
struct State {
    initial: [u32; 33],
    actual: [u32; 33],
    rounds: u32,
    mismatches: u32,
    before: u32,
    after: u32,
    status: u32,
    initialized: u32,
    role: u32,
    go: u32,
    waiting: u32,
}
const _: () = assert!(core::mem::size_of::<State>() == 300);
const _: () = assert!(core::mem::offset_of!(State, rounds) == 264);
const _: () = assert!(core::mem::offset_of!(State, waiting) == 296);
const CLOCK: Handle = Handle::from_raw(0xC001_0700);

#[unsafe(naked)]
extern "C" fn first(_: usize) -> ! {
    naked_asm!("b __fp_first_entry");
}
#[unsafe(naked)]
extern "C" fn second(_: usize) -> ! {
    naked_asm!("b __fp_second_entry");
}
#[unsafe(naked)]
extern "C" fn basic(_: usize) -> ! {
    naked_asm!("b __fp_basic_entry");
}

unsafe extern "C" {
    fn __fp_seed_and_start() -> !;
    fn __fp_irq_noise();
}

pub fn register() {
    let count = if crate::task::probe::CASE == "fp-denied" {
        1
    } else {
        3
    };
    for (index, entry) in [first as extern "C" fn(usize) -> !, second, basic]
        .into_iter()
        .enumerate()
    {
        if index >= count {
            break;
        }
        // TaskSpec stores this address only as the initial exception PC; it never
        // calls it with Rust ABI. The naked entry consumes the hardware R0 directly.
        let entry: fn(usize) -> ! = unsafe { core::mem::transmute(entry) };
        let mut domain = F411_DOMAINS[index];
        if (index == 0 && crate::task::probe::CASE != "fp-denied")
            || (index == 1 && crate::task::probe::CASE == "fp-context")
        {
            domain.permissions |= Domain::FPU;
        }
        // Trusted, single boot owner; no task has yet borrowed these arenas.
        unsafe {
            ptr::write_bytes(domain.arena.start as *mut u8, 0, domain.arena.size);
        }
        let state = domain.arena.start as *mut State;
        unsafe {
            ptr::addr_of_mut!((*state).role).write((index + 1) as u32);
        }
        let stack = unsafe {
            core::slice::from_raw_parts_mut(
                (domain.stack.start + Domain::GUARD_BYTES) as *mut u32,
                (domain.stack.size - Domain::GUARD_BYTES) / 4,
            )
        };
        assert_eq!(
            scheduler::create_task_spec(TaskSpec::protected(
                entry,
                state as usize,
                stack,
                1,
                domain,
            )),
            Ok(index + 1)
        );
    }
    #[cfg(cortexos_case = "fp-context")]
    crate::mixed::register();
    let mut policy = PolicyBuilder::<MAX_SERVICE_OBJECTS, 8>::new();
    policy.define(0, ObjectKind::Clock).unwrap();
    for pid in 1..=count {
        policy.grant(pid, CLOCK, Operation::ClockSleep).unwrap();
    }
    gate::install_services(policy.finish()).unwrap();
}

pub fn start() -> ! {
    // This terminal assembly branch deliberately leaves a nonzero trusted FP bank.
    unsafe { __fp_seed_and_start() }
}
#[unsafe(no_mangle)]
extern "C" fn __fp_trusted_start() -> ! {
    scheduler::start_first_task_with_systick()
}

fn expected(role: u32, register: usize) -> u32 {
    if register == 32 {
        return if role == 1 { 0x0040_0001 } else { 0x0080_0010 };
    }
    let base: u32 = if role == 1 { 0x1100_0000 } else { 0x5500_0000 };
    base.wrapping_add(register as u32 * 0x0001_0101)
}

#[unsafe(no_mangle)]
extern "C" fn __fp_captured(state: *mut State, initial: u32) {
    // Only fixed fixture entries pass their own arena. No reference spans an IRQ.
    unsafe {
        let role = ptr::addr_of!((*state).role).read_volatile();
        let bank = if initial != 0 {
            ptr::addr_of!((*state).initial).cast::<u32>()
        } else {
            ptr::addr_of!((*state).actual).cast::<u32>()
        };
        let mut errors = ptr::addr_of!((*state).mismatches).read_volatile();
        for register in 0..33 {
            let want = if initial != 0 {
                0
            } else {
                expected(role, register)
            };
            errors += u32::from(bank.add(register).read_volatile() != want);
        }
        errors += u32::from(ptr::addr_of!((*state).status).read_volatile() != 0);
        ptr::addr_of_mut!((*state).mismatches).write_volatile(errors);
        if initial != 0 {
            ptr::addr_of_mut!((*state).initialized).write_volatile(1);
        } else {
            let rounds = ptr::addr_of!((*state).rounds).read_volatile();
            ptr::addr_of_mut!((*state).rounds).write_volatile(rounds + 1);
        }
    }
}

pub fn on_tick(now: u32) {
    let mut ready = true;
    let mut done = true;
    let mut errors = 0;
    for index in 0..3 {
        let state = F411_DOMAINS[index].arena.start as *mut State;
        // Trusted observer reads only the fixed boot-owned fixture records.
        unsafe {
            if index == 1
                && ptr::addr_of!((*state).waiting).read_volatile() == 1
                && ptr::addr_of!((*state).go).read_volatile() == 0
            {
                // Low FP registers/FPSCR are caller-saved. High FP registers obey ABI.
                __fp_irq_noise();
                ptr::addr_of_mut!((*state).go).write_volatile(1);
            }
            ready &= ptr::addr_of!((*state).initialized).read_volatile() == 1;
            done &= ptr::addr_of!((*state).rounds).read_volatile() >= 64;
            errors += ptr::addr_of!((*state).mismatches).read_volatile();
            if index < 2 && ptr::addr_of!((*state).initialized).read_volatile() == 1 {
                errors += u32::from(ptr::addr_of!((*state).before).read_volatile() != 7);
                errors += u32::from(ptr::addr_of!((*state).after).read_volatile() != 7);
            }
            if index == 2 && ptr::addr_of!((*state).rounds).read_volatile() != 0 {
                errors += u32::from(ptr::addr_of!((*state).before).read_volatile() != 3);
                errors += u32::from(ptr::addr_of!((*state).after).read_volatile() != 3);
                errors += u32::from(ptr::addr_of!((*state).status).read_volatile() != 0);
            }
        }
    }
    #[cfg(cortexos_case = "fp-context")]
    {done &= crate::mixed::complete();}
    if (ready && (done || errors != 0)) || now > 1000 {
        #[cfg(cortexos_case = "fp-context")]
        if ready && done && errors == 0 {
            crate::mixed::assert_complete();
            let (rounds, saves, restores) = crate::mixed::counters();
            hprintln!("MIXED_CONTEXT trusted_pid=4 rounds={} raw_saves={} raw_restores={} initial_control=2 control=6 initial_return=4294967293 restored_return=4294967277 valid=true", rounds, saves, restores);
        }
        for index in 0..3 {
            let state = F411_DOMAINS[index].arena.start as *const State;
            unsafe {
                hprintln!(
                    "FP_CONTEXT role={} before={:#x} after={:#x} initial={} rounds={} mismatches={} status={} waiting={}",
                    index + 1,
                    ptr::addr_of!((*state).before).read_volatile(),
                    ptr::addr_of!((*state).after).read_volatile(),
                    ptr::addr_of!((*state).initialized).read_volatile(),
                    ptr::addr_of!((*state).rounds).read_volatile(),
                    ptr::addr_of!((*state).mismatches).read_volatile(),
                    ptr::addr_of!((*state).status).read_volatile(),
                    ptr::addr_of!((*state).waiting).read_volatile()
                );
                if index < 2 {
                    let bank = ptr::addr_of!((*state).initial).read_volatile();
                    hprintln!("FP_INITIAL role={} registers={:08x?}", index + 1, bank);
                }
            }
        }
        crate::log::probe_result(u32::from(!ready || !done || errors != 0));
    }
}

pub fn denial_verified(cfsr: u32, cpacr: u32) -> bool {
    let case = crate::task::probe::CASE;
    if !matches!(case, "fp-denied" | "fp-revoked") {
        return false;
    }
    let expected_pid = if case == "fp-denied" { 1 } else { 2 };
    let denied = matches!(scheduler::current_privilege(),
        Some(crate::task::domain::TaskPrivilege::Protected(domain)) if !domain.allows_fpu());
    let first = F411_DOMAINS[0].arena.start as *const State;
    let initialized = unsafe { ptr::addr_of!((*first).initialized).read_volatile() };
    let clean = unsafe { ptr::addr_of!((*first).mismatches).read_volatile() == 0 };
    hprintln!(
        "FP_DENIAL pid={:?} expected_pid={} denied={} cpacr={:#x} first_initialized={} first_clean={}",
        scheduler::current_pid(),
        expected_pid,
        denied,
        cpacr,
        initialized,
        clean
    );
    cfsr == 1 << 19
        && cpacr & (0xF << 20) == 0x5 << 20
        && denied
        && scheduler::current_pid() == Some(expected_pid)
        && initialized == u32::from(case == "fp-revoked")
        && clean
}
