use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use cortex_m::interrupt::free;
#[cfg(feature = "bench")]
use cortex_m::peripheral::{DCB, DWT};
use stm32f1::stm32f103::{self as pac, interrupt};

use crate::{
    ipc::ringbuf::SyncRingBuf,
    kernel,
    platform::uart::UartStats,
    sync::event::{Event, EventError},
};

// Historical module name: this BSP is reused by both the compile-only
// f103c8-bluepill profile and the hardware-tested f103rct6-generic profile.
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
            // Keep the profile conservative and predictable in this stage.
            sysclk_hz: 8_000_000,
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

        let _ = writeln!(tx, "boot ok (F103)");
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
        panic!("bench is not supported for board-f103c8-bluepill in this stage");
    }
}

struct BootWriter;

impl Write for BootWriter {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        uart::boot_write_bytes(s.as_bytes());
        Ok(())
    }
}

const RCC_BASE: usize = 0x4002_1000;
const RCC_APB2ENR: *mut u32 = (RCC_BASE + 0x18) as *mut u32;
const RCC_APB1ENR: *mut u32 = (RCC_BASE + 0x1C) as *mut u32;
const RCC_CSR: *mut u32 = (RCC_BASE + 0x24) as *mut u32;
const AFIO_MAPR: *mut u32 = 0x4001_0004 as *mut u32;
const GPIOA_CRL: *mut u32 = 0x4001_0800 as *mut u32;
const GPIOA_CRH: *mut u32 = 0x4001_0804 as *mut u32;
const GPIOA_ODR: *mut u32 = 0x4001_080C as *mut u32;
const GPIOB_CRH: *mut u32 = 0x4001_0C04 as *mut u32;
const GPIOB_ODR: *mut u32 = 0x4001_0C0C as *mut u32;
const GPIOC_CRH: *mut u32 = 0x4001_1004 as *mut u32;
const GPIOC_BSRR: *mut u32 = 0x4001_1010 as *mut u32;

fn detect_reset_reason() -> kernel::ResetReason {
    let csr = unsafe { RCC_CSR.read_volatile() };

    // STM32F1 RCC_CSR reset flags:
    // PINRSTF[26], PORRSTF[27], SFTRSTF[28], IWDGRSTF[29], WWDGRSTF[30], LPWRRSTF[31]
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
    } else if csr & (1 << 27) != 0 {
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
    const APB2_AFIOEN: u32 = 1 << 0;
    const APB2_IOPAEN: u32 = 1 << 2;
    const APB2_IOPBEN: u32 = 1 << 3;
    const APB2_IOPCEN: u32 = 1 << 4;
    const APB2_TIM1EN: u32 = 1 << 11;
    const APB2_USART1EN: u32 = 1 << 14;
    const APB1_USART3EN: u32 = 1 << 18;

    unsafe {
        let mut apb2 = RCC_APB2ENR.read_volatile();
        apb2 |= APB2_AFIOEN | APB2_IOPAEN | APB2_IOPBEN | APB2_IOPCEN | APB2_TIM1EN | APB2_USART1EN;
        RCC_APB2ENR.write_volatile(apb2);
        let mut apb1 = RCC_APB1ENR.read_volatile();
        apb1 |= APB1_USART3EN;
        RCC_APB1ENR.write_volatile(apb1);

        // USART1 remap = 0 (PA9/PA10)
        let mut mapr = AFIO_MAPR.read_volatile();
        mapr &= !((1 << 2) | (1 << 3) | (0b11 << 4));
        AFIO_MAPR.write_volatile(mapr);

        // PA8  = alternate push-pull 50MHz (TIM1 CH1)
        // PA9  = alternate push-pull 50MHz (USART1_TX)
        // PA10 = input pull-up           (USART1_RX)
        let mut a_crh = GPIOA_CRH.read_volatile();
        a_crh &= !((0x0F << 0) | (0x0F << 4) | (0x0F << 8));
        a_crh |= (0x0B << 0) | (0x0B << 4) | (0x08 << 8);
        GPIOA_CRH.write_volatile(a_crh);
        let mut a_odr = GPIOA_ODR.read_volatile();
        a_odr |= 1 << 10;
        GPIOA_ODR.write_volatile(a_odr);

        // PB10 = alternate push-pull 50MHz (USART3_TX)
        // PB11 = input pull-up           (USART3_RX)
        let mut b_crh = GPIOB_CRH.read_volatile();
        b_crh &= !((0x0F << 8) | (0x0F << 12));
        b_crh |= (0x0B << 8) | (0x08 << 12);
        GPIOB_CRH.write_volatile(b_crh);
        let mut b_odr = GPIOB_ODR.read_volatile();
        b_odr |= 1 << 11;
        GPIOB_ODR.write_volatile(b_odr);

        // PC13 as push-pull output 2MHz; default off (high, active-low LED)
        let mut c_crh = GPIOC_CRH.read_volatile();
        c_crh &= !(0x0F << 20);
        c_crh |= 0x02 << 20;
        GPIOC_CRH.write_volatile(c_crh);
        GPIOC_BSRR.write_volatile(1 << 13);
    }
}

