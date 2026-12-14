use crate::{kernel, task::context::startup};
use cortex_m_semihosting::hprintln;

mod board_policy {
    use crate::kernel::{InterruptPolicy, IrqPriority};
    include!("fixture_irqs.rs");
}

const UART_BITS: u32 = (1 << 5) | (1 << 6);
unsafe fn read(address: usize) -> u32 { unsafe { (address as *const u32).read_volatile() } }
unsafe fn write(address: usize, value: u32) {
    unsafe { (address as *mut u32).write_volatile(value) };
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
}
fn basepri() -> u32 {
    let value: u32;
    unsafe { core::arch::asm!("mrs {0}, basepri",out(reg) value,options(nostack)); }
    value
}
#[inline(never)]
fn state() -> [u32; 14] {
    unsafe {
        [read(0xE000_ED0C),read(0xE000_ED18),read(0xE000_ED1C),read(0xE000_ED20),
            read(0xE000_ED24),read(0xE000_ED14),read(0xE000_EDFC),
            read(0xE000_E100),read(0xE000_E104),read(0xE000_E108),
            read(0xE000_E200),read(0xE000_E204),read(0xE000_E208),read(0xE000_ED04)]
    }
}
fn reject(expected: startup::StartError) {
    let before = state();
    assert_eq!(basepri(),0);
    let actual = kernel::prepare_start_with_interrupts(&board_policy::POLICY);
    if !matches!(&actual, Err(error) if *error==expected) {
        hprintln!("INTERRUPT_POLICY_MISMATCH expected={:?} actual={:?} state={:x?}",expected,actual.as_ref().err(),before);
        panic!("interrupt policy rejection mismatch");
    }
    assert_eq!(state(),before);
    assert_eq!(basepri(),0);
    assert!(cortex_m::register::primask::read().is_active());
    assert_eq!(crate::timer::systick::now(),0);
}

#[inline(never)]
pub fn prepare() -> kernel::PreparedStart {
    use startup::StartError::{InvalidInterruptState,InvalidPriorities};
    // QEMU exposes all priority bits. Install the effective F411 byte values.
    let encoded = u8::MAX << (8-board_policy::POLICY.implemented_bits);
    unsafe {
        (0xE000_ED23 as *mut u8).write_volatile(0xFE & encoded);
        (0xE000_ED22 as *mut u8).write_volatile(encoded);
    }
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
    assert_eq!(unsafe {read(0xE000_ED20)} >> 16,0xF0F0);
    assert_eq!(unsafe { read(0xE000_E104) },0);
    unsafe { write(0xE000_E104,UART_BITS) };
    let mut rejections = 0;
    let debug_monitor_supported;
    for address in [0xE000_ED18usize,0xE000_ED19,0xE000_ED1A,0xE000_ED20,0xE000_ED1F,0xE000_ED23,0xE000_ED22] {
        unsafe {
            let p = address as *mut u8;
            let saved = p.read_volatile();
            p.write_volatile(0x10);
            assert_eq!(p.read_volatile(),0x10);
            reject(InvalidPriorities);
            p.write_volatile(saved);
        }
        rejections += 1;
    }
    unsafe {
        write(0xE000_ED0C,0x05FA_0100);
        reject(InvalidPriorities);
        write(0xE000_ED0C,0x05FA_0000);
        rejections += 1;
        let original = read(0xE000_ED24);
        for bit in 16..19 {
            write(0xE000_ED24,original & !(1 << bit));
            reject(InvalidInterruptState);
            write(0xE000_ED24,original);
            rejections += 1;
        }
        let original = read(0xE000_ED14);
        for changed in [original & !(1<<9), original|1, original|2] {
            write(0xE000_ED14,changed);
            assert_eq!(read(0xE000_ED14),changed);
            reject(InvalidInterruptState);
            write(0xE000_ED14,original);
            rejections += 1;
        }
        let original = read(0xE000_EDFC);
        write(0xE000_EDFC,original | (1<<16));
        debug_monitor_supported = read(0xE000_EDFC) & (1<<16) != 0;
        if debug_monitor_supported {
            reject(InvalidInterruptState);
            rejections += 1;
        } else {
            hprintln!("UNSUPPORTED_INTERRUPT_POLICY stimulus=debug-monitor-enable observed=0 required=F411");
        }
        write(0xE000_EDFC,original);
        write(0xE000_E184,1<<6);
        reject(InvalidInterruptState);
        write(0xE000_E104,1<<6);
        rejections += 1;
        write(0xE000_E104,1<<8);
        reject(InvalidInterruptState);
        write(0xE000_E184,1<<8);
        rejections += 1;
        (0xE000_E425 as *mut u8).write_volatile(0x80);
        reject(InvalidPriorities);
        (0xE000_E425 as *mut u8).write_volatile(0);
        rejections += 1;
    }
    assert_eq!(rejections,17+u32::from(debug_monitor_supported));
    let token = kernel::prepare_start_with_interrupts(&board_policy::POLICY).unwrap();
    assert_eq!(token.check_interrupts(),Ok(()));
    unsafe { write(0xE000_ED04,(1<<28)|(1<<26)) };
    for changed_irq in [false,true] {
        unsafe {
            if changed_irq { write(0xE000_E104,1<<8); }
            else { (0xE000_ED18 as *mut u8).write_volatile(0x10); }
        }
        let before = state();
        assert_eq!(token.check_interrupts(),Err(if changed_irq {InvalidInterruptState} else {InvalidPriorities}));
        assert_eq!(state(),before);
        assert_ne!(basepri(),0);
        unsafe {
            if changed_irq { write(0xE000_E184,1<<8); }
            else { (0xE000_ED18 as *mut u8).write_volatile(0); }
        }
    }
    assert_eq!(token.check_interrupts(),Ok(()));
    assert_eq!(unsafe {read(0xE000_ED04)} & ((1<<28)|(1<<26)),(1<<28)|(1<<26));
    unsafe { write(0xE000_ED04,(1<<27)|(1<<25)) };
    drop(token);
    assert_eq!(basepri(),0);
    hprintln!("BOOT_INTERRUPT_POLICY_RESULT rejections={} late_rejections=2 irqs=2 align=true pending_preserved=true debug_monitor_supported={} valid=true",rejections,debug_monitor_supported);
    kernel::prepare_start_with_interrupts(&board_policy::POLICY).unwrap()
}
