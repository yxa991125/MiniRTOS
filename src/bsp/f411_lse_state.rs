//! Bounded TIM5/LSE accounting, independent of registers and IRQ publication.
#![forbid(unsafe_code)]
use core::sync::atomic::{AtomicU32, Ordering};

pub const CAPTURES_PER_WINDOW: u32 = 129;
pub const PERIODS_PER_CAPTURE: u32 = 8;
pub const REFERENCE_PERIODS: u32 = (CAPTURES_PER_WINDOW - 1) * PERIODS_PER_CAPTURE;
pub const WINDOW_LIMIT_TICKS: u32 = 8_400_000;
const CC4IF: u32 = 1 << 4;
const ALLOWED_STATUS: u32 = CC4IF | 1;
pub const UNSTARTED: u32 = 0;
pub const ACTIVE: u32 = 1;
pub const FROZEN: u32 = 2;
pub const CLOSING: u32 = 3;
pub const FINALIZED: u32 = 4;
pub const FAILED: u32 = 1 << 31;

pub fn irq_admitted(publication: u32, phase: u32, exception: u32) -> bool {
    exception == 66 && ((publication == UNSTARTED && matches!(phase, 0 | 2))
        || (publication == ACTIVE && phase <= 4) || (publication == CLOSING && phase == 4))
}

pub fn arm_admitted(publication: u32, phase: u32, exception: u32) -> bool {
    exception == 0 && phase == 0 && publication == UNSTARTED
}

pub fn closing_admitted(publication: u32, phase: u32, exception: u32) -> bool {
    exception == 15 && phase == 4 && publication == ACTIVE
}

pub fn begin_closing(publication: &AtomicU32) -> bool {
    publication.compare_exchange(ACTIVE, CLOSING, Ordering::AcqRel, Ordering::Acquire).is_ok()
}

pub fn publish_finalized(publication: &AtomicU32) -> bool {
    publication.compare_exchange(CLOSING, FINALIZED, Ordering::AcqRel, Ordering::Acquire).is_ok()
}

pub fn finish_admitted(publication: u32, phase: u32, exception: u32) -> bool {
    exception == 15 && phase == 4 && publication == FINALIZED
}

pub fn publish_frozen(publication: &AtomicU32) -> bool {
    publication.compare_exchange(FINALIZED, FROZEN, Ordering::AcqRel, Ordering::Acquire).is_ok()
}

