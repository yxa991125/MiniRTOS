use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use cortexos_arch_cm::critical::free;
use crate::pac::{Interrupt, interrupt};
use crate::uart_regs;

use cortexos_core::ipc::ringbuf::{SyncRingBuf, SyncRxStream};
use cortexos_core::sync::event::{Event, EventError};
use cortexos_types::uart::{UartRole, UartStats};

use crate::current::{UART_BASE, UART_IRQ};
#[cfg(feature = "f407")]
#[path = "f407_uart.rs"]
mod uart4;
#[cfg(feature = "f407")]
pub use uart4::boot_write_bytes;
#[cfg(feature = "f407")]
pub(crate) use uart4::configure;

const SR_RXNE: u32 = super::rx_errors::RXNE;
const SR_TXE: u32 = 1 << 7;
const SR_TC: u32 = 1 << 6;
const CR1_RXNEIE: u32 = 1 << 5;
#[cfg(feature = "mpu")]
const CR1_TXEIE: u32 = 1 << 7;

pub const RX_BUF_SIZE: usize = 256;
#[cfg(not(feature = "f407"))]
pub const TX_BUF_SIZE: usize = 1024;
#[cfg(feature = "f407")]
pub const TX_BUF_SIZE: usize = 4096;
const TX_DRAIN_BURST_BYTES: usize = 64;

static APP_UART_READY: AtomicBool = AtomicBool::new(false);
#[cfg(feature = "mpu")]
static PROTECTED_PORTS: AtomicU32 = AtomicU32::new(0);
static APP_RX_RING: SyncRxStream<RX_BUF_SIZE> = SyncRxStream::new();
static APP_TX_RING: SyncRingBuf<TX_BUF_SIZE> = SyncRingBuf::new();
static APP_RX_EVENT: Event<1> = Event::new();
static APP_TX_EVENT: Event<1> = Event::new();

static APP_RX_BYTES: AtomicU32 = AtomicU32::new(0);
static APP_TX_BYTES: AtomicU32 = AtomicU32::new(0);
static APP_RX_OVERFLOWS: AtomicU32 = AtomicU32::new(0);
static APP_TX_OVERFLOWS: AtomicU32 = AtomicU32::new(0);
static APP_RX_ERRORS: AtomicU32 = AtomicU32::new(0);
static APP_RX_ERROR_DETAIL: super::rx_errors::RxErrorCounters =
    super::rx_errors::RxErrorCounters::new();

#[derive(Clone, Copy)]
enum Port {
    App,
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
        UartRole::BootConsole => None,
    }
}

#[inline]
fn port_base(port: Port) -> usize {
    match port {
        Port::App => UART_BASE,
    }
}

#[inline]
fn sr(base: usize) -> *const u32 {
    (base + uart_regs::STATUS) as *const u32
}

#[inline]
fn rdr(base: usize) -> *const u32 {
    (base + uart_regs::RX) as *const u32
}

#[inline]
fn tdr(base: usize) -> *mut u32 {
    (base + uart_regs::TX) as *mut u32
}

#[inline]
fn cr1(base: usize) -> *mut u32 {
    (base + uart_regs::CR1) as *mut u32
}

fn ready_flag(port: Port) -> &'static AtomicBool {
    match port {
        Port::App => &APP_UART_READY,
    }
}

fn rx_ring(port: Port) -> &'static SyncRxStream<RX_BUF_SIZE> {
    match port {
        Port::App => &APP_RX_RING,
    }
}

fn tx_ring(port: Port) -> &'static SyncRingBuf<TX_BUF_SIZE> {
    match port {
        Port::App => &APP_TX_RING,
    }
}

fn rx_event(port: Port) -> &'static Event<1> {
    match port {
        Port::App => &APP_RX_EVENT,
    }
}

fn tx_event(port: Port) -> &'static Event<1> {
    match port {
        Port::App => &APP_TX_EVENT,
    }
}

fn rx_bytes_counter(port: Port) -> &'static AtomicU32 {
    match port {
        Port::App => &APP_RX_BYTES,
    }
}

fn tx_bytes_counter(port: Port) -> &'static AtomicU32 {
    match port {
        Port::App => &APP_TX_BYTES,
    }
}

fn rx_overflow_counter(port: Port) -> &'static AtomicU32 {
    match port {
        Port::App => &APP_RX_OVERFLOWS,
    }
}

fn tx_overflow_counter(port: Port) -> &'static AtomicU32 {
    match port {
        Port::App => &APP_TX_OVERFLOWS,
    }
}

fn rx_error_counter(port: Port) -> &'static AtomicU32 {
    match port {
        Port::App => &APP_RX_ERRORS,
    }
}

