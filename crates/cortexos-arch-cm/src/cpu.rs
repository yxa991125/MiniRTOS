use cortex_m::asm;
pub use cortex_m::register::msp::read as read_msp;
#[expect(deprecated, reason = "preserve the upstream deprecation and unsafe signature for callers")]
pub use cortex_m::register::msp::write as write_msp;
pub use cortex_m::register::psp::{read as read_psp, write as write_psp};

#[inline]
pub fn nop() {
    asm::nop();
}

#[inline]
pub fn wfi() {
    asm::wfi();
}

#[inline]
pub fn wfe() {
    asm::wfe();
}

#[inline]
pub fn sev() {
    asm::sev();
}

#[inline]
pub fn isb() {
    asm::isb();
}

#[inline]
pub fn dsb() {
    asm::dsb();
}

#[inline]
pub fn dmb() {
    asm::dmb();
}

#[inline]
pub fn bkpt() {
    asm::bkpt();
}

#[inline]
pub fn delay(cycles: u32) {
    asm::delay(cycles);
}
