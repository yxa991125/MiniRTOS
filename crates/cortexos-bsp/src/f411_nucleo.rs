#[cfg(not(feature = "mpu"))]
use core::fmt::Write;

use cortex_m::interrupt::Mutex;
use stm32f4xx_hal::{
    gpio::{
        Alternate, GpioExt,
        gpioa::{PA2, PA3},
    },
    pac,
    prelude::*,
    rcc::{Config as RccConfig, RccExt},
    serial::{Serial, config::Config as UartConfig},
};

#[cfg(not(feature = "bench"))]
use stm32f4xx_hal::{
    gpio::{Output, PushPull, gpioa::PA5},
    timer::{PwmChannel as HalPwmChannel, PwmExt},
};

#[cfg(not(feature = "bench"))]
use crate::device::{gpio::GpioOutput, pwm::PwmChannel};

#[cfg(feature = "mpu")]
#[path = "f411_boot_banner.rs"]
mod boot_banner;

pub use crate::f4_memory::{
    BENCH_DOMAINS, BENCH_TIMER_REGION, PROTECTED_DOMAINS, PROTECTED_TOPOLOGY, REFERENCE_DOMAINS,
};
pub use crate::{BoardContext, uart};
#[cfg(feature = "mpu")]
use cortexos_arch_cm::startup::{InterruptPolicy, configure_irqs};
use cortexos_types::diagnostics::ResetReason;

pub(crate) const UART_BASE: usize = 0x4000_4400;
pub(crate) const UART_IRQ: pac::Interrupt = pac::Interrupt::USART2;
#[cfg(feature = "mpu")]
pub(crate) const UART_ENABLE: u32 = 1 << 17;

#[cfg(feature = "mpu")]
#[path = "f411_interrupt_policy.rs"]
mod interrupt_policy;
#[cfg(feature = "mpu")]
const _: () = {
    assert!(pac::NVIC_PRIO_BITS == interrupt_policy::POLICY.implemented_bits);
    assert!(pac::Interrupt::USART2 as u16 == interrupt_policy::REFERENCE_POLICY.irqs[0].number);
    assert!(pac::Interrupt::EXTI0 as u16 == interrupt_policy::REFERENCE_POLICY.irqs[1].number);
    #[cfg(feature = "mpu-bench")]
    assert!(pac::Interrupt::TIM2 as u16 == interrupt_policy::REFERENCE_POLICY.irqs[2].number);
};

impl BoardContext {
    pub fn take() -> Option<Self> {
        let dp = pac::Peripherals::take()?;
        #[cfg(feature = "mpu")]
        {
            // Preserve the former reset-value policy explicitly, before either UART is enabled.
            configure_irqs(pac::NVIC_PRIO_BITS, interrupt_policy::POLICY.irqs)
                .expect("invalid protected UART interrupt configuration");
        }
        let reset_reason = detect_reset_reason(&dp.RCC);
        clear_reset_flags(&dp.RCC);

        let mut rcc = dp.RCC.freeze(
            RccConfig::hsi()
                .sysclk(84.MHz())
                .pclk1(42.MHz())
                .pclk2(84.MHz()),
        );
        let sysclk_hz = rcc.clocks.sysclk().raw();

        let gpioa = dp.GPIOA.split(&mut rcc);
        let tx_pin: PA2<Alternate<7>> = gpioa.pa2.into_alternate::<7>();
        let rx_pin: PA3<Alternate<7>> = gpioa.pa3.into_alternate::<7>();

        let _serial = Serial::<_, u8>::new(
            dp.USART2,
            (tx_pin, rx_pin),
            UartConfig::default().baudrate(115_200.bps()),
            &mut rcc,
        )
        .unwrap();
        #[cfg(not(feature = "bench"))]
        {
            uart::init_app_uart();
            controls::register_led(gpioa.pa5.into_push_pull_output());
            let (_, (ch1, ..)) = dp.TIM1.pwm_us(100.micros(), &mut rcc);
            let pwm = PwmChannel::new(ch1.with(gpioa.pa8));
            controls::install_pwm(pwm);
            watchdog::register(dp.IWDG);
            #[cfg(not(feature = "mpu-bench"))]
            let _ = dp.TIM2;
        }

        Some(Self {
            reset_reason,
            sysclk_hz,
            tim2_clk_hz: rcc.clocks.timclk1().raw(),
            #[cfg(any(feature = "bench", feature = "mpu-bench"))]
            tim2: Some(dp.TIM2),
            #[cfg(feature = "bench")]
            tim3: Some(dp.TIM3),
            #[cfg(feature = "bench")]
            rcc,
        })
    }

