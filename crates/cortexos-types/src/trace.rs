//! Static instrumentation points. Implementations must be bounded and nonblocking.

use crate::wait::{Outcome, WaitKey};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskKind {
    Primask,
    Basepri,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitTraceKind {
    Begin,
    Complete(Outcome),
}

pub trait TraceSink {
    fn on_irq_mask_enter(kind: MaskKind);
    fn on_irq_mask_exit(kind: MaskKind);
    fn on_svc_enter(selector: u32);
    fn on_svc_exit(selector: u32, status: u32);
    fn on_context_switch(from: usize, to: usize);
    fn on_wait_event(pid: usize, key: WaitKey, event: WaitTraceKind);
}

pub struct NoopTrace;

impl TraceSink for NoopTrace {
    #[inline(always)]
    fn on_irq_mask_enter(_: MaskKind) {}
    #[inline(always)]
    fn on_irq_mask_exit(_: MaskKind) {}
    #[inline(always)]
    fn on_svc_enter(_: u32) {}
    #[inline(always)]
    fn on_svc_exit(_: u32, _: u32) {}
    #[inline(always)]
    fn on_context_switch(_: usize, _: usize) {}
    #[inline(always)]
    fn on_wait_event(_: usize, _: WaitKey, _: WaitTraceKind) {}
}

#[cfg(not(feature = "trace-counters"))]
pub type ActiveTrace = NoopTrace;

#[cfg(feature = "trace-counters")]
pub use counters::{CounterTrace, TraceSnapshot};
#[cfg(feature = "trace-counters")]
pub type ActiveTrace = CounterTrace;

#[cfg(feature = "trace-counters")]
mod counters {
    use super::*;
    use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

    pub struct CounterTrace;

    // Keep storage, snapshot and reset in lockstep. Each counter wraps at 2^32.
    macro_rules! counters {
        ($($field:ident),+ $(,)?) => {
            #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
            pub struct TraceSnapshot {
                $(pub $field: u32,)+
            }

            #[cfg(feature = "mpu-bench")]
            impl TraceSnapshot {
                pub const WIRE_BYTES: usize = 11 * 4;

                pub fn encode(self) -> [u8; Self::WIRE_BYTES] {
                    crate::health::encode(&[$(self.$field,)+])
                }

                pub fn decode(bytes: &[u8]) -> Option<Self> {
                    let [$($field,)+] = crate::health::decode(bytes)?;
                    Some(Self { $($field,)+ })
                }
            }

            struct Counters {
                $($field: AtomicU32,)+
            }

            static COUNTERS: Counters = Counters {
                $($field: AtomicU32::new(0),)+
            };

            impl CounterTrace {
                /// Independent samples, not a transaction across interrupt contexts.
                pub fn snapshot() -> TraceSnapshot {
                    TraceSnapshot {
                        $($field: COUNTERS.$field.load(Relaxed),)+
                    }
                }

                /// Reset each counter independently. Quiesce producers for an exact epoch.
                pub fn reset() {
                    $(COUNTERS.$field.store(0, Relaxed);)+
                }
            }
        };
    }

    counters!(
        irq_mask_basepri,
        irq_mask_primask,
        svc_enter,
        svc_exit,
        svc_errors,
        context_switches,
        wait_begin,
        wait_granted,
        wait_timed_out,
        wait_cancelled,
        wait_failed,
    );

    impl TraceSink for CounterTrace {
        #[inline(always)]
        fn on_irq_mask_enter(kind: MaskKind) {
            let counter = match kind {
                MaskKind::Basepri => &COUNTERS.irq_mask_basepri,
                MaskKind::Primask => &COUNTERS.irq_mask_primask,
            };
            counter.fetch_add(1, Relaxed);
        }

        // Count mask scopes once, at entry, including nested scopes.
        #[inline(always)]
        fn on_irq_mask_exit(_: MaskKind) {}

        #[inline]
        fn on_svc_enter(_: u32) {
            COUNTERS.svc_enter.fetch_add(1, Relaxed);
        }

        #[inline]
        fn on_svc_exit(_: u32, status: u32) {
            COUNTERS.svc_exit.fetch_add(1, Relaxed);
            if status != 0 {
                COUNTERS.svc_errors.fetch_add(1, Relaxed);
            }
        }

        #[inline]
        fn on_context_switch(_: usize, _: usize) {
            COUNTERS.context_switches.fetch_add(1, Relaxed);
        }

        #[inline]
        fn on_wait_event(_: usize, _: WaitKey, event: WaitTraceKind) {
            let counter = match event {
                WaitTraceKind::Begin => &COUNTERS.wait_begin,
                WaitTraceKind::Complete(Outcome::Granted) => &COUNTERS.wait_granted,
                WaitTraceKind::Complete(Outcome::TimedOut) => &COUNTERS.wait_timed_out,
                WaitTraceKind::Complete(Outcome::Cancelled) => &COUNTERS.wait_cancelled,
                WaitTraceKind::Complete(Outcome::Failed) => &COUNTERS.wait_failed,
            };
            counter.fetch_add(1, Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{syscall_abi::Operation, wait::WaitKind};

    #[test]
    fn noop_covers_all_anchors_without_storage() {
        assert_eq!(size_of::<NoopTrace>(), 0);
        #[cfg(not(feature = "trace-counters"))]
        let _: ActiveTrace = NoopTrace;
        let selector = Operation::SignalWait.selector();
        let key = WaitKey {
            object: 0,
            kind: WaitKind::Signal,
        };
        NoopTrace::on_svc_enter(selector);
        NoopTrace::on_irq_mask_enter(MaskKind::Basepri);
        NoopTrace::on_wait_event(1, key, WaitTraceKind::Begin);
        NoopTrace::on_irq_mask_exit(MaskKind::Basepri);
        NoopTrace::on_svc_exit(selector, 0);
        NoopTrace::on_context_switch(1, 2);
        NoopTrace::on_wait_event(1, key, WaitTraceKind::Complete(Outcome::Granted));
    }

    #[cfg(feature = "trace-counters")]
    #[test]
    fn active_counters_track_distinct_events_and_reset() {
        ActiveTrace::reset();
        assert_eq!(ActiveTrace::snapshot(), TraceSnapshot::default());
        for mask in [MaskKind::Basepri, MaskKind::Primask, MaskKind::Basepri] {
            ActiveTrace::on_irq_mask_enter(mask);
            ActiveTrace::on_irq_mask_exit(mask);
        }
        let selector = Operation::SignalWait.selector();
        ActiveTrace::on_svc_enter(selector);
        ActiveTrace::on_svc_exit(selector, 0);
        ActiveTrace::on_svc_enter(selector);
        ActiveTrace::on_svc_exit(selector, 1);
        ActiveTrace::on_svc_enter(selector);
        ActiveTrace::on_context_switch(1, 2);
        let key = WaitKey {
            object: 0,
            kind: WaitKind::Signal,
        };
        for (i, outcome) in [
            Outcome::Granted,
            Outcome::TimedOut,
            Outcome::Cancelled,
            Outcome::Failed,
        ]
        .into_iter()
        .enumerate()
        {
            for _ in 0..=i {
                ActiveTrace::on_wait_event(1, key, WaitTraceKind::Begin);
                ActiveTrace::on_wait_event(1, key, WaitTraceKind::Complete(outcome));
            }
        }
        assert_eq!(
            ActiveTrace::snapshot(),
            TraceSnapshot {
                irq_mask_basepri: 2,
                irq_mask_primask: 1,
                svc_enter: 3,
                svc_exit: 2,
                svc_errors: 1,
                context_switches: 1,
                wait_begin: 10,
                wait_granted: 1,
                wait_timed_out: 2,
                wait_cancelled: 3,
                wait_failed: 4,
            }
        );
        #[cfg(feature = "mpu-bench")]
        {
            let snapshot = ActiveTrace::snapshot();
            assert_eq!(TraceSnapshot::decode(&snapshot.encode()), Some(snapshot));
            assert_eq!(TraceSnapshot::decode(&[]), None);
        }
        ActiveTrace::reset();
        assert_eq!(ActiveTrace::snapshot(), TraceSnapshot::default());
    }
}
