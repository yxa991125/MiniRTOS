//! Kernel-aware handlers are masked; the reference byte-capture IRQ owns only atomics.
pub use cortex_m::interrupt::CriticalSection;
use cortexos_types::trace::{ActiveTrace, MaskKind, TraceSink};

#[inline(always)]
fn masked<R>(kind: MaskKind, cs: &CriticalSection, f: impl FnOnce(&CriticalSection) -> R) -> R {
    // Boot preflight can reject an unprivileged caller inside free(). Mask
    // writes are ignored there and reads return zero; never touch kernel RAM.
    #[cfg(feature = "trace-counters")]
    let effective = match kind {
        MaskKind::Primask => cortex_m::register::primask::read().is_inactive(),
        MaskKind::Basepri => cortex_m::register::basepri::read() != 0,
    };
    #[cfg(not(feature = "trace-counters"))]
    let effective = true;

    if effective {
        ActiveTrace::on_irq_mask_enter(kind);
    }
    let result = f(cs);
    if effective {
        ActiveTrace::on_irq_mask_exit(kind);
    }
    result
}

#[cfg(not(feature = "mpu-reference"))]
#[inline(always)]
pub fn free<R>(f: impl FnOnce(&CriticalSection) -> R) -> R {
    cortex_m::interrupt::free(|cs| masked(MaskKind::Primask, cs, f))
}

#[cfg(feature = "mpu-reference")]
#[inline]
pub fn free<R>(f: impl FnOnce(&CriticalSection) -> R) -> R {
    use cortex_m::{asm, register::{basepri, basepri_max}};
    struct Restore(u8);
    impl Drop for Restore {
        // Keep restoration visible to callers across the crate boundary.
        #[inline]
        fn drop(&mut self) {
            asm::dsb();
            if basepri::read() != self.0 {
                unsafe { basepri::write(self.0); }
            }
            asm::isb();
        }
    }
    let restore = Restore(basepri::read());
    if restore.0 != 0x10 {
        basepri_max::write(0x10);
    }
    asm::dsb();
    asm::isb();
    // Only the audited priority-zero UART capture path can run here. It must
    // never borrow kernel Mutex/RefCell state or invoke a kernel-aware service.
    let cs = unsafe { CriticalSection::new() };
    let result = masked(MaskKind::Basepri, &cs, f);
    drop(restore);
    result
}