    #[cfg(feature = "mpu")]
    pub fn interrupt_policy(&self) -> &'static InterruptPolicy {
        &interrupt_policy::POLICY
    }

    pub fn emit_boot_banner(&self) {
        let msp_v = cortex_m::register::msp::read();
        let psp_v = cortex_m::register::psp::read();
        let vtor = unsafe { (*cortex_m::peripheral::SCB::PTR).vtor.read() };
        let pendsv_vec = unsafe { *((vtor as *const u32).add(14)) };
        let systick_vec = unsafe { *((vtor as *const u32).add(15)) };

        #[cfg(feature = "mpu")]
        {
            let banner = boot_banner::render(
                self.reset_reason.as_str(),
                boot_banner::Snapshot {
                    msp: msp_v,
                    psp: psp_v,
                    vtor,
                    pendsv: pendsv_vec,
                    systick: systick_vec,
                    cpu_hz: self.sysclk_hz,
                },
            )
            .expect("invalid fixed boot reset label");
            // Terminate any receiver fragment left across reset before the banner.
            crate::platform::uart::boot_write_bytes(boot_banner::RECORD_BOUNDARY);
            crate::platform::uart::boot_write_bytes(banner.as_bytes());
        }
        #[cfg(not(feature = "mpu"))]
        {
            let mut tx = BootWriter;
            let _ = writeln!(tx, "boot ok (F411)");
            let _ = writeln!(tx, "reset={}", self.reset_reason.as_str());
            let _ = writeln!(
                tx,
                "MSP=0x{:08x} PSP=0x{:08x} VTOR=0x{:08x}",
                msp_v, psp_v, vtor
            );
            let _ = writeln!(
                tx,
                "VEC PendSV=0x{:08x} SysTick=0x{:08x}",
                pendsv_vec, systick_vec
            );
            let _ = writeln!(tx, "cpu={}Hz", self.sysclk_hz);
        }
    }
}

#[cfg(not(feature = "mpu"))]
struct BootWriter;

#[cfg(not(feature = "mpu"))]
impl Write for BootWriter {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        crate::platform::uart::boot_write_bytes(s.as_bytes());
        Ok(())
    }
}

fn detect_reset_reason(rcc: &pac::RCC) -> ResetReason {
    let csr = rcc.csr().read();

    if csr.wdgrstf().is_reset() {
        ResetReason::IndependentWatchdog
    } else if csr.wwdgrstf().is_reset() {
        ResetReason::WindowWatchdog
    } else if csr.sftrstf().is_reset() {
        ResetReason::Software
    } else if csr.lpwrrstf().is_reset() {
        ResetReason::LowPower
    } else if csr.padrstf().is_reset() {
        ResetReason::PinReset
    } else if csr.borrstf().is_reset() && !csr.porrstf().is_reset() {
        ResetReason::Brownout
    } else if csr.porrstf().is_reset() || csr.borrstf().is_reset() {
        ResetReason::PowerOn
    } else {
        ResetReason::Unknown
    }
}

fn clear_reset_flags(rcc: &pac::RCC) {
    rcc.csr().modify(|_, w| w.rmvf().clear());
}

pub mod controls {
    #[cfg(not(feature = "bench"))]
    use super::*;
    #[cfg(not(feature = "bench"))]
    use cortexos_core::sync::mutex::IrqMutex;

    #[cfg(not(feature = "bench"))]
    type LedPin = PA5<Output<PushPull>>;
    #[cfg(not(feature = "bench"))]
    type PwmPin = HalPwmChannel<pac::TIM1, 0>;

