//! Five real domains, one independent fatal access per fresh QEMU process.
use crate::task::{
    domain::{Domain, F411_DOMAINS, TaskPrivilege, TaskSpec},
    scheduler,
};
use core::{
    arch::naked_asm,
    ptr,
    sync::atomic::{AtomicU32, Ordering},
};
use cortex_m_semihosting::hprintln;
#[path = "domain_case.rs"]
mod domain_case;
use domain_case::Case;

static SELECTED: AtomicU32 = AtomicU32::new(u32::MAX);
const OFFSET: usize = 0x100;
const REACHED: u32 = 0xACCE_5501;

#[repr(C)]
struct Arguments {
    own: u32,
    target: u32,
    marker: u32,
    write: u32,
    control: u32,
    psp: u32,
    actual: u32,
    reached: u32,
}
const _: () = assert!(core::mem::size_of::<Arguments>() == 32);
const _: () = assert!(core::mem::offset_of!(Arguments, control) == 16);
const _: () = assert!(core::mem::offset_of!(Arguments, reached) == 28);

#[unsafe(naked)]
extern "C" fn actor(_: usize) -> ! {
    naked_asm!(
        "mov r4, r0",
        "mrs r1, control",
        "str r1, [r4, #16]",
        "mov r1, sp",
        "str r1, [r4, #20]",
        "ldr r2, [r4]",
        "ldr r3, [r4, #8]",
        "str r3, [r2]",
        "ldr r1, [r2]",
        "cmp r1, r3",
        "bne 3f",
        "str r1, [r4, #24]",
        "ldr r2, [r4, #4]",
        "ldr r0, [r4, #12]",
        "ldr r1, =0xACCE5501",
        "str r1, [r4, #28]",
        "cmp r0, #0",
        "bne 2f",
        ".global __domain_read_access",
        "__domain_read_access:",
        "ldr r0, [r2]",
        "b 3f",
        "2:",
        ".global __domain_write_access",
        "__domain_write_access:",
        "str r3, [r2]",
        "3:",
        "udf #0",
        "b 3b",
    );
}
unsafe extern "C" {
    static __domain_read_access: u8;
    static __domain_write_access: u8;
}

fn selected() -> Case {
    Case::from_index(
        SELECTED
            .load(Ordering::Acquire)
            .try_into()
            .expect("selector initialized"),
    )
    .expect("valid selector")
}
fn argument() -> Case {
    let mut buffer = [0xA5u8; 128];
    let mut block = [buffer.as_mut_ptr() as usize, buffer.len()];
    // Trusted pre-scheduler semihosting only. Validate the returned block before
    // decoding; no task receives this host interface or a writable kernel pointer.
    let result = unsafe {
        cortex_m_semihosting::syscall1(
            cortex_m_semihosting::nr::GET_CMDLINE,
            block.as_mut_ptr() as usize,
        )
    };
    assert_eq!(result, 0, "semihosting command line unavailable");
    assert_eq!(block[0], buffer.as_mut_ptr() as usize);
    assert!(block[1] < buffer.len() && buffer[block[1]] == 0);
    Case::parse(&buffer[..block[1]]).expect("invalid domain matrix selector")
}
fn seed(index: usize) -> u32 {
    0xABCD_0000 | index as u32
}
fn marker(index: usize) -> u32 {
    0xC0DE_0000 | index as u32
}

