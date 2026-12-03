//! Fixed-capacity timing accounting. Callers provide coherent, extended hardware
//! timestamps and exclusive ownership of each bank; this module installs no hooks.
#![forbid(unsafe_code)]

#[cfg(any(not(feature = "lse-reference"), feature = "queue-cost"))]
pub const APP_TASKS: usize = 5;
#[cfg(all(feature = "lse-reference", not(feature = "queue-cost")))]
pub const APP_TASKS: usize = 4;
pub const SVC_CLASSES: usize = 30;
pub const MASK_CONTEXTS: usize = 6;
pub const BINS: usize = 16;
pub const PROCESSING_BUDGET_US: u32 = 100;
pub const RESPONSE_BUDGET_US: u32 = 20_000;
pub const MAX_PROCESSING_SPAN_US: u64 = 1_000_000;
pub const QUANTIZATION_US: u32 = 1;

const BOUND: u32 = 1;
const QUEUED: u32 = 2;
const RESPONSE: u32 = 4;
const SELECTED: u32 = 8;
const OVERDUE: u32 = 16;
const BUDGET_FAULT: u32 = 1 << 31;
const CANCELLED_FAULT: u32 = 1 << 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidSlot,
    InvalidGeneration,
    AlreadyBound,
    Unbound,
    StaleGeneration,
    NotQueued,
    NotSelected,
    ClockReversed,
    SpanTooLong,
    CounterStopped,
    CounterSaturated,
    UnknownOperation,
    InvalidMask,
    MaskAlreadyActive,
    UntrackedMask,
    MaskNotActive,
    MaskPublicationPending,
    StaleMaskSample,
    ClockInvalid,
    InvalidOutcome,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Faults {
    flags: u32,
    rejected_samples: u32,
}
impl Faults {
    pub const fn new() -> Self { Self { flags: 0, rejected_samples: 0 } }
    pub fn flags(&self) -> u32 { self.flags }
    pub fn rejected_samples(&self) -> u32 { self.rejected_samples }
    pub fn is_clear(&self) -> bool { self.flags == 0 }
    fn reject(&mut self, error: Error) {
        self.flags |= 1 << error as u32;
        match self.rejected_samples.checked_add(1) {
            Some(next) => self.rejected_samples = next,
            None => self.flags |= 1 << Error::CounterSaturated as u32,
        }
    }
    fn budget(&mut self) { self.flags |= BUDGET_FAULT; }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Stamp {
    pub micros: u64,
    pub cycles: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scale { cycles_per_us: u32 }
impl Scale {
    pub const fn for_hz(core_hz: u32) -> Option<Self> {
        if core_hz == 0 || core_hz % 1_000_000 != 0 { None }
        else { Some(Self { cycles_per_us: core_hz / 1_000_000 }) }
    }
}

fn elapsed(since: u64, now: u64) -> Result<u32, Error> {
    let delta = now.checked_sub(since).ok_or(Error::ClockReversed)?;
    let delta = u32::try_from(delta).map_err(|_| Error::SpanTooLong)?;
    delta.checked_add(QUANTIZATION_US).ok_or(Error::SpanTooLong)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    pub wall_delta_us: u32,
    pub cycles: u32,
    pub upper_us: u32,
}
impl Sample {
    #[inline(always)]
    pub fn processing(start: Stamp, end: Stamp, scale: Scale) -> Result<Self, Error> {
        let wall_upper = elapsed(start.micros, end.micros)?;
        if end.micros - start.micros > MAX_PROCESSING_SPAN_US {
            return Err(Error::SpanTooLong);
        }
        // The extended wall clock and the one-second limit disambiguate cycle
        // rollover. An unvalidated/reset hardware clock is never a valid Stamp.
        let cycles = end.cycles.wrapping_sub(start.cycles);
        if cycles == 0 { return Err(Error::CounterStopped); }
        let cpu_upper = cycles / scale.cycles_per_us
            + u32::from(cycles % scale.cycles_per_us != 0);
        Ok(Self { wall_delta_us: wall_upper - QUANTIZATION_US, cycles,
            upper_us: wall_upper.max(cpu_upper) })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Histogram {
    bins: [u32; BINS],
    maximum: u32,
    exceeded: u32,
}
impl Histogram {
    pub const fn new() -> Self { Self { bins: [0; BINS], maximum: 0, exceeded: 0 } }
    pub fn bins(&self) -> &[u32; BINS] { &self.bins }
    // Deriving the total after capture saves one redundant word per histogram.
    #[inline(always)]
    pub fn count(&self) -> u64 {
        let mut sum=0u64;
        // Sixteen u32 bins total less than 2^36; no u64 overflow is possible.
        for &n in &self.bins {sum=sum.wrapping_add(u64::from(n));}
        sum
    }
    pub fn maximum(&self) -> u32 { self.maximum }
    pub fn exceeded(&self) -> u32 { self.exceeded }
    pub fn bin_range(index: usize) -> Option<(u32, u32)> {
        match index {
            0 => Some((0, 1)),
            1..=14 => Some((1 << index, (1 << (index + 1)) - 1)),
            15 => Some((1 << 15, u32::MAX)),
            _ => None,
        }
    }
    pub fn percentile_range(&self, percentile: u32) -> Option<(u32, u32)> {
        if percentile == 0 || percentile > 100 || self.count() == 0 { return None; }
        let rank = (self.count() * u64::from(percentile)).div_ceil(100);
        let mut count = 0;
        for (index, &n) in self.bins.iter().enumerate() {
            count += u64::from(n);
            if count >= rank { return Self::bin_range(index); }
        }
        None
    }
    #[inline(always)]
    fn record(&mut self, value: u32, budget: u32) -> Result<(), Error> {
        let bin = (31 - value.max(1).leading_zeros()).min(15) as usize;
        let next = self.bins[bin].checked_add(1).ok_or(Error::CounterSaturated)?;
        let exceeded = self.exceeded.checked_add(u32::from(value > budget))
            .ok_or(Error::CounterSaturated)?;
        self.bins[bin] = next;
        self.exceeded = exceeded;
        self.maximum = self.maximum.max(value);
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome { Returned, Rejected, Blocked }

#[derive(Debug, PartialEq, Eq)]
pub struct SvcClass {
    histogram: Histogram,
    rejected: u32,
    blocked: u32,
}
impl SvcClass {
    const fn new() -> Self { Self { histogram: Histogram::new(), rejected: 0, blocked: 0 } }
    pub fn histogram(&self) -> &Histogram { &self.histogram }
    pub fn rejected(&self) -> u32 { self.rejected }
    pub fn blocked(&self) -> u32 { self.blocked }
    pub fn returned(&self) -> u64 {
        self.histogram.count() - u64::from(self.rejected) - u64::from(self.blocked)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Witness { pub sample: Sample, pub operation: u32 }
impl Witness {
    const fn empty() -> Self {
        Self { sample: Sample { wall_delta_us: 0, cycles: 0, upper_us: 0 }, operation: 0 }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct SvcBank {
    classes: [SvcClass; SVC_CLASSES],
    largest: Witness,
    faults: Faults,
}
impl SvcBank {
    pub const fn new() -> Self {
        Self { classes: [const { SvcClass::new() }; SVC_CLASSES],
            largest: Witness::empty(), faults: Faults::new() }
    }
    pub fn class(&self, operation: u32) -> &SvcClass {
        &self.classes[if (1..SVC_CLASSES as u32).contains(&operation) { operation as usize } else { 0 }]
    }
    pub fn largest(&self) -> Witness { self.largest }
    pub fn faults(&self) -> &Faults { &self.faults }
    #[inline(always)]
    pub fn record(&mut self, operation: u32, outcome: Outcome, start: Stamp,
                  end: Stamp, scale: Scale) -> Result<Sample, Error> {
        let result = self.record_inner(operation, outcome, start, end, scale);
        if let Err(error) = result { self.faults.reject(error); }
        result
    }
    #[inline(always)]
    fn record_inner(&mut self, operation: u32, outcome: Outcome, start: Stamp,
                    end: Stamp, scale: Scale) -> Result<Sample, Error> {
        let index = if (1..SVC_CLASSES as u32).contains(&operation) { operation as usize } else { 0 };
        if index == 0 && outcome != Outcome::Rejected { return Err(Error::UnknownOperation); }
        let sample = Sample::processing(start, end, scale)?;
        let entry = &mut self.classes[index];
        let rejected = entry.rejected.checked_add(u32::from(outcome == Outcome::Rejected))
            .ok_or(Error::CounterSaturated)?;
        let blocked = entry.blocked.checked_add(u32::from(outcome == Outcome::Blocked))
            .ok_or(Error::CounterSaturated)?;
        entry.histogram.record(sample.upper_us, PROCESSING_BUDGET_US)?;
        entry.rejected = rejected;
        entry.blocked = blocked;
        if sample.upper_us > self.largest.sample.upper_us { self.largest = Witness { sample, operation }; }
        if sample.upper_us > PROCESSING_BUDGET_US { self.faults.budget(); }
        Ok(sample)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum MaskContext { IdleThread, Svc, SysTick, PendSv, Uart1, Uart2, Completion }
impl MaskContext {
    #[inline(always)]
    pub const fn bank_index(self, reference: bool) -> Option<usize> {
        match self {
            Self::Uart1 if reference => None,
            Self::Completion if reference => Some(Self::Uart1 as usize),
            Self::Completion => None,
            _ => Some(self as usize),
        }
    }
    #[inline(always)]
    pub fn from_exception(exception: u32) -> Option<Self> {
        match exception {
            0 => Some(Self::IdleThread), 11 => Some(Self::Svc), 15 => Some(Self::SysTick),
            14 => Some(Self::PendSv), 53 => Some(Self::Uart1), 54 => Some(Self::Uart2),
            22 => Some(Self::Completion), _ => None,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct MaskBank {
    histogram: Histogram,
    largest: Sample,
    faults: Faults,
    epoch: MaskEpoch,
    // Two cycle maxima occupy the former four-byte tail padding. Only the
    // non-reentrant SVC handler writes this independent software-span value.
    handler_cycles: u32,
}
#[derive(Debug, PartialEq, Eq)]
struct MaskEpoch { micros: u64, cycles: u32, active: bool, publishing: bool }
pub(crate) const HANDLER_CYCLES_OFFSET:usize=core::mem::offset_of!(MaskBank,handler_cycles);
const _:()=assert!(HANDLER_CYCLES_OFFSET==108&&core::mem::size_of::<MaskBank>()==112);
impl MaskBank {
    pub const fn new() -> Self {
        Self { histogram: Histogram::new(), largest: Sample { wall_delta_us: 0, cycles: 0, upper_us: 0 },
            faults: Faults::new(), epoch: MaskEpoch { micros: 0, cycles: 0, active: false, publishing: false },
            handler_cycles: 0 }
    }
    pub fn handler_cycle_maxima(&self) -> (u32,u32) {
        (self.handler_cycles&0xffff,self.handler_cycles>>16)
    }
    pub fn record_handler(&mut self,cycles:u32,outcome:u32)->Result<(),Error> {
        if outcome>2 {return Err(Error::InvalidOutcome)}
        if cycles==0 {return Err(Error::CounterStopped)}
        if cycles>=u16::MAX as u32 {return Err(Error::SpanTooLong)}
        let shift=if outcome==2 {16}else{0};
        let old=(self.handler_cycles>>shift)&0xffff;
        if cycles>old {
            self.handler_cycles=(self.handler_cycles&!(0xffff<<shift))|(cycles<<shift);
        }
        Ok(())
    }
    pub fn histogram(&self) -> &Histogram { &self.histogram }
    pub fn largest(&self) -> Sample { self.largest }
    pub fn faults(&self) -> &Faults { &self.faults }
    pub fn active(&self) -> bool { self.epoch.active }
    pub fn publishing(&self) -> bool { self.epoch.publishing }
    /// Supply 0/1 for the original exclusion state, never an inverted predicate.
    /// The reference observer uses PRIMASK-or-BASEPRI; the legacy observer uses
    /// raw PRIMASK. Publish only after the actual mask instruction.
    pub fn begin(&mut self, original_primask: u32, start: Stamp) -> Result<bool, Error> {
        let result = if self.epoch.publishing { Err(Error::MaskPublicationPending) }
            else { match (original_primask, self.epoch.active) {
            (0, false) => {
                self.epoch.micros = start.micros;
                self.epoch.cycles = start.cycles;
                self.epoch.active = true;
                Ok(true)
            }
            (1, true) => Ok(false),
            (0, true) => Err(Error::MaskAlreadyActive),
            (1, false) => Err(Error::UntrackedMask),
            _ => Err(Error::InvalidMask),
        }};
        if let Err(error) = result { self.faults.reject(error); }
        result
    }
    /// Take the outer record while still masked; execute CPSIE and acquire the
    /// end stamp before recording the sample. This function writes no register.
    pub fn take_before_enable(&mut self, current_primask: u32) -> Result<Stamp, Error> {
        self.open_publication(current_primask)?;
        Ok(Stamp { micros: self.epoch.micros, cycles: self.epoch.cycles })
    }
    /// Keep the start stamp in its owning bank instead of copying it onto PSP.
    #[inline(always)]
    pub fn open_publication(&mut self, current_primask: u32) -> Result<(), Error> {
        let result = if current_primask != 1 { Err(Error::InvalidMask) }
            else if !self.epoch.active { Err(Error::MaskNotActive) }
            else {
                self.epoch.active = false;
                self.epoch.publishing = true;
                Ok(())
            };
        if let Err(error) = result { self.faults.reject(error); }
        result
    }
    #[inline(always)]
    pub fn record_end(&mut self, end: Stamp, scale: Scale) -> Result<Sample, Error> {
        self.record(Stamp {micros:self.epoch.micros,cycles:self.epoch.cycles},end,scale)
    }
    #[inline(always)]
    pub fn record(&mut self, start: Stamp, end: Stamp, scale: Scale) -> Result<Sample, Error> {
        let result = self.record_inner(start,end,scale);
        if let Err(error) = result { self.faults.reject(error); }
        result
    }
    #[inline(always)]
    fn record_inner(&mut self,start:Stamp,end:Stamp,scale:Scale)->Result<Sample,Error>{
        self.validate_publication(start)?;
        let sample=Sample::processing(start,end,scale)?;
        self.histogram.record(sample.upper_us,PROCESSING_BUDGET_US)?;
        if sample.upper_us>self.largest.upper_us{self.largest=sample;}
        if sample.upper_us>PROCESSING_BUDGET_US{self.faults.budget();}
        self.epoch.publishing=false;
        Ok(sample)
    }
    fn validate_publication(&self, start: Stamp) -> Result<(), Error> {
        if !self.epoch.publishing { return Err(Error::MaskNotActive); }
        if start.micros != self.epoch.micros || start.cycles != self.epoch.cycles {
            return Err(Error::StaleMaskSample);
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Epoch { queue_since: u64, response_since: u64, generation: u32, flags: u32 }
impl Epoch {
    const fn new() -> Self { Self { queue_since: 0, response_since: 0, generation: 0, flags: 0 } }
}
#[derive(Debug, PartialEq, Eq)]
pub struct TaskTiming { epoch: Epoch, selected: Histogram, responded: Histogram }
impl TaskTiming {
    const fn new() -> Self {
        Self { epoch: Epoch::new(), selected: Histogram::new(), responded: Histogram::new() }
    }
    pub fn selected(&self) -> &Histogram { &self.selected }
    pub fn responded(&self) -> &Histogram { &self.responded }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Totals {
    pub published: u32, pub selected: u32, pub responses_started: u32, pub responses_completed: u32,
    pub coalesced: u32, pub cancelled_queued: u32, pub cancelled_response: u32, pub overdue: u32,
}
impl Totals {
    const fn new() -> Self {
        Self { published: 0, selected: 0, responses_started: 0, responses_completed: 0,
            coalesced: 0, cancelled_queued: 0, cancelled_response: 0, overdue: 0 }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Readiness {
    pub queued: u32, pub responses: u32, pub conserved: bool,
    pub observed_tasks: u32, pub drained_without_faults: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ReadyBank { tasks: [TaskTiming; APP_TASKS], totals: Totals, faults: Faults }
impl ReadyBank {
    pub const fn new() -> Self {
        Self { tasks: [const { TaskTiming::new() }; APP_TASKS], totals: Totals::new(), faults: Faults::new() }
    }
    pub fn task(&self, slot: usize) -> Option<&TaskTiming> { self.tasks.get(slot) }
    pub fn totals(&self) -> Totals { self.totals }
    pub fn faults(&self) -> &Faults { &self.faults }
    pub fn bound(&self,slot:usize)->bool {self.tasks.get(slot).is_some_and(|t|t.epoch.flags&BOUND!=0)}
    pub fn queued(&self,slot:usize)->bool {self.tasks.get(slot).is_some_and(|t|t.epoch.flags&QUEUED!=0)}
    fn validate(&self, slot: usize, generation: u32) -> Result<(), Error> {
        let task = self.tasks.get(slot).ok_or(Error::InvalidSlot)?;
        if task.epoch.flags & BOUND == 0 { return Err(Error::Unbound); }
        if generation == 0 || generation != task.epoch.generation { return Err(Error::StaleGeneration); }
        Ok(())
    }
    fn noted<T>(&mut self, result: Result<T, Error>) -> Result<T, Error> {
        if let Err(error) = result { self.faults.reject(error); }
        result
    }
    pub fn bind(&mut self, slot: usize, generation: u32) -> Result<(), Error> {
        let result = self.bind_inner(slot, generation);
        self.noted(result)
    }
    fn bind_inner(&mut self, slot: usize, generation: u32) -> Result<(), Error> {
        let task = self.tasks.get_mut(slot).ok_or(Error::InvalidSlot)?;
        if task.epoch.flags & BOUND != 0 { return Err(Error::AlreadyBound); }
        if generation == 0 || generation <= task.epoch.generation { return Err(Error::InvalidGeneration); }
        task.epoch.generation = generation;
        task.epoch.flags = BOUND;
        Ok(())
    }
    pub fn publish(&mut self, slot: usize, generation: u32, now: u64) -> Result<bool, Error> {
        let result = self.publish_inner(slot, generation, now);
        self.noted(result)
    }
    fn publish_inner(&mut self, slot: usize, generation: u32, now: u64) -> Result<bool, Error> {
        self.validate(slot, generation)?;
        let task = &mut self.tasks[slot];
        if task.epoch.flags & QUEUED != 0 {
            elapsed(task.epoch.queue_since, now)?;
            return Ok(false);
        }
        let pending = task.epoch.flags & RESPONSE != 0;
        if pending { elapsed(task.epoch.response_since, now)?; }
        let published = self.totals.published.checked_add(1).ok_or(Error::CounterSaturated)?;
        let started = self.totals.responses_started.checked_add(u32::from(!pending)).ok_or(Error::CounterSaturated)?;
        let coalesced = self.totals.coalesced.checked_add(u32::from(pending)).ok_or(Error::CounterSaturated)?;
        self.totals.published = published;
        self.totals.responses_started = started;
        self.totals.coalesced = coalesced;
        task.epoch.queue_since = now;
        if !pending { task.epoch.response_since = now; }
        task.epoch.flags |= QUEUED | RESPONSE;
        Ok(true)
    }
    #[inline(always)]
    pub fn selected(&mut self, slot: usize, generation: u32, now: u64) -> Result<u32, Error> {
        let result = self.selected_inner(slot, generation, now);
        self.noted(result)
    }
    #[inline(always)]
    fn selected_inner(&mut self, slot: usize, generation: u32, now: u64) -> Result<u32, Error> {
        self.validate(slot, generation)?;
        let task = &mut self.tasks[slot];
        if task.epoch.flags & QUEUED == 0 { return Err(Error::NotQueued); }
        let upper = elapsed(task.epoch.queue_since, now)?;
        let selected = self.totals.selected.checked_add(1).ok_or(Error::CounterSaturated)?;
        task.selected.record(upper, RESPONSE_BUDGET_US)?;
        self.totals.selected = selected;
        task.epoch.flags = (task.epoch.flags & !QUEUED) | SELECTED;
        if upper > RESPONSE_BUDGET_US { self.faults.budget(); }
        Ok(upper)
    }
    #[inline(always)]
    pub fn first_svc(&mut self, slot: usize, generation: u32, now: u64) -> Result<Option<u32>, Error> {
        let result = self.first_svc_inner(slot, generation, now);
        self.noted(result)
    }
    #[inline(always)]
    fn first_svc_inner(&mut self, slot: usize, generation: u32, now: u64) -> Result<Option<u32>, Error> {
        self.validate(slot, generation)?;
        let task = &mut self.tasks[slot];
        if task.epoch.flags & RESPONSE == 0 { return Ok(None); }
        if task.epoch.flags & SELECTED == 0 || task.epoch.flags & QUEUED != 0 { return Err(Error::NotSelected); }
        let upper = elapsed(task.epoch.response_since, now)?;
        let completed = self.totals.responses_completed.checked_add(1).ok_or(Error::CounterSaturated)?;
        task.responded.record(upper, RESPONSE_BUDGET_US)?;
        self.totals.responses_completed = completed;
        task.epoch.flags = BOUND;
        if upper > RESPONSE_BUDGET_US { self.faults.budget(); }
        Ok(Some(upper))
    }
    pub fn retire(&mut self, slot: usize, generation: u32) -> Result<(), Error> {
        let result = self.retire_inner(slot, generation);
        self.noted(result)
    }
    fn retire_inner(&mut self, slot: usize, generation: u32) -> Result<(), Error> {
        self.validate(slot, generation)?;
        let task = &mut self.tasks[slot];
        let queued = u32::from(task.epoch.flags & QUEUED != 0);
        let response = u32::from(task.epoch.flags & RESPONSE != 0);
        let cancelled_queued = self.totals.cancelled_queued.checked_add(queued).ok_or(Error::CounterSaturated)?;
        let cancelled_response = self.totals.cancelled_response.checked_add(response).ok_or(Error::CounterSaturated)?;
        self.totals.cancelled_queued = cancelled_queued;
        self.totals.cancelled_response = cancelled_response;
        if queued + response != 0 { self.faults.flags |= CANCELLED_FAULT; }
        task.epoch.flags = 0;
        Ok(())
    }
    #[inline(never)]
    pub fn check_deadlines(&mut self, now: u64) -> Result<u32, Error> {
        let result = self.check_deadlines_inner(now);
        self.noted(result)
    }
    #[inline(always)]
    fn check_deadlines_inner(&mut self, now: u64) -> Result<u32, Error> {
        let mut due = 0u32;
        for (slot, task) in self.tasks.iter().enumerate() {
            if task.epoch.flags & RESPONSE != 0 {
                let upper = elapsed(task.epoch.response_since, now)?;
                if upper > RESPONSE_BUDGET_US && task.epoch.flags & OVERDUE == 0 {
                    due |= 1 << slot;
                }
            }
        }
        let count = due.count_ones();
        let overdue = self.totals.overdue.checked_add(count).ok_or(Error::CounterSaturated)?;
        for (slot, task) in self.tasks.iter_mut().enumerate() {
            if due & (1 << slot) != 0 { task.epoch.flags |= OVERDUE; }
        }
        self.totals.overdue = overdue;
        if count != 0 { self.faults.budget(); }
        Ok(count)
    }
    #[inline(always)]
    pub fn readiness(&self) -> Readiness {
        let histograms_conserved=self.histograms_match();
        let(mut queued,mut responses,mut observed_tasks)=(0u32,0u32,0u32);
        for task in &self.tasks {
            // Each tally is at most APP_TASKS=5, independent of counter values.
            queued=queued.wrapping_add(u32::from(task.epoch.flags&QUEUED!=0));
            responses=responses.wrapping_add(u32::from(task.epoch.flags&RESPONSE!=0));
            let selected=task.selected.bins.iter().any(|&n|n!=0);
            let responded=task.responded.bins.iter().any(|&n|n!=0);
            observed_tasks=observed_tasks.wrapping_add(u32::from(selected&&responded));
        }
        let totals = &self.totals;
        // Subtract nonnegative terms from the u32 target; underflow is a failed
        // equality, never a wrapped sum that could hide a corrupted counter.
        let conserved = totals.published.checked_sub(totals.selected)
                .and_then(|n|n.checked_sub(totals.cancelled_queued))==Some(queued)
            && totals.responses_started.checked_sub(totals.responses_completed)
                .and_then(|n|n.checked_sub(totals.cancelled_response))==Some(responses)
            && totals.published.checked_sub(totals.responses_started)==Some(totals.coalesced)
            && histograms_conserved;
        Readiness { queued, responses, conserved, observed_tasks,
            drained_without_faults: conserved && queued == 0 && responses == 0 && self.faults.is_clear() }
    }
    #[inline(always)]
    fn histograms_match(&self)->bool {
        self.histogram_matches(false,self.totals.selected)
            &&self.histogram_matches(true,self.totals.responses_completed)
    }
    #[inline(never)]
    fn histogram_matches(&self,responded:bool,remaining:u32)->bool {
        // Check every bin without a per-bin rejection branch. The fixed geometry
        // bounds the exact sum even for corrupted bins, so overflow cannot hide.
        const _: () = assert!((APP_TASKS as u128) * (BINS as u128) * (u32::MAX as u128)
            <= u64::MAX as u128);
        let mut total=0u64;
        for task in &self.tasks {
            let histogram=if responded{&task.responded}else{&task.selected};
            for &n in &histogram.bins {
                total+=u64::from(n);
            }
        }
        total==u64::from(remaining)
    }
}
const _:()=assert!(APP_TASKS<=u32::BITS as usize);

// Geometry only: architecture code must own/borrow each independently written
// bank separately, never create concurrent &mut references to this aggregate.
pub struct StorageLayout {
    pub svc: SvcBank,
    pub masks: [MaskBank; MASK_CONTEXTS],
    pub ready: ReadyBank,
}
const _: () = assert!(core::mem::size_of::<StorageLayout>() <= 4_000);

#[cfg(test)]
mod overflow_tests {
    use super::*;
    fn readiness_reference(bank:&ReadyBank)->Readiness {
            let(mut queued,mut responses,mut observed)=(0u32,0u32,0u32);
            let(mut selected,mut responded)=(0u64,0u64);
            for task in &bank.tasks {
                queued+=u32::from(task.epoch.flags&QUEUED!=0);
                responses+=u32::from(task.epoch.flags&RESPONSE!=0);
                let a:u64=task.selected.bins.iter().map(|&n|u64::from(n)).sum();
                let b:u64=task.responded.bins.iter().map(|&n|u64::from(n)).sum();
                selected+=a;responded+=b;observed+=u32::from(a!=0&&b!=0);
            }
            let t=&bank.totals;
            let conserved=u64::from(t.published)==u64::from(t.selected)+u64::from(t.cancelled_queued)+u64::from(queued)
                &&u64::from(t.responses_started)==u64::from(t.responses_completed)+u64::from(t.cancelled_response)+u64::from(responses)
                &&u64::from(t.published)==u64::from(t.responses_started)+u64::from(t.coalesced)
                &&u64::from(t.selected)==selected&&u64::from(t.responses_completed)==responded;
            Readiness{queued,responses,conserved,observed_tasks:observed,
                drained_without_faults:conserved&&queued==0&&responses==0&&bank.faults.is_clear()}
    }
    #[test]
    fn staged_readiness_matches_combined_wide_reference() {
        let mut seed=0x53e1_70a9u32;
        let(mut valid,mut invalid)=(0,0);
        for case in 0..1024 {
            let mut bank=ReadyBank::new();
            for slot in 0..APP_TASKS {
                seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);
                bank.bind(slot,1).unwrap();
                if seed&1!=0{bank.publish(slot,1,100).unwrap();}
                if bank.queued(slot)&&seed&2!=0 {
                    bank.selected(slot,1,101).unwrap();
                    if seed&4!=0 {bank.first_svc(slot,1,102).unwrap();}
                    if seed&8!=0 {bank.publish(slot,1,103).unwrap();}
                }
                if seed&16!=0 {bank.retire(slot,1).unwrap();}
            }
            if case%4==0 {bank.tasks[case%APP_TASKS].selected.bins[case%BINS]=u32::MAX;}
            let expected=readiness_reference(&bank);
            if expected.conserved{valid+=1}else{invalid+=1}
            assert_eq!(bank.readiness(),expected);
        }
        assert!(valid>0&&invalid>0);
    }
    #[test]
    fn histogram_residuals_match_wide_sums_at_u32_boundaries() {
        for selected in [0,1,5,1<<31,u32::MAX-1,u32::MAX] {
            for responded in [0,1,5,1<<31,u32::MAX-1,u32::MAX] {
                let mut bank=ReadyBank::new();
                bank.totals.selected=selected;bank.totals.responses_completed=responded;
                let(mut a,mut b)=(selected,responded);
                for (i,task) in bank.tasks.iter_mut().enumerate() {
                    let n=(APP_TASKS-i)as u32;
                    task.selected.bins[i]=a/n;a-=a/n;
                    task.responded.bins[BINS-1-i]=b/n;b-=b/n;
                }
                assert_eq!((a,b),(0,0));
                assert!(bank.histograms_match());
                // Adding one to a previously empty bin must reject MAX+1 too.
                bank.tasks[0].selected.bins[BINS-1]=1;
                assert!(!bank.histograms_match());
                bank.tasks[0].selected.bins[BINS-1]=0;
                bank.tasks[0].responded.bins[0]=1;
                assert!(!bank.histograms_match());
                bank.tasks[0].responded.bins[0]=0;
                if selected!=0 {
                    let h=bank.tasks.iter_mut().find(|t|t.selected.bins.iter().any(|&n|n!=0)).unwrap();
                    *h.selected.bins.iter_mut().find(|n|**n!=0).unwrap()-=1;
                    assert!(!bank.histograms_match());
                }
                assert!(bank.faults.is_clear());
            }
        }
    }
    #[test]
    fn residual_balances_match_wide_reference_without_wrapped_false_positives() {
        for n in [0,1,5,1<<31,u32::MAX-1,u32::MAX] {
            for queued in 0..=APP_TASKS {
                for pending in 0..=APP_TASKS {
                    let mut bank=ReadyBank::new();
                    bank.tasks[0].selected.bins[0]=n;
                    bank.tasks[0].responded.bins[0]=n;
                    for i in 0..APP_TASKS {
                        bank.tasks[i].epoch.flags=BOUND|if i<queued{QUEUED}else{0}|if i<pending{RESPONSE}else{0};
                    }
                    for variant in 0..8 {
                        bank.tasks[APP_TASKS-1].selected.bins[BINS-1]=0;
                        bank.tasks[APP_TASKS-1].responded.bins[BINS-1]=0;
                        bank.totals=Totals{published:n.wrapping_add(queued as u32),selected:n,
                            responses_started:n.wrapping_add(pending as u32),responses_completed:n,
                            coalesced:(queued as u32).wrapping_sub(pending as u32),
                            cancelled_queued:0,cancelled_response:0,overdue:0};
                        match variant {
                            1=>bank.totals.cancelled_queued=1,
                            2=>bank.totals.cancelled_response=1,
                            3=>bank.totals.coalesced=u32::MAX,
                            4=>bank.totals.published=u32::MAX,
                            5=>bank.totals.responses_started=0,
                            6=>bank.tasks[APP_TASKS-1].selected.bins[BINS-1]=u32::MAX,
                            7=>bank.tasks[APP_TASKS-1].responded.bins[BINS-1]=u32::MAX,
                            _=>{},
                        }
                        assert_eq!(bank.readiness(),readiness_reference(&bank));
                    }
                }
            }
        }
    }
    #[test]
    fn deadline_bitmap_matches_transactional_boolean_reference() {
        let mut seed=0x72c4_319bu32;
        for case in 0..2048 {
            let mut bank=ReadyBank::new();
            let now=100_000u64;
            let old_total=if case%17==0{u32::MAX}else{case as u32};
            bank.totals.overdue=old_total;
            for (slot,task) in bank.tasks.iter_mut().enumerate() {
                seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);
                task.epoch.flags=BOUND|if seed&1!=0{RESPONSE}else{0}|if seed&2!=0{OVERDUE}else{0};
                task.epoch.response_since=match (case+slot)%11 {
                    0=>now+1,
                    1=>now-u64::from(RESPONSE_BUDGET_US-1),
                    2=>now-u64::from(RESPONSE_BUDGET_US),
                    _=>now-u64::from(seed%30_000),
                };
            }
            let old_flags:[u32;APP_TASKS]=core::array::from_fn(|i|bank.tasks[i].epoch.flags);
            let expected=(|| {
                let mut due=[false;APP_TASKS];
                for (i,t) in bank.tasks.iter().enumerate() {
                    if t.epoch.flags&RESPONSE!=0 {
                        let delta=now.checked_sub(t.epoch.response_since).ok_or(Error::ClockReversed)?;
                        let upper=u32::try_from(delta).map_err(|_|Error::SpanTooLong)?
                            .checked_add(1).ok_or(Error::SpanTooLong)?;
                        due[i]=upper>RESPONSE_BUDGET_US&&t.epoch.flags&OVERDUE==0;
                    }
                }
                let count=due.iter().filter(|&&n|n).count()as u32;
                old_total.checked_add(count).ok_or(Error::CounterSaturated)?;
                Ok((count,due))
            })();
            let actual=bank.check_deadlines(now);
            assert_eq!(actual,expected.as_ref().map(|(n,_)|*n).map_err(|e|*e));
            match expected {
                Ok((count,due))=> {
                    assert_eq!(bank.totals.overdue,old_total+count);
                    assert_eq!(bank.faults.rejected_samples(),0);
                    for i in 0..APP_TASKS{assert_eq!(bank.tasks[i].epoch.flags,old_flags[i]|if due[i]{OVERDUE}else{0});}
                },
                Err(_)=> {
                    assert_eq!(bank.totals.overdue,old_total);
                    assert_eq!(bank.faults.rejected_samples(),1);
                    assert_eq!(core::array::from_fn::<_,APP_TASKS,_>(|i|bank.tasks[i].epoch.flags),old_flags);
                },
            }
        }
    }
    #[test]
    fn all_maximum_bins_have_an_exact_nonwrapping_aggregate() {
        let mut h=Histogram::new();h.bins=[u32::MAX;BINS];
        assert_eq!(h.count(),u64::from(u32::MAX)*BINS as u64);
    }
    #[test]
    fn maximum_readonly_rows_reject_conservation_without_overflow_or_panic() {
        let mut b=ReadyBank::new();
        for task in &mut b.tasks {
            task.selected.bins=[u32::MAX;BINS];task.responded.bins=[u32::MAX;BINS];
        }
        let r=b.readiness();
        assert!(!r.conserved && !r.drained_without_faults);
        assert_eq!(r.observed_tasks,APP_TASKS as u32);
    }
    #[test]
    fn histogram_saturation_is_atomic() {
        let mut h = Histogram::new();
        h.bins[0] = u32::MAX;
        assert_eq!(h.record(1, 100), Err(Error::CounterSaturated));
        assert_eq!(h.maximum(), 0);
        assert_eq!(h.count(), u64::from(u32::MAX));
    }
    #[test]
    fn exceeded_saturation_does_not_accept_a_partial_sample() {
        let mut h = Histogram::new();
        h.exceeded = u32::MAX;
        assert_eq!(h.record(101, 100), Err(Error::CounterSaturated));
        assert_eq!(h.count(), 0);
        assert_eq!(h.maximum(), 0);
    }
    #[test]
    fn svc_outcome_overflow_is_sticky_and_does_not_update_histogram() {
        let mut bank = SvcBank::new();
        bank.classes[1].rejected = u32::MAX;
        let start = Stamp { micros: 0, cycles: 0 };
        let end = Stamp { micros: 1, cycles: 84 };
        assert_eq!(bank.record(1, Outcome::Rejected, start, end, Scale::for_hz(84_000_000).unwrap()), Err(Error::CounterSaturated));
        assert_eq!(bank.class(1).histogram().count(), 0);
        assert!(!bank.faults().is_clear());
    }
    #[test]
    fn publish_counter_overflow_does_not_hide_pending_epoch() {
        let mut bank = ReadyBank::new();
        bank.bind(0, 1).unwrap();
        bank.totals.published = u32::MAX;
        assert_eq!(bank.publish(0, 1, 0), Err(Error::CounterSaturated));
        assert_eq!(bank.readiness().queued, 0);
        assert_eq!(bank.readiness().responses, 0);
        assert!(!bank.faults().is_clear());
    }
}

pub(crate) const MASK_ACTIVE_OFFSET:usize=core::mem::offset_of!(MaskBank,epoch.active);
const _:()=assert!(MASK_ACTIVE_OFFSET&1==0
    &&core::mem::offset_of!(MaskBank,epoch.publishing)==MASK_ACTIVE_OFFSET+1);

#[cfg(test)]
mod nested_reference_contract {
    use super::*;
    #[test]
    fn packed_active_publishing_matches_only_stateless_nested_success() {
        assert_eq!(core::mem::size_of::<MaskBank>(),112);
        assert_eq!(MASK_ACTIVE_OFFSET,12);
        for active in [false,true] {for publishing in [false,true] {
            let mut bank=MaskBank::new();
            bank.epoch.active=active;bank.epoch.publishing=publishing;
            let original=MaskBank{
                epoch:MaskEpoch{active,publishing,micros:0,cycles:0},..MaskBank::new()
            };
            let predicate=u16::from_le_bytes([u8::from(active),u8::from(publishing)])==1;
            assert_eq!(predicate,bank.begin(1,Stamp{micros:0,cycles:0})==Ok(false));
            if predicate{assert_eq!(bank,original);}
        }}
    }
}
