//! Fault-only USART2 output, with one caller-owned poll budget for the whole log.
const TXE: u32 = 1 << 7;
const TC: u32 = 1 << 6;

pub(crate) trait Registers {
    fn enabled(&mut self) -> bool;
    fn status(&mut self) -> u32;
    fn write(&mut self, byte: u8);
}

pub(crate) fn write_with(io: &mut impl Registers, bytes: &[u8], remaining: &mut u32) -> bool {
    if *remaining == 0 || !io.enabled() { return false; }
    for &byte in bytes {
        if !wait(io, TXE, remaining) { return false; }
        io.write(byte);
    }
    bytes.is_empty() || wait(io, TC, remaining)
}
fn wait(io: &mut impl Registers, mask: u32, remaining: &mut u32) -> bool {
    while *remaining != 0 {
        *remaining -= 1;
        if io.status() & mask != 0 { return true; }
    }
    false
}

#[cfg(target_arch = "arm")]
pub(crate) fn write(bytes: &[u8], remaining: &mut u32) -> bool {
    struct Usart2;
    impl Registers for Usart2 {
        fn enabled(&mut self) -> bool {
            // Do not touch a clock-disabled peripheral or wait for initialization.
            unsafe {
                (0x4002_3840 as *const u32).read_volatile() & (1 << 17) != 0
                    && (0x4000_440C as *const u32).read_volatile() & ((1 << 13) | (1 << 3))
                        == (1 << 13) | (1 << 3)
            }
        }
        fn status(&mut self) -> u32 { unsafe { (0x4000_4400 as *const u32).read_volatile() } }
        fn write(&mut self, byte: u8) { unsafe { (0x4000_4404 as *mut u32).write_volatile(byte as u32) } }
    }
    write_with(&mut Usart2, bytes, remaining)
}
