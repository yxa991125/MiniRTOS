//! C63A UART4 setup and bounded polling recovery for trusted writers.
use super::*;

pub(super) static APP_TX_ERRORS: AtomicU32 = AtomicU32::new(0);
pub(super) static APP_TX_RECOVERS: AtomicU32 = AtomicU32::new(0);
static BRR: AtomicU32 = AtomicU32::new(0);

pub(crate) fn configure(pclk1: u32) {
    // OVER8=0: BRR encodes the nearest integer of PCLK1 / baud.
    BRR.store((pclk1 + 57_600) / 115_200, Ordering::Relaxed);
    configure_port();
}

fn configure_port() {
    const UE_TE_RE: u32 = (1 << 13) | (1 << 3) | (1 << 2);
    unsafe {
        cr1(UART_BASE).write_volatile(0);
        ((UART_BASE + 0x10) as *mut u32).write_volatile(0);
        ((UART_BASE + 0x14) as *mut u32).write_volatile(0);
        ((UART_BASE + 8) as *mut u32).write_volatile(BRR.load(Ordering::Relaxed));
        cr1(UART_BASE).write_volatile(UE_TE_RE);
    }
}

fn recover_port() {
    free(|_| unsafe {
        let _ = sr(UART_BASE).read_volatile();
        let _ = dr(UART_BASE).read_volatile();
        configure_port();
        let bits = cr1(UART_BASE).read_volatile();
        cr1(UART_BASE).write_volatile(bits | CR1_RXNEIE);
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

pub(super) fn write_bytes(bytes: &[u8]) {
    for &byte in bytes {
        if try_write_byte(UART_BASE, byte) {
            continue;
        }

        APP_TX_ERRORS.fetch_add(1, Ordering::Relaxed);
        recover_port();
        if !try_write_byte(UART_BASE, byte) {
            APP_TX_ERRORS.fetch_add(1, Ordering::Relaxed);
            break;
        }
    }
}

pub fn boot_write_bytes(bytes: &[u8]) {
    write_bytes(bytes);
    unsafe {
        let mut guard = 200_000u32;
        while sr(UART_BASE).read_volatile() & SR_TC == 0 && guard > 0 {
            guard = guard.saturating_sub(1);
        }
    }
}
