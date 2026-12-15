use core::fmt::Write;
use core::sync::atomic::{AtomicBool, Ordering};
use cortexos_arch_cm::critical::free;
use stm32f4xx_hal::{
    pac,
    prelude::*,
    rcc::{Config as RccConfig, RccExt},
};

pub use crate::f4_memory::{
    BENCH_DOMAINS, BENCH_TIMER_REGION, PROTECTED_DOMAINS, PROTECTED_TOPOLOGY, REFERENCE_DOMAINS,
};
pub use crate::{BoardContext, uart};
#[cfg(feature = "mpu")]
use cortexos_arch_cm::startup::{InterruptPolicy, configure_irqs};
use cortexos_types::diagnostics::ResetReason;

pub(crate) const UART_BASE: usize = 0x4000_4C00;
pub(crate) const UART_IRQ: pac::Interrupt = pac::Interrupt::UART4;
#[cfg(feature = "mpu")]
pub(crate) const UART_ENABLE: u32 = 1 << 19;

#[cfg(feature = "mpu")]
#[path = "f407_interrupt_policy.rs"]
mod interrupt_policy;
#[cfg(feature = "mpu")]
const _: () = {
    assert!(pac::NVIC_PRIO_BITS == interrupt_policy::POLICY.implemented_bits);
    assert!(pac::Interrupt::UART4 as u16 == interrupt_policy::REFERENCE_POLICY.irqs[0].number);
    assert!(pac::Interrupt::EXTI0 as u16 == interrupt_policy::REFERENCE_POLICY.irqs[1].number);
    #[cfg(feature = "mpu-bench")]
    assert!(pac::Interrupt::TIM2 as u16 == interrupt_policy::REFERENCE_POLICY.irqs[2].number);
};

