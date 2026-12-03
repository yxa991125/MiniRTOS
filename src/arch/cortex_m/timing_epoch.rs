//! Single-writer coarse anchor, lock-free readers. No 64-bit atomic or retry.
#![forbid(unsafe_code)]
use core::sync::atomic::{AtomicU32, Ordering};

pub const QUANTUM: u32 = 1 << 20;
const LOW: u32 = QUANTUM - 1;
const COARSE_MASK: u32 = (1 << 12) - 1;
const ACTIVE: u32 = 1;
const FAILED: u32 = 2;
const INSTALLING: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { NotStarted, Failed, AlreadyStarted, Stopped, Gap, Exhausted, Interrupted }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endpoint { Start, End }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capture { pub micros: u64, pub cycles: u32 }

/// Trusted counter source, never a syscall-provided callback.
pub trait Counters {
    fn micros(&self) -> u32;
    fn cycles(&self) -> u32;
}

#[repr(C)]
pub struct Clock {
    phase: AtomicU32,
    coarse: AtomicU32,
    last: AtomicU32,
}
impl Clock {
    pub const fn new() -> Self {
        Self { phase: AtomicU32::new(0), coarse: AtomicU32::new(0), last: AtomicU32::new(0) }
    }
    /// Boot only. The winning initializer installs its source before ACTIVE.
    pub fn initialize(&self, read: impl FnOnce() -> u32) -> Result<(), Error> {
        self.phase.compare_exchange(0, INSTALLING, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| Error::AlreadyStarted)?;
        let raw = read();
        self.coarse.store(raw >> 20, Ordering::Relaxed);
        self.last.store(raw, Ordering::Relaxed);
        self.phase.compare_exchange(INSTALLING, ACTIVE, Ordering::Release, Ordering::Relaxed)
            .map(|_| ()).map_err(|_| Error::Failed)
    }
    fn active(&self) -> Result<(), Error> {
        match self.phase.load(Ordering::Acquire) {
            ACTIVE => Ok(()), FAILED => Err(Error::Failed), _ => Err(Error::NotStarted),
        }
    }
    pub fn fail(&self) { self.phase.store(FAILED, Ordering::Release); }
    fn checked<T>(&self, result: Result<T, Error>) -> Result<T, Error> {
        if result.is_err() { self.fail(); }
        result
    }
    /// Exactly one SysTick writer; readers may preempt it at any instruction.
    pub fn checkpoint(&self, counters: &impl Counters) -> Result<(), Error> {
        self.active()?;
        let previous = self.last.load(Ordering::Relaxed);
        let anchor = self.coarse.load(Ordering::Acquire);
        let raw = counters.micros();
        let delta = raw.wrapping_sub(previous);
        let result = if delta == 0 { Err(Error::Stopped) }
            else if delta >= QUANTUM { Err(Error::Gap) }
            else { project(anchor, raw).map(|next| {
                self.last.store(raw, Ordering::Relaxed);
                self.coarse.store(next, Ordering::Release);
            }) };
        self.checked(result)?;
        self.active()
    }
    /// Start uses the earlier wall read; End the later one. Their interval
    /// encloses BOTH CYCCNT endpoints, including preemption and probe work.
    #[inline(always)]
    pub fn capture(&self, counters: &impl Counters, endpoint: Endpoint) -> Result<Capture, Error> {
        self.active()?;
        let previous = self.last.load(Ordering::Acquire);
        let a = self.coarse.load(Ordering::Acquire);
        let lo = counters.micros();
        let cycles = counters.cycles();
        let hi = counters.micros();
        let b = self.coarse.load(Ordering::Acquire);
        self.active()?;
        if lo.wrapping_sub(previous) >= QUANTUM {
            return self.checked(Err(Error::Gap));
        }
        self.checked(bracket(a, b, lo, hi, cycles, endpoint))
    }
}

fn project(anchor: u32, raw: u32) -> Result<u32, Error> {
    let delta = (raw >> 20).wrapping_sub(anchor & COARSE_MASK) & COARSE_MASK;
    if delta > 1 { return Err(Error::Gap); }
    anchor.checked_add(delta).ok_or(Error::Exhausted)
}
fn bracket(a: u32, b: u32, lo: u32, hi: u32, cycles: u32, endpoint: Endpoint)
    -> Result<Capture, Error>
{
    if b.checked_sub(a).is_none_or(|delta| delta > 1) || hi.wrapping_sub(lo) >= QUANTUM {
        return Err(Error::Interrupted);
    }
    let first = project(a, lo)?;
    let last = project(a, hi)?;
    if last < first || (last==first && hi&LOW < lo&LOW) { return Err(Error::Interrupted); }
    let (coarse,raw)=if endpoint==Endpoint::Start{(first,lo)}else{(last,hi)};
    Ok(Capture { micros: (u64::from(coarse)<<20)|u64::from(raw&LOW), cycles })
}
const _: () = assert!(core::mem::size_of::<Clock>() == 12);

#[cfg(test)]
mod limits {
    use super::*;
    #[test]
    fn anchor_exhaustion_cannot_wrap_to_an_early_time() {
        assert_eq!(project(u32::MAX, 0), Err(Error::Exhausted));
    }
    #[test]
    fn word_order_matches_full_width_bracket_at_wrap_and_exhaustion() {
        fn reference(a:u32,b:u32,lo:u32,hi:u32,e:Endpoint)->Result<Capture,Error>{
            if b.checked_sub(a).is_none_or(|d|d>1)||hi.wrapping_sub(lo)>=QUANTUM{return Err(Error::Interrupted)}
            let first=(u64::from(project(a,lo)?)<<20)|u64::from(lo&LOW);
            let last=(u64::from(project(a,hi)?)<<20)|u64::from(hi&LOW);
            if last<first{return Err(Error::Interrupted)}
            Ok(Capture{micros:if e==Endpoint::Start{first}else{last},cycles:123})
        }
        let mut seed=0x42d1_38f1u32;
        for a in [0,1,4095,4096,u32::MAX-1,u32::MAX] {
            for _ in 0..2000 {
                seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let lo=((a&COARSE_MASK)<<20)|(seed&LOW);
                let hi=lo.wrapping_add((seed>>3)&LOW);
                for b in [a,a.wrapping_add(1),a.wrapping_add(2)]{
                    for e in [Endpoint::Start,Endpoint::End]{
                        assert_eq!(bracket(a,b,lo,hi,123,e),reference(a,b,lo,hi,e));
                    }
                }
            }
        }
    }
}