fn record_rx_error(port: Port, status: u32) {
    // USART v2 clears only the sampled PE/FE/NF/ORE flags by writing ones.
    #[cfg(feature = "f303")]
    unsafe {
        ((port_base(port) + uart_regs::ICR) as *mut u32)
            .write_volatile(status & super::rx_errors::ERROR_MASK);
    }
    rx_error_counter(port).fetch_add(1, Ordering::Relaxed);
    match port {
        Port::App => APP_RX_ERROR_DETAIL.observe(status),
    }
}

pub fn init_app_uart() {
    init_port(Port::App, UART_IRQ);
}

fn init_port(port: Port, irq: Interrupt) {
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
        cortex_m::peripheral::NVIC::unmask(Interrupt::EXTI0);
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
    #[cfg(not(feature = "f407"))]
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

        #[cfg(feature = "f407")]
        uart4::write_bytes(&buf[..count]);
        #[cfg(not(feature = "f407"))]
        for &byte in &buf[..count] {
            unsafe {
                while sr(base).read_volatile() & SR_TXE == 0 {}
                tdr(base).write_volatile(byte as u32);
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
        #[cfg(not(feature = "f407"))]
        tx_errors: 0,
        #[cfg(not(feature = "f407"))]
        tx_recovers: 0,
        #[cfg(feature = "f407")]
        tx_errors: uart4::APP_TX_ERRORS.load(Ordering::Relaxed),
        #[cfg(feature = "f407")]
        tx_recovers: uart4::APP_TX_RECOVERS.load(Ordering::Relaxed),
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

#[cfg(not(feature = "f407"))]
pub fn boot_write_bytes(bytes: &[u8]) {
    unsafe {
        for &byte in bytes {
            while sr(UART_BASE).read_volatile() & SR_TXE == 0 {}
            tdr(UART_BASE).write_volatile(byte as u32);
        }

        while sr(UART_BASE).read_volatile() & SR_TC == 0 {}
    }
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
    match rx_ring(port).read(out) {
        cortexos_types::rx_stream::Read::Bytes(n) => Ok(n),
        cortexos_types::rx_stream::Read::Gap => Err(()),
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
    impl cortexos_core::ipc::ringbuf::ByteSink for RegisterSink {
        fn try_write(&mut self, byte: u8) -> bool {
            unsafe {
                if sr(self.0).read_volatile() & SR_TXE == 0 {
                    return false;
                }
                tdr(self.0).write_volatile(byte as u32);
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
    let base = port_base(port);
    #[cfg(not(feature = "mpu-reference"))]
    let mut received = false;

    for _ in 0..RX_BUF_SIZE.min(64) {
        let status = unsafe { sr(base).read_volatile() };
        let has_error = status & super::rx_errors::ERROR_MASK != 0;
        if status & SR_RXNE == 0 {
            if has_error {
                // Only USART v1 requires SR then DR, even without RXNE.
                #[cfg(not(feature = "f303"))]
                unsafe {
                    rdr(base).read_volatile();
                }
                record_rx_error(port, status);
                rx_ring(port).mark_gap_from_isr();
                continue;
            }
            break;
        }

        let byte = unsafe { rdr(base).read_volatile() as u8 };
        if has_error {
            record_rx_error(port, status);
        }

        // Tag from initialization, including before a protected consumer claims the port.
        if rx_ring(port).push_from_isr(byte, has_error).is_ok() {
            rx_bytes_counter(port).fetch_add(1, Ordering::Relaxed);
            #[cfg(not(feature = "mpu-reference"))]
            {
                received = true;
            }
        } else {
            rx_overflow_counter(port).fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(feature = "mpu")]
    if claimed(port) {
        // The fast IRQ may preempt any kernel critical section. Do not
        // touch TX RefCells, waits, scheduler state or service callbacks.
        unsafe {
            let register = cr1(base);
            register.write_volatile(register.read_volatile() & !CR1_TXEIE);
        }
        cortex_m::peripheral::NVIC::pend(Interrupt::EXTI0);
        return;
    }
    #[cfg(not(feature = "mpu-reference"))]
    if received {
        let _ = rx_event(port).set();
    }
}

#[cfg(feature = "f407")]
#[interrupt]
fn UART4() {
    handle_uart_irq(Port::App);
}

#[cfg(feature = "f303")]
#[interrupt]
fn USART1_EXTI25() {
    handle_uart_irq(Port::App);
}

#[cfg(feature = "f411")]
#[interrupt]
fn USART2() {
    handle_uart_irq(Port::App);
}

#[cfg(feature = "mpu-reference")]
#[inline(always)]
pub fn deferred_irq() {
    // Software-pended only; EXTI line zero is never enabled by this BSP.
    // Priority 0x20 is masked by every kernel critical section.
    if claimed(Port::App) {
        let _ = protected_drain(UartRole::AppUart, TX_DRAIN_BURST_BYTES);
        cortexos_services::protection::uart_irq::<crate::BoardPlatform>(UartRole::AppUart);
    }
}
