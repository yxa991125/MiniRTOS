//! Fault injection only after all unchanged production workers pass their baseline.
use crate::{kernel, reference_app_config::DOMAINS, task::{fault, scheduler, syscall_abi}};
use core::{arch::naked_asm, ptr, sync::atomic::{AtomicU32, Ordering}};
use cortex_m_semihosting::hprintln;
#[path = "reference_isolation_case.rs"]
mod plan;

static SELECTED: AtomicU32 = AtomicU32::new(u32::MAX);
static STARTED: AtomicU32 = AtomicU32::new(u32::MAX);
static INJECTED: AtomicU32 = AtomicU32::new(0);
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
    word: u32,
}
const _: () = assert!(core::mem::size_of::<Arguments>() == 36);
const _: () = assert!(core::mem::offset_of!(Arguments, word) == 32);

#[unsafe(naked)]
extern "C" fn access(_: usize) -> ! {
    naked_asm!(
        "mov r4, r0",
        "mrs r1, control", "str r1, [r4, #16]",
        "mov r1, sp", "str r1, [r4, #20]",
        "ldr r2, [r4]", "ldr r3, [r4, #8]",
        "str r3, [r2]", "ldr r1, [r2]", "cmp r1, r3", "bne 3f",
        "str r1, [r4, #24]", "ldr r2, [r4, #4]", "ldr r0, [r4, #12]",
        "ldr r1, =0xACCE5501", "str r1, [r4, #28]",
        "cmp r0, #0", "bne 2f",
        ".global __reference_peer_read", "__reference_peer_read:",
        "ldr r0, [r2]", "b 3f",
        "2:", ".global __reference_peer_write", "__reference_peer_write:",
        "str r3, [r2]",
        "3:", "udf #0", "b 3b",
    );
}
unsafe extern "C" {
    static __reference_peer_read: u8;
    static __reference_peer_write: u8;
}

fn selected() -> plan::Case {
    plan::Case::from_index(SELECTED.load(Ordering::Acquire) as usize).unwrap()
}
fn location(role: usize) -> usize {
    let image = crate::reference_boot::images().unwrap()[role];
    let layout = image.layout();
    let at = layout.state.end().unwrap().checked_add(3).unwrap() & !3;
    assert!(at >= layout.header.end().unwrap());
    assert!(at.checked_add(core::mem::size_of::<Arguments>()).unwrap() <= DOMAINS[role].stack.start);
    at
}
fn seed(role: usize) -> u32 { 0xABCD_0000 | role as u32 }
fn marker(role: usize) -> u32 { 0xC0DE_0000 | role as u32 }

pub fn parse(bytes: &[u8]) -> usize {
    let case = plan::Case::parse(bytes).expect("invalid four-role isolation selector");
    assert_eq!(SELECTED.swap(case.index as u32, Ordering::AcqRel), u32::MAX);
    // Keep the original normal-start baseline, including every production worker.
    0
}
pub fn active() -> bool { STARTED.load(Ordering::Acquire) != u32::MAX }
pub fn on_tick(now: u32) {
    assert!(now.wrapping_sub(STARTED.load(Ordering::Acquire)) <= plan::DEADLINE,
        "reference isolation injection deadline");
}
pub fn start(now: u32) {
    let case = selected();
    assert!(!active());
    for role in 0..4 {
        let domain = DOMAINS[role];
        assert_eq!(scheduler::task_privilege(role + 1), Some(kernel::TaskPrivilege::Protected(domain)));
        assert_eq!(kernel::task_priority(role + 1), Some((role + 1) as u8));
        // Only unused arena padding is used; no business state, stack or mapping changes.
        unsafe { (location(role) as *mut Arguments).write(Arguments {
            own: (location(role) + 32) as u32,
            target: (location(case.target) + 32) as u32,
            marker: marker(role), write: u32::from(case.write),
            control: 0, psp: 0, actual: 0, reached: 0, word: seed(role),
        }); }
    }
    STARTED.store(now, Ordering::Release);
    hprintln!("REFERENCE_ISOLATION_ARMED index={} source={} target={} access={} tasks=4 priorities=1,2,3,4 baseline=true test_injection=svc-return prototype=false",
        case.index, case.source, case.target, if case.write { "write" } else { "read" });
}