impl BoardContext {
    pub fn take() -> Option<Self> {
        let dp = pac::Peripherals::take()?;
        #[cfg(feature = "mpu")]
        configure_irqs(pac::NVIC_PRIO_BITS, interrupt_policy::POLICY.irqs)
            .expect("invalid protected interrupt configuration");
        let reset_reason = detect_reset_reason();
        clear_reset_flags();

        #[cfg(feature = "f407-168mhz")]
        {
            dp.RCC.apb1enr().modify(|_, w| w.pwren().set_bit());
            let _ = dp.RCC.apb1enr().read();
            // F407 VOS bit 14: Scale 1 before enabling the 168 MHz PLL.
            dp.PWR
                .cr()
                .modify(|r, w| unsafe { w.bits(r.bits() | (1 << 14)) });
        }
        // HAL sets FLASH latency (2/5 WS), prefetch and I/D caches before switching.
        let mhz = if cfg!(feature = "f407-168mhz") {
            168
        } else {
            84
        };
        let rcc = dp.RCC.freeze(
            RccConfig::hsi()
                .sysclk(mhz.MHz())
                .pclk1(42.MHz())
                .pclk2(84.MHz()),
        );
        let sysclk_hz = rcc.clocks.sysclk().raw();
        configure_board_peripherals();
        uart::configure(rcc.clocks.pclk1().raw());
        #[cfg(not(feature = "bench"))]
        {
            uart::init_app_uart();
            controls::init_hardware();
        }
        watchdog::reset_state();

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
        #[cfg(feature = "mpu")]
        uart::boot_write_bytes(b"\n");
        let mut tx = BootWriter;
        let msp_v = cortex_m::register::msp::read();
        let psp_v = cortex_m::register::psp::read();
        let vtor = unsafe { (*cortex_m::peripheral::SCB::PTR).vtor.read() };
        let pendsv_vec = unsafe { *((vtor as *const u32).add(14)) };
        let systick_vec = unsafe { *((vtor as *const u32).add(15)) };

        let _ = writeln!(tx, "boot ok (F407)");
        let _ = writeln!(tx, "board=f407vet6-c63a uart=UART4 PC10/PC11");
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

struct BootWriter;

impl Write for BootWriter {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        uart::boot_write_bytes(s.as_bytes());
        Ok(())
    }
}

const RCC_BASE: usize = 0x4002_3800;
const RCC_AHB1ENR: *mut u32 = (RCC_BASE + 0x30) as *mut u32;
const RCC_APB1ENR: *mut u32 = (RCC_BASE + 0x40) as *mut u32;
const RCC_CSR: *mut u32 = (RCC_BASE + 0x74) as *mut u32;

const GPIOC_BASE: usize = 0x4002_0800;
const GPIOD_BASE: usize = 0x4002_0C00;

const GPIO_MODER_OFFSET: usize = 0x00;
const GPIO_OTYPER_OFFSET: usize = 0x04;
const GPIO_OSPEEDR_OFFSET: usize = 0x08;
const GPIO_PUPDR_OFFSET: usize = 0x0C;
const GPIO_ODR_OFFSET: usize = 0x14;
const GPIO_BSRR_OFFSET: usize = 0x18;
const GPIO_AFRH_OFFSET: usize = 0x24;

#[inline]
fn reg(base: usize, offset: usize) -> *mut u32 {
    (base + offset) as *mut u32
}

fn detect_reset_reason() -> ResetReason {
    let csr = unsafe { RCC_CSR.read_volatile() };

    if csr & (1 << 29) != 0 {
        ResetReason::IndependentWatchdog
    } else if csr & (1 << 30) != 0 {
        ResetReason::WindowWatchdog
    } else if csr & (1 << 28) != 0 {
        ResetReason::Software
    } else if csr & (1 << 31) != 0 {
        ResetReason::LowPower
    } else if csr & (1 << 26) != 0 {
        ResetReason::PinReset
    } else if csr & (1 << 25) != 0 && csr & (1 << 27) == 0 {
        ResetReason::Brownout
    } else if csr & ((1 << 27) | (1 << 25)) != 0 {
        ResetReason::PowerOn
    } else {
        ResetReason::Unknown
    }
}

fn clear_reset_flags() {
    unsafe {
        let csr = RCC_CSR.read_volatile();
        RCC_CSR.write_volatile(csr | (1 << 24));
    }
}

fn configure_board_peripherals() {
    const AHB1_GPIOAEN: u32 = 1 << 0;
    const AHB1_GPIOCEN: u32 = 1 << 2;
    const AHB1_GPIODEN: u32 = 1 << 3;
    const AHB1_GPIOEEN: u32 = 1 << 4;
    const APB1_TIM4EN: u32 = 1 << 2;
    const APB1_UART4EN: u32 = 1 << 19;

    unsafe {
        let mut ahb1 = RCC_AHB1ENR.read_volatile();
        ahb1 |= AHB1_GPIOAEN | AHB1_GPIOCEN | AHB1_GPIODEN | AHB1_GPIOEEN;
        RCC_AHB1ENR.write_volatile(ahb1);
        let _ = RCC_AHB1ENR.read_volatile();

        let mut apb1 = RCC_APB1ENR.read_volatile();
        apb1 |= APB1_TIM4EN | APB1_UART4EN;
        RCC_APB1ENR.write_volatile(apb1);

        configure_uart4_pins();
        configure_led_pins();
        configure_pwm_pin();
    }
}

fn configure_uart4_pins() {
    unsafe {
        // C63A upper Type-C communication port: UART4 PC10/PC11, AF8.
        let moder = reg(GPIOC_BASE, GPIO_MODER_OFFSET);
        let ospeedr = reg(GPIOC_BASE, GPIO_OSPEEDR_OFFSET);
        let pupdr = reg(GPIOC_BASE, GPIO_PUPDR_OFFSET);
        let afrh = reg(GPIOC_BASE, GPIO_AFRH_OFFSET);

        let mut mode = moder.read_volatile();
        mode &= !((0b11 << (10 * 2)) | (0b11 << (11 * 2)));
        mode |= (0b10 << (10 * 2)) | (0b10 << (11 * 2));
        moder.write_volatile(mode);

        let mut speed = ospeedr.read_volatile();
        speed |= (0b10 << (10 * 2)) | (0b10 << (11 * 2));
        ospeedr.write_volatile(speed);

        let mut pull = pupdr.read_volatile();
        pull &= !((0b11 << (10 * 2)) | (0b11 << (11 * 2)));
        pull |= 0b01 << (11 * 2);
        pupdr.write_volatile(pull);

        let mut afr = afrh.read_volatile();
        afr &= !((0xF << ((10 - 8) * 4)) | (0xF << ((11 - 8) * 4)));
        afr |= (8 << ((10 - 8) * 4)) | (8 << ((11 - 8) * 4));
        afrh.write_volatile(afr);
    }
}

fn configure_led_pins() {
    unsafe {
        // C63A resource table maps the programmable LED to PD5.
        let moder = reg(GPIOD_BASE, GPIO_MODER_OFFSET);
        let otyper = reg(GPIOD_BASE, GPIO_OTYPER_OFFSET);
        let ospeedr = reg(GPIOD_BASE, GPIO_OSPEEDR_OFFSET);
        let pupdr = reg(GPIOD_BASE, GPIO_PUPDR_OFFSET);
        let bsrr = reg(GPIOD_BASE, GPIO_BSRR_OFFSET);

        let pins = 1u32 << 5;
        let mut mode = moder.read_volatile();
        for pin in [5u32] {
            mode &= !(0b11 << (pin * 2));
            mode |= 0b01 << (pin * 2);
        }
        moder.write_volatile(mode);

        otyper.write_volatile(otyper.read_volatile() & !pins);

        let mut speed = ospeedr.read_volatile();
        for pin in [5u32] {
            speed &= !(0b11 << (pin * 2));
            speed |= 0b01 << (pin * 2);
        }
        ospeedr.write_volatile(speed);

        let mut pull = pupdr.read_volatile();
        for pin in [5u32] {
            pull &= !(0b11 << (pin * 2));
        }
        pupdr.write_volatile(pull);

        // Default off for active-high LEDs.
        bsrr.write_volatile(pins << 16);
    }
}

fn configure_pwm_pin() {
    unsafe {
        // C63A maps the servo/aero-model header to PD12..PD15 = TIM4_CH1..CH4.
        let moder = reg(GPIOD_BASE, GPIO_MODER_OFFSET);
        let otyper = reg(GPIOD_BASE, GPIO_OTYPER_OFFSET);
        let ospeedr = reg(GPIOD_BASE, GPIO_OSPEEDR_OFFSET);
        let pupdr = reg(GPIOD_BASE, GPIO_PUPDR_OFFSET);
        let afrh = reg(GPIOD_BASE, GPIO_AFRH_OFFSET);

        let pins = (1u32 << 12) | (1u32 << 13) | (1u32 << 14) | (1u32 << 15);
        let mut mode = moder.read_volatile();
        for pin in [12u32, 13u32, 14u32, 15u32] {
            mode &= !(0b11 << (pin * 2));
            mode |= 0b10 << (pin * 2);
        }
        moder.write_volatile(mode);

        otyper.write_volatile(otyper.read_volatile() & !pins);

        let mut speed = ospeedr.read_volatile();
        for pin in [12u32, 13u32, 14u32, 15u32] {
            speed &= !(0b11 << (pin * 2));
            speed |= 0b10 << (pin * 2);
        }
        ospeedr.write_volatile(speed);

        let mut pull = pupdr.read_volatile();
        for pin in [12u32, 13u32, 14u32, 15u32] {
            pull &= !(0b11 << (pin * 2));
        }
        pupdr.write_volatile(pull);

        let mut afr = afrh.read_volatile();
        for pin in [12u32, 13u32, 14u32, 15u32] {
            afr &= !(0xF << ((pin - 8) * 4));
            afr |= 2 << ((pin - 8) * 4);
        }
        afrh.write_volatile(afr);
    }
}

pub mod controls {
    use super::*;

