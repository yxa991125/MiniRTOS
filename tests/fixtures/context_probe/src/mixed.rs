//! Trusted-thread evidence shared by native and QEMU fp-context fixtures.
use core::{ptr, sync::atomic::{AtomicBool, AtomicU32, Ordering}};
use crate::task::{domain::{TaskPrivilege, TaskSpec}, scheduler};

pub const PID: usize = 4;
pub const ROUNDS: u32 = 64;
pub const STACK_BYTES: usize = 2048;
#[repr(C)]
pub struct MixedState {
    pub words: [AtomicU32; 12],
    pub gpr: [AtomicU32; 8],
    pub fp: [AtomicU32; 33],
}
impl MixedState {
    const fn new() -> Self {
        Self { words: [const { AtomicU32::new(0) }; 12],
               gpr: [const { AtomicU32::new(0) }; 8],
               fp: [const { AtomicU32::new(0) }; 33] }
    }
}
const _: () = {
    assert!(core::mem::size_of::<MixedState>() == 212);
    assert!(core::mem::offset_of!(MixedState, gpr) == 48);
    assert!(core::mem::offset_of!(MixedState, fp) == 80);
};
#[unsafe(no_mangle)]
pub static MIXED_STATE: MixedState = MixedState::new();
#[unsafe(no_mangle)]
static mut MIXED_STACK: [u64; STACK_BYTES / 8] = [0; STACK_BYTES / 8];
static CLAIMED: AtomicBool = AtomicBool::new(false);
unsafe extern "C" {
    fn __mixed_entry_raw(arg: usize) -> !;
    fn __real___cortexos_switch_context(sp: *mut u32) -> *mut u32;
    static __mixed_spin_begin: u8;
    static __mixed_spin_end: u8;
}
fn get(index: usize) -> u32 { MIXED_STATE.words[index].load(Ordering::Relaxed) }
fn put(index: usize, value: u32) { MIXED_STATE.words[index].store(value, Ordering::Relaxed); }
fn increment(index: usize) { MIXED_STATE.words[index].fetch_add(1, Ordering::Relaxed); }
pub fn complete() -> bool { MIXED_STATE.words[11].load(Ordering::Acquire) == 1 }
pub fn register() {
    assert!(!CLAIMED.swap(true, Ordering::AcqRel));
    let stack = unsafe { core::slice::from_raw_parts_mut(ptr::addr_of_mut!(MIXED_STACK).cast::<u32>(), STACK_BYTES / 4) };
    let entry: fn(usize) -> ! = unsafe { core::mem::transmute(__mixed_entry_raw as unsafe extern "C" fn(usize) -> !) };
    assert_eq!(scheduler::create_task_spec(TaskSpec::trusted(entry, 0, stack, 1)), Ok(PID));
}
fn inspect(sp: *mut u32, restoring: bool) {
    assert_eq!(scheduler::current_privilege(), Some(TaskPrivilege::Trusted));
    let start = ptr::addr_of!(MIXED_STACK) as usize;
    let end = start + STACK_BYTES;
    let at = sp as usize;
    assert!(at & 7 == 0 && at >= start && at.checked_add(40).is_some_and(|v| v <= end));
    let word = |i: usize| unsafe { sp.add(i).read_volatile() };
    let control = word(8);
    let ret = word(9);
    if ret == 0xFFFF_FFFD {
        assert!(restoring && control == 2 && at.checked_add(72).is_some_and(|v| v <= end));
        assert_eq!(get(8), 0);
        put(5, ret);
        increment(8);
        return;
    }
    assert_eq!((control, ret), (6, 0xFFFF_FFED));
    assert!(at.checked_add(208).is_some_and(|v| v <= end));
    let xpsr = word(33);
    assert_eq!(xpsr & 0x1ff, 0);
    assert_ne!(xpsr & (1 << 24), 0);
    assert!(at.checked_add(208 + if xpsr & (1 << 9) != 0 { 4 } else { 0 }).is_some_and(|v| v <= end));
    put(6, ret);
    let pc = word(32) as usize;
    let raw = (ptr::addr_of!(__mixed_spin_begin) as usize..ptr::addr_of!(__mixed_spin_end) as usize).contains(&pc);
    if raw {
        for i in 0..8 { assert_eq!(word(i), 0x77000000 + i as u32 * 0x10101); }
        for i in 0..16 {
            assert_eq!(word(10 + i), 0x66000000 + (i + 16) as u32 * 0x10101);
            assert_eq!(word(34 + i), 0x66000000 + i as u32 * 0x10101);
        }
        assert_eq!(word(50), 0x00C00002);
        increment(if restoring { 4 } else { 3 });
    } else {
        increment(if restoring { 10 } else { 9 });
    }
}
#[unsafe(no_mangle)]
#[inline(never)]
extern "C" fn __mixed_observe_current(sp: *mut u32, restoring: u32) {
    if scheduler::current_pid() == Some(PID) { inspect(sp, restoring != 0); }
}
#[unsafe(no_mangle)]
#[cfg(context_trusted_mixed)]
pub unsafe extern "C" fn __wrap___cortexos_switch_context(sp: *mut u32) -> *mut u32 {
    __mixed_observe_current(sp, 0);
    let next = unsafe { __real___cortexos_switch_context(sp) };
    __mixed_observe_current(next, 1);
    next
}
#[unsafe(no_mangle)]
extern "C" fn __mixed_cycle() -> u32 {
    assert_eq!(get(0), 2);
    assert_eq!(get(1), 6);
    for i in 0..8 { assert_eq!(MIXED_STATE.gpr[i].load(Ordering::Relaxed), 0x77000000 + i as u32 * 0x10101); }
    for i in 0..32 { assert_eq!(MIXED_STATE.fp[i].load(Ordering::Relaxed), 0x66000000 + i as u32 * 0x10101); }
    assert_eq!(MIXED_STATE.fp[32].load(Ordering::Relaxed), 0x00C00002);
    assert!(get(3) >= get(2) + 1 && get(4) == get(3));
    increment(2);
    if get(2) == ROUNDS {
        MIXED_STATE.words[11].store(1, Ordering::Release);
        return 1;
    }
    scheduler::sleep_ms(2);
    0
}
#[unsafe(no_mangle)]
extern "C" fn __mixed_park() -> ! { loop { scheduler::sleep_ms(2); } }
pub fn assert_complete() {
    assert!(complete());
    assert_eq!((get(0), get(1), get(2), get(5), get(6), get(8)), (2, 6, ROUNDS, 0xFFFF_FFFD, 0xFFFF_FFED, 1));
    assert!(get(3) >= ROUNDS && get(4) == get(3) && get(9) >= ROUNDS - 1 && get(10) >= ROUNDS - 1);
}
pub fn counters() -> (u32, u32, u32) { (get(2), get(3), get(4)) }
