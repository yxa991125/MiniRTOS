//! Real MSP observations; the dedicated actor is not a production APP task.
use crate::task::context::msp;
use core::sync::atomic::{AtomicU32, Ordering};
use cortex_m_semihosting::hprintln;

static LAST_FREE: AtomicU32 = AtomicU32::new(u32::MAX);
static LAST_PASSES: AtomicU32 = AtomicU32::new(0);
static MAX_POSITIONS: AtomicU32 = AtomicU32::new(0);
static OBSERVATIONS: AtomicU32 = AtomicU32::new(0);

pub fn observe(now: u32) {
    if let Some(value) = msp::snapshot().unwrap() {
        assert_eq!(value.total_words, 2048);
        assert!(value.positions <= 32 && value.cursor <= value.total_words);
        MAX_POSITIONS.fetch_max(value.positions, Ordering::Relaxed);
        if value.valid() {
            assert!(value.free_low_words < value.total_words && value.passes != 0);
            assert!(value.cursor <= value.free_low_words && value.tick <= now);
            assert!(value.free_low_words <= LAST_FREE.swap(value.free_low_words, Ordering::Relaxed));
            assert!(value.passes >= LAST_PASSES.swap(value.passes, Ordering::Relaxed));
            OBSERVATIONS.fetch_add(1, Ordering::Relaxed);
        } else {
            assert_eq!((value.free_low_words, value.passes, value.tick), (0, 0, 0));
        }
    }
}

pub fn receipt() {
    let value = msp::snapshot().unwrap().expect("missing MSP observation");
    let observations = OBSERVATIONS.load(Ordering::Relaxed);
    let maximum = MAX_POSITIONS.load(Ordering::Relaxed);
    assert!(value.valid() && value.passes >= 2 && observations >= 2);
    assert!((1..=32).contains(&maximum));
    assert_eq!(value.free_low_words, LAST_FREE.load(Ordering::Relaxed));
    assert_eq!(value.passes, LAST_PASSES.load(Ordering::Relaxed));
    hprintln!("MSP_WATERMARK_RESULT total_words={} free_low_words={} used_bytes={} passes={} max_positions={} observations={} tick={} observer_boundary={} valid=true",
        value.total_words, value.free_low_words, (value.total_words-value.free_low_words)*4,
        value.passes, maximum, observations, value.tick, value.observer_boundary);
}

#[cfg(cortexos_case = "msp-watermark")]
mod dedicated {
    use super::*;
    use crate::task::{domain::{F411_DOMAINS, TaskSpec}, protection as gate, scheduler,
        service_policy::{Handle, MAX_SERVICE_OBJECTS, ObjectKind, Operation, PolicyBuilder}};
    const CLOCK: Handle = Handle::from_raw(0xC001_0700);
    const STATE: usize = F411_DOMAINS[1].arena.start;
    unsafe extern "C" {
        fn __cortexos_msp_paint();
        static mut __cortexos_msp_paint_cookie: u32;
    }
    fn word(address: usize) -> u32 { unsafe { (address as *const u32).read_volatile() } }
    fn control() -> u32 { cortex_m::register::control::read().bits() }
    fn ipsr() -> u32 {
        let value: u32;
        unsafe { core::arch::asm!("mrs {0}, ipsr", out(reg) value, options(nostack, nomem)); }
        value
    }
    fn primask() -> u32 {
        let value: u32;
        unsafe { core::arch::asm!("mrs {0}, primask", out(reg) value, options(nostack, nomem)); }
        value & 1
    }
    fn guard() -> [u32; 32] { core::array::from_fn(|i| word(0x2001_E000 + i*4)) }