pub mod controls {
    use super::*;

    const GPIOA_CRL: *mut u32 = 0x4001_0800 as *mut u32;
    const GPIOA_ODR: *const u32 = 0x4001_080C as *const u32;
    const GPIOA_BSRR: *mut u32 = 0x4001_0810 as *mut u32;
    const GPIOA_BRR: *mut u32 = 0x4001_0814 as *mut u32;
    const GPIOC_ODR: *const u32 = 0x4001_100C as *const u32;
    const GPIOC_BSRR: *mut u32 = 0x4001_1010 as *mut u32;
    const GPIOC_BRR: *mut u32 = 0x4001_1014 as *mut u32;

    const TIM1_PSC: *mut u32 = 0x4001_2C28 as *mut u32;
    const TIM1_ARR: *mut u32 = 0x4001_2C2C as *mut u32;
    const TIM1_CCMR1: *mut u32 = 0x4001_2C18 as *mut u32;
    const TIM1_CCER: *mut u32 = 0x4001_2C20 as *mut u32;
    const TIM1_BDTR: *mut u32 = 0x4001_2C44 as *mut u32;
    const TIM1_EGR: *mut u32 = 0x4001_2C14 as *mut u32;
    const TIM1_CR1: *mut u32 = 0x4001_2C00 as *mut u32;
    const TIM1_CCR1: *mut u32 = 0x4001_2C34 as *mut u32;

    const LED_PIN: u32 = 13;
    // Some STM32F103RCT6 boards route user LED to PA1 (active-high).
    const LED_ALT_PIN: u32 = 1;
    const PWM_ARR: u32 = 999;
    const PWM_PSC: u32 = 7;

    static LED_READY: AtomicBool = AtomicBool::new(false);
    static PWM_READY: AtomicBool = AtomicBool::new(false);

