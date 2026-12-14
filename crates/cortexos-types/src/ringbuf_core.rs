#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingBufError {
    Full,
}

/// Trusted, nonblocking sink. False means the byte was not accepted.
pub trait ByteSink {
    fn try_write(&mut self, byte: u8) -> bool;
}

/// Fixed-size ring buffer for bytes.
pub struct RingBuf<const N: usize> {
    buf: [u8; N],
    head: usize,
    tail: usize,
    full: bool,
}

impl<const N: usize> RingBuf<N> {
    pub const fn new() -> Self {
        Self {
            buf: [0; N],
            head: 0,
            tail: 0,
            full: false,
        }
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        N
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        !self.full && self.head == self.tail
    }

    #[inline]
    pub fn is_full(&self) -> bool {
        self.full
    }

    #[inline]
    pub fn len(&self) -> usize {
        if self.full {
            N
        } else if self.head >= self.tail {
            self.head - self.tail
        } else {
            N - (self.tail - self.head)
        }
    }

    #[inline]
    pub fn clear(&mut self) {
        self.head = 0;
        self.tail = 0;
        self.full = false;
    }

    pub fn push(&mut self, byte: u8) -> Result<(), RingBufError> {
        if self.full {
            return Err(RingBufError::Full);
        }

        self.buf[self.head] = byte;
        self.head = (self.head + 1) % N;
        if self.head == self.tail {
            self.full = true;
        }
        Ok(())
    }

    pub fn pop(&mut self) -> Option<u8> {
        if self.is_empty() {
            return None;
        }

        let byte = self.buf[self.tail];
        self.tail = (self.tail + 1) % N;
        self.full = false;
        Some(byte)
    }

    /// Push as many bytes as possible, return count pushed.
    pub fn push_slice(&mut self, data: &[u8]) -> usize {
        let count = data.len().min(N - self.len());
        if count == 0 {
            return 0;
        }
        // A ring write spans at most the tail of storage and its beginning.
        let to_end = N - self.head;
        let first = count.min(to_end);
        self.buf[self.head..self.head + first].copy_from_slice(&data[..first]);
        self.buf[..count - first].copy_from_slice(&data[first..count]);
        self.head = if count < to_end { self.head + count } else { count - to_end };
        self.full = self.head == self.tail;
        count
    }

    pub fn push_exact(&mut self, data: &[u8]) -> Result<(), RingBufError> {
        if data.len() > N - self.len() {
            return Err(RingBufError::Full);
        }
        let count = self.push_slice(data);
        debug_assert_eq!(count, data.len());
        Ok(())
    }

    pub fn drain_to(&mut self, sink: &mut impl ByteSink, budget: usize) -> usize {
        let mut sent = 0;
        while sent < budget.min(N) && !self.is_empty() {
            if !sink.try_write(self.buf[self.tail]) {
                break;
            }
            let _ = self.pop();
            sent += 1;
        }
        sent
    }

    /// Pop into `out`, return count popped.
    pub fn pop_slice(&mut self, out: &mut [u8]) -> usize {
        let mut popped = 0;
        for slot in out {
            if let Some(b) = self.pop() {
                *slot = b;
                popped += 1;
            } else {
                break;
            }
        }
        popped
    }
}
