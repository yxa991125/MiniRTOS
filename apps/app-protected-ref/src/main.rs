#![no_std]
#![no_main]

const _: () = assert!(!cortexos_core::FIXTURES_ENABLED, "kernel fixtures forbidden in firmware");
const _: () = assert!(!cortexos_isolation::FIXTURES_ENABLED, "isolation fixtures forbidden in firmware");
#[cfg(not(feature = "p4-message-fixture"))]
const _: () = assert!(!cortexos_services::FIXTURES_ENABLED, "service fixtures forbidden in firmware");
#[cfg(feature = "p4-message-fixture")]
const _: () = assert!(!cortexos_services::NON_MESSAGE_FIXTURES_ENABLED, "only P4 message storage allowed");

const _: () = assert!(!cortexos_bsp::MPU_BENCH, "reference image must not map benchmark peripherals");

#[cfg(context_native_irq)]
compile_error!("native IRQ stimulus must never be enabled in product firmware");
use cortex_m_rt::entry;
use panic_halt as _;

#[used]
#[unsafe(no_mangle)]
#[unsafe(link_section = ".cortexos.identity")]
static CORTEXOS_FIRMWARE_IDENTITY: [u8; 32] =
    *include_bytes!(concat!(env!("OUT_DIR"), "/firmware_identity.bin"));

#[entry]
fn main() -> ! {
    app_protected_ref::protected_startup::run()
}