    pub fn init_hardware() {
        free(|_| unsafe {
            // PA1 optional user LED (active-high on some boards)
            let mut a_crl = GPIOA_CRL.read_volatile();
            a_crl &= !(0x0F << (LED_ALT_PIN * 4));
            a_crl |= 0x02 << (LED_ALT_PIN * 4); // push-pull output 2MHz
            GPIOA_CRL.write_volatile(a_crl);
            GPIOA_BRR.write_volatile(1 << LED_ALT_PIN); // default off

            // TIM1 CH1 PWM mode 1, 1kHz base at 8MHz clock.
            TIM1_PSC.write_volatile(PWM_PSC);
            TIM1_ARR.write_volatile(PWM_ARR);
            TIM1_CCR1.write_volatile(0);
            TIM1_CCMR1.write_volatile((6 << 4) | (1 << 3)); // OC1M=110, OC1PE=1
            TIM1_CCER.write_volatile(1 << 0); // CC1E
            TIM1_BDTR.write_volatile(1 << 15); // MOE
            TIM1_EGR.write_volatile(1); // UG
            TIM1_CR1.write_volatile((1 << 7) | (1 << 0)); // ARPE + CEN

            GPIOC_BSRR.write_volatile(1 << LED_PIN); // active-low LED: off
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
                // active-low LED on PC13
                GPIOC_BRR.write_volatile(1 << LED_PIN);
                // active-high LED on PA1 (board dependent)
                GPIOA_BSRR.write_volatile(1 << LED_ALT_PIN);
            } else {
                GPIOC_BSRR.write_volatile(1 << LED_PIN);
                GPIOA_BRR.write_volatile(1 << LED_ALT_PIN);
            }
        });
        true
    }

    pub fn toggle_led() -> bool {
        if !led_available() {
            return false;
        }

        free(|_| unsafe {
            let a_odr = GPIOA_ODR.read_volatile();
            let odr = GPIOC_ODR.read_volatile();
            if (odr & (1 << LED_PIN)) != 0 {
                GPIOC_BRR.write_volatile(1 << LED_PIN);
            } else {
                GPIOC_BSRR.write_volatile(1 << LED_PIN);
            }
            if (a_odr & (1 << LED_ALT_PIN)) != 0 {
                GPIOA_BRR.write_volatile(1 << LED_ALT_PIN);
            } else {
                GPIOA_BSRR.write_volatile(1 << LED_ALT_PIN);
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
            TIM1_CCR1.write_volatile(duty.min(PWM_ARR));
        });
        true
    }
}

pub mod uart {
    use super::*;
    use crate::platform::uart::UartRole;

    const USART1_BASE: usize = 0x4001_3800;
    const USART3_BASE: usize = 0x4000_4800;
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
    const SR_TXE: u32 = 1 << 7;
    const SR_TC: u32 = 1 << 6;

    const CR1_RE: u32 = 1 << 2;
    const CR1_TE: u32 = 1 << 3;
    const CR1_RXNEIE: u32 = 1 << 5;
    const CR1_UE: u32 = 1 << 13;

    // 8 MHz / 19200 -> BRR = 0x1A1
    const USART1_BRR_19200_AT_8MHZ: u32 = 0x1A1;
    // 8 MHz / 115200 -> BRR = 0x45
    const USART3_BRR_115200_AT_8MHZ: u32 = 0x45;

    pub const APP_RX_BUF_SIZE: usize = 192;
    pub const APP_TX_BUF_SIZE: usize = 768;
    pub const CNC_RX_BUF_SIZE: usize = 64;
    pub const CNC_TX_BUF_SIZE: usize = 160;
    const TX_DRAIN_BURST_BYTES: usize = 64;

    static APP_UART_READY: AtomicBool = AtomicBool::new(false);
    static CNC_UART_READY: AtomicBool = AtomicBool::new(false);
    static APP_RX_RING: SyncRingBuf<APP_RX_BUF_SIZE> = SyncRingBuf::new();
    static APP_TX_RING: SyncRingBuf<APP_TX_BUF_SIZE> = SyncRingBuf::new();
    static APP_RX_EVENT: Event<1> = Event::new();
    static APP_TX_EVENT: Event<1> = Event::new();
    static CNC_RX_RING: SyncRingBuf<CNC_RX_BUF_SIZE> = SyncRingBuf::new();
    static CNC_TX_RING: SyncRingBuf<CNC_TX_BUF_SIZE> = SyncRingBuf::new();
    static CNC_RX_EVENT: Event<1> = Event::new();
    static CNC_TX_EVENT: Event<1> = Event::new();

    static APP_RX_BYTES: AtomicU32 = AtomicU32::new(0);
    static APP_TX_BYTES: AtomicU32 = AtomicU32::new(0);
    static APP_RX_OVERFLOWS: AtomicU32 = AtomicU32::new(0);
    static APP_TX_OVERFLOWS: AtomicU32 = AtomicU32::new(0);
    static APP_RX_ERRORS: AtomicU32 = AtomicU32::new(0);
    static APP_TX_ERRORS: AtomicU32 = AtomicU32::new(0);
    static APP_TX_RECOVERS: AtomicU32 = AtomicU32::new(0);
    static CNC_RX_BYTES: AtomicU32 = AtomicU32::new(0);
    static CNC_TX_BYTES: AtomicU32 = AtomicU32::new(0);
    static CNC_RX_OVERFLOWS: AtomicU32 = AtomicU32::new(0);
    static CNC_TX_OVERFLOWS: AtomicU32 = AtomicU32::new(0);
    static CNC_RX_ERRORS: AtomicU32 = AtomicU32::new(0);
    static CNC_TX_ERRORS: AtomicU32 = AtomicU32::new(0);
    static CNC_TX_RECOVERS: AtomicU32 = AtomicU32::new(0);