    const GPIOD_ODR: *const u32 = (GPIOD_BASE + GPIO_ODR_OFFSET) as *const u32;
    const GPIOD_BSRR: *mut u32 = (GPIOD_BASE + GPIO_BSRR_OFFSET) as *mut u32;

    const TIM4_BASE: usize = 0x4000_0800;
    const TIM4_CR1: *mut u32 = (TIM4_BASE + 0x00) as *mut u32;
    const TIM4_EGR: *mut u32 = (TIM4_BASE + 0x14) as *mut u32;
    const TIM4_CCMR1: *mut u32 = (TIM4_BASE + 0x18) as *mut u32;
    const TIM4_CCMR2: *mut u32 = (TIM4_BASE + 0x1C) as *mut u32;
    const TIM4_CCER: *mut u32 = (TIM4_BASE + 0x20) as *mut u32;
    const TIM4_PSC: *mut u32 = (TIM4_BASE + 0x28) as *mut u32;
    const TIM4_ARR: *mut u32 = (TIM4_BASE + 0x2C) as *mut u32;
    const TIM4_CCR1: *mut u32 = (TIM4_BASE + 0x34) as *mut u32;
    const TIM4_CCR2: *mut u32 = (TIM4_BASE + 0x38) as *mut u32;
    const TIM4_CCR3: *mut u32 = (TIM4_BASE + 0x3C) as *mut u32;
    const TIM4_CCR4: *mut u32 = (TIM4_BASE + 0x40) as *mut u32;

    const LED_PIN: u32 = 5;
    const PWM_ARR: u32 = 999;
    const PWM_PSC: u32 = 1679;

    static LED_READY: AtomicBool = AtomicBool::new(false);
    static PWM_READY: AtomicBool = AtomicBool::new(false);

