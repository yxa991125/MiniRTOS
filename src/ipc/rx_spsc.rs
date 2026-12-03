//! One ISR producer and one kernel-serialized consumer; no shared RefCell.
#![forbid(unsafe_code)]
use core::sync::atomic::{AtomicU16, AtomicUsize, Ordering};
use super::rx_stream::Read;

const GAP: u16 = 0x100;
const DAMAGED: u16 = 0x200;
const SEQUENCE: usize = 0x7fff_ffff;
const MARKER: usize = 0x8000_0000;

pub struct RxSpsc<const N: usize> {
    bytes: [AtomicU16; N],
    head: AtomicUsize,
    tail: AtomicUsize,
    gap: AtomicUsize,
}
impl<const N: usize> RxSpsc<N> {
    pub const fn new() -> Self {
        assert!(N.is_power_of_two() && N <= 0x4000_0000);
        Self { bytes: [const { AtomicU16::new(0) }; N], head: AtomicUsize::new(0),
               tail: AtomicUsize::new(0), gap: AtomicUsize::new(0) }
    }
    /// Boot only, while the owning USART IRQ is disabled.
    pub fn clear(&self) {
        self.head.store(0, Ordering::Relaxed);
        self.tail.store(0, Ordering::Relaxed);
        self.gap.store(0, Ordering::Relaxed);
    }
    pub fn len(&self) -> usize {
        let tail = self.tail.load(Ordering::Acquire);
        (self.head.load(Ordering::Acquire).wrapping_sub(tail) & SEQUENCE).min(N)
    }
    /// Producer only. A pending boundary follows all already published bytes.
    pub fn mark_gap(&self) {
        self.gap.store(self.head.load(Ordering::Relaxed) | MARKER, Ordering::Release);
    }
    pub fn push_sample(&self, byte: u8, damaged: bool) -> bool {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head.wrapping_sub(tail) & SEQUENCE == N { self.mark_gap(); return false; }
        let pending = self.gap.swap(0, Ordering::AcqRel) != 0;
        self.bytes[head & (N - 1)].store(byte as u16 | if pending { GAP } else { 0 }
                                       | if damaged { DAMAGED } else { 0 }, Ordering::Relaxed);
        self.head.store((head + 1) & SEQUENCE, Ordering::Release);
        true
    }
    pub fn pop_raw(&self) -> Option<u8> {
        let tail = self.tail.load(Ordering::Relaxed);
        if tail == self.head.load(Ordering::Acquire) { return None; }
        let value = self.bytes[tail & (N - 1)].load(Ordering::Relaxed) as u8;
        self.tail.store((tail + 1) & SEQUENCE, Ordering::Release);
        Some(value)
    }
    pub fn read(&self, out: &mut [u8]) -> Read {
        let mut count = 0;
        while count < out.len() {
            let tail = self.tail.load(Ordering::Relaxed);
            if tail == self.head.load(Ordering::Acquire) {
                let marker = self.gap.load(Ordering::Acquire);
                if marker == (tail | MARKER) {
                    if count != 0 { break; }
                    // The producer may have attached this marker to a new byte.
                    if self.gap.compare_exchange(marker, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                        return Read::Gap;
                    }
                    continue;
                }
                break;
            }
            let cell = &self.bytes[tail & (N - 1)];
            let value = cell.load(Ordering::Relaxed);
            if value & (GAP | DAMAGED) != 0 {
                if count != 0 { break; }
                if value & DAMAGED != 0 {
                    self.tail.store((tail + 1) & SEQUENCE, Ordering::Release);
                } else {
                    cell.store(value & !GAP, Ordering::Relaxed);
                }
                return Read::Gap;
            }
            out[count] = value as u8;
            count += 1;
            self.tail.store((tail + 1) & SEQUENCE, Ordering::Release);
        }
        Read::Bytes(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prefix_gap_tail_and_damaged_lf_preserve_order_and_canaries() {
        let queue = RxSpsc::<8>::new();
        assert!(queue.push_sample(b'A', false));
        queue.mark_gap();
        assert!(queue.push_sample(b'B', false));
        assert!(queue.push_sample(b'\n', true));
        assert!(queue.push_sample(b'C', false));
        let mut out = [0xcc; 8];
        assert_eq!(queue.read(&mut out), Read::Bytes(1));
        assert_eq!(&out[..2], &[b'A', 0xcc]);
        out.fill(0xcc);
        assert_eq!(queue.read(&mut out), Read::Gap);
        assert_eq!(out, [0xcc; 8]);
        assert_eq!(queue.read(&mut out), Read::Bytes(1));
        assert_eq!(out[0], b'B');
        assert_eq!(queue.read(&mut out), Read::Gap);
        assert_eq!(queue.read(&mut out), Read::Bytes(1));
        assert_eq!(out[0], b'C');
    }
    #[test]
    fn full_queue_keeps_boundary_without_a_later_byte_and_zero_output_consumes_nothing() {
        let queue = RxSpsc::<2>::new();
        assert!(queue.push_sample(1, false));
        assert!(queue.push_sample(2, false));
        assert!(!queue.push_sample(3, false));
        assert_eq!(queue.read(&mut []), Read::Bytes(0));
        let mut out = [0; 4];
        assert_eq!(queue.read(&mut out), Read::Bytes(2));
        assert_eq!(&out[..2], &[1, 2]);
        assert_eq!(queue.read(&mut out), Read::Gap);
        assert_eq!(queue.read(&mut out), Read::Bytes(0));
    }
    #[test]
    fn marker_claimed_before_publication_is_not_repeated_after_a_clean_lf() {
        let queue = RxSpsc::<4>::new();
        queue.mark_gap();
        let mut out = [0; 4];
        assert_eq!(queue.read(&mut out), Read::Gap);
        assert!(queue.push_sample(b'\n', false));
        assert!(queue.push_sample(b'N', false));
        assert_eq!(queue.read(&mut out), Read::Bytes(2));
        assert_eq!(&out[..2], b"\nN");
        assert_eq!(queue.read(&mut out), Read::Bytes(0));
    }
    #[test]
    fn sequence_wrap_preserves_capacity_boundary_and_every_binary_raw_value() {
        let queue = RxSpsc::<8>::new();
        queue.head.store(SEQUENCE - 3, Ordering::Relaxed);
        queue.tail.store(SEQUENCE - 3, Ordering::Relaxed);
        for byte in 0..=255 {
            assert!(queue.push_sample(byte, true));
            assert_eq!(queue.len(), 1);
            assert_eq!(queue.pop_raw(), Some(byte));
        }
        queue.mark_gap();
        assert_eq!(queue.read(&mut [0; 1]), Read::Gap);
        queue.clear();
        assert_eq!(queue.len(), 0);
    }
}
