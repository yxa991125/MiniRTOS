//! Fault-only UART output, with one caller-owned poll budget for the whole log.
const TXE: u32 = 1 << 7;
const TC: u32 = 1 << 6;

pub(crate) trait Registers {
    fn enabled(&mut self) -> bool;
    fn status(&mut self) -> u32;
    fn write(&mut self, byte: u8);
}

pub(crate) fn write_with(io: &mut impl Registers, bytes: &[u8], remaining: &mut u32) -> bool {
    if *remaining == 0 || !io.enabled() {
        return false;
    }
    for &byte in bytes {
        if !wait(io, TXE, remaining) {
            return false;
        }
        io.write(byte);
    }
    bytes.is_empty() || wait(io, TC, remaining)
}
fn wait(io: &mut impl Registers, mask: u32, remaining: &mut u32) -> bool {
    while *remaining != 0 {
        *remaining -= 1;
        if io.status() & mask != 0 {
            return true;
        }
    }
    false
}

/// APB1 UART register block selected by peripheral address and clock gate.
#[cfg(target_arch = "arm")]
pub(crate) struct Port<const BASE: usize, const ENABLE: u32>;

#[cfg(target_arch = "arm")]
impl<const UART_BASE: usize, const UART_ENABLE: u32> Registers for Port<UART_BASE, UART_ENABLE> {
    fn enabled(&mut self) -> bool {
        const UE_TE: u32 = (1 << 13) | (1 << 3);
        // Never read CR1 with a gated APB1 clock.
        unsafe {
            (0x4002_3840 as *const u32).read_volatile() & UART_ENABLE != 0
                && ((UART_BASE + 0x0C) as *const u32).read_volatile() & UE_TE == UE_TE
        }
    }
    fn status(&mut self) -> u32 {
        unsafe { (UART_BASE as *const u32).read_volatile() }
    }
    fn write(&mut self, byte: u8) {
        unsafe { ((UART_BASE + 4) as *mut u32).write_volatile(byte as u32) }
    }
}