    #[cfg(not(feature = "bench"))]
    static LED: IrqMutex<Option<GpioOutput<LedPin>>> = IrqMutex::new(None);
    #[cfg(not(feature = "bench"))]
    static PWM: IrqMutex<Option<PwmChannel<PwmPin>>> = IrqMutex::new(None);

    #[cfg(not(feature = "bench"))]
    pub fn register_led(pin: LedPin) {
        let mut led = GpioOutput::new(pin);
        let _ = led.set_low();
        LED.lock(|slot| *slot = Some(led));
    }

    #[cfg(not(feature = "bench"))]
    pub fn install_pwm(mut pwm: PwmChannel<PwmPin>) {
        let _ = pwm.set_duty_percent(0);
        pwm.inner_mut().enable();
        PWM.lock(|slot| *slot = Some(pwm));
    }

    #[cfg(not(feature = "bench"))]
    pub fn led_available() -> bool {
        LED.lock(|slot| slot.is_some())
    }

    #[cfg(feature = "bench")]
    pub fn led_available() -> bool {
        false
    }

    #[cfg(not(feature = "bench"))]
    pub fn set_led(on: bool) -> bool {
        LED.lock(|slot| {
            let Some(led) = slot.as_mut() else {
                return false;
            };
            let _ = if on { led.set_high() } else { led.set_low() };
            true
        })
    }

    #[cfg(feature = "bench")]
    pub fn set_led(_on: bool) -> bool {
        false
    }

    #[cfg(not(feature = "bench"))]
    pub fn toggle_led() -> bool {
        LED.lock(|slot| {
            let Some(led) = slot.as_mut() else {
                return false;
            };
            let _ = led.toggle();
            true
        })
    }

    #[cfg(feature = "bench")]
    pub fn toggle_led() -> bool {
        false
    }

    #[cfg(not(feature = "bench"))]
    pub fn pwm_available() -> bool {
        PWM.lock(|slot| slot.is_some())
    }

    #[cfg(feature = "bench")]
    pub fn pwm_available() -> bool {
        false
    }

    #[cfg(not(feature = "bench"))]
    pub fn set_pwm_percent(percent: u8) -> bool {
        PWM.lock(|slot| {
            let Some(pwm) = slot.as_mut() else {
                return false;
            };
            let _ = pwm.set_duty_percent(percent);
            true
        })
    }

    #[cfg(feature = "bench")]
    pub fn set_pwm_percent(_percent: u8) -> bool {
        false
    }
}

pub mod watchdog {
    use super::*;

    use core::cell::RefCell;
    use cortexos_arch_cm::critical::free;
    use fugit::MillisDurationU32 as MilliSeconds;
    use stm32f4xx_hal::watchdog::IndependentWatchdog;

    static WATCHDOG: Mutex<RefCell<Option<IndependentWatchdog>>> = Mutex::new(RefCell::new(None));

    pub fn register(iwdg: pac::IWDG) {
        let watchdog = IndependentWatchdog::new(iwdg);
        free(|cs| {
            *WATCHDOG.borrow(cs).borrow_mut() = Some(watchdog);
        });
    }

    #[cfg(feature = "mpu")]
    pub fn ready() -> bool {
        // Software binding only; hardware startup/timing still needs validation.
        free(|cs| {
            WATCHDOG
                .borrow(cs)
                .try_borrow()
                .map(|driver| driver.is_some())
                .unwrap_or(false)
        })
    }

    pub fn start(timeout_ms: u32) -> bool {
        free(|cs| {
            let mut watchdog = WATCHDOG.borrow(cs).borrow_mut();
            let Some(watchdog) = watchdog.as_mut() else {
                return false;
            };
            watchdog.start(MilliSeconds::from_ticks(timeout_ms));
            true
        })
    }

    pub fn feed() -> bool {
        free(|cs| {
            let mut watchdog = WATCHDOG.borrow(cs).borrow_mut();
            let Some(watchdog) = watchdog.as_mut() else {
                return false;
            };
            watchdog.feed();
            true
        })
    }
}
