#[cfg(not(feature = "mpu"))]
use core::fmt::Write;

use cortex_m::interrupt::Mutex;
#[cfg(any(feature = "bench", feature = "mpu-timing", feature = "mpu-bench"))]
use cortex_m::peripheral::{DCB, DWT};
#[cfg(feature = "bench")]
use stm32f4xx_hal::rcc::Rcc;
use stm32f4xx_hal::{
    gpio::{
        Alternate, GpioExt, Output, PushPull,
        gpioa::{PA2, PA3, PA5},
    },
    pac,
    prelude::*,
    rcc::{Config as RccConfig, RccExt},
    serial::{Serial, config::Config as UartConfig},
    timer::PwmExt,
};
#[cfg(not(feature = "mpu-reference"))]
use stm32f4xx_hal::gpio::gpioa::{PA9, PA10};

#[cfg(not(feature = "bench"))]
use stm32f4xx_hal::timer::PwmChannel as HalPwmChannel;

use crate::{
    device::{gpio::GpioOutput, pwm::PwmChannel},
    kernel,
};

#[cfg(feature = "mpu")]
#[path = "f411_interrupt_policy.rs"]
mod interrupt_policy;
#[cfg(feature = "mpu")]
#[path = "f411_boot_banner.rs"]
mod boot_banner;
#[cfg(feature = "mpu-timing")]
#[path = "f411_timing.rs"]
mod timing;
#[cfg(feature = "mpu-lse-reference")]
#[path = "f411_lse.rs"]
mod lse;
#[cfg(feature = "mpu")]
const _: () = {
    assert!(pac::NVIC_PRIO_BITS == interrupt_policy::POLICY.implemented_bits);
    assert!(pac::Interrupt::USART2 as u16 == interrupt_policy::REFERENCE_POLICY.irqs[0].number);
    assert!(pac::Interrupt::EXTI0 as u16 == interrupt_policy::REFERENCE_POLICY.irqs[1].number);
    #[cfg(feature = "mpu-lse-reference")]
    assert!(pac::Interrupt::TIM5 as u16 == interrupt_policy::REFERENCE_POLICY.irqs[2].number);
    #[cfg(feature = "mpu-bench")]
    assert!(pac::Interrupt::TIM2 as u16 == interrupt_policy::REFERENCE_POLICY.irqs[2].number);
    #[cfg(not(feature = "mpu-reference"))]
    {
        assert!(pac::Interrupt::USART1 as u16 == interrupt_policy::POLICY.irqs[0].number);
        assert!(pac::Interrupt::USART2 as u16 == interrupt_policy::POLICY.irqs[1].number);
    }
};

pub struct BoardContext {
    reset_reason: kernel::ResetReason,
    sysclk_hz: u32,
    #[cfg(any(feature = "bench", feature = "mpu-timing", feature = "mpu-bench"))]
    tim2: Option<pac::TIM2>,
    #[cfg(feature = "bench")]
    rcc: Option<Rcc>,
}

#[cfg(feature = "mpu-timing")]
pub(crate) fn timing_checkpoint() { timing::on_tick(); }
#[cfg(feature = "mpu-lse-prepared")]
pub(crate) fn timing_capture_start() { lse::start_capture(); }
#[cfg(feature = "mpu-lse-prepared")]
pub(crate) fn timing_witness_clock_valid() -> bool { timing::witness_clock_valid() }