    pub fn init_hardware() {
        free(|_| unsafe {
            // TIM4 CH1..CH4 PWM mode 1, 50 Hz at 84 MHz TIM4CLK. The C63A board
            // labels these pins as servo/aero-model outputs.
            TIM4_PSC.write_volatile(PWM_PSC);
            TIM4_ARR.write_volatile(PWM_ARR);
            TIM4_CCR1.write_volatile(0);
            TIM4_CCR2.write_volatile(0);
            TIM4_CCR3.write_volatile(0);
            TIM4_CCR4.write_volatile(0);
            TIM4_CCMR1.write_volatile((6 << 4) | (1 << 3) | (6 << 12) | (1 << 11));
            TIM4_CCMR2.write_volatile((6 << 4) | (1 << 3) | (6 << 12) | (1 << 11));
            TIM4_CCER.write_volatile((1 << 0) | (1 << 4) | (1 << 8) | (1 << 12));
            TIM4_EGR.write_volatile(1);
            TIM4_CR1.write_volatile((1 << 7) | (1 << 0));
            GPIOD_BSRR.write_volatile((1 << LED_PIN) << 16);
        });

        LED_READY.store(true, Ordering::Release);
        PWM_READY.store(true, Ordering::Release);
    }

    pub fn led_available() -> bool {
        LED_READY.load(Ordering::Acquire)
    }

    pub fn set_led(on: bool) -> bool {
        if !led_available() {
            return false;
        }

        free(|_| unsafe {
            if on {
                GPIOD_BSRR.write_volatile(1 << LED_PIN);
            } else {
                GPIOD_BSRR.write_volatile((1 << LED_PIN) << 16);
            }
        });
        true
    }

    pub fn toggle_led() -> bool {
        if !led_available() {
            return false;
        }

        free(|_| unsafe {
            if GPIOD_ODR.read_volatile() & (1 << LED_PIN) == 0 {
                GPIOD_BSRR.write_volatile(1 << LED_PIN);
            } else {
                GPIOD_BSRR.write_volatile((1 << LED_PIN) << 16);
            }
        });
        true
    }

    pub fn pwm_available() -> bool {
        PWM_READY.load(Ordering::Acquire)
    }

    pub fn set_pwm_percent(percent: u8) -> bool {
        if !pwm_available() {
            return false;
        }

        let clamped = percent.min(100) as u32;
        let duty = ((PWM_ARR + 1) * clamped) / 100;
        free(|_| unsafe {
            let duty = duty.min(PWM_ARR);
            TIM4_CCR1.write_volatile(duty);
            TIM4_CCR2.write_volatile(duty);
            TIM4_CCR3.write_volatile(duty);
            TIM4_CCR4.write_volatile(duty);
        });
        true
    }
}

pub mod watchdog {
    use super::*;

    const IWDG_KR: *mut u32 = 0x4000_3000 as *mut u32;
    const IWDG_PR: *mut u32 = 0x4000_3004 as *mut u32;
    const IWDG_RLR: *mut u32 = 0x4000_3008 as *mut u32;
    const IWDG_SR: *const u32 = 0x4000_300C as *const u32;

    static STARTED: AtomicBool = AtomicBool::new(false);

    pub fn ready() -> bool {
        true
    }

    pub fn reset_state() {
        STARTED.store(false, Ordering::Relaxed);
    }

    pub fn start(timeout_ms: u32) -> bool {
        let reload = timeout_ms_to_reload(timeout_ms);

        free(|_| unsafe {
            IWDG_KR.write_volatile(0x5555);
            IWDG_PR.write_volatile(4);
            IWDG_RLR.write_volatile(reload);

            let mut guard = 10_000u32;
            while (IWDG_SR.read_volatile() & 0x03) != 0 && guard > 0 {
                guard = guard.saturating_sub(1);
            }

            IWDG_KR.write_volatile(0xAAAA);
            IWDG_KR.write_volatile(0xCCCC);
        });

        STARTED.store(true, Ordering::Release);
        true
    }

    pub fn feed() -> bool {
        free(|_| unsafe {
            IWDG_KR.write_volatile(0xAAAA);
        });
        STARTED.load(Ordering::Acquire)
    }

    fn timeout_ms_to_reload(timeout_ms: u32) -> u32 {
        // LSI nominal 32 kHz, prescaler /64 => 500 Hz tick.
        let ticks = timeout_ms.saturating_mul(500).saturating_div(1000);
        ticks.saturating_sub(1).min(0x0FFF)
    }
}