pub fn before(sp: *mut u32, exc: u32) -> bool {
    if !active() || INJECTED.load(Ordering::Acquire) != 0 { return false; }
    let case = selected();
    // HeartbeatOwn is immediate and does not register a wait or rewrite this frame later.
    scheduler::current_pid() == Some(case.source + 1) && exc == 0xFFFF_FFFD &&
        unsafe { sp.read_volatile() } == syscall_abi::Operation::HeartbeatOwn.selector()
}
pub fn after(sp: *mut u32) {
    let case = selected();
    let domain = DOMAINS[case.source];
    assert_eq!(INJECTED.swap(1, Ordering::AcqRel), 0);
    assert!(domain.stack_contains(sp as usize, 32) && sp as usize & 7 == 0);
    assert_eq!(unsafe { sp.read_volatile() }, 0);
    let original_pc = unsafe { sp.add(6).read_volatile() };
    assert!((0x0800_0000..0x0808_0000).contains(&original_pc));
    // Dedicated trusted test wrapper redirects a real worker's exception return.
    // The LDR/STR itself executes in unprivileged Thread mode after normal SVC return.
    unsafe {
        sp.write_volatile(location(case.source) as u32);
        sp.add(6).write_volatile(access as usize as u32 & !1);
    }
    hprintln!("REFERENCE_ISOLATION_INJECT index={} source={} pid={} operation=23 status=0 original_pc={} frame={} valid=true",
        case.index, case.source, case.source + 1, original_pc, sp as usize);
}

pub fn fault(record: &fault::Record, privilege: Option<kernel::TaskPrivilege>) -> ! {
    hprintln!("REFERENCE_ISOLATION_RECORD control={} exc_return={} frame={} psp={} msp={} pid={} arena_start={} arena_size={} permissions={} bfar={} valid=true",
        record.registers.control, record.exc_return, record.frame_sp, record.registers.psp,
        record.registers.msp, record.pid, record.arena[0], record.arena[1], record.arena[2], record.registers.bfar);
    let case = selected();
    let domain = DOMAINS[case.source];
    let state = unsafe { &*(location(case.source) as *const Arguments) };
    let own_ok = state.control == 3 && state.actual == marker(case.source) && state.reached == REACHED &&
        domain.stack_contains(state.psp as usize, 4);
    let memory_ok = (0..4).all(|role| unsafe {
        ((location(role) + 32) as *const u32).read_volatile() ==
            if role == case.source { marker(role) } else { seed(role) }
    });
    let pc = if case.write { ptr::addr_of!(__reference_peer_write) } else { ptr::addr_of!(__reference_peer_read) } as usize;
    let target = location(case.target) + 32;
    let valid = active() && INJECTED.load(Ordering::Acquire) == 1 && own_ok && memory_ok &&
        privilege == Some(kernel::TaskPrivilege::Protected(domain)) &&
        scheduler::current_pid() == Some(case.source + 1) && record.pid == (case.source + 1) as u32 &&
        record.valid == (fault::PID | fault::DOMAIN | fault::ADDRESS | fault::PC) &&
        record.arena == [domain.arena.start as u32, domain.arena.size as u32, domain.permissions] &&
        record.exc_return == 0xFFFF_FFFD && record.registers.exception == 4 &&
        // Handler SPSEL is zero; nPRIV still describes the interrupted Thread.
        record.registers.cfsr == 0x82 && record.registers.hfsr == 0 && record.registers.control == 1 &&
        record.registers.mmfar as usize == target && record.registers.bfar == 0 &&
        record.frame_sp == record.registers.psp && domain.stack_contains(record.frame_sp as usize, 32) &&
        record.pc as usize & !1 == pc & !1 &&
        fault::RECORD.snapshot() == Some(*record);
    hprintln!("REFERENCE_ISOLATION_RESULT index={} source={} target={} access={} pid={} own_ok={} memory_ok={} control={} psp={} pc={} expected_pc={} address={} expected_address={} exception={} cfsr={} hfsr={} valid_flags={} published=true valid={}",
        case.index, case.source, case.target, if case.write { "write" } else { "read" }, record.pid,
        own_ok, memory_ok, state.control, state.psp, record.pc, pc, record.registers.mmfar, target,
        record.registers.exception, record.registers.cfsr, record.registers.hfsr, record.valid, valid);
    if valid { hprintln!("PASS MPU case=reference-app result=0"); }
    crate::finish(valid)
}