impl BoardContext {
    pub fn take() -> Option<Self> {
        let dp = pac::Peripherals::take()?;
        #[cfg(feature = "mpu")]
        {
            // Preserve the former reset-value policy explicitly, before either UART is enabled.
            kernel::configure_irqs(pac::NVIC_PRIO_BITS, interrupt_policy::POLICY.irqs)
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
        #[cfg(feature = "mpu-lse-reference")]
        lse::reserve(dp.TIM5);

        let gpioa = dp.GPIOA.split(&mut rcc);
        let tx_pin: PA2<Alternate<7>> = gpioa.pa2.into_alternate::<7>();
        let rx_pin: PA3<Alternate<7>> = gpioa.pa3.into_alternate::<7>();
        #[cfg(not(feature = "mpu-reference"))]
        let cnc_tx_pin: PA9<Alternate<7>> = gpioa.pa9.into_alternate::<7>();
        #[cfg(not(feature = "mpu-reference"))]
        let cnc_rx_pin: PA10<Alternate<7>> = gpioa.pa10.into_alternate::<7>();

        let _serial = Serial::<_, u8>::new(
            dp.USART2,
            (tx_pin, rx_pin),
            UartConfig::default().baudrate(115_200.bps()),
            &mut rcc,
        )
        .unwrap();
        #[cfg(not(any(feature = "bench", feature = "mpu-reference")))]
        let _cnc_serial = Serial::<_, u8>::new(
            dp.USART1,
            (cnc_tx_pin, cnc_rx_pin),
            UartConfig::default().baudrate(115_200.bps()),
            &mut rcc,
        )
        .unwrap();
        #[cfg(not(feature = "bench"))]
        {
            uart::init_app_uart();
            #[cfg(not(feature = "mpu-reference"))]
            uart::init_cnc_uart();
            controls::register_led(gpioa.pa5.into_push_pull_output());
            let (_, (ch1, ..)) = dp.TIM1.pwm_us(100.micros(), &mut rcc);
            let pwm = PwmChannel::new(ch1.with(gpioa.pa8));
            controls::install_pwm(pwm);
            watchdog::register(dp.IWDG);
            #[cfg(not(any(feature = "mpu-timing", feature = "mpu-bench")))]
            let _ = dp.TIM2;
        }

        Some(Self {
            reset_reason,
            sysclk_hz,
            #[cfg(any(feature = "bench", feature = "mpu-timing", feature = "mpu-bench"))]
            tim2: Some(dp.TIM2),
            #[cfg(feature = "bench")]
            rcc: Some(rcc),
        })
    }

    pub fn reset_reason(&self) -> kernel::ResetReason {
        self.reset_reason
    }

    pub fn sysclk_hz(&self) -> u32 {
        self.sysclk_hz
    }

    #[cfg(feature = "mpu-timing")]
    pub fn init_timing(&mut self, dcb: &mut DCB, dwt: &mut DWT) {
        // Prepare before the TIM2 epoch starts, so LSE startup cannot stale it.
        #[cfg(feature = "mpu-lse-prepared")]
        lse::prepare();
        let timer = self.tim2.take().expect("F411 TIM2 already taken");
        timing::initialize(timer, self.sysclk_hz, dcb, dwt)
            .expect("measurement clock startup failed");
    }

    #[cfg(feature = "mpu-bench")]
    pub fn init_mpu_bench(&mut self, dcb: &mut DCB, dwt: &mut DWT) {
        let timer = self.tim2.take().expect("F411 TIM2 already taken");
        crate::protected_bench::init_hardware(timer, self.sysclk_hz, dcb, dwt);
    }

    #[cfg(feature = "mpu")]
    pub fn interrupt_policy(&self) -> &'static kernel::InterruptPolicy {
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
            let banner = boot_banner::render(self.reset_reason.as_str(), boot_banner::Snapshot {
                msp: msp_v, psp: psp_v, vtor, pendsv: pendsv_vec, systick: systick_vec,
                cpu_hz: self.sysclk_hz,
            }).expect("invalid fixed boot reset label");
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

    #[cfg(feature = "bench")]
    pub fn init_bench(&mut self, dcb: &mut DCB, dwt: &mut DWT) {
        let tim2 = self.tim2.take().expect("F411 TIM2 already taken");
        let rcc = self.rcc.as_mut().expect("F411 RCC unavailable");
        crate::bench::init(dcb, dwt, tim2, rcc, self.sysclk_hz);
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

fn detect_reset_reason(rcc: &pac::RCC) -> kernel::ResetReason {
    let csr = rcc.csr().read();

    if csr.wdgrstf().is_reset() {
        kernel::ResetReason::IndependentWatchdog
    } else if csr.wwdgrstf().is_reset() {
        kernel::ResetReason::WindowWatchdog
    } else if csr.sftrstf().is_reset() {
        kernel::ResetReason::Software
    } else if csr.lpwrrstf().is_reset() {
        kernel::ResetReason::LowPower
    } else if csr.padrstf().is_reset() {
        kernel::ResetReason::PinReset
    } else if csr.borrstf().is_reset() && !csr.porrstf().is_reset() {
        kernel::ResetReason::Brownout
    } else if csr.porrstf().is_reset() || csr.borrstf().is_reset() {
        kernel::ResetReason::PowerOn
    } else {
        kernel::ResetReason::Unknown
    }
}

fn clear_reset_flags(rcc: &pac::RCC) {
    rcc.csr().modify(|_, w| w.rmvf().clear());
}

#[cfg(feature = "mpu")]
#[path = "f411_fault_uart.rs"]
pub(crate) mod fault_uart;

pub mod controls {
    use super::*;
    use crate::sync::mutex::IrqMutex;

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

#[path = "f411_rx_errors.rs"]
mod rx_errors;

pub mod uart {
    use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

    use crate::task::critical::free;
    use stm32f4xx_hal::pac::interrupt;

    use crate::ipc::ringbuf::{SyncRingBuf, SyncRxStream};
    use crate::platform::uart::{UartRole, UartStats};
    use crate::sync::event::{Event, EventError};

    const USART1_BASE: usize = 0x4001_1000;
    const USART2_BASE: usize = 0x4000_4400;
    const USART_SR_OFFSET: usize = 0x00;
    const USART_DR_OFFSET: usize = 0x04;
    const USART_CR1_OFFSET: usize = 0x0C;

    const SR_RXNE: u32 = super::rx_errors::RXNE;
    const SR_TXE: u32 = 1 << 7;
    const SR_TC: u32 = 1 << 6;
    const CR1_RXNEIE: u32 = 1 << 5;
    const CR1_TXEIE: u32 = 1 << 7;

    pub const RX_BUF_SIZE: usize = 256;
    pub const TX_BUF_SIZE: usize = 1024;
    const TX_DRAIN_BURST_BYTES: usize = 64;

    static APP_UART_READY: AtomicBool = AtomicBool::new(false);
    static CNC_UART_READY: AtomicBool = AtomicBool::new(false);
    #[cfg(feature = "mpu")]
    static PROTECTED_PORTS: AtomicU32 = AtomicU32::new(0);
    static APP_RX_RING: SyncRxStream<RX_BUF_SIZE> = SyncRxStream::new();
    static APP_TX_RING: SyncRingBuf<TX_BUF_SIZE> = SyncRingBuf::new();
    static APP_RX_EVENT: Event<1> = Event::new();
    static APP_TX_EVENT: Event<1> = Event::new();
    static CNC_RX_RING: SyncRxStream<RX_BUF_SIZE> = SyncRxStream::new();
    static CNC_TX_RING: SyncRingBuf<TX_BUF_SIZE> = SyncRingBuf::new();
    static CNC_RX_EVENT: Event<1> = Event::new();
    static CNC_TX_EVENT: Event<1> = Event::new();

    static APP_RX_BYTES: AtomicU32 = AtomicU32::new(0);
    static APP_TX_BYTES: AtomicU32 = AtomicU32::new(0);
    static APP_RX_OVERFLOWS: AtomicU32 = AtomicU32::new(0);
    static APP_TX_OVERFLOWS: AtomicU32 = AtomicU32::new(0);
    static APP_RX_ERRORS: AtomicU32 = AtomicU32::new(0);
    static APP_RX_ERROR_DETAIL: super::rx_errors::RxErrorCounters = super::rx_errors::RxErrorCounters::new();
    static CNC_RX_BYTES: AtomicU32 = AtomicU32::new(0);
    static CNC_TX_BYTES: AtomicU32 = AtomicU32::new(0);
    static CNC_RX_OVERFLOWS: AtomicU32 = AtomicU32::new(0);
    static CNC_TX_OVERFLOWS: AtomicU32 = AtomicU32::new(0);
    static CNC_RX_ERRORS: AtomicU32 = AtomicU32::new(0);
    static CNC_RX_ERROR_DETAIL: super::rx_errors::RxErrorCounters = super::rx_errors::RxErrorCounters::new();

    #[derive(Clone, Copy)]
    enum Port {
        App,
        Cnc,
    }

    fn claimed(port: Port) -> bool {
        #[cfg(feature = "mpu")]
        {
            return PROTECTED_PORTS.load(Ordering::Acquire) & (1 << port as u8) != 0;
        }
        #[cfg(not(feature = "mpu"))]
        {
            let _ = port;
            false
        }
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
            Port::App => USART2_BASE,
            Port::Cnc => USART1_BASE,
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
    fn cr1(base: usize) -> *mut u32 {
        (base + USART_CR1_OFFSET) as *mut u32
    }

    fn ready_flag(port: Port) -> &'static AtomicBool {
        match port {
            Port::App => &APP_UART_READY,
            Port::Cnc => &CNC_UART_READY,
        }
    }

    fn rx_ring(port: Port) -> &'static SyncRxStream<RX_BUF_SIZE> {
        match port {
            Port::App => &APP_RX_RING,
            Port::Cnc => &CNC_RX_RING,
        }
    }

    fn tx_ring(port: Port) -> &'static SyncRingBuf<TX_BUF_SIZE> {
        match port {
            Port::App => &APP_TX_RING,
            Port::Cnc => &CNC_TX_RING,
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

    fn record_rx_error(port: Port, status: u32) {
        rx_error_counter(port).fetch_add(1, Ordering::Relaxed);
        match port {
            Port::App => APP_RX_ERROR_DETAIL.observe(status),
            Port::Cnc => CNC_RX_ERROR_DETAIL.observe(status),
        }
    }

    pub fn init_app_uart() {
        init_port(Port::App, stm32f4xx_hal::pac::Interrupt::USART2);
    }

    pub fn init_cnc_uart() {
        init_port(Port::Cnc, stm32f4xx_hal::pac::Interrupt::USART1);
    }

    fn init_port(port: Port, irq: stm32f4xx_hal::pac::Interrupt) {
        free(|_| {
            rx_ring(port).clear();
            tx_ring(port).clear();
            rx_event(port).clear();
            tx_event(port).clear();
        });

        rx_bytes_counter(port).store(0, Ordering::Relaxed);
        tx_bytes_counter(port).store(0, Ordering::Relaxed);
        rx_overflow_counter(port).store(0, Ordering::Relaxed);
        tx_overflow_counter(port).store(0, Ordering::Relaxed);
        rx_error_counter(port).store(0, Ordering::Relaxed);

        let base = port_base(port);
        unsafe {
            let bits = cr1(base).read_volatile();
            cr1(base).write_volatile(bits | CR1_RXNEIE);
            cortex_m::peripheral::NVIC::unmask(irq);
            #[cfg(feature = "mpu-reference")]
            cortex_m::peripheral::NVIC::unmask(stm32f4xx_hal::pac::Interrupt::EXTI0);
        }

        ready_flag(port).store(true, Ordering::Release);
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
        if claimed(port) {
            return Err(EventError::NoCurrentTask);
        }
        rx_event(port).wait(timeout_ms)
    }

    pub fn clear_rx_event(role: UartRole) {
        if let Some(port) = port_from_role(role) {
            if claimed(port) {
                return;
            }
            rx_event(port).clear();
        }
    }

    pub fn read_byte(role: UartRole) -> Option<u8> {
        let port = port_from_role(role)?;
        if claimed(port) {
            return None;
        }
        rx_ring(port).pop()
    }

    pub fn wait_for_tx(role: UartRole, timeout_ms: Option<u32>) -> Result<(), EventError> {
        let Some(port) = port_from_role(role) else {
            return Err(EventError::NoCurrentTask);
        };
        if claimed(port) {
            return Err(EventError::NoCurrentTask);
        }
        tx_event(port).wait(timeout_ms)
    }

    pub fn clear_tx_event(role: UartRole) {
        if let Some(port) = port_from_role(role) {
            if claimed(port) {
                return;
            }
            tx_event(port).clear();
        }
    }

    pub fn enqueue_tx_bytes(role: UartRole, bytes: &[u8]) -> usize {
        let Some(port) = port_from_role(role) else {
            return 0;
        };
        if claimed(port) {
            return 0;
        }
        let written = tx_ring(port).push_slice(bytes);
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
        if claimed(port) {
            return 0;
        }
        let mut buf = [0u8; 32];
        let mut total = 0usize;
        let base = port_base(port);

        loop {
            if total >= TX_DRAIN_BURST_BYTES {
                break;
            }

            let remaining = TX_DRAIN_BURST_BYTES - total;
            let chunk = remaining.min(buf.len());
            let count = tx_ring(port).pop_slice(&mut buf[..chunk]);
            if count == 0 {
                break;
            }

            for &byte in &buf[..count] {
                unsafe {
                    while sr(base).read_volatile() & SR_TXE == 0 {}
                    dr(base).write_volatile(byte as u32);
                }
            }
            total += count;
            tx_bytes_counter(port).fetch_add(count as u32, Ordering::Relaxed);
        }

        if tx_ring(port).len() > 0 {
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
            tx_errors: 0,
            tx_recovers: 0,
            rx_pending: rx_ring(port).len(),
            tx_pending: tx_ring(port).len(),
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

    pub fn boot_write_bytes(bytes: &[u8]) {
        unsafe {
            for &byte in bytes {
                while sr(USART2_BASE).read_volatile() & SR_TXE == 0 {}
                dr(USART2_BASE).write_volatile(byte as u32);
            }

            while sr(USART2_BASE).read_volatile() & SR_TC == 0 {}
        }
    }

    #[cfg(feature = "mpu")]
    pub(crate) fn fault_write_bytes(bytes: &[u8], remaining: &mut u32) -> bool {
        super::fault_uart::write(bytes, remaining)
    }

    #[cfg(feature = "mpu")]
    pub fn protected_claim(role: UartRole) {
        let port = port_from_role(role).expect("preflighted UART role");
        free(|_| {
            PROTECTED_PORTS.fetch_or(1 << port as u8, Ordering::Release);
            protected_kick(role);
        });
    }

    #[cfg(feature = "mpu")]
    pub fn protected_read(role: UartRole, out: &mut [u8]) -> Result<usize, ()> {
        let Some(port) = port_from_role(role) else {
            return Ok(0);
        };
        // The CNC compatibility endpoint retains its original raw-byte contract.
        if matches!(role, UartRole::CncUart) {
            return Ok(rx_ring(port).pop_slice(out));
        }
        match rx_ring(port).read(out) {
            crate::ipc::rx_stream::Read::Bytes(n) => Ok(n),
            crate::ipc::rx_stream::Read::Gap => Err(()),
        }
    }

    #[cfg(feature = "mpu")]
    pub fn protected_write(role: UartRole, bytes: &[u8]) -> bool {
        let Some(port) = port_from_role(role) else {
            return false;
        };
        free(|_| {
            if tx_ring(port).push_exact(bytes).is_err() {
                return false;
            }
            protected_kick(role);
            true
        })
    }

    #[cfg(feature = "mpu")]
    fn protected_kick(role: UartRole) {
        let port = port_from_role(role).unwrap();
        if !tx_ring(port).is_empty() {
            unsafe {
                let register = cr1(port_base(port));
                register.write_volatile(register.read_volatile() | CR1_TXEIE);
            }
        }
    }

    #[cfg(feature = "mpu")]
    pub fn protected_drain(role: UartRole, budget: usize) -> usize {
        struct RegisterSink(usize);
        impl crate::ipc::ringbuf::ByteSink for RegisterSink {
            fn try_write(&mut self, byte: u8) -> bool {
                unsafe {
                    if sr(self.0).read_volatile() & SR_TXE == 0 {
                        return false;
                    }
                    dr(self.0).write_volatile(byte as u32);
                }
                true
            }
        }
        let Some(port) = port_from_role(role) else {
            return 0;
        };
        free(|_| {
            let count = tx_ring(port).drain_to(
                &mut RegisterSink(port_base(port)),
                budget.min(TX_DRAIN_BURST_BYTES),
            );
            tx_bytes_counter(port).fetch_add(count as u32, Ordering::Relaxed);
            if tx_ring(port).is_empty() {
                unsafe {
                    let register = cr1(port_base(port));
                    register.write_volatile(register.read_volatile() & !CR1_TXEIE);
                }
            } else {
                protected_kick(role);
            }
            count
        })
    }

    fn handle_uart_irq(port: Port) {
        #[cfg(feature = "mpu-rx-latency")]
        let start = if matches!(port, Port::App) { cortexos_timing_runtime::rx_latency::start() } else { 0 };
        #[cfg(feature = "mpu-rx-latency")]
        let mut overrun = false;
        let base = port_base(port);
        let mut received = false;

        for _ in 0..RX_BUF_SIZE.min(64) {
            let status = unsafe { sr(base).read_volatile() };
            let has_error = status & super::rx_errors::ERROR_MASK != 0;
            #[cfg(feature = "mpu-rx-latency")]
            { overrun |= status & (1 << 3) != 0; }
            if status & SR_RXNE == 0 {
                if has_error {
                    let _ = unsafe { dr(base).read_volatile() };
                    record_rx_error(port, status);
                    rx_ring(port).mark_gap_from_isr();
                    continue;
                }
                break;
            }

            let byte = unsafe { dr(base).read_volatile() as u8 };
            if has_error {
                record_rx_error(port, status);
            }

            // Tag from initialization, including before a protected consumer claims the port.
            if rx_ring(port).push_from_isr(byte, has_error).is_ok() {
                rx_bytes_counter(port).fetch_add(1, Ordering::Relaxed);
                received = true;
            } else {
                rx_overflow_counter(port).fetch_add(1, Ordering::Relaxed);
            }
        }

        #[cfg(feature = "mpu-rx-latency")]
        let tail = {
            cortexos_timing_runtime::rx_latency::finish(1, 0, start);
            if start != 0 { cortexos_timing_runtime::rx_latency::start() } else { 0 }
        };
        #[cfg(feature = "mpu")]
        if claimed(port) {
            #[cfg(feature = "mpu-reference")]
            {
                // The fast IRQ may preempt any kernel critical section. Do not
                // touch TX RefCells, waits, scheduler state or service callbacks.
                unsafe {
                    let register = cr1(base);
                    register.write_volatile(register.read_volatile() & !CR1_TXEIE);
                }
                cortex_m::peripheral::NVIC::pend(stm32f4xx_hal::pac::Interrupt::EXTI0);
                #[cfg(feature = "mpu-rx-latency")]
                {
                    cortexos_timing_runtime::rx_latency::finish(2, 0, tail);
                    if overrun && start != 0 { cortexos_timing_runtime::rx_latency::freeze(); }
                }
                return;
            }
            #[cfg(not(feature = "mpu-reference"))]
            {
            let role = match port {
                Port::App => UartRole::AppUart,
                Port::Cnc => UartRole::CncUart,
            };
            let enabled = unsafe { cr1(base).read_volatile() & CR1_TXEIE != 0 };
            if enabled {
                let _ = protected_drain(role, TX_DRAIN_BURST_BYTES);
            }
            crate::kernel::uart_irq(role);
            #[cfg(feature = "mpu-rx-latency")]
            {
                cortexos_timing_runtime::rx_latency::finish(2, 0, tail);
                if overrun && start != 0 { cortexos_timing_runtime::rx_latency::freeze(); }
            }
            return;
            }
        }
        #[cfg(not(feature = "mpu-reference"))]
        if received {
            let _ = rx_event(port).set();
        }
        #[cfg(feature = "mpu-rx-latency")]
        {
            cortexos_timing_runtime::rx_latency::finish(2, 0, tail);
            if overrun && start != 0 { cortexos_timing_runtime::rx_latency::freeze(); }
        }
    }

    #[interrupt]
    fn USART1() {
        handle_uart_irq(Port::Cnc);
    }

    #[interrupt]
    fn USART2() {
        handle_uart_irq(Port::App);
    }

    #[cfg(feature = "mpu-reference")] #[cfg(not(context_native_irq))]
    #[interrupt]
    fn EXTI0() {
        // Software-pended only; EXTI line zero is never enabled by this BSP.
        // Priority 0x20 is masked by every kernel critical section.
        if claimed(Port::App) {
            let _ = protected_drain(UartRole::AppUart, TX_DRAIN_BURST_BYTES);
            crate::kernel::uart_irq(UartRole::AppUart);
        }
    }
}

pub mod watchdog {
    use super::*;

    use core::cell::RefCell;
    use crate::task::critical::free;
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
            WATCHDOG.borrow(cs).try_borrow()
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
