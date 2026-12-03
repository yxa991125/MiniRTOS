//! Fixed window admission/drain control; frozen is immutable, not a PASS.
#![forbid(unsafe_code)]
use core::sync::atomic::{AtomicU8, AtomicU16, AtomicU32, Ordering};
pub const OFF:u32=0; pub const BUILDING:u32=1; pub const CAPTURE:u32=2;
pub const DRAIN:u32=3; pub const FROZEN:u32=4;
pub const DRAIN_US:u64=1_000_000;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum DrainProgress { Invalid, Pending, Drained }
impl DrainProgress {
    #[inline(always)]
    fn from_counts(queued:u32,responses:u32,conserved:bool)->Self {
        if !conserved{Self::Invalid}
        else if queued==0&&responses==0{Self::Drained}
        else{Self::Pending}
    }
}
#[repr(C,align(8))]
pub struct WindowStorage<const OWNER_SLOTS: usize> {
    svc_lo:AtomicU32,svc_hi:AtomicU32,svc_cycles:AtomicU32,
    end_lo:AtomicU32,end_hi:AtomicU32,
    phase:AtomicU8,invalid:AtomicU8,
    owners:[AtomicU8;OWNER_SLOTS],
    // For seven owners this occupies the last byte of original alignment padding.
    svc_published_cycles_64:AtomicU8,
    svc_observed_cycles:AtomicU16,
}
pub type Window = WindowStorage<7>;
impl<const OWNER_SLOTS: usize> WindowStorage<OWNER_SLOTS> {
    pub const fn new()->Self {Self{phase:AtomicU8::new(OFF as u8),invalid:AtomicU8::new(0),
        svc_lo:AtomicU32::new(0),svc_hi:AtomicU32::new(0),svc_cycles:AtomicU32::new(0),
        end_lo:AtomicU32::new(0),end_hi:AtomicU32::new(0),
        owners:[const{AtomicU8::new(0)};OWNER_SLOTS],svc_published_cycles_64:AtomicU8::new(0),
        svc_observed_cycles:AtomicU16::new(0)}}
    pub fn phase(&self)->u32 {u32::from(self.phase.load(Ordering::Acquire))}
    pub fn svc_cost_raw_cycles(&self)->u16 {self.svc_observed_cycles.load(Ordering::Acquire)}
    pub fn svc_cost_max_cycles(&self)->Option<u16> {
        if self.phase()!=FROZEN||self.failed(){return None}
        let cycles=self.svc_cost_raw_cycles();
        (cycles!=0&&cycles!=u16::MAX).then_some(cycles)
    }
    /// Upper-rounded maximum through the original cost publisher, not complete
    /// exception latency. The new publisher and exception return remain outside.
    pub fn svc_published_max_cycles(&self)->Option<u32> {
        if self.phase()!=FROZEN||self.failed(){return None}
        let units=self.svc_published_cycles_64.load(Ordering::Acquire);
        (units!=0&&units!=u8::MAX).then_some(u32::from(units)*64)
    }
    pub fn failed(&self)->bool {self.invalid.load(Ordering::Acquire)!=0}
    pub fn fail(&self){if self.phase()!=FROZEN{self.invalid.store(1,Ordering::Release)}}
    pub fn ready_admitted(&self)->bool {matches!(self.phase(),BUILDING|CAPTURE)}
    pub fn begin(&self,start:u64,span:u32)->bool {
        if self.phase.compare_exchange(OFF as u8,BUILDING as u8,Ordering::AcqRel,Ordering::Acquire).is_err(){self.fail();return false}
        let Some(end)=start.checked_add(u64::from(span)) else{self.fail();return false};
        self.set_end(end);true
    }
    pub fn runtime(&self)->bool {
        let ok=self.phase.compare_exchange(BUILDING as u8,CAPTURE as u8,Ordering::AcqRel,Ordering::Acquire).is_ok();
        if !ok{self.fail()} ok
    }
    pub fn owner(&self,index:usize)->bool {self.owners[index].load(Ordering::Acquire)!=0}
    /// Context owner only; admission occurs while IRQs are masked or in SVC0.
    pub fn claim(&self,index:usize)->bool {
        if self.phase()!=CAPTURE{return false}
        if self.owner(index){self.fail();return false}
        self.owners[index].store(if index==6{0xe0}else{1},Ordering::Release);true
    }
    pub fn release(&self,index:usize){self.owners[index].store(0,Ordering::Release)}
    /// SVC0 is the unique writer. Its start stays in kernel RAM, not on MSP.
    #[inline(always)]
    pub fn svc_started(&self,micros:u64,cycles:u32)->bool {
        if self.owners[6].load(Ordering::Acquire)!=0xe0{self.fail();return false}
        self.svc_lo.store(micros as u32,Ordering::Relaxed);
        self.svc_hi.store((micros>>32)as u32,Ordering::Relaxed);
        self.svc_cycles.store(cycles,Ordering::Relaxed);
        self.owners[6].store(0xa0,Ordering::Release);true
    }
    #[inline(always)]
    pub fn svc_result(&self,operation:u32,outcome:u32)->bool {
        let owner=self.owners[6].load(Ordering::Acquire);
        if owner==0{return false}
        if owner==0xe0||operation>29||outcome>2{self.fail();return false}
        self.owners[6].store(0x80|operation as u8|((outcome as u8)<<5),Ordering::Release);true
    }
    #[inline(always)]
    pub fn svc_sample(&self)->Option<(u64,u32,u32)> {
        let owner=self.owners[6].load(Ordering::Acquire);
        if owner==0||owner==0xe0{return None}
        Some((u64::from(self.svc_lo.load(Ordering::Relaxed))|
            (u64::from(self.svc_hi.load(Ordering::Relaxed))<<32),
            self.svc_cycles.load(Ordering::Relaxed),
            u32::from(owner&31)|(u32::from((owner>>5)&3)<<8)))
    }
    fn set_end(&self,end:u64){self.end_lo.store(end as u32,Ordering::Relaxed);self.end_hi.store((end>>32)as u32,Ordering::Relaxed)}
    pub fn end(&self)->u64 {u64::from(self.end_lo.load(Ordering::Relaxed))|(u64::from(self.end_hi.load(Ordering::Relaxed))<<32)}
    /// Read only under the same tick exclusion as service and the READY bank.
    /// Before drain, service discards progress without checking conservation.
    #[inline(always)]
    pub fn needs_drain_progress(&self,now:u64)->bool {
        let phase=self.phase();
        phase==DRAIN || (phase==CAPTURE && (self.failed() || now>=self.end()))
    }
    /// Unique tick owner, inside the existing scheduler critical section.
    #[inline(always)]
    pub fn service(&self,now:u64,queued:u32,responses:u32,conserved:bool) {
        self.service_progress(DrainProgress::from_counts(queued,responses,conserved),now);
    }
    #[inline(never)]
    fn service_progress(&self,progress:DrainProgress,now:u64) {
        if self.phase()==CAPTURE&&(self.failed()||now>=self.end()) {
            self.set_end(now);self.phase.store(DRAIN as u8,Ordering::Release);
        }
        if self.phase()!=DRAIN{return}
        let overdue=now.checked_sub(self.end()).is_none_or(|n|n>DRAIN_US);
        if overdue||progress==DrainProgress::Invalid{self.fail()}
        if self.owners.iter().any(|n|n.load(Ordering::Acquire)!=0){return}
        if self.failed()||progress==DrainProgress::Drained{self.phase.store(FROZEN as u8,Ordering::Release)}
    }
}
const _:()=assert!(core::mem::size_of::<Window>()==32);
const _:()=assert!(core::mem::size_of::<WindowStorage<8>>()==40);
pub(crate) const SVC_PUBLISHED_OFFSET:usize=core::mem::offset_of!(Window,svc_published_cycles_64);
pub(crate) const SVC_COST_OFFSET:usize=core::mem::offset_of!(Window,svc_observed_cycles);
pub(crate) const SVC_OWNER_OFFSET:usize=core::mem::offset_of!(Window,owners)+6;
pub(crate) const INVALID_OFFSET:usize=core::mem::offset_of!(Window,invalid);
pub(crate) const PHASE_OFFSET:usize=core::mem::offset_of!(Window,phase);
const _:()=assert!(SVC_COST_OFFSET==30&&SVC_OWNER_OFFSET==28&&INVALID_OFFSET==21&&SVC_PUBLISHED_OFFSET==29);
const _:()=assert!(PHASE_OFFSET==20);

