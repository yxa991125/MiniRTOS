//! QEMU boot storage: no large array value crosses a runtime call boundary.
use core::{cell::UnsafeCell,sync::atomic::{AtomicBool,Ordering}};

#[repr(C,align(8))]
pub struct OnceStack<const N:usize>{memory:UnsafeCell<[u32;N]>,claimed:AtomicBool}
// Only the successful atomic claimant can obtain the private mutable buffer.
unsafe impl<const N:usize> Sync for OnceStack<N>{}
impl<const N:usize> OnceStack<N>{
    pub const fn new()->Self{Self{memory:UnsafeCell::new([0;N]),claimed:AtomicBool::new(false)}}
    pub fn claim(&'static self)->Option<&'static mut [u32;N]>{
        self.claimed.compare_exchange(false,true,Ordering::AcqRel,Ordering::Relaxed).ok()?;
        Some(unsafe{&mut *self.memory.get()})
    }
}

#[cfg(target_arch="arm")]
#[path="../../../src/arch/cortex_m/msp_state.rs"]
mod limits;
#[cfg(target_arch="arm")]
pub fn boundary()->(u32,bool){
    unsafe extern "C"{static _stack_end:u8;static _stack_start:u8;static __cortexos_msp_paint_cookie:u32;}
    let msp=cortex_m::register::msp::read();let floor=core::ptr::addr_of!(_stack_end) as usize;let top=core::ptr::addr_of!(_stack_start) as usize;
    let valid=top.checked_sub(floor)==Some(limits::STACK_BYTES)&&floor<msp as usize&&msp as usize<=top
        &&unsafe{core::ptr::addr_of!(__cortexos_msp_paint_cookie).read_volatile()}==limits::COOKIE
        &&unsafe{(floor as *const u32).read_volatile()}==limits::SENTINEL;
    (msp,valid)
}
#[cfg(target_arch="arm")]
pub fn assert_boundary(fixture:&str){
    let(msp,valid)=boundary();cortex_m_semihosting::hprintln!("QEMU_BOOT_STACK fixture={} msp={} boundary={}",fixture,msp,valid);assert!(valid);
}
