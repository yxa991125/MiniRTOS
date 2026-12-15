//! STM32F3DISCOVERY MB1035E, STM32F303VCT6.
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, Ordering};
#[cfg(feature = "mpu")]
use cortexos_arch_cm::startup::{InterruptPolicy, configure_irqs};
use cortexos_types::diagnostics::ResetReason;

pub use crate::f303_memory::{
    BENCH_DOMAINS, BENCH_TIMER_REGION, PROTECTED_TOPOLOGY, REFERENCE_DOMAINS,
};
use crate::pac;
pub use crate::{BoardContext, uart};

const SYSCLK_HZ: u32 = 72_000_000;
pub(crate) const UART_BASE: usize = 0x4001_3800;
pub(crate) const UART_IRQ: pac::Interrupt = pac::Interrupt::USART1_EXTI25;
#[cfg(feature = "mpu")]
pub(crate) const UART_ENABLE: u32 = 1 << 14;

#[cfg(feature = "mpu")]
#[path = "f303_interrupt_policy.rs"]
mod interrupt_policy;
#[cfg(feature = "mpu")]
const _: () = {
    use interrupt_policy::POLICY;
    assert!(pac::NVIC_PRIO_BITS == POLICY.implemented_bits);
    assert!(UART_IRQ as u16 == POLICY.irqs[0].number);
    assert!(pac::Interrupt::EXTI0 as u16 == POLICY.irqs[1].number);
    #[cfg(feature = "mpu-bench")]
    assert!(pac::Interrupt::TIM2 as u16 == POLICY.irqs[2].number);
};

// Only BoardContext::take owns the GPIO, TIM1 and IWDG peripherals. Publish
// their availability together once the clock gates and pins are configured.
static READY: AtomicBool = AtomicBool::new(false);

impl BoardContext {
    pub fn take() -> Option<Self> {
        let dp = pac::Peripherals::take()?;
        #[cfg(feature = "mpu")]
        configure_irqs(pac::NVIC_PRIO_BITS, interrupt_policy::POLICY.irqs)
            .expect("invalid protected interrupt configuration");
        let reset_reason = reset_reason(&dp.RCC);
        configure_clocks(&dp.RCC, &dp.FLASH);
        configure_uart(dp.GPIOC, dp.USART1);
        uart::init_app_uart();
        controls::init(dp.GPIOA, dp.GPIOE, dp.TIM1);
        READY.store(true, Ordering::Release);

        Some(Self {
            reset_reason,
            sysclk_hz: SYSCLK_HZ,
            tim2_clk_hz: SYSCLK_HZ, // APB1 /2, timer multiplier x2
            #[cfg(feature = "mpu-bench")]
            tim2: Some(dp.TIM2),
        })
    }

    #[cfg(feature = "mpu")]
    pub fn interrupt_policy(&self) -> &'static InterruptPolicy {
        &interrupt_policy::POLICY
    }

    pub fn emit_boot_banner(&self) {
        struct BootWriter;
        impl Write for BootWriter {
            fn write_str(&mut self, s: &str) -> core::fmt::Result {
                uart::boot_write_bytes(s.as_bytes());
                Ok(())
            }
        }
        #[cfg(feature = "mpu")]
        uart::boot_write_bytes(b"\n");
        let vectors = unsafe { (*cortex_m::peripheral::SCB::PTR).vtor.read() } as *const u32;
        writeln!(
            BootWriter,
            "boot ok (F303)\nboard=f303-discovery uart=USART1 PC4/PC5\nreset={}\n\
             MSP=0x{:08x} PSP=0x{:08x} VTOR=0x{:08x}\n\
             VEC PendSV=0x{:08x} SysTick=0x{:08x}\ncpu={}Hz",
            self.reset_reason.as_str(),
            cortex_m::register::msp::read(),
            cortex_m::register::psp::read(),
            vectors as usize,
            // VTOR may still select the Flash alias at address zero.
            unsafe { vectors.wrapping_add(14).read_volatile() },
            unsafe { vectors.wrapping_add(15).read_volatile() },
            self.sysclk_hz,
        )
        .expect("boot UART write");
    }
}

fn reset_reason(rcc: &pac::RCC) -> ResetReason {
    let flags = rcc.csr.read();
    rcc.csr.modify(|_, w| w.rmvf().set_bit());
    if flags.iwdgrstf().bit_is_set() {
        ResetReason::IndependentWatchdog
    } else if flags.wwdgrstf().bit_is_set() {
        ResetReason::WindowWatchdog
    } else if flags.sftrstf().bit_is_set() {
        ResetReason::Software
    } else if flags.lpwrrstf().bit_is_set() {
        ResetReason::LowPower
    } else if flags.porrstf().bit_is_set() {
        ResetReason::PowerOn
    } else if flags.pinrstf().bit_is_set() {
        ResetReason::PinReset
    } else {
        ResetReason::Unknown
    }
}

