use core::cell::RefCell;

use cortex_m::interrupt::{CriticalSection, Mutex};
use crate::task::critical::free;

pub use crate::ipc::ringbuf_core::{ByteSink, RingBuf, RingBufError};

#[cfg(not(feature = "mpu-reference"))]
pub struct SyncRxStream<const N: usize> {
    inner: Mutex<RefCell<crate::ipc::rx_stream::RxStream<N>>>,
}

#[cfg(not(feature = "mpu-reference"))]
impl<const N: usize> SyncRxStream<N> {
    pub const fn new() -> Self {
        Self { inner: Mutex::new(RefCell::new(crate::ipc::rx_stream::RxStream::new())) }
    }
    pub fn clear(&self) {
        free(|cs| self.inner.borrow(cs).borrow_mut().clear());
    }
    pub fn len(&self) -> usize {
        free(|cs| self.inner.borrow(cs).borrow().len())
    }
    pub fn mark_gap_from_isr(&self) {
        let cs = unsafe { CriticalSection::new() };
        self.inner.borrow(&cs).borrow_mut().mark_gap();
    }
    pub fn push_from_isr(&self, byte: u8, damaged: bool) -> Result<(), RingBufError> {
        let cs = unsafe { CriticalSection::new() };
        self.inner.borrow(&cs).borrow_mut().push_sample(byte, damaged).then_some(()).ok_or(RingBufError::Full)
    }
    pub fn pop(&self) -> Option<u8> {
        free(|cs| self.inner.borrow(cs).borrow_mut().pop_raw())
    }
    pub fn pop_slice(&self, out: &mut [u8]) -> usize {
        free(|cs| {
            let mut stream = self.inner.borrow(cs).borrow_mut();
            let mut n = 0;
            for byte in out {
                let Some(value) = stream.pop_raw() else { break; };
                *byte = value;
                n += 1;
            }
            n
        })
    }
    pub fn read(&self, out: &mut [u8]) -> crate::ipc::rx_stream::Read {
        free(|cs| self.inner.borrow(cs).borrow_mut().read(out))
    }
}

#[cfg(feature = "mpu-reference")]
pub struct SyncRxStream<const N: usize> { inner: crate::ipc::rx_spsc::RxSpsc<N> }
#[cfg(feature = "mpu-reference")]
impl<const N: usize> SyncRxStream<N> {
    pub const fn new() -> Self { Self { inner: crate::ipc::rx_spsc::RxSpsc::new() } }
    pub fn clear(&self) { self.inner.clear(); }
    pub fn len(&self) -> usize { self.inner.len() }
    pub fn mark_gap_from_isr(&self) { self.inner.mark_gap(); }
    pub fn push_from_isr(&self, byte: u8, damaged: bool) -> Result<(), RingBufError> {
        self.inner.push_sample(byte, damaged).then_some(()).ok_or(RingBufError::Full)
    }
    pub fn pop(&self) -> Option<u8> { free(|_| self.inner.pop_raw()) }
    pub fn pop_slice(&self, out: &mut [u8]) -> usize {
        free(|_| {
            let mut count = 0;
            for byte in out {
                let Some(value) = self.inner.pop_raw() else { break; };
                *byte = value;
                count += 1;
            }
            count
        })
    }
    pub fn read(&self, out: &mut [u8]) -> crate::ipc::rx_stream::Read { free(|_| self.inner.read(out)) }
}

/// Kernel-aware IRQ wrapper for `RingBuf`; never used by the fast capture ISR.
pub struct SyncRingBuf<const N: usize> {
    inner: Mutex<RefCell<RingBuf<N>>>,
}

impl<const N: usize> SyncRingBuf<N> {
    pub const fn new() -> Self {
        Self {
            inner: Mutex::new(RefCell::new(RingBuf::new())),
        }
    }

    pub fn push(&self, byte: u8) -> Result<(), RingBufError> {
        free(|cs| self.inner.borrow(cs).borrow_mut().push(byte))
    }

    pub fn push_from_isr(&self, byte: u8) -> Result<(), RingBufError> {
        let cs: &CriticalSection = unsafe { &CriticalSection::new() };
        self.inner.borrow(cs).borrow_mut().push(byte)
    }

    pub fn pop(&self) -> Option<u8> {
        free(|cs| self.inner.borrow(cs).borrow_mut().pop())
    }

    pub fn pop_from_isr(&self) -> Option<u8> {
        let cs: &CriticalSection = unsafe { &CriticalSection::new() };
        self.inner.borrow(cs).borrow_mut().pop()
    }

    pub fn push_slice(&self, data: &[u8]) -> usize {
        free(|cs| self.inner.borrow(cs).borrow_mut().push_slice(data))
    }

    pub fn push_exact(&self, data: &[u8]) -> Result<(), RingBufError> {
        free(|cs| self.inner.borrow(cs).borrow_mut().push_exact(data))
    }

    pub fn drain_to(&self, sink: &mut impl ByteSink, budget: usize) -> usize {
        free(|cs| self.inner.borrow(cs).borrow_mut().drain_to(sink, budget))
    }

    pub fn pop_slice(&self, out: &mut [u8]) -> usize {
        free(|cs| self.inner.borrow(cs).borrow_mut().pop_slice(out))
    }

    pub fn len(&self) -> usize {
        free(|cs| self.inner.borrow(cs).borrow().len())
    }

    pub fn is_empty(&self) -> bool {
        free(|cs| self.inner.borrow(cs).borrow().is_empty())
    }

    pub fn is_full(&self) -> bool {
        free(|cs| self.inner.borrow(cs).borrow().is_full())
    }

    pub fn clear(&self) {
        free(|cs| self.inner.borrow(cs).borrow_mut().clear())
    }
}