pub fn register() -> crate::kernel::PreparedStart {
    let case = argument();
    SELECTED.store(u32::from(case.index), Ordering::Release);
    let prepared = crate::kernel::prepare_start_with_systick().unwrap();
    // TaskSpec stores only the initial PC. There is no Rust-ABI invocation of
    // this naked C entry, and no compiler-generated FP prologue before capture.
    let entry: fn(usize) -> ! = unsafe { core::mem::transmute(actor as extern "C" fn(usize) -> !) };
    for (index, domain) in F411_DOMAINS.into_iter().enumerate() {
        assert_eq!(domain.permissions, 0);
        // Trusted one-shot ownership, before any task can borrow these arenas.
        unsafe {
            ptr::write_bytes(domain.arena.start as *mut u8, 0, domain.arena.size);
            (domain.arena.start as *mut Arguments).write(Arguments {
                own: (domain.arena.start + OFFSET) as u32,
                target: (F411_DOMAINS[case.target].arena.start + OFFSET) as u32,
                marker: marker(index),
                write: u32::from(case.write),
                control: 0,
                psp: 0,
                actual: 0,
                reached: 0,
            });
            ((domain.arena.start + OFFSET) as *mut u32).write(seed(index));
        }
        let stack = unsafe {
            core::slice::from_raw_parts_mut(
                (domain.stack.start + Domain::GUARD_BYTES) as *mut u32,
                (domain.stack.size - Domain::GUARD_BYTES) / 4,
            )
        };
        let priority = if index == case.source { 0 } else { 6 };
        assert_eq!(
            scheduler::create_task_spec(TaskSpec::protected(
                entry,
                domain.arena.start,
                stack,
                priority,
                domain
            )),
            Ok(index + 1)
        );
    }
    hprintln!(
        "DOMAIN_MATRIX_ARMED index={} source={} target={} access={} tasks=5 prototype_permissions=0",
        case.index,
        case.source,
        case.target,
        if case.write { "write" } else { "read" }
    );
    prepared
}

pub fn fault(cfsr: u32, mmfar: u32) -> bool {
    let case = selected();
    let domain = F411_DOMAINS[case.source];
    let target = F411_DOMAINS[case.target].arena.start + OFFSET;
    let mut ids = [usize::MAX; 8];
    let all_created = scheduler::list_tasks(&mut ids) == 6 && ids[..6] == [0, 1, 2, 3, 4, 5];
    let identities = F411_DOMAINS.into_iter().enumerate().all(|(index, domain)| {
        scheduler::task_privilege(index + 1) == Some(TaskPrivilege::Protected(domain))
    });
    let exception: u32;
    unsafe {
        core::arch::asm!("mrs {0}, ipsr", out(reg) exception, options(nostack));
    }
    let sp = cortex_m::register::psp::read() as usize;
    // Do not dereference an unvalidated fault stack, even in this trusted sink.
    let pc = if domain.stack_contains(sp, 32) && sp & 7 == 0 {
        Some(unsafe { ((sp + 24) as *const u32).read_volatile() as usize })
    } else {
        None
    };
    let expected_pc = if case.write {
        ptr::addr_of!(__domain_write_access) as usize
    } else {
        ptr::addr_of!(__domain_read_access) as usize
    };
    let state = unsafe { &*(domain.arena.start as *const Arguments) };
    let own_ok = state.control == 3
        && state.actual == marker(case.source)
        && state.reached == REACHED
        && (state.psp as usize)
            .checked_sub(8)
            .is_some_and(|sp| domain.stack_contains(sp, 8));
    let memory_ok = F411_DOMAINS.into_iter().enumerate().all(|(index, d)| {
        let expected = if index == case.source {
            marker(index)
        } else {
            seed(index)
        };
        unsafe { ((d.arena.start + OFFSET) as *const u32).read_volatile() == expected }
    });
    let valid = all_created
        && identities
        && own_ok
        && memory_ok
        && exception == 4
        && scheduler::current_pid() == Some(case.source + 1)
        && cfsr == 0x82
        && mmfar as usize == target
        && pc.is_some_and(|pc| pc & !1 == expected_pc & !1);
    hprintln!(
        "DOMAIN_MATRIX_RESULT index={} source={} target={} access={} pid={} own_ok={} memory_ok={} control={} psp={:#x} pc={:?} expected_pc={:#x} address={:#x} cfsr={:#x} valid={}",
        case.index,
        case.source,
        case.target,
        if case.write { "write" } else { "read" },
        scheduler::current_pid().unwrap_or(usize::MAX),
        own_ok,
        memory_ok,
        state.control,
        state.psp,
        pc,
        expected_pc,
        mmfar,
        cfsr,
        valid
    );
    valid
}
