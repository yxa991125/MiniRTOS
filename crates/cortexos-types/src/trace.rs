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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{syscall_abi::Operation, wait::WaitKind};

    #[test]
    fn noop_covers_all_anchors_without_storage() {
        assert_eq!(size_of::<NoopTrace>(), 0);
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
}
