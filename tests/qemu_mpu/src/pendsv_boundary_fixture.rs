//! Test-owned data and real SysTick/PendSV; the wrapper only observes completed saves.
use super::{cases::Case, scheduler, fault, F411_DOMAINS, Domain, TaskSpec};
use core::{arch::naked_asm, sync::atomic::{AtomicU32, Ordering}};
use cortex_m_semihosting::hprintln;

const STATE: usize = 0x20011000;
const FRAME: usize = 0x20012040;
const PREFIX: usize = FRAME - 40;
const SENTINEL: u32 = 0xA55A17E0;
static SWITCHES: AtomicU32 = AtomicU32::new(0);

fn read(address: usize) -> u32 { unsafe { (address as *const u32).read_volatile() } }
fn write(address: usize, value: u32) { unsafe { (address as *mut u32).write_volatile(value) } }
fn marker() -> (u32, u32) {
    let mut changed = 0;
    let mut hash = 2166136261u32;
    for i in 0..10 {
        let value = read(PREFIX + i * 4);
        changed += u32::from(value != SENTINEL + i as u32);
        hash = (hash ^ value).wrapping_mul(16777619);
    }
    (changed, hash)
}
fn registers(sp: usize) {
    for i in 0..8 { assert_eq!(read(sp + i * 4), 0x44440004 + i as u32); }
    assert_eq!(read(sp + 32), 3);
    assert_eq!(read(sp + 36), 0xFFFFFFFD);
}
fn mapping() {
    assert_eq!(read(0xE000ED94), 5);
    let regions = (read(0xE000ED90) >> 8) & 255;
    assert!(regions >= 3);
    let old = read(0xE000ED98);
    write(0xE000ED98, 1);
    assert_eq!(read(0xE000ED9C) & !31, 0x20010000);
    assert_eq!(read(0xE000EDA0), 0x1308001D);
    write(0xE000ED98, 2);
    assert_eq!(read(0xE000ED9C) & !31, 0x20016000);
    assert_eq!(read(0xE000EDA0), 0x10000009);
    write(0xE000ED98, old);
    hprintln!("PENDSV_BOUNDARY_MAP regions={} enabled=5 arena=0x20010000 size=32768 guard=0x20016000 guard_size=32 actual=true", regions);
}
pub fn run(case: Case) -> ! {
    let domain = F411_DOMAINS[0];
    // No other actor owns this arena. Data, observation prefix and stack are disjoint.
    assert!(domain.arena.contains(STATE, 64));
    assert!(domain.arena.contains(PREFIX, 72));
    assert!(STATE + 64 <= PREFIX && FRAME + 32 < domain.stack.start);
    for i in 0..16 { write(STATE + i * 4, 0); }
    for i in 0..10 { write(PREFIX + i * 4, SENTINEL + i as u32); }
    let stack = unsafe { core::slice::from_raw_parts_mut(
        (domain.stack.start + Domain::GUARD_BYTES) as *mut u32,
        (domain.stack.size - Domain::GUARD_BYTES) / 4) };
    let entry: fn(usize) -> ! = unsafe { core::mem::transmute(actor as extern "C" fn(usize) -> !) };
    assert_eq!(scheduler::create_task_spec(TaskSpec::protected(entry, case as usize, stack, 1, domain)), Ok(1));
    assert!(fault::RECORD.snapshot().is_none());
    hprintln!("PENDSV_BOUNDARY_ARMED index={} name={} watchdog=false trusted_injection=false", case as u8, case.name());
    scheduler::start_first_task_with_systick()
}

#[unsafe(naked)]
extern "C" fn actor(_: usize) -> ! {
    naked_asm!(
        "ldr r4, =0x44440004", "ldr r5, =0x44440005",
        "ldr r6, =0x44440006", "ldr r7, =0x44440007",
        "ldr r8, =0x44440008", "ldr r9, =0x44440009",
        "ldr r10, =0x4444000a", "ldr r11, =0x4444000b",
        "cmp r0, #17", "bne 2f",
        "ldr r1, ={thread_sp}", "mov sp, r1",
        "2:", "ldr r0, ={state}", "movs r1, #1", "str r1, [r0]",
        ".global __pendsv_boundary_loop", "__pendsv_boundary_loop:",
        "ldr r1, [r0, #4]", "cmp r1, #1", "bne __pendsv_boundary_loop",
        "add r1, r0, #8", "stmia r1!, {{r4-r11}}",
        "mrs r2, control", "str r2, [r0, #40]", "mov r2, sp", "str r2, [r0, #44]",
        "movs r1, #2", "str r1, [r0]",
        ".global __pendsv_boundary_done", "__pendsv_boundary_done:", "b __pendsv_boundary_done",
        state = const STATE, thread_sp = const FRAME + 32,
    );
}

