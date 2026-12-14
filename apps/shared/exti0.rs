//! Native context tests replace this vector with the assembly IRQ stimulus.
use cortexos_bsp::pac::interrupt;

#[interrupt]
fn EXTI0() {
    cortexos_bsp::uart::deferred_irq();
}
