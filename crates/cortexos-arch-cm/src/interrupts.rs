use crate::critical::{CriticalSection, free};

/// # Safety
/// Do not unmask interrupts inside a critical section.
#[inline]
pub unsafe fn enable() {
    unsafe { cortex_m::interrupt::enable() };
}

#[inline]
pub fn disable() {
    cortex_m::interrupt::disable();
}

#[inline]
pub fn with_critical_section<F, R>(f: F) -> R
where
    F: FnOnce(&CriticalSection) -> R,
{
    free(f)
}
