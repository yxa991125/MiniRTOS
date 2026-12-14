#![no_std]
#![no_main]

const _: () = assert!(!cortexos_core::FIXTURES_ENABLED, "kernel fixtures forbidden in firmware");
const _: () = assert!(!cortexos_isolation::FIXTURES_ENABLED, "isolation fixtures forbidden in firmware");
const _: () = assert!(!cortexos_services::FIXTURES_ENABLED, "service fixtures forbidden in firmware");

#[cfg(context_native_irq)]
compile_error!("native IRQ stimulus must never be enabled in product firmware");
use cortex_m_rt::entry;
use panic_halt as _;

#[used]
#[unsafe(no_mangle)]
#[unsafe(link_section = ".cortexos.identity")]
static CORTEXOS_FIRMWARE_IDENTITY: [u8; 32] =
    *include_bytes!(concat!(env!("OUT_DIR"), "/firmware_identity.bin"));

use app_protected_ref::protected_startup;
mod protected_bench;

#[entry]
fn main() -> ! {
    let startup = protected_startup::initialize_with(|board, cp| {
        cortexos_bsp::hw_timer::set_tim2_fast_handler(protected_bench::on_tim2_irq);
        protected_bench::set_clocks(board.sysclk_hz(), board.tim2_clk_hz());
        board.init_mpu_bench(&mut cp.DCB, &mut cp.DWT);
        board.bench_topology()
    });
    protected_startup::launch(startup, || {
        use protected_bench::Error;
        match protected_bench::register() {
            Ok(()) => {}
            Err(Error::Image(e)) => panic!("benchmark image: {e:?}"),
            Err(Error::Policy(e)) => panic!("benchmark policy: {e:?}"),
            Err(Error::Boot(e)) => panic!("benchmark boot: {e:?}"),
        }
    })
}
