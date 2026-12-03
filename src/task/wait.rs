// Fixed-capacity completion records shared by protected services. The caller
// serializes condition checks, resource changes and these transitions together.
#![forbid(unsafe_code)]

use super::domain::reached;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    Poll,
    For(u32),
    Forever,
}

impl Wait {
    pub const fn validate(self) -> Result<(), WaitError> {
        match self {
            Self::For(ticks) if ticks > i32::MAX as u32 => Err(WaitError::InvalidTimeout),
            _ => Ok(()),
        }
    }

    // Prototype register encoding only, not the final versioned syscall ABI.
    pub const fn from_raw(ticks: u32) -> Result<Self, WaitError> {
        match ticks {
            0 => Ok(Self::Poll),
            u32::MAX => Ok(Self::Forever),
            ticks if ticks <= i32::MAX as u32 => Ok(Self::For(ticks)),
            _ => Err(WaitError::InvalidTimeout),
        }
    }

    pub const fn raw(self) -> Result<u32, WaitError> {
        match self.validate() {
            Err(error) => Err(error),
            Ok(()) => Ok(match self {
                Self::Poll => 0,
                Self::For(ticks) => ticks,
                Self::Forever => u32::MAX,
            }),
        }
    }

    const fn deadline(self, now: u32) -> Result<Option<u32>, WaitError> {
        match self.validate() {
            Err(error) => Err(error),
            Ok(()) => match self {
                Self::Poll | Self::For(0) => Err(WaitError::WouldBlock),
                Self::For(ticks) => Ok(Some(now.wrapping_add(ticks))),
                Self::Forever => Ok(None),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitError {
    InvalidTask,
    InvalidTimeout,
    WouldBlock,
    Busy,
    SequenceExhausted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitKind {
    Signal,
    QueueSend,
    QueueReceive,
    RpcAccept,
    UartRx,
    UartTx,
    Reply,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaitKey {
    pub object: usize,
    pub kind: WaitKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket {
    pid: usize,
    sequence: u32,
}

impl Ticket {
    pub const fn pid(self) -> usize {
        self.pid
    }
    pub const fn sequence(self) -> u32 {
        self.sequence
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Granted,
    TimedOut,
    Cancelled,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompleteError {
    StaleTicket,
    WrongObject,
    NotExpired,
}

#[derive(Clone, Copy)]
struct Pending {
    ticket: Ticket,
    key: WaitKey,
    context: usize,
    deadline: Option<u32>,
}

// Not Clone/Copy: one returned completion is consumed by the kernel delivery
// path before making its task runnable. There is no stored user callback.
#[derive(Debug, PartialEq, Eq)]
pub struct Completion {
    ticket: Ticket,
    key: WaitKey,
    context: usize,
    outcome: Outcome,
}

impl Completion {
    pub const fn ticket(&self) -> Ticket {
        self.ticket
    }
    pub const fn key(&self) -> WaitKey {
        self.key
    }
    pub const fn context(&self) -> usize {
        self.context
    }
    pub const fn outcome(&self) -> Outcome {
        self.outcome
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WaitStats {
    pub started: u32,
    pub granted: u32,
    pub timed_out: u32,
    pub cancelled: u32,
    pub failed: u32,
}

pub struct WaitTable<const TASKS: usize> {
    pending: [Option<Pending>; TASKS],
    pending_mask: u32,
    sequence: u32,
    stats: WaitStats,
}

impl<const TASKS: usize> WaitTable<TASKS> {
    pub const fn new() -> Self {
        assert!(TASKS <= 32);
        Self {
            pending: [None; TASKS],
            pending_mask: 0,
            sequence: 0,
            stats: WaitStats {
                started: 0,
                granted: 0,
                timed_out: 0,
                cancelled: 0,
                failed: 0,
            },
        }
    }

    pub fn pending_count(&self) -> usize {
        self.pending_mask.count_ones() as usize
    }
    pub const fn has_pending(&self) -> bool { self.pending_mask != 0 }
    pub const fn pending_mask(&self) -> u32 { self.pending_mask }
    #[cfg(feature = "mpu-queue-cost")]
    pub(crate) fn cost_counts(&self, key: WaitKey, now: u32) -> (u32, u32) {
        let mut live = 0;
        let mut due = 0;
        for p in self.pending.iter().flatten().filter(|p| p.key == key) {
            if p.deadline.is_some_and(|d| reached(now, d)) { due += 1; }
            else { live += 1; }
        }
        (live, due)
    }
    pub const fn stats(&self) -> WaitStats {
        self.stats
    }
    pub fn ticket(&self, pid: usize) -> Option<Ticket> {
        self.pending.get(pid)?.map(|p| p.ticket)
    }

    /// `context` is kernel-owned delivery metadata (for example a validated
    /// exception frame), never an unvalidated pointer supplied by a task.
    pub fn begin(
        &mut self,
        pid: usize,
        key: WaitKey,
        wait: Wait,
        now: u32,
        context: usize,
    ) -> Result<Ticket, WaitError> {
        let deadline = wait.deadline(now)?;
        let slot = self.pending.get_mut(pid).ok_or(WaitError::InvalidTask)?;
        if slot.is_some() {
            return Err(WaitError::Busy);
        }
        let sequence = self
            .sequence
            .checked_add(1)
            .ok_or(WaitError::SequenceExhausted)?;
        let ticket = Ticket { pid, sequence };
        *slot = Some(Pending {
            ticket,
            key,
            context,
            deadline,
        });
        self.sequence = sequence;
        self.pending_mask |= 1 << pid;
        self.stats.started += 1;
        Ok(ticket)
    }

    pub fn select(&self, key: WaitKey, now: u32, priorities: &[u8; TASKS]) -> Option<Ticket> {
        self.select_with_priorities(key, now, || *priorities)
    }

    /// Read the serialized priority snapshot only when eligible waiters compete.
    pub(crate) fn select_with_priorities(
        &self,
        key: WaitKey,
        now: u32,
        priorities: impl FnOnce() -> [u8; TASKS],
    ) -> Option<Ticket> {
        let mut mask = self.pending_mask;
        let mut eligible = core::iter::from_fn(|| {
            if mask == 0 { return None; }
            let pid = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            Some(self.pending[pid].as_ref().expect("pending mask owner"))
        })
            .filter(|p| p.key == key && !p.deadline.is_some_and(|d| reached(now, d)));
        let mut best = eligible.next()?;
        let Some(second) = eligible.next() else {
            return Some(best.ticket);
        };
        let priorities = priorities();
        for candidate in core::iter::once(second).chain(eligible) {
            if (priorities[candidate.ticket.pid], candidate.ticket.sequence)
                < (priorities[best.ticket.pid], best.ticket.sequence)
            {
                best = candidate;
            }
        }
        Some(best.ticket)
    }

    pub fn eligible(&self, ticket: Ticket, key: WaitKey, now: u32) -> bool {
        self.pending
            .get(ticket.pid)
            .and_then(|p| p.as_ref())
            .is_some_and(|p| {
                p.ticket == ticket && p.key == key && !p.deadline.is_some_and(|d| reached(now, d))
            })
    }

    /// Grant/cancel at the deadline loses to timeout, even if expiry scanning
    /// has not run. Resources may be consumed only when outcome is Granted.
    pub fn finish(
        &mut self,
        ticket: Ticket,
        key: WaitKey,
        requested: Outcome,
        now: u32,
    ) -> Result<Completion, CompleteError> {
        let slot = self
            .pending
            .get_mut(ticket.pid)
            .ok_or(CompleteError::StaleTicket)?;
        let pending = slot
            .as_ref()
            .filter(|p| p.ticket == ticket)
            .ok_or(CompleteError::StaleTicket)?;
        if pending.key != key {
            return Err(CompleteError::WrongObject);
        }
        let expired = pending.deadline.is_some_and(|d| reached(now, d));
        if requested == Outcome::TimedOut && !expired {
            return Err(CompleteError::NotExpired);
        }
        let outcome = if expired {
            Outcome::TimedOut
        } else {
            requested
        };
        let pending = slot.take().unwrap();
        self.pending_mask &= !(1 << ticket.pid);
        match outcome {
            Outcome::Granted => self.stats.granted += 1,
            Outcome::TimedOut => self.stats.timed_out += 1,
            Outcome::Cancelled => self.stats.cancelled += 1,
            Outcome::Failed => self.stats.failed += 1,
        }
        Ok(Completion {
            ticket,
            key,
            context: pending.context,
            outcome,
        })
    }

    pub fn expire(&mut self, pid: usize, now: u32) -> Option<Completion> {
        let pending = self.pending.get(pid).copied().flatten()?;
        if !pending.deadline.is_some_and(|d| reached(now, d)) {
            return None;
        }
        self.finish(pending.ticket, pending.key, Outcome::TimedOut, now)
            .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exhausted_identity_counter_never_reuses_an_old_ticket() {
        let mut table = WaitTable::<1>::new();
        table.sequence = u32::MAX - 1;
        let key = WaitKey {
            object: 0,
            kind: WaitKind::Signal,
        };
        let last = table.begin(0, key, Wait::Forever, 0, 123).unwrap();
        assert_eq!(last.sequence(), u32::MAX);
        table.finish(last, key, Outcome::Granted, 0).unwrap();
        assert_eq!(
            table.begin(0, key, Wait::Forever, 0, 456),
            Err(WaitError::SequenceExhausted)
        );
        assert_eq!(table.pending_count(), 0);
        assert_eq!(
            table.finish(last, key, Outcome::Granted, 0),
            Err(CompleteError::StaleTicket)
        );
    }
}