fn configure_clocks(rcc: &pac::RCC, flash: &pac::FLASH) {
    // R29 routes the ST-LINK 8 MHz MCO to OSC_IN. Select bypass before HSEON.
    rcc.cr.modify(|_, w| w.hsebyp().set_bit());
    rcc.cr.modify(|_, w| w.hseon().set_bit());
    while rcc.cr.read().hserdy().bit_is_clear() {}
    flash
        .acr
        .modify(|_, w| w.latency().ws2().prftbe().set_bit());
    rcc.cfgr2.modify(|_, w| w.prediv().div1());
    rcc.cfgr.modify(|_, w| {
        w.pllsrc()
            .hse_div_prediv()
            .pllmul()
            .mul9()
            .hpre()
            .div1()
            .ppre1()
            .div2()
            .ppre2()
            .div1()
    });
    rcc.cr.modify(|_, w| w.pllon().set_bit());
    while rcc.cr.read().pllrdy().bit_is_clear() {}
    rcc.cfgr.modify(|_, w| w.sw().pll());
    while !rcc.cfgr.read().sws().is_pll() {}

    rcc.ahbenr
        .modify(|_, w| w.iopaen().set_bit().iopcen().set_bit().iopeen().set_bit());
    rcc.apb2enr
        .modify(|_, w| w.usart1en().set_bit().tim1en().set_bit());
    rcc.apb2enr.read();
}

fn configure_uart(port: pac::GPIOC, uart: pac::USART1) {
    port.afrl.modify(|_, w| w.afrl4().af7().afrl5().af7());
    port.moder
        .modify(|_, w| w.moder4().alternate().moder5().alternate());
    // Reset defaults: PCLK2, oversampling by 16, 8N1.
    uart.brr.write(|w| unsafe { w.bits(SYSCLK_HZ / 115_200) });
    uart.cr1
        .write(|w| w.re().set_bit().te().set_bit().ue().set_bit());
}

pub mod controls {
    use super::{Ordering, READY, SYSCLK_HZ, pac};
    use cortexos_arch_cm::critical::free;

    const PERIOD: u32 = SYSCLK_HZ / 10_000;

    pub(super) fn init(pa: pac::GPIOA, pe: pac::GPIOE, tim: pac::TIM1) {
        pe.bsrr.write(|w| w.br8().set_bit());
        pe.otyper.modify(|_, w| w.ot8().push_pull());
        pe.moder.modify(|_, w| w.moder8().output());

        pa.afrh.modify(|_, w| w.afrh8().af6());
        pa.otyper.modify(|_, w| w.ot8().push_pull());
        pa.moder.modify(|_, w| w.moder8().alternate());
        tim.psc.reset();
        tim.arr.write(|w| unsafe { w.bits(PERIOD - 1) });
        tim.ccr1().reset();
        tim.ccmr1_output()
            .write(|w| w.oc1m().pwm_mode1().oc1pe().set_bit());
        tim.ccer.write(|w| w.cc1e().set_bit());
        tim.egr.write(|w| w.ug().set_bit());
        tim.bdtr.write(|w| w.moe().set_bit());
        tim.cr1.write(|w| w.cen().set_bit());
    }

    pub fn led_available() -> bool {
        READY.load(Ordering::Acquire)
    }

    pub fn set_led(on: bool) -> bool {
        if !led_available() {
            return false;
        }
        let pe = unsafe { &*pac::GPIOE::ptr() };
        pe.bsrr.write(|w| {
            if on {
                w.bs8().set_bit()
            } else {
                w.br8().set_bit()
            }
        });
        true
    }

    pub fn toggle_led() -> bool {
        if !led_available() {
            return false;
        }
        let pe = unsafe { &*pac::GPIOE::ptr() };
        free(|_| pe.odr.modify(|r, w| w.odr8().bit(!r.odr8().bit())));
        true
    }

    pub fn pwm_available() -> bool {
        READY.load(Ordering::Acquire)
    }

    pub fn set_pwm_percent(percent: u8) -> bool {
        if percent > 100 || !pwm_available() {
            return false;
        }
        let timer = unsafe { &*pac::TIM1::ptr() };
        timer
            .ccr1()
            .write(|w| unsafe { w.bits(PERIOD * u32::from(percent) / 100) });
        true
    }
}

pub mod watchdog {
    use super::{Ordering, READY, pac};

    pub fn ready() -> bool {
        READY.load(Ordering::Acquire)
    }

    pub fn start(timeout_ms: u32) -> bool {
        // Nominal 40 kHz LSI. Choose the finest /4../256 divider that fits
        // the 12-bit reload, rounding up (1500 ms => /16, RLR = 3749).
        if !ready() || timeout_ms == 0 || timeout_ms > 4096 * 256 / 40 {
            return false;
        }
        let cycles = timeout_ms * 40;
        let mut pr = 0;
        while cycles > (4096 * 4) << pr {
            pr += 1;
        }
        let reload = cycles.div_ceil(4 << pr) - 1;
        let wd = unsafe { &*pac::IWDG::ptr() };
        wd.kr.write(|w| w.key().start());
        wd.kr.write(|w| w.key().enable());
        wd.pr.write(|w| unsafe { w.bits(pr) });
        wd.rlr.write(|w| unsafe { w.bits(reload) });
        for _ in 0..72_000 {
            let status = wd.sr.read();
            if status.pvu().bit_is_clear() && status.rvu().bit_is_clear() {
                wd.kr.write(|w| w.key().reset());
                return true;
            }
        }
        false
    }

    pub fn feed() -> bool {
        if !ready() {
            return false;
        }
        unsafe { &*pac::IWDG::ptr() }.kr.write(|w| w.key().reset());
        true
    }
}