#[cfg(test)]
mod progress_tests {
    use super::*;
    #[test]
    fn cost_observation_reuses_padding_without_changing_prefix_offsets() {
        assert_eq!(core::mem::size_of::<Window>(),32);
        assert_eq!(core::mem::size_of::<WindowStorage<8>>(),40);
        assert_eq!(core::mem::align_of::<Window>(),8);
        assert_eq!((SVC_COST_OFFSET,SVC_OWNER_OFFSET,INVALID_OFFSET),(30,28,21));
        assert_eq!(core::mem::offset_of!(Window,svc_cycles),8);
        assert_eq!(core::mem::offset_of!(Window,phase),20);
        assert_eq!(SVC_PUBLISHED_OFFSET,29);
    }
    #[test]
    fn publication_observation_requires_freeze_validity_and_unsaturated_units() {
        for units in 0..=255 {
            let w=Window::new();assert!(w.begin(0,1)&&w.runtime()&&w.claim(6));
            w.svc_published_cycles_64.store(units,Ordering::Relaxed);
            assert_eq!(w.svc_published_max_cycles(),None);
            w.service(1,0,0,true);assert_eq!(w.phase(),DRAIN);
            w.release(6);w.service(1,0,0,true);
            assert_eq!(w.svc_published_max_cycles(),
                if units==0||units==255{None}else{Some(u32::from(units)*64)});
        }
        let w=Window::new();assert!(w.begin(0,1)&&w.runtime());
        w.svc_published_cycles_64.store(1,Ordering::Relaxed);w.fail();
        w.service(1,0,0,true);assert_eq!(w.svc_published_max_cycles(),None);
    }
    #[test]
    fn cost_observation_requires_freeze_and_a_nonzero_unsaturated_value() {
        let w=Window::new();assert_eq!(w.svc_cost_max_cycles(),None);
        assert!(w.begin(0,1)&&w.runtime());
        w.svc_observed_cycles.store(65534,Ordering::Relaxed);
        assert_eq!(w.svc_cost_max_cycles(),None);
        w.service(1,0,0,true);assert_eq!(w.svc_cost_max_cycles(),Some(65534));
        let empty=Window::new();assert!(empty.begin(0,1)&&empty.runtime());
        empty.service(1,0,0,true);assert_eq!(empty.svc_cost_max_cycles(),None);
    }
    #[test]
    fn saturated_cost_is_invalid_even_if_a_damaged_flag_is_clear() {
        let w=Window::new();assert!(w.begin(0,1)&&w.runtime());
        w.svc_observed_cycles.store(u16::MAX,Ordering::Relaxed);
        w.service(1,0,0,true);assert!(!w.failed());
        assert_eq!(w.svc_cost_max_cycles(),None);
    }
    #[test]
    fn svc_owner_blocks_freeze_until_cost_publication_and_release() {
        let w=Window::new();assert!(w.begin(0,1)&&w.runtime()&&w.claim(6));
        w.service(1,0,0,true);assert_eq!(w.phase(),DRAIN);
        w.svc_observed_cycles.store(100,Ordering::Relaxed);
        assert_eq!(w.svc_cost_max_cycles(),None);
        w.release(6);w.service(1,0,0,true);
        assert_eq!(w.svc_cost_max_cycles(),Some(100));
    }
    #[test]
    fn gated_progress_preserves_all_original_window_transitions() {
        fn snapshot(w:&Window)->(u32,bool,u64,Option<(u64,u32,u32)>,[u8;7]) {
            (w.phase(),w.failed(),w.end(),w.svc_sample(),
                core::array::from_fn(|i|w.owners[i].load(Ordering::Acquire)))
        }
        let mut skipped=0;
        let mut consumed=0;
        for phase in [OFF,BUILDING,CAPTURE,DRAIN,FROZEN] {
            for failed in [false,true] {for conserved in [false,true] {
                for queued in [0,1,u32::MAX] {for responses in [0,2,u32::MAX] {
                    for owners in [0,1,1<<4,1<<6,(1<<4)|(1<<6),127] {
                        for now in [0,99,100,101,100+DRAIN_US,101+DRAIN_US,u64::MAX] {
                            let gated=Window::new();let original=Window::new();
                            for w in [&gated,&original] {
                                w.set_end(100);w.phase.store(phase as u8,Ordering::Relaxed);
                                w.invalid.store(u8::from(failed),Ordering::Relaxed);
                                for i in 0..7 {
                                    w.owners[i].store(u8::from(owners&(1<<i)!=0),Ordering::Relaxed);
                                }
                            }
                            for step in 0..3 {
                                let time=now.wrapping_add(step);
                                let before=snapshot(&gated);
                                if gated.needs_drain_progress(time) {
                                    consumed+=1;
                                    gated.service(time,queued,responses,conserved);
                                } else {
                                    skipped+=1;
                                }
                                original.service(time,queued,responses,conserved);
                                assert_eq!(snapshot(&gated),snapshot(&original));
                                if !gated.needs_drain_progress(time) && before.0==FROZEN {
                                    assert_eq!(snapshot(&gated),before);
                                }
                                // A completed writer or a new failure between ticks must
                                // not be missed by the next guarded service call.
                                for w in [&gated,&original] {
                                    if step==0{for i in 0..7{w.release(i)}}
                                    if step==1{w.fail()}
                                }
                            }
                        }
                    }
                }}
            }}
        }
        assert!(skipped>0 && consumed>0);
    }
    #[test]
    fn drain_progress_is_required_on_exact_end_and_sticky_failure() {
        let w=Window::new();
        assert!(!w.needs_drain_progress(u64::MAX));
        assert!(w.begin(100,100));
        assert!(!w.needs_drain_progress(u64::MAX));
        assert!(w.runtime());
        assert!(!w.needs_drain_progress(199));
        assert!(w.needs_drain_progress(200));
        assert!(w.claim(4));
        w.service(200,1,1,true);
        assert!(w.needs_drain_progress(199));
        w.service(199,1,1,true);
        assert!(w.failed());
        assert!(w.needs_drain_progress(0));
        w.release(4);w.service(201,1,1,true);
        assert_eq!(w.phase(),FROZEN);
        assert!(!w.needs_drain_progress(u64::MAX));

        let w=Window::new();assert!(w.begin(100,100));assert!(w.runtime());
        w.fail();
        assert!(w.needs_drain_progress(150));
        w.service(150,0,0,false);
        assert_eq!(w.phase(),FROZEN);assert!(w.failed());
    }
    #[test]
    fn compact_progress_preserves_count_classification() {
        for q in [0,1,5,u32::MAX] {
            for r in [0,1,5,u32::MAX] {
                for conserved in [false,true] {
                    let p=DrainProgress::from_counts(q,r,conserved);
                    assert_eq!(p==DrainProgress::Invalid,!conserved);
                    if conserved{assert_eq!(p==DrainProgress::Drained,q==0&&r==0);}
                }
            }
        }
    }
    #[test]
    fn compact_service_matches_original_count_transition_in_all_phases() {
        fn reference(w:&Window,now:u64,q:u32,r:u32,conserved:bool) {
            if w.phase()==CAPTURE&&(w.failed()||now>=w.end()) {
                w.set_end(now);w.phase.store(DRAIN as u8,Ordering::Release);
            }
            if w.phase()!=DRAIN{return}
            let overdue=now.checked_sub(w.end()).is_none_or(|n|n>DRAIN_US);
            if overdue||!conserved{w.fail()}
            if w.owners.iter().any(|n|n.load(Ordering::Acquire)!=0){return}
            if w.failed()||(q==0&&r==0){w.phase.store(FROZEN as u8,Ordering::Release)}
        }
        for phase in [OFF,BUILDING,CAPTURE,DRAIN,FROZEN] {
            for q in [0,1,u32::MAX] {for r in [0,1,u32::MAX] {
                for conserved in [false,true] {for failed in [false,true] {
                    for owner in [None,Some(0),Some(6)] {
                        for now in [0,99,100,101,100+DRAIN_US,u64::MAX] {
                            let actual=Window::new();let expected=Window::new();
                            for w in [&actual,&expected] {
                                w.set_end(100);w.phase.store(phase as u8,Ordering::Relaxed);
                                w.invalid.store(u8::from(failed),Ordering::Relaxed);
                                if let Some(i)=owner{w.owners[i].store(1,Ordering::Relaxed);}
                            }
                            for time in [now,now.wrapping_add(1)] {
                                actual.service(time,q,r,conserved);reference(&expected,time,q,r,conserved);
                                assert_eq!((actual.phase(),actual.failed(),actual.end()),
                                    (expected.phase(),expected.failed(),expected.end()));
                                if let Some(i)=owner{assert_eq!(actual.owner(i),expected.owner(i));actual.release(i);expected.release(i);}
                            }
                        }
                    }
                }}
            }}
        }
    }
}