pub fn mark_failed(publication: &AtomicU32, code: u32) {
    let previous = publication.load(Ordering::Acquire);
    if previous & FAILED == 0 {
        // A preempting fault wins; never overwrite it using the stale read.
        let _ = publication.compare_exchange(previous, FAILED | code, Ordering::AcqRel, Ordering::Acquire);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Error {
    MissingCapture = 1,
    StatusBefore = 2,
    StatusAfter = 3,
    CounterStopped = 4,
    IntervalTooLong = 5,
    WindowTooLong = 6,
    CounterSaturated = 7,
    Stopped = 8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Snapshot {
    pub captures: u32,
    pub windows: u32,
    pub first: u32,
    pub last: u32,
    pub in_window: u32,
    pub minimum_window_ticks: u32,
    pub maximum_window_ticks: u32,
    pub minimum_interval_ticks: u32,
    pub maximum_interval_ticks: u32,
    pub total_ticks_lo: u32,
    pub total_ticks_hi: u32,
    pub error: u32,
    pub rejected_before: u32,
    pub rejected_after: u32,
}

impl Snapshot {
    pub fn total_ticks(&self) -> u64 {
        u64::from(self.total_ticks_lo) | (u64::from(self.total_ticks_hi) << 32)
    }
}

#[repr(transparent)]
pub struct Capture {
    state: Snapshot,
}

impl Capture {
    pub const fn new() -> Self {
        Self { state: Snapshot {
            captures: 0, windows: 0, first: 0, last: 0, in_window: 0,
            minimum_window_ticks: 0, maximum_window_ticks: 0,
            minimum_interval_ticks: 0, maximum_interval_ticks: 0,
            total_ticks_lo: 0, total_ticks_hi: 0, error: 0,
            rejected_before: 0, rejected_after: 0,
        } }
    }

    pub fn snapshot(&self) -> Snapshot { self.state }

    // The IRQ adapter must call this before reading CCR4, which acknowledges it.
    pub fn check_before(&mut self, status: u32) -> Result<(), Error> {
        if self.state.error != 0 { return Err(Error::Stopped); }
        let error = if status & !ALLOWED_STATUS != 0 { Some(Error::StatusBefore) }
            else if status & CC4IF == 0 { Some(Error::MissingCapture) }
            else { None };
        match error {
            Some(error) => Err(self.reject(error, status, 0)),
            None => Ok(()),
        }
    }

    /// Accept one acknowledged capture. True completes another 1024-period window.
    pub fn record(&mut self, before: u32, counter: u32, after: u32) -> Result<bool, Error> {
        self.check_before(before)?;
        if after & !ALLOWED_STATUS != 0 {
            return Err(self.reject(Error::StatusAfter, before, after));
        }
        match self.record_inner(counter) {
            Ok(complete) => Ok(complete),
            Err(error) => Err(self.reject(error, before, after)),
        }
    }

    fn reject(&mut self, error: Error, before: u32, after: u32) -> Error {
        self.state.error = error as u32;
        self.state.rejected_before = before;
        self.state.rejected_after = after;
        error
    }

    fn record_inner(&mut self, counter: u32) -> Result<bool, Error> {
        let s = &mut self.state;
        let captures = s.captures.checked_add(1).ok_or(Error::CounterSaturated)?;
        if s.captures == 0 {
            s.captures = captures;
            s.first = counter;
            s.last = counter;
            s.in_window = 1;
            return Ok(false);
        }
        let delta = counter.wrapping_sub(s.last);
        if delta == 0 { return Err(Error::CounterStopped); }
        if delta >= WINDOW_LIMIT_TICKS { return Err(Error::IntervalTooLong); }
        let elapsed = counter.wrapping_sub(s.first);
        if elapsed >= WINDOW_LIMIT_TICKS { return Err(Error::WindowTooLong); }
        let count = s.in_window.checked_add(1).ok_or(Error::CounterSaturated)?;
        let complete = count == CAPTURES_PER_WINDOW;
        let windows = s.windows.checked_add(u32::from(complete)).ok_or(Error::CounterSaturated)?;
        let total = s.total_ticks().checked_add(u64::from(delta)).ok_or(Error::CounterSaturated)?;
        // Commit only after every rejecting calculation has completed.
        s.total_ticks_lo = total as u32;
        s.total_ticks_hi = (total >> 32) as u32;
        s.minimum_interval_ticks = if s.captures == 1 { delta }
            else { s.minimum_interval_ticks.min(delta) };
        s.maximum_interval_ticks = s.maximum_interval_ticks.max(delta);
        if complete {
            if s.windows == 0 || elapsed < s.minimum_window_ticks {
                s.minimum_window_ticks = elapsed;
            }
            s.maximum_window_ticks = s.maximum_window_ticks.max(elapsed);
            s.windows = windows;
            // Adjacent windows share one endpoint, so no interval is skipped.
            s.first = counter;
            s.in_window = 1;
        } else { s.in_window = count; }
        s.captures = captures;
        s.last = counter;
        Ok(complete)
    }
}

const _: () = assert!(core::mem::size_of::<Capture>() == 56);
const _: () = assert!(core::mem::offset_of!(Snapshot, total_ticks_lo) == 36
    && core::mem::offset_of!(Snapshot, total_ticks_hi) == 40);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn total_ticks_overflow_stops_without_partial_commit() {
        let mut capture = Capture::new();
        capture.record(16, 100, 0).unwrap();
        capture.state.total_ticks_lo = u32::MAX;
        capture.state.total_ticks_hi = u32::MAX;
        let mut expected = capture.snapshot();
        expected.error = Error::CounterSaturated as u32;
        expected.rejected_before = 16;
        assert_eq!(capture.record(16, 101, 0), Err(Error::CounterSaturated));
        assert_eq!(capture.snapshot(), expected);
    }

    #[test]
    fn capture_count_overflow_stops_without_partial_commit() {
        let mut capture = Capture::new();
        capture.state.captures = u32::MAX;
        capture.state.windows = (u32::MAX - 1) / 128;
        capture.state.in_window = (u32::MAX - 1) % 128 + 1;
        capture.state.first = 100;
        capture.state.last = 226;
        let before = capture.snapshot();
        assert_eq!(capture.record(16, 227, 0), Err(Error::CounterSaturated));
        let mut expected = before;
        expected.error = Error::CounterSaturated as u32;
        expected.rejected_before = 16;
        assert_eq!(capture.snapshot(), expected);
    }
}