unsafe extern "C" {
    fn __real___cortexos_switch_context(sp: *mut u32) -> *mut u32;
    static __pendsv_boundary_loop: u8;
    static __pendsv_boundary_done: u8;
}
fn report(case: Case, psp: usize, saved: usize, outcome: &str, restored: bool, exception: u32) -> ! {
    let (changed, hash) = marker();
    let domain = F411_DOMAINS[0];
    let lower = domain.stack.start + Domain::GUARD_BYTES;
    let upper = domain.stack.start + domain.stack.size;
    assert_eq!(scheduler::current_pid(), Some(1));
    assert_eq!(read(0xE000ED28), 0);
    mapping();
    let pc = if domain.arena.contains(psp, 32) { read(psp + 24) } else { 0 };
    let first = core::ptr::addr_of!(__pendsv_boundary_loop) as usize & !1;
    let last = core::ptr::addr_of!(__pendsv_boundary_done) as usize & !1;
    assert!((first..=last).contains(&(pc as usize)));
    hprintln!("PENDSV_BOUNDARY_CONTEXT index={} pid=1 ipsr={} psp={:#x} save={:#x} end={:#x} stack_start={:#x} stack_end={:#x} control=3 exc_return=0xfffffffd pc={:#x} reached=true", case as u8, exception, psp, saved, psp+32, lower, upper, pc);
    hprintln!("PENDSV_BOUNDARY_RESULT index={} outcome={} changed={} marker_hash={:#x} restored={} switches={} cfsr=0 trusted_injection=false valid=true", case as u8, outcome, changed, hash, restored, SWITCHES.load(Ordering::Acquire));
    let good = matches!(outcome, "legal-save" | "prewrite-rejected");
    hprintln!("{} MPU case=fault-matrix boundary={}", if good {"PASS"} else {"FAIL"}, case as u8);
    crate::finish(good)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wrap___cortexos_switch_context(sp: *mut u32) -> *mut u32 {
    let case = super::selected();
    if !case.pendsv() || read(STATE) == 0 { return unsafe { __real___cortexos_switch_context(sp) }; }
    let saved = sp as usize;
    let psp = cortex_m::register::psp::read() as usize;
    let ipsr: u32;
    unsafe { core::arch::asm!("mrs {}, ipsr", out(reg) ipsr, options(nostack)); }
    assert_eq!(ipsr, 14);
    assert!(cortex_m::register::primask::read().is_active());
    assert_eq!(cortex_m::register::control::read().bits(), 1);
    assert_eq!(saved.checked_add(40), Some(psp));
    // Every read below is in the single test-owned arena, not an arbitrary PSP.
    assert!(F411_DOMAINS[0].arena.contains(saved, 72));
    registers(saved);
    SWITCHES.fetch_add(1, Ordering::AcqRel);
    if case == Case::PendSvOutsideStack {
        assert_eq!(psp, FRAME);
        assert_eq!(saved, PREFIX);
        assert_eq!(marker().0, 10);
        report(case, psp, saved, "out-of-stack-write", false, 14);
    }
    assert!(scheduler::current_stack_contains(saved, 72));
    assert_eq!(marker().0, 0);
    if read(STATE) == 2 {
        for i in 0..8 { assert_eq!(read(STATE + 8 + i * 4), 0x44440004 + i as u32); }
        assert_eq!(read(STATE + 40), 3);
        assert_eq!(read(STATE + 44), psp as u32 + 32);
        assert!(SWITCHES.load(Ordering::Acquire) >= 2);
        report(case, psp, saved, "legal-save", true, 14);
    }
    let next = unsafe { __real___cortexos_switch_context(sp) };
    assert_eq!(next, sp);
    write(STATE + 4, 1);
    next
}

pub fn verify_rejection(case: Case) -> ! {
    assert_eq!(case, Case::PendSvOutsideStack);
    let record = fault::RECORD.snapshot().unwrap();
    assert_eq!(record.registers.exception, 14);
    assert_eq!(record.registers.cfsr, 0);
    assert_eq!(record.frame_sp as usize, FRAME);
    assert_eq!(record.exc_return, 0xFFFFFFFD);
    assert_eq!(record.valid, fault::PID | fault::DOMAIN);
    assert_eq!(record.pid, 1);
    assert_eq!(marker().0, 0);
    assert_eq!(SWITCHES.load(Ordering::Acquire), 0);
    report(case, FRAME, PREFIX, "prewrite-rejected", false, 14)
}
