use crate::ringbuf_core::{ByteSink, RingBuf};
#[path = "../../../src/ipc/rx_stream.rs"]
mod rx_stream;
use rx_stream::{Read, RxStream};
use core::cell::RefCell;
use cortex_m::interrupt::{Mutex, free};
#[cfg(cortexos_case = "normal-abi")]
static DRAIN_CALLS: core::sync::atomic::AtomicU32=core::sync::atomic::AtomicU32::new(0);
#[cfg(cortexos_case = "normal-abi")]
pub fn drain_calls()->u32 {DRAIN_CALLS.load(core::sync::atomic::Ordering::Relaxed)}
#[cfg(cortexos_case="normal-abi")]
static NORMAL_CALLS:Mutex<RefCell<[u32;4]>>=Mutex::new(RefCell::new([0;4]));
#[cfg(cortexos_case="normal-abi")]
pub fn normal_calls()->[u32;4]{free(|cs|*NORMAL_CALLS.borrow(cs).borrow())}
#[derive(Clone, Copy)]
pub enum UartRole {
    BootConsole,
    AppUart,
    CncUart,
}
#[derive(Clone, Copy, Default)]
pub struct UartStats {
    pub rx_bytes: u32,
    pub tx_bytes: u32,
    pub rx_overflows: u32,
    pub tx_overflows: u32,
    pub rx_errors: u32,
    pub tx_errors: u32,
    pub tx_recovers: u32,
    pub rx_pending: usize,
    pub tx_pending: usize,
}
pub fn app_stats()->UartStats {kernel::stats(UartRole::AppUart)}
#[cfg(cortexos_case = "fault-matrix")]
pub fn boot_write_bytes(bytes:&[u8]) {crate::fault_fixture::forbidden_boot_write(bytes)}
#[cfg(cortexos_case = "fault-matrix")]
pub fn fault_write_bytes(bytes:&[u8],remaining:&mut u32)->bool {crate::fault_fixture::write_bytes(bytes,remaining)}
struct Port {
    ready: bool,
    rx: RxStream<256>,
    tx: RingBuf<1024>,
    claimed: bool,
    rx_bytes: u32,
    tx_bytes: u32,
    sum: u32,
    rx_errors: u32,
}
impl Port {
    const fn new() -> Self {
        Self {
            ready: true,
            rx: RxStream::new(),
            tx: RingBuf::new(),
            claimed: false,
            rx_bytes: 0,
            tx_bytes: 0,
            sum: 0,
            rx_errors: 0,
        }
    }
}
static PORTS: Mutex<RefCell<[Port; 2]>> = Mutex::new(RefCell::new([const { Port::new() }; 2]));
fn index(role: UartRole) -> usize {
    match role {
        UartRole::AppUart => 0,
        UartRole::CncUart => 1,
        _ => panic!("boot console is not a service"),
    }
}
pub mod kernel {
    use super::*;
    pub fn supported() -> bool {
        true
    }
    pub fn ready(role: UartRole) -> bool {
        if matches!(role, UartRole::BootConsole) { return false; }
        free(|cs| PORTS.borrow(cs).borrow()[index(role)].ready)
    }
    pub fn claim(role: UartRole) {
        free(|cs| PORTS.borrow(cs).borrow_mut()[index(role)].claimed = true);
    }
    pub fn read(role: UartRole, out: &mut [u8]) -> Result<usize, ()> {
        #[cfg(cortexos_case="normal-abi")]
        free(|cs|NORMAL_CALLS.borrow(cs).borrow_mut()[index(role)]+=1);
        free(|cs| {
            let mut ports = PORTS.borrow(cs).borrow_mut();
            let rx = &mut ports[index(role)].rx;
            if matches!(role, UartRole::CncUart) {
                let mut n = 0;
                for byte in out { let Some(value) = rx.pop_raw() else { break; }; *byte = value; n += 1; }
                return Ok(n);
            }
            match rx.read(out) { Read::Bytes(n) => Ok(n), Read::Gap => Err(()) }
        })
    }
    pub fn write(role: UartRole, bytes: &[u8]) -> bool {
        #[cfg(cortexos_case="normal-abi")]
        free(|cs|NORMAL_CALLS.borrow(cs).borrow_mut()[2+index(role)]+=1);
        let committed = free(|cs| {
            let mut ports = PORTS.borrow(cs).borrow_mut();
            let p = &mut ports[index(role)];
            p.claimed && p.tx.push_exact(bytes).is_ok()
        });
        #[cfg(all(cortexos_case = "protected-startup", not(any(feature = "joint-load",feature="timing-hooks"))))]
        if committed && matches!(role, UartRole::AppUart) {
            crate::output_fairness_fixture::committed(bytes);
        }
        #[cfg(feature="reference-pressure")]
        if committed&&matches!(role,UartRole::AppUart){crate::reference_pressure_fixture::committed(bytes);}
        committed
    }
    pub fn stats(role: UartRole) -> UartStats {
        free(|cs| {
            let ports = PORTS.borrow(cs).borrow();
            let p = &ports[index(role)];
            UartStats {
                rx_bytes: p.rx_bytes,
                tx_bytes: p.tx_bytes,
                rx_pending: p.rx.len(),
                tx_pending: p.tx.len(),
                rx_errors: p.rx_errors,
                ..UartStats::default()
            }
        })
    }
    pub fn drain(_: UartRole, _: usize) -> usize {
        #[cfg(cortexos_case = "normal-abi")]
        DRAIN_CALLS.fetch_add(1,core::sync::atomic::Ordering::Relaxed);
        0
    } // Model TXE stays false until fixed IRQ stimulus.
}
#[cfg(any(cortexos_case = "boot-rollback", cortexos_case = "protected-startup", cortexos_case = "reference-app"))]
pub fn set_ready(role: UartRole, ready: bool) {
    assert!(crate::task::scheduler::current_pid().is_none());
    free(|cs| {
        let mut ports = PORTS.borrow(cs).borrow_mut();
        assert!(!ports[index(role)].claimed);
        ports[index(role)].ready = ready;
    });
}
#[cfg(any(cortexos_case = "boot-rollback", cortexos_case = "protected-startup", cortexos_case = "reference-app"))]
pub fn claimed_mask() -> u32 {
    free(|cs| {
        let ports = PORTS.borrow(cs).borrow();
        ports[0].claimed as u32 | ((ports[1].claimed as u32) << 1)
    })
}
pub(super) fn control() -> Option<u8> {
    free(|cs| PORTS.borrow(cs).borrow_mut()[1].tx.pop())
}
pub(super) fn sender_transmit_cnc()->Option<u8>{
    free(|cs|{
        let mut ports=PORTS.borrow(cs).borrow_mut();let p=&mut ports[1];
        let b=p.tx.pop()?;p.tx_bytes+=1;p.sum+=b as u32;Some(b)
    })
}
pub(super) fn receive(bytes: &[u8]) {
    free(|cs| {
        let mut ports = PORTS.borrow(cs).borrow_mut();
        let p = &mut ports[0];
        for &byte in bytes { assert!(p.rx.push(byte)); }
        p.rx_bytes += bytes.len() as u32;
    });
}
pub(super) fn receive_error() { free(|cs| {
    let mut p=PORTS.borrow(cs).borrow_mut();
    p[0].rx_errors=p[0].rx_errors.wrapping_add(1);
    p[0].rx.mark_gap();
}); }
pub(super) fn receive_control(bytes:&[u8]) {
    free(|cs|{
        let mut ports=PORTS.borrow(cs).borrow_mut();
        for &byte in bytes { assert!(ports[1].rx.push(byte)); }
        ports[1].rx_bytes+=bytes.len() as u32;
    });
}
pub(super) fn transmit() {
    struct Sink {
        sum: u32,
    }
    impl ByteSink for Sink {
        fn try_write(&mut self, b: u8) -> bool {
            #[cfg(cortexos_case="uart-wrap")]
            crate::uart_deadline_fixture::transmitted(b);
            #[cfg(cortexos_case = "uart")]
            crate::uart_rewait_fixture::transmitted(b);
            #[cfg(cortexos_command_worker_fixture)]
            crate::command_worker_fixture::observe_byte(b);
            #[cfg(cortexos_case = "reference-app")]
            crate::reference_fixture::observe_byte(b);
            #[cfg(cortexos_case = "tx-worker")]
            if crate::task::probe::CASE=="tx-worker" {crate::tx_worker_fixture::observe_byte(b);}
            #[cfg(cortexos_case = "sender-worker")]
            if crate::task::probe::CASE=="sender-worker" {crate::sender_worker_fixture::observe_byte(b);}
            self.sum += b as u32;
            true
        }
    }
    free(|cs| {
        let mut ports = PORTS.borrow(cs).borrow_mut();
        let p = &mut ports[0];
        let mut sink = Sink { sum: 0 };
        let n = p.tx.drain_to(&mut sink, 64);
        p.tx_bytes += n as u32;
        p.sum += sink.sum;
    });
}
pub(super) fn checksum() -> u32 {
    free(|cs| PORTS.borrow(cs).borrow()[0].sum)
}
#[cfg(cortexos_case="normal-abi")]
pub(super) fn normal_pop(role:UartRole)->Option<u8>{free(|cs|{
    let mut ports=PORTS.borrow(cs).borrow_mut();let p=&mut ports[index(role)];let byte=p.tx.pop()?;
    p.tx_bytes+=1;p.sum+=byte as u32;Some(byte)
})}
#[cfg(cortexos_case = "uart-multi")]
pub(super) fn multi_transmit_one()->Option<u8> {
    free(|cs| {
        let mut ports=PORTS.borrow(cs).borrow_mut();let p=&mut ports[0];
        let byte=p.tx.pop()?;p.tx_bytes+=1;p.sum+=byte as u32;Some(byte)
    })
}
