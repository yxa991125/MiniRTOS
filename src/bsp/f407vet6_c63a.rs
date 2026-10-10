use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use cortex_m::interrupt::free;
#[cfg(feature = "bench")]
use cortex_m::peripheral::{DCB, DWT};
use stm32f4xx_hal::pac::{self, interrupt};

use crate::{
    ipc::ringbuf::SyncRingBuf,
    kernel,
    platform::uart::UartStats,
    sync::event::{Event, EventError},
};

pub struct BoardContext {
    reset_reason: kernel::ResetReason,
    sysclk_hz: u32,
}

impl BoardContext {
    pub fn take() -> Option<Self> {
        let _ = pac::Peripherals::take()?;
        let reset_reason = detect_reset_reason();
        clear_reset_flags();
        configure_board_peripherals();
        uart::init_hardware();
        #[cfg(not(feature = "bench"))]
        {
            uart::init_app_uart();
            uart::init_cnc_uart();
            controls::init_hardware();
        }
        watchdog::reset_state();

        Some(Self {
            reset_reason,
            // Keep initial F407 bring-up on the reset-default HSI clock.
            sysclk_hz: 16_000_000,
        })
    }

    pub fn reset_reason(&self) -> kernel::ResetReason {
        self.reset_reason
    }

    pub fn sysclk_hz(&self) -> u32 {
        self.sysclk_hz
    }

