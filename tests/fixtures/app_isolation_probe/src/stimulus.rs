use crate::{app_state::*, kernel, ProbeSpec as Spec};
#[cfg(not(feature = "mpu-reference"))]
use crate::{cnc_state::SenderPrivate, protected_app as workers, protected_app_config::*};
#[cfg(feature = "mpu-reference")]
use crate::{reference_app as workers, reference_app_config::*};
use core::ptr::{read_volatile, write_volatile};

const SPEC: Spec = match Spec::decode(crate::VARIANT) { Some(s) => s, None => panic!("invalid selection") };
static FLASH_PROOF: u8 = 0x5a;

unsafe extern "C" {
    fn app_isolation_read(address: usize) -> u32;
    fn app_isolation_write(address: usize, value: u32);
    fn app_isolation_execute(address: usize);
    fn app_isolation_failed() -> !;
    #[cfg(feature = "mpu-reference")]
    fn app_isolation_usage() -> !;
    #[cfg(feature = "mpu-reference")]
    fn app_isolation_stack(address: usize) -> !;
}
fn check(value: bool) {
    if !value { unsafe { app_isolation_failed() } }
}

#[inline(never)]
fn before(actor: usize, scratch: &mut [u8]) {
    if actor != SPEC.actor { return; }
    let domain = kernel::F411_DOMAINS[SPEC.domain()];
    let control: u32;
    let ipsr: u32;
    let psp: usize;
    // Reading PSP with MRS is privileged; SP names the active PSP in this Thread.
    unsafe { core::arch::asm!("mrs {0}, control", "mrs {1}, ipsr", "mov {2}, sp",
        out(reg) control, out(reg) ipsr, out(reg) psp, options(nostack)); }
    check(control & 3 == 3 && ipsr == 0 && domain.stack_contains(psp, 32));
    check(scratch.len() >= 4 && domain.writable(scratch.as_ptr() as usize, scratch.len()));
    let expected = &crate::descriptor::APP_ISOLATION_SPEC.rows[actor].words;
    check(scratch.as_ptr() as usize == expected[6] as usize && scratch.len() == expected[7] as usize);
    let mut local = 0u32;
    unsafe {
        let original = read_volatile(scratch.as_ptr());
        write_volatile(scratch.as_mut_ptr(), 0xa5);
        check(read_volatile(scratch.as_ptr()) == 0xa5);
        write_volatile(scratch.as_mut_ptr(), original);
        write_volatile(&mut local, 0x1234_abcd);
        check(read_volatile(&local) == 0x1234_abcd);
        check(read_volatile(&FLASH_PROOF) == 0x5a);
    }
    if SPEC.clock_now_allowed() {
        check(kernel::clock_now(CLOCK).is_ok());
    } else {
        check(kernel::clock_now(CLOCK).is_err_and(|e| e.code == kernel::ServiceErrorCode::Denied));
    }
    #[cfg(feature = "mpu-reference")]
    check(kernel::clock_sleep(CLOCK, 0).is_ok());
    check(kernel::clock_now(kernel::Handle::from_raw(0)).is_err_and(|e| e.code == kernel::ServiceErrorCode::InvalidHandle));
    let denied = if actor == 3 {
        kernel::queue_send(COMMANDS, 0, &scratch[..1], kernel::Wait::Poll).map(|_| false)
    } else { kernel::watchdog_feed(HEALTH) };
    check(denied.is_err_and(|e| e.code == kernel::ServiceErrorCode::Denied));
    let target = match SPEC.case {
        0 | 1 => kernel::F411_DOMAINS[SPEC.peer_domain()].arena.start,
        2 => 0x2000_0000,
        3 => 0x4000_0000,
        4 => domain.guard().start,
        5 => {
            check(scratch.as_ptr() as usize & 1 == 0);
            scratch[..4].copy_from_slice(&[0x70, 0x47, 0x70, 0x47]);
            cortex_m::asm::dsb();
            cortex_m::asm::isb();
            scratch.as_ptr() as usize | 1
        }
        #[cfg(feature = "mpu-reference")]
        6 => unsafe { app_isolation_usage() },
        #[cfg(feature = "mpu-reference")]
        7 => unsafe { app_isolation_stack(domain.guard().start + 16) },
        #[cfg(cortexos_reference_kernel_boundary)]
        10 => unsafe { app_isolation_usage() },
        _ => unsafe { app_isolation_failed() },
    };
    unsafe {
        match SPEC.case {
            1 => app_isolation_write(target, 0x55aa_33cc),
            5 => app_isolation_execute(target),
            _ => { core::hint::black_box(app_isolation_read(target)); }
        }
        app_isolation_failed()
    }
}

pub fn command(s: &'static mut CommandPrivate) -> ! { before(0, &mut s.incoming); workers::command(s) }
pub fn rx(s: &'static mut RxPrivate) -> ! { before(1, &mut s.input); workers::rx(s) }
pub fn tx(s: &'static mut TxPrivate) -> ! { before(2, &mut s.record); workers::tx(s) }
pub fn health(s: &'static mut HealthPrivate) -> ! { before(3, &mut s.output); workers::health(s) }
#[cfg(not(feature = "mpu-reference"))]
pub fn sender(s: &'static mut SenderPrivate) -> ! { before(4, &mut s.core.response_buf); workers::sender(s) }
