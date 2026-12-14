//! STM32F4 board selection, hardware drivers and kernel backend.
#![no_std]
#![cfg(target_arch = "arm")]

#[cfg(feature = "f407")]
pub mod f407vet6_c63a;
#[cfg(feature = "f411")]
pub mod f411_nucleo;

#[cfg(feature = "f407")]
pub use f407vet6_c63a as current;
#[cfg(feature = "f411")]
pub use f411_nucleo as current;

#[cfg(not(any(feature = "f411", feature = "f407",)))]
compile_error!("no board feature enabled");

#[cfg(all(feature = "f411", feature = "f407"))]
compile_error!("multiple board features enabled");

pub mod device;
mod f4_memory;
pub use current::{BENCH_TIMER_REGION, PROTECTED_DOMAINS, PROTECTED_TOPOLOGY};
#[cfg(feature = "mpu")]
mod fault_uart;
pub mod hw_timer;
pub mod platform;
mod rx_errors;
pub mod uart;
pub use platform::BoardPlatform;
pub use stm32f4xx_hal::pac;

#[cfg(any(feature = "bench", feature = "mpu-bench"))]
use cortex_m::peripheral::{DCB, DWT};
use cortexos_types::diagnostics::ResetReason;
use cortexos_types::domain::MemoryTopology;
#[cfg(feature = "bench")]
use stm32f4xx_hal::rcc::Rcc;

// The two benchmark runtimes have incompatible scheduler/exception ABIs.
#[cfg(all(feature = "bench", feature = "mpu"))]
compile_error!("build trusted and protected firmware separately");

pub const MPU_BENCH: bool = cfg!(feature = "mpu-bench");
pub const CPU_CYCLES_PER_TIM2_TICK: u32 = if cfg!(feature = "f407-168mhz") { 2 } else { 1 };

pub struct BoardContext {
    reset_reason: ResetReason,
    sysclk_hz: u32,
    tim2_clk_hz: u32,
    #[cfg(feature = "bench")]
    tim3: Option<pac::TIM3>,
    #[cfg(any(feature = "bench", feature = "mpu-bench"))]
    tim2: Option<pac::TIM2>,
    #[cfg(feature = "bench")]
    rcc: Rcc,
}

impl BoardContext {
    pub const fn memory_topology(&self) -> MemoryTopology {
        PROTECTED_TOPOLOGY
    }

    #[cfg(feature = "mpu-bench")]
    pub const fn bench_topology(&self) -> MemoryTopology {
        PROTECTED_TOPOLOGY.with_extra_ro_device(BENCH_TIMER_REGION)
    }

    pub fn reset_reason(&self) -> ResetReason {
        self.reset_reason
    }

    pub fn sysclk_hz(&self) -> u32 {
        self.sysclk_hz
    }

    pub fn tim2_clk_hz(&self) -> u32 {
        self.tim2_clk_hz
    }

    #[cfg(feature = "bench")]
    pub fn init_bench(&mut self, dcb: &mut DCB, dwt: &mut DWT, hz: u32, callback: fn()) {
        dcb.enable_trace();
        dwt.enable_cycle_counter();
        dwt.set_cycle_count(0);
        let tim2 = self.tim2.take().expect("TIM2 already taken");
        let rcc = &mut self.rcc;
        crate::hw_timer::init_tim2(
            tim2,
            rcc,
            hz,
            crate::device::timer::TimerMode::Periodic,
            callback,
        );
    }

    #[cfg(feature = "bench")]
    pub fn init_tim3(&mut self, hz: u32, callback: fn()) {
        let tim3 = self.tim3.take().expect("TIM3 already taken");
        let rcc = &mut self.rcc;
        crate::hw_timer::init_tim3(
            tim3,
            rcc,
            hz,
            crate::device::timer::TimerMode::Periodic,
            callback,
        );
    }

    #[cfg(feature = "mpu-bench")]
    pub fn init_mpu_bench(&mut self, dcb: &mut DCB, dwt: &mut DWT) {
        let timer = self.tim2.take().expect("TIM2 already taken");
        crate::hw_timer::free_running(timer, dcb, dwt);
    }
}
