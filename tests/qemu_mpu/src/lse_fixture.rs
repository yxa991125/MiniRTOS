//! Actual IRQ66 and production reference accounting; capture words are test I/O.
use core::sync::atomic::{AtomicU32, Ordering};
use cortexos_timing_runtime::{envelope_phase, lse};
use cortex_m_semihosting::hprintln;

static EVENTS: AtomicU32 = AtomicU32::new(0);
static IRQS: AtomicU32 = AtomicU32::new(0);
static SENT: AtomicU32 = AtomicU32::new(0);
static FINISHED: AtomicU32 = AtomicU32::new(0);
static THREAD_DENIED: AtomicU32 = AtomicU32::new(0);
static SVC_DENIED: AtomicU32 = AtomicU32::new(0);
unsafe extern "C" { static CORTEXOS_LSE_REFERENCE: [u32; 15]; }

fn exception() -> u32 {
    let value: u32;
    unsafe { core::arch::asm!("mrs {0}, ipsr", out(reg) value, options(nostack, nomem, preserves_flags)); }
    value
}

fn raw() -> [u32; 15] {
    let pointer = core::ptr::addr_of!(CORTEXOS_LSE_REFERENCE).cast::<u32>();
    core::array::from_fn(|i| unsafe { pointer.add(i).read_volatile() })
}

fn denied() {
    let before = raw();
    assert!(!lse::admit_irq());
    assert!(!lse::before(0x1010));
    assert!(!lse::record(16, 1, 0));
    assert!(!lse::finish_pending());
    assert_eq!(raw(), before);
}

pub fn thread_probe() {
    assert_eq!(exception(), 0);
    denied();
    THREAD_DENIED.store(1, Ordering::Release);
}

pub fn svc_probe() {
    assert_eq!(exception(), 11);
    denied();
    SVC_DENIED.store(1, Ordering::Release);
}

fn pend() {
    unsafe { (0xE000_E204 as *mut u32).write_volatile(1 << 18); }
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
}

pub fn irq() {
    assert_eq!(exception(), 66);
    IRQS.fetch_add(1, Ordering::Release);
    if envelope_phase() != 2 {
        assert!(!lse::admit_irq());
        assert!(!lse::record(16, 42, 0));
        return;
    }
    assert_eq!(cortex_m::register::basepri::read(), 16);
    assert!(lse::admit_irq() && lse::before(16));
    let index = EVENTS.load(Ordering::Acquire);
    let counter = (u32::MAX - 10000).wrapping_add(index * 20840);
    assert!(lse::record(16, counter, 0));
    EVENTS.store(index + 1, Ordering::Release);
}

pub fn checkpoint() {
    if cortex_m::register::primask::read().is_inactive() { return; }
    if envelope_phase() == 2 && SENT.swap(1, Ordering::AcqRel) == 0 {
        crate::task::critical::free(|_| {
            cortex_m::peripheral::SCB::set_pendsv();
            for count in 1..=129 {
                pend();
                assert_eq!(EVENTS.load(Ordering::Acquire), count);
                assert!(cortex_m::peripheral::SCB::is_pendsv_pending());
            }
        });
    }
    if lse::finish_pending() {
        let before = raw();
        pend();
        assert_eq!(raw(), before, "drain IRQ changed the capture record");
        // Test stop/readback only; the native BSP's TIM5 register path is separate.
        lse::publish_stopped();
        let frozen = raw();
        assert_eq!(frozen[0], 2);
        pend();
        lse::publish_stopped();
        assert_eq!(raw(), frozen, "late IRQ changed frozen reference data");
        FINISHED.store(1, Ordering::Release);
    }
}

pub fn verify_frozen() -> bool {
    if FINISHED.load(Ordering::Acquire) != 1 { return false; }
    let words = raw();
    assert_eq!(words[0], 2);
    assert_eq!((words[1], words[2], words[5]), (129, 1, 1));
    assert_eq!(words[6], 2667520);
    assert_eq!(words[7], words[6]);
    assert_eq!((words[8], words[9]), (20840, 20840));
    assert_eq!(words[11].wrapping_sub(words[10]), words[6]);
    assert_eq!(&words[12..], &[0; 3]);
    assert_eq!(IRQS.load(Ordering::Acquire), 131);
    assert_eq!(THREAD_DENIED.load(Ordering::Acquire), 1);
    assert_eq!(SVC_DENIED.load(Ordering::Acquire), 1);
    hprintln!("TIMING_LSE_REFERENCE captures={} windows={} periods=1024 delta={} irqs={} basepri=16 wrap=true thread_denied=true svc_denied=true drain_rejected=true frozen_immutable=true source=test-io target_timing=false",
        words[1], words[2], words[6], IRQS.load(Ordering::Acquire));
    true
}
