//! Kernel-aware handlers are masked; the reference byte-capture IRQ owns only atomics.
pub use cortex_m::interrupt::CriticalSection;

#[cfg(not(feature = "mpu-reference"))]
pub use cortex_m::interrupt::free;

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
    let result = f(&cs);
    drop(restore);
    result
}