    #[derive(Clone, Copy)]
    enum Port {
        App,
        Cnc,
    }

    #[inline]
    fn port_from_role(role: UartRole) -> Option<Port> {
        match role {
            UartRole::AppUart => Some(Port::App),
            UartRole::CncUart => Some(Port::Cnc),
            UartRole::BootConsole => None,
        }
    }

    #[inline]
    fn port_base(port: Port) -> usize {
        match port {
            Port::App => USART1_BASE,
            Port::Cnc => USART3_BASE,
        }
    }

    #[inline]
    fn port_brr(port: Port) -> u32 {
        match port {
            Port::App => USART1_BRR_19200_AT_8MHZ,
            Port::Cnc => USART3_BRR_115200_AT_8MHZ,
        }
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

    fn ready_flag(port: Port) -> &'static AtomicBool {
        match port {
            Port::App => &APP_UART_READY,
            Port::Cnc => &CNC_UART_READY,
        }
    }

    fn app_rx_ring() -> &'static SyncRingBuf<APP_RX_BUF_SIZE> {
        &APP_RX_RING
    }

    fn app_tx_ring() -> &'static SyncRingBuf<APP_TX_BUF_SIZE> {
        &APP_TX_RING
    }

    fn cnc_rx_ring() -> &'static SyncRingBuf<CNC_RX_BUF_SIZE> {
        &CNC_RX_RING
    }

    fn cnc_tx_ring() -> &'static SyncRingBuf<CNC_TX_BUF_SIZE> {
        &CNC_TX_RING
    }

    fn rx_len(port: Port) -> usize {
        match port {
            Port::App => app_rx_ring().len(),
            Port::Cnc => cnc_rx_ring().len(),
        }
    }

    fn tx_len(port: Port) -> usize {
        match port {
            Port::App => app_tx_ring().len(),
            Port::Cnc => cnc_tx_ring().len(),
        }
    }

    fn rx_event(port: Port) -> &'static Event<1> {
        match port {
            Port::App => &APP_RX_EVENT,
            Port::Cnc => &CNC_RX_EVENT,
        }
    }

    fn tx_event(port: Port) -> &'static Event<1> {
        match port {
            Port::App => &APP_TX_EVENT,
            Port::Cnc => &CNC_TX_EVENT,
        }
    }

    fn rx_bytes_counter(port: Port) -> &'static AtomicU32 {
        match port {
            Port::App => &APP_RX_BYTES,
            Port::Cnc => &CNC_RX_BYTES,
        }
    }

    fn tx_bytes_counter(port: Port) -> &'static AtomicU32 {
        match port {
            Port::App => &APP_TX_BYTES,
            Port::Cnc => &CNC_TX_BYTES,
        }
    }

    fn rx_overflow_counter(port: Port) -> &'static AtomicU32 {
        match port {
            Port::App => &APP_RX_OVERFLOWS,
            Port::Cnc => &CNC_RX_OVERFLOWS,
        }
    }

    fn tx_overflow_counter(port: Port) -> &'static AtomicU32 {
        match port {
            Port::App => &APP_TX_OVERFLOWS,
            Port::Cnc => &CNC_TX_OVERFLOWS,
        }
    }

    fn rx_error_counter(port: Port) -> &'static AtomicU32 {
        match port {
            Port::App => &APP_RX_ERRORS,
            Port::Cnc => &CNC_RX_ERRORS,
        }
    }

    fn tx_error_counter(port: Port) -> &'static AtomicU32 {
        match port {
            Port::App => &APP_TX_ERRORS,
            Port::Cnc => &CNC_TX_ERRORS,
        }
    }

    fn tx_recover_counter(port: Port) -> &'static AtomicU32 {
        match port {
            Port::App => &APP_TX_RECOVERS,
            Port::Cnc => &CNC_TX_RECOVERS,
        }
    }

    fn configure_port(port: Port) {
        let base = port_base(port);
        unsafe {
            cr2(base).write_volatile(0);
            cr3(base).write_volatile(0);
            brr(base).write_volatile(port_brr(port));
            cr1(base).write_volatile(CR1_UE | CR1_TE | CR1_RE);
        }
    }

    pub fn init_hardware() {
        configure_port(Port::App);
        configure_port(Port::Cnc);
    }

    pub fn init_app_uart() {
        init_port(Port::App, pac::Interrupt::USART1);
    }

    pub fn init_cnc_uart() {
        init_port(Port::Cnc, pac::Interrupt::USART3);
    }

    fn init_port(port: Port, irq: pac::Interrupt) {
        free(|_| {
            match port {
                Port::App => {
                    app_rx_ring().clear();
                    app_tx_ring().clear();
                }
                Port::Cnc => {
                    cnc_rx_ring().clear();
                    cnc_tx_ring().clear();
                }
            }
            rx_event(port).clear();
            tx_event(port).clear();
        });

        rx_bytes_counter(port).store(0, Ordering::Relaxed);
        tx_bytes_counter(port).store(0, Ordering::Relaxed);
        rx_overflow_counter(port).store(0, Ordering::Relaxed);
        tx_overflow_counter(port).store(0, Ordering::Relaxed);
        rx_error_counter(port).store(0, Ordering::Relaxed);
        tx_error_counter(port).store(0, Ordering::Relaxed);
        tx_recover_counter(port).store(0, Ordering::Relaxed);

        let base = port_base(port);
        unsafe {
            let bits = cr1(base).read_volatile();
            cr1(base).write_volatile(bits | CR1_RXNEIE);
            cortex_m::peripheral::NVIC::unmask(irq);
        }

        ready_flag(port).store(true, Ordering::Release);
    }

    fn recover_port(port: Port) {
        let base = port_base(port);
        free(|_| unsafe {
            let _ = sr(base).read_volatile();
            let _ = dr(base).read_volatile();
            configure_port(port);
        });
        tx_recover_counter(port).fetch_add(1, Ordering::Relaxed);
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
        let base = port_base(Port::App);
        for &byte in bytes {
            if try_write_byte(base, byte) {
                continue;
            }

            tx_error_counter(Port::App).fetch_add(1, Ordering::Relaxed);
            recover_port(Port::App);
            if !try_write_byte(base, byte) {
                tx_error_counter(Port::App).fetch_add(1, Ordering::Relaxed);
                break;
            }
        }
    }

    pub fn is_ready(role: UartRole) -> bool {
        port_from_role(role)
            .map(|port| ready_flag(port).load(Ordering::Acquire))
            .unwrap_or(false)
    }

    pub fn wait_for_rx(role: UartRole, timeout_ms: Option<u32>) -> Result<(), EventError> {
        let Some(port) = port_from_role(role) else {
            return Err(EventError::NoCurrentTask);
        };
        rx_event(port).wait(timeout_ms)
    }

    pub fn clear_rx_event(role: UartRole) {
        if let Some(port) = port_from_role(role) {
            rx_event(port).clear();
        }
    }

    pub fn read_byte(role: UartRole) -> Option<u8> {
        match port_from_role(role)? {
            Port::App => app_rx_ring().pop(),
            Port::Cnc => cnc_rx_ring().pop(),
        }
    }

    pub fn wait_for_tx(role: UartRole, timeout_ms: Option<u32>) -> Result<(), EventError> {
        let Some(port) = port_from_role(role) else {
            return Err(EventError::NoCurrentTask);
        };
        tx_event(port).wait(timeout_ms)
    }

    pub fn clear_tx_event(role: UartRole) {
        if let Some(port) = port_from_role(role) {
            tx_event(port).clear();
        }
    }

    pub fn enqueue_tx_bytes(role: UartRole, bytes: &[u8]) -> usize {
        let Some(port) = port_from_role(role) else {
            return 0;
        };
        let written = match port {
            Port::App => app_tx_ring().push_slice(bytes),
            Port::Cnc => cnc_tx_ring().push_slice(bytes),
        };
        let dropped = bytes.len().saturating_sub(written);
        if dropped > 0 {
            tx_overflow_counter(port).fetch_add(dropped as u32, Ordering::Relaxed);
        }
        if written > 0 {
            let _ = tx_event(port).set();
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
            let count = match port {
                Port::App => app_tx_ring().pop_slice(&mut buf[..chunk]),
                Port::Cnc => cnc_tx_ring().pop_slice(&mut buf[..chunk]),
            };
            if count == 0 {
                break;
            }

            for &byte in &buf[..count] {
                if !try_write_byte(base, byte) {
                    tx_error_counter(port).fetch_add(1, Ordering::Relaxed);
                    recover_port(port);
                    if !try_write_byte(base, byte) {
                        tx_error_counter(port).fetch_add(1, Ordering::Relaxed);
                        break;
                    }
                }
            }
            total += count;
            tx_bytes_counter(port).fetch_add(count as u32, Ordering::Relaxed);
        }

        if tx_len(port) > 0 {
            let _ = tx_event(port).set();
        }

        total
    }

    pub fn stats(role: UartRole) -> UartStats {
        let Some(port) = port_from_role(role) else {
            return UartStats::default();
        };
        UartStats {
            rx_bytes: rx_bytes_counter(port).load(Ordering::Relaxed),
            tx_bytes: tx_bytes_counter(port).load(Ordering::Relaxed),
            rx_overflows: rx_overflow_counter(port).load(Ordering::Relaxed),
            tx_overflows: tx_overflow_counter(port).load(Ordering::Relaxed),
            rx_errors: rx_error_counter(port).load(Ordering::Relaxed),
            tx_errors: tx_error_counter(port).load(Ordering::Relaxed),
            tx_recovers: tx_recover_counter(port).load(Ordering::Relaxed),
            rx_pending: rx_len(port),
            tx_pending: tx_len(port),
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

    fn handle_uart_irq(port: Port) {
        let mut received = false;
        let base = port_base(port);

        loop {
            let status = unsafe { sr(base).read_volatile() };
            let has_error = status & (SR_PE | SR_FE | SR_NE | SR_ORE) != 0;
            if status & SR_RXNE == 0 {
                // Clear sticky error flags even if no pending payload remains.
                if has_error {
                    let _ = unsafe { dr(base).read_volatile() };
                    rx_error_counter(port).fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                break;
            }

            let byte = unsafe { dr(base).read_volatile() as u8 };
            if has_error {
                rx_error_counter(port).fetch_add(1, Ordering::Relaxed);
            }

            let pushed = match port {
                Port::App => app_rx_ring().push_from_isr(byte).is_ok(),
                Port::Cnc => cnc_rx_ring().push_from_isr(byte).is_ok(),
            };
            if pushed {
                rx_bytes_counter(port).fetch_add(1, Ordering::Relaxed);
                received = true;
            } else {
                rx_overflow_counter(port).fetch_add(1, Ordering::Relaxed);
            }
        }

        if received {
            let _ = rx_event(port).set();
        }
    }

    #[interrupt]
    fn USART1() {
        handle_uart_irq(Port::App);
    }

    #[interrupt]
    fn USART3() {
        handle_uart_irq(Port::Cnc);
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
            IWDG_PR.write_volatile(4); // /64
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
        // LSI ~40kHz, prescaler /64 => 625Hz tick (~1.6ms)
        // reload = timeout * 625 / 1000 - 1
        let ticks = timeout_ms.saturating_mul(625).saturating_div(1000);
        ticks.saturating_sub(1).min(0x0FFF)
    }
}
