//! Trusted boot-only hardware mutations, never exposed through task services.
use crate::{board_policy, kernel, task::context::startup, timer::systick};
use core::sync::atomic::{AtomicU32, Ordering};

pub const WORDS:usize=128;
#[repr(C)]
pub struct Store { status:AtomicU32, words:[AtomicU32;WORDS] }
#[unsafe(no_mangle)]
pub static CONTEXT_POLICY_RESULT:Store=Store {status:AtomicU32::new(0),words:[const {AtomicU32::new(0)};WORDS]};
const PENDING:u32=(1<<28)|(1<<26);
fn read(address:usize)->u32 {unsafe {(address as *const u32).read_volatile()}}
fn write(address:usize,value:u32) {unsafe {(address as *mut u32).write_volatile(value)};cortex_m::asm::dsb();cortex_m::asm::isb();}
fn byte(address:usize)->u32 {unsafe {(address as *const u8).read_volatile() as u32}}
fn put_byte(address:usize,value:u32) {unsafe {(address as *mut u8).write_volatile(value as u8)};cortex_m::asm::dsb();cortex_m::asm::isb();}
fn basepri()->u32 {let v:u32;unsafe {core::arch::asm!("mrs {0}, basepri",out(reg)v,options(nostack));}v}
fn state()->[u32;14] {
    [read(0xE000ED0C),read(0xE000ED18),read(0xE000ED1C),read(0xE000ED20),read(0xE000ED24),
     read(0xE000ED14),read(0xE000EDFC),read(0xE000E100),read(0xE000E104),read(0xE000E108),
     read(0xE000E200),read(0xE000E204),read(0xE000E208),read(0xE000ED04)]
}
fn reject(expected:startup::StartError)->u32 {
    let before=state();
    assert_eq!(basepri(),0);
    let actual=kernel::prepare_start_with_interrupts(&board_policy::POLICY);
    assert!(matches!(&actual,Err(error) if *error==expected));
    assert_eq!(state(),before);assert_eq!(basepri(),0);assert_eq!(systick::now(),0);
    assert!(cortex_m::register::primask::read().is_active());
    if expected==startup::StartError::InvalidPriorities {1}else{2}
}
fn row(index:usize,address:usize,original:u32,changed:u32,reason:u32,restored:u32) {
    assert_eq!(original,restored);
    for (j,value) in [index as u32,address as u32,original,changed,reason,restored].into_iter().enumerate() {
        CONTEXT_POLICY_RESULT.words[8+index*6+j].store(value,Ordering::Relaxed);
    }
}

pub fn check() {
    use startup::StartError::{InvalidInterruptState,InvalidPriorities};
    assert_eq!(CONTEXT_POLICY_RESULT.status.compare_exchange(0,1,Ordering::AcqRel,Ordering::Acquire),Ok(0));
    assert_eq!(board_policy::POLICY.implemented_bits,4);
    assert_eq!(read(0xE000ED20)>>16,0xF0F0);
    assert_eq!((read(0xE000E004)&15)+1,3);
    assert_eq!(read(0xE000E100),1<<6);assert_eq!(read(0xE000E104),1<<6);assert_eq!(read(0xE000E108),0);
    let mut index=0;
    for address in [0xE000ED18usize,0xE000ED19,0xE000ED1A,0xE000ED20,0xE000ED1F,0xE000ED23,0xE000ED22] {
        let original=byte(address);put_byte(address,original^0x20);let changed=byte(address);
        assert_eq!(changed,original^0x20);
        let reason=reject(InvalidPriorities);put_byte(address,original);
        row(index,address,original,changed,reason,byte(address));index+=1;
    }
    let address=0xE000ED0C;let original=read(address);
    write(address,0x05FA0100);let changed=read(address);assert_eq!((changed>>8)&7,1);
    let reason=reject(InvalidPriorities);write(address,0x05FA0000);
    row(index,address,original,changed,reason,read(address));index+=1;
    let address=0xE000ED24;let original=read(address);
    for bit in 16..19 {
        write(address,original&!(1<<bit));let changed=read(address);assert_eq!(changed,original&!(1<<bit));
        let reason=reject(InvalidInterruptState);write(address,original);
        row(index,address,original,changed,reason,read(address));index+=1;
    }
    let address=0xE000ED14;let original=read(address);
    for value in [original&!(1<<9),original|1,original|2] {
        write(address,value);let changed=read(address);assert_eq!(changed,value);
        let reason=reject(InvalidInterruptState);write(address,original);
        row(index,address,original,changed,reason,read(address));index+=1;
    }
    let address=0xE000EDFC;let original=read(address);
    write(address,original|1<<16);let changed=read(address);
    assert_ne!(changed&(1<<16),0,"hardware DebugMonitor stimulus unavailable");
    let reason=reject(InvalidInterruptState);write(address,original);
    row(index,address,original,changed,reason,read(address));index+=1;
    let address=0xE000E100;let original=read(address);
    write(0xE000E180,1<<6);let changed=read(address);assert_eq!(changed,original&!(1<<6));
    let reason=reject(InvalidInterruptState);write(address,1<<6);
    row(index,address,original,changed,reason,read(address));index+=1;
    let address=0xE000E104;let original=read(address);
    write(address,1<<8);let changed=read(address);assert_eq!(changed,original|1<<8);
    let reason=reject(InvalidInterruptState);write(0xE000E184,1<<8);
    row(index,address,original,changed,reason,read(address));index+=1;
    let address=0xE000E406;let original=byte(address);
    put_byte(address,original^0x40);let changed=byte(address);assert_eq!(changed,original^0x40);
    let reason=reject(InvalidPriorities);put_byte(address,original);
    row(index,address,original,changed,reason,byte(address));index+=1;
    assert_eq!(index,18);

    let token=kernel::prepare_start_with_interrupts(&board_policy::POLICY).unwrap();
    assert_eq!(token.check_interrupts(),Ok(()));assert_eq!(basepri(),0xF0);
    write(0xE000ED04,PENDING);assert_eq!(read(0xE000ED04)&PENDING,PENDING);
    for extra_irq in [false,true] {
        let address=if extra_irq {0xE000E104}else{0xE000ED18};
        let original=if extra_irq {read(address)}else{byte(address)};
        if extra_irq {write(address,1<<8);}else{put_byte(address,original^0x20);}
        let changed=if extra_irq {read(address)}else{byte(address)};
        let before=state();let expected=if extra_irq {InvalidInterruptState}else{InvalidPriorities};
        assert_eq!(token.check_interrupts(),Err(expected));assert_eq!(state(),before);
        assert_eq!(basepri(),0xF0);assert_eq!(systick::now(),0);
        assert!(cortex_m::register::primask::read().is_active());
        if extra_irq {write(0xE000E184,1<<8);}else{put_byte(address,original);}
        row(index,address,original,changed,if extra_irq {2}else{1},if extra_irq {read(address)}else{byte(address)});index+=1;
    }
    assert_eq!(token.check_interrupts(),Ok(()));assert_eq!(read(0xE000ED04)&PENDING,PENDING);
    write(0xE000ED04,(1<<27)|(1<<25));drop(token);
    assert_eq!(basepri(),0);assert_eq!(systick::now(),0);assert_eq!(index,20);
    for (j,value) in [0x43584950,1,18,2,1,3,PENDING,basepri()].into_iter().enumerate() {
        CONTEXT_POLICY_RESULT.words[j].store(value,Ordering::Relaxed);
    }
    CONTEXT_POLICY_RESULT.status.store(2,Ordering::Release);
}