    pub fn run() -> ! {
        assert_eq!((ipsr(), control() & 3), (0, 0));
        assert_eq!(msp::snapshot(), Ok(None));
        let cookie = core::ptr::addr_of_mut!(__cortexos_msp_paint_cookie);
        let original = unsafe { cookie.read_volatile() };
        assert_eq!(original, 0x4D53_5031);
        assert!(guard().iter().all(|&word| word == 0xA55A_B007));
        // Exercise unknown/error handling without repainting or inventing a peak.
        unsafe { cookie.write_volatile(0); }
        assert_eq!(msp::step(0), Err(msp::Error::NotPainted));
        assert_eq!(msp::snapshot(), Ok(None));
        unsafe { cookie.write_volatile(original); }
        let domain = F411_DOMAINS[1];
        unsafe { core::ptr::write_bytes(domain.arena.start as *mut u8, 0, domain.arena.size); }
        let stack = unsafe { core::slice::from_raw_parts_mut((domain.stack.start+32) as *mut u32, (domain.stack.size-32)/4) };
        assert_eq!(scheduler::create_task_spec(TaskSpec::protected(actor, STATE, stack, 1, domain)), Ok(1));
        let mut policy = PolicyBuilder::<MAX_SERVICE_OBJECTS, 8>::new();
        policy.define(0, ObjectKind::Clock).unwrap();
        policy.grant(1, CLOCK, Operation::ClockSleep).unwrap();
        gate::install_services(policy.finish()).unwrap();
        hprintln!("MSP_WATERMARK_ARMED actor=1 unknown=true missing_cookie=true guard_words=32 valid=true");
        scheduler::start_prepared(crate::kernel::prepare_start_with_systick().unwrap())
    }

    fn actor(state: usize) -> ! {
        assert_eq!(state, STATE);
        assert_eq!((ipsr(), control() & 3), (0, 3));
        assert_eq!(msp::snapshot(), Err(msp::Error::WrongContext));
        assert_eq!(msp::step(u32::MAX), Err(msp::Error::WrongContext));
        unsafe { __cortexos_msp_paint(); }
        assert_eq!((ipsr(), control() & 3), (0, 3));
        unsafe { (state as *mut u32).write_volatile(7); }
        loop {
            gate::clock_sleep(CLOCK, 1).unwrap();
            unsafe { ((state+4) as *mut u32).write_volatile(word(state+4)+1); }
        }
    }

    pub fn on_tick(now: u32) {
        observe(now);
        if now == 2 {
            assert_eq!(ipsr(), 15);
            let saved = guard();
            let address = core::ptr::addr_of_mut!(__cortexos_msp_paint_cookie);
            let cookie = unsafe { address.read_volatile() };
            // A repaint would publish COOKIE again. A zero cookie makes this
            // rejection observable without modifying any stack canary word.
            unsafe { address.write_volatile(0); }
            unsafe { __cortexos_msp_paint(); }
            assert_eq!(unsafe { address.read_volatile() }, 0);
            unsafe { address.write_volatile(cookie); }
            assert_eq!(guard(), saved);
        }
        if now == 3 {
            assert_eq!(primask(), 0);
            unsafe { (0xE000_ED04 as *mut u32).write_volatile(1 << 28); }
            cortex_m::asm::dsb();
            cortex_m::asm::isb();
            let pending = word(0xE000_ED04) & ((1 << 28) | (1 << 26));
            assert_ne!(pending & (1 << 28), 0);
            msp::step(now).unwrap();
            assert_eq!(primask(), 0);
            assert_eq!(word(0xE000_ED04) & pending, pending);
            cortex_m::interrupt::disable();
            msp::step(now).unwrap();
            assert_eq!(primask(), 1);
            assert_eq!(word(0xE000_ED04) & pending, pending);
            let cookie = core::ptr::addr_of_mut!(__cortexos_msp_paint_cookie);
            let original = unsafe { cookie.read_volatile() };
            unsafe { cookie.write_volatile(0); }
            assert_eq!(msp::step(now), Err(msp::Error::NotPainted));
            assert_eq!(primask(), 1);
            assert_eq!(word(0xE000_ED04) & pending, pending);
            unsafe { cookie.write_volatile(original); cortex_m::interrupt::enable(); }
            hprintln!("MSP_WATERMARK_MASK incoming_clear=1 incoming_set=1 rejected_masked=1 restored=true pending=true valid=true");
        }
        if now >= 128 {
            assert_eq!(word(STATE), 7);
            let resumed = word(STATE+4);
            assert!(resumed >= 64);
            assert_eq!(word(0xE000_ED28), 0);
            assert!(guard().iter().all(|&word| word == 0xA55A_B007));
            receipt();
            hprintln!("MSP_WATERMARK_DENIAL query=1 sample=1 repaint=1 handler_repaint=1 resumed={} cfsr=0 guard=true valid=true", resumed);
            hprintln!("PASS MPU case=msp-watermark result=0");
            crate::finish(true);
        }
    }
}
#[cfg(cortexos_case = "msp-watermark")]
pub use dedicated::{on_tick, run};