    pub fn emit_boot_banner(&self) {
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

    #[cfg(feature = "bench")]
    pub fn init_bench(&mut self, _dcb: &mut DCB, _dwt: &mut DWT) {
        panic!("bench is not supported for board-f407vet6-c63a in this stage");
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
const RCC_APB2ENR: *mut u32 = (RCC_BASE + 0x44) as *mut u32;
const RCC_CSR: *mut u32 = (RCC_BASE + 0x74) as *mut u32;

const GPIOA_BASE: usize = 0x4002_0000;
const GPIOC_BASE: usize = 0x4002_0800;
const GPIOD_BASE: usize = 0x4002_0C00;
const GPIOE_BASE: usize = 0x4002_1000;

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

fn detect_reset_reason() -> kernel::ResetReason {
    let csr = unsafe { RCC_CSR.read_volatile() };

    if csr & (1 << 29) != 0 {
        kernel::ResetReason::IndependentWatchdog
    } else if csr & (1 << 30) != 0 {
        kernel::ResetReason::WindowWatchdog
    } else if csr & (1 << 28) != 0 {
        kernel::ResetReason::Software
    } else if csr & (1 << 31) != 0 {
        kernel::ResetReason::LowPower
    } else if csr & (1 << 26) != 0 {
        kernel::ResetReason::PinReset
    } else if csr & (1 << 25) != 0 && csr & (1 << 27) == 0 {
        kernel::ResetReason::Brownout
    } else if csr & ((1 << 27) | (1 << 25)) != 0 {
        kernel::ResetReason::PowerOn
    } else {
        kernel::ResetReason::Unknown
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
    const PWM_PSC: u32 = 319;

    static LED_READY: AtomicBool = AtomicBool::new(false);
    static PWM_READY: AtomicBool = AtomicBool::new(false);

    pub fn init_hardware() {
        free(|_| unsafe {
            // TIM4 CH1..CH4 PWM mode 1, 50 Hz at 16 MHz HSI. The C63A board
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

pub mod uart {
    use super::*;
    use crate::platform::uart::UartRole;

    const APP_UART_BASE: usize = 0x4000_4C00;
    const USART_SR_OFFSET: usize = 0x00;
    const USART_DR_OFFSET: usize = 0x04;
    const USART_BRR_OFFSET: usize = 0x08;
    const USART_CR1_OFFSET: usize = 0x0C;
    const USART_CR2_OFFSET: usize = 0x10;
    const USART_CR3_OFFSET: usize = 0x14;

    const SR_PE: u32 = 1 << 0;
    const SR_FE: u32 = 1 << 1;
    const SR_NE: u32 = 1 << 2;
    const SR_ORE: u32 = 1 << 3;
    const SR_RXNE: u32 = 1 << 5;
    const SR_TC: u32 = 1 << 6;
    const SR_TXE: u32 = 1 << 7;

    const CR1_RE: u32 = 1 << 2;
    const CR1_TE: u32 = 1 << 3;
    const CR1_RXNEIE: u32 = 1 << 5;
    const CR1_UE: u32 = 1 << 13;

    const APP_UART_BRR_115200_AT_16MHZ: u32 = 0x8B;

    pub const RX_BUF_SIZE: usize = 256;
    pub const TX_BUF_SIZE: usize = 4096;
    const TX_DRAIN_BURST_BYTES: usize = 64;

    static APP_UART_READY: AtomicBool = AtomicBool::new(false);
    static CNC_UART_READY: AtomicBool = AtomicBool::new(false);
    static APP_RX_RING: SyncRingBuf<RX_BUF_SIZE> = SyncRingBuf::new();
    static APP_TX_RING: SyncRingBuf<TX_BUF_SIZE> = SyncRingBuf::new();
    static APP_RX_EVENT: Event<1> = Event::new();
    static APP_TX_EVENT: Event<1> = Event::new();

    static APP_RX_BYTES: AtomicU32 = AtomicU32::new(0);
    static APP_TX_BYTES: AtomicU32 = AtomicU32::new(0);
    static APP_RX_OVERFLOWS: AtomicU32 = AtomicU32::new(0);
    static APP_TX_OVERFLOWS: AtomicU32 = AtomicU32::new(0);
    static APP_RX_ERRORS: AtomicU32 = AtomicU32::new(0);
    static APP_TX_ERRORS: AtomicU32 = AtomicU32::new(0);
    static APP_TX_RECOVERS: AtomicU32 = AtomicU32::new(0);

    #[derive(Clone, Copy)]
    enum Port {
        App,
    }

    #[inline]
    fn port_from_role(role: UartRole) -> Option<Port> {
        match role {
            UartRole::AppUart => Some(Port::App),
            UartRole::BootConsole | UartRole::CncUart => None,
        }
    }

    #[inline]
    fn port_base(_port: Port) -> usize {
        APP_UART_BASE
    }

    #[inline]
    fn sr(base: usize) -> *const u32 {
        (base + USART_SR_OFFSET) as *const u32
    }

    #[inline]
    fn dr(base: usize) -> *mut u32 {
        (base + USART_DR_OFFSET) as *mut u32
    }

    #[inline]
    fn brr(base: usize) -> *mut u32 {
        (base + USART_BRR_OFFSET) as *mut u32
    }

    #[inline]
    fn cr1(base: usize) -> *mut u32 {
        (base + USART_CR1_OFFSET) as *mut u32
    }

    #[inline]
    fn cr2(base: usize) -> *mut u32 {
        (base + USART_CR2_OFFSET) as *mut u32
    }

    #[inline]
    fn cr3(base: usize) -> *mut u32 {
        (base + USART_CR3_OFFSET) as *mut u32
    }

    fn configure_port() {
        unsafe {
            let base = APP_UART_BASE;
            cr1(base).write_volatile(0);
            cr2(base).write_volatile(0);
            cr3(base).write_volatile(0);
            brr(base).write_volatile(APP_UART_BRR_115200_AT_16MHZ);
            cr1(base).write_volatile(CR1_UE | CR1_TE | CR1_RE);
        }
    }

    pub fn init_hardware() {
        configure_port();
    }

    pub fn init_app_uart() {
        free(|_| {
            APP_RX_RING.clear();
            APP_TX_RING.clear();
            APP_RX_EVENT.clear();
            APP_TX_EVENT.clear();
        });

        APP_RX_BYTES.store(0, Ordering::Relaxed);
        APP_TX_BYTES.store(0, Ordering::Relaxed);
        APP_RX_OVERFLOWS.store(0, Ordering::Relaxed);
        APP_TX_OVERFLOWS.store(0, Ordering::Relaxed);
        APP_RX_ERRORS.store(0, Ordering::Relaxed);
        APP_TX_ERRORS.store(0, Ordering::Relaxed);
        APP_TX_RECOVERS.store(0, Ordering::Relaxed);

        unsafe {
            let bits = cr1(APP_UART_BASE).read_volatile();
            cr1(APP_UART_BASE).write_volatile(bits | CR1_RXNEIE);
            cortex_m::peripheral::NVIC::unmask(pac::Interrupt::UART4);
        }

        APP_UART_READY.store(true, Ordering::Release);
    }

    pub fn init_cnc_uart() {
        // The current C63A bring-up maps only UART4. CNC transport stays disabled
        // until a second physical UART/USB-host path is assigned in the board profile.
        CNC_UART_READY.store(false, Ordering::Release);
    }

    fn recover_port() {
        free(|_| unsafe {
            let _ = sr(APP_UART_BASE).read_volatile();
            let _ = dr(APP_UART_BASE).read_volatile();
            configure_port();
            let bits = cr1(APP_UART_BASE).read_volatile();
            cr1(APP_UART_BASE).write_volatile(bits | CR1_RXNEIE);
        });
        APP_TX_RECOVERS.fetch_add(1, Ordering::Relaxed);
    }

    fn try_write_byte(base: usize, byte: u8) -> bool {
        unsafe {
            let mut guard = 200_000u32;
            while sr(base).read_volatile() & SR_TXE == 0 {
                if guard == 0 {
                    return false;
                }
                guard = guard.saturating_sub(1);
            }
            dr(base).write_volatile(byte as u32);
        }
        true
    }

    pub fn boot_write_bytes(bytes: &[u8]) {
        for &byte in bytes {
            if try_write_byte(APP_UART_BASE, byte) {
                continue;
            }

            APP_TX_ERRORS.fetch_add(1, Ordering::Relaxed);
            recover_port();
            if !try_write_byte(APP_UART_BASE, byte) {
                APP_TX_ERRORS.fetch_add(1, Ordering::Relaxed);
                break;
            }
        }
        unsafe {
            let mut guard = 200_000u32;
            while sr(APP_UART_BASE).read_volatile() & SR_TC == 0 && guard > 0 {
                guard = guard.saturating_sub(1);
            }
        }
    }

    pub fn is_ready(role: UartRole) -> bool {
        match role {
            UartRole::AppUart => APP_UART_READY.load(Ordering::Acquire),
            UartRole::CncUart => CNC_UART_READY.load(Ordering::Acquire),
            UartRole::BootConsole => false,
        }
    }

    pub fn wait_for_rx(role: UartRole, timeout_ms: Option<u32>) -> Result<(), EventError> {
        let Some(_port) = port_from_role(role) else {
            return Err(EventError::NoCurrentTask);
        };
        APP_RX_EVENT.wait(timeout_ms)
    }

    pub fn clear_rx_event(role: UartRole) {
        if port_from_role(role).is_some() {
            APP_RX_EVENT.clear();
        }
    }

    pub fn read_byte(role: UartRole) -> Option<u8> {
        let _ = port_from_role(role)?;
        APP_RX_RING.pop()
    }

    pub fn wait_for_tx(role: UartRole, timeout_ms: Option<u32>) -> Result<(), EventError> {
        let Some(_port) = port_from_role(role) else {
            return Err(EventError::NoCurrentTask);
        };
        APP_TX_EVENT.wait(timeout_ms)
    }

    pub fn clear_tx_event(role: UartRole) {
        if port_from_role(role).is_some() {
            APP_TX_EVENT.clear();
        }
    }

    pub fn enqueue_tx_bytes(role: UartRole, bytes: &[u8]) -> usize {
        let Some(_port) = port_from_role(role) else {
            return 0;
        };
        let written = APP_TX_RING.push_slice(bytes);
        let dropped = bytes.len().saturating_sub(written);
        if dropped > 0 {
            APP_TX_OVERFLOWS.fetch_add(dropped as u32, Ordering::Relaxed);
        }
        if written > 0 {
            let _ = APP_TX_EVENT.set();
        }
        written
    }

    pub fn drain_tx(role: UartRole) -> usize {
        let Some(port) = port_from_role(role) else {
            return 0;
        };
        let mut buf = [0u8; 32];
        let mut total = 0usize;
        let base = port_base(port);

        loop {
            if total >= TX_DRAIN_BURST_BYTES {
                break;
            }

            let remaining = TX_DRAIN_BURST_BYTES - total;
            let chunk = remaining.min(buf.len());
            let count = APP_TX_RING.pop_slice(&mut buf[..chunk]);
            if count == 0 {
                break;
            }

            for &byte in &buf[..count] {
                if !try_write_byte(base, byte) {
                    APP_TX_ERRORS.fetch_add(1, Ordering::Relaxed);
                    recover_port();
                    if !try_write_byte(base, byte) {
                        APP_TX_ERRORS.fetch_add(1, Ordering::Relaxed);
                        break;
                    }
                }
            }
            total += count;
            APP_TX_BYTES.fetch_add(count as u32, Ordering::Relaxed);
        }

        if APP_TX_RING.len() > 0 {
            let _ = APP_TX_EVENT.set();
        }

        total
    }

    pub fn stats(role: UartRole) -> UartStats {
        if role != UartRole::AppUart {
            return UartStats::default();
        }
        UartStats {
            rx_bytes: APP_RX_BYTES.load(Ordering::Relaxed),
            tx_bytes: APP_TX_BYTES.load(Ordering::Relaxed),
            rx_overflows: APP_RX_OVERFLOWS.load(Ordering::Relaxed),
            tx_overflows: APP_TX_OVERFLOWS.load(Ordering::Relaxed),
            rx_errors: APP_RX_ERRORS.load(Ordering::Relaxed),
            tx_errors: APP_TX_ERRORS.load(Ordering::Relaxed),
            tx_recovers: APP_TX_RECOVERS.load(Ordering::Relaxed),
            rx_pending: APP_RX_RING.len(),
            tx_pending: APP_TX_RING.len(),
        }
    }

    pub fn app_is_ready() -> bool {
        is_ready(UartRole::AppUart)
    }

    pub fn app_wait_for_rx(timeout_ms: Option<u32>) -> Result<(), EventError> {
        wait_for_rx(UartRole::AppUart, timeout_ms)
    }

    pub fn app_clear_rx_event() {
        clear_rx_event(UartRole::AppUart);
    }

    pub fn app_read_byte() -> Option<u8> {
        read_byte(UartRole::AppUart)
    }

    pub fn app_wait_for_tx(timeout_ms: Option<u32>) -> Result<(), EventError> {
        wait_for_tx(UartRole::AppUart, timeout_ms)
    }

    pub fn app_clear_tx_event() {
        clear_tx_event(UartRole::AppUart);
    }

    pub fn app_enqueue_tx_bytes(bytes: &[u8]) -> usize {
        enqueue_tx_bytes(UartRole::AppUart, bytes)
    }

    pub fn app_drain_tx() -> usize {
        drain_tx(UartRole::AppUart)
    }

    pub fn app_stats() -> UartStats {
        stats(UartRole::AppUart)
    }

    fn handle_uart_irq() {
        let mut received = false;

        loop {
            let status = unsafe { sr(APP_UART_BASE).read_volatile() };
            let has_error = status & (SR_PE | SR_FE | SR_NE | SR_ORE) != 0;
            if status & SR_RXNE == 0 {
                if has_error {
                    let _ = unsafe { dr(APP_UART_BASE).read_volatile() };
                    APP_RX_ERRORS.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                break;
            }

            let byte = unsafe { dr(APP_UART_BASE).read_volatile() as u8 };
            if has_error {
                APP_RX_ERRORS.fetch_add(1, Ordering::Relaxed);
            }

            if APP_RX_RING.push_from_isr(byte).is_ok() {
                APP_RX_BYTES.fetch_add(1, Ordering::Relaxed);
                received = true;
            } else {
                APP_RX_OVERFLOWS.fetch_add(1, Ordering::Relaxed);
            }
        }

        if received {
            let _ = APP_RX_EVENT.set();
        }
    }

    #[interrupt]
    fn UART4() {
        handle_uart_irq();
    }
}

pub mod watchdog {
    use super::*;

    const IWDG_KR: *mut u32 = 0x4000_3000 as *mut u32;
    const IWDG_PR: *mut u32 = 0x4000_3004 as *mut u32;
    const IWDG_RLR: *mut u32 = 0x4000_3008 as *mut u32;
    const IWDG_SR: *const u32 = 0x4000_300C as *const u32;

    static STARTED: AtomicBool = AtomicBool::new(false);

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
