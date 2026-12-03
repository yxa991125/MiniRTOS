//! Controlled live-register perturbation; the real hardware frame is unchanged.
use core::sync::atomic::{AtomicU32,Ordering};
use cortex_m_semihosting::hprintln;
use crate::task::{critical::free,domain::TaskPrivilege,scheduler};

static ENDS:AtomicU32=AtomicU32::new(0);
#[unsafe(no_mangle)]
static __qemu_svc_entry_live_r0:AtomicU32=AtomicU32::new(u32::MAX);

#[unsafe(no_mangle)]
extern "C" fn __qemu_svc_entry_scratch(sp:*const u32,exc:u32)->u32 {
    let count=free(|_| {
        assert_eq!(exc,0xffff_fffd);
        assert!(matches!(scheduler::current_privilege(),Some(TaskPrivilege::Protected(_))));
        assert!(scheduler::current_stack_contains(sp as usize,32));
        let selector=unsafe{sp.read_volatile()};
        if selector!=251{return 0}
        let count=ENDS.fetch_add(1,Ordering::Relaxed)+1;
        assert_eq!(unsafe{sp.read_volatile()},selector);
        count
    });
    if count==1 {
        hprintln!("SVC_ENTRY_SCRATCH_ARMED saved_r0=251 action=clear-live-r0 frame_unchanged=true source=test-io target_timing=false");
    }
    u32::from(count!=0)
}

pub fn rejection(word:u32) {
    hprintln!("SVC_ENTRY_SCRATCH_REJECT reason={} ends={} live_r0={} saved_r0=251 source=test-io target_timing=false",
        (word>>28)&7,ENDS.load(Ordering::Relaxed),__qemu_svc_entry_live_r0.load(Ordering::Acquire));
}

pub fn ordinary_selector(selector:u32) {
    if selector==250 || selector==251 {
        hprintln!("SVC_ENTRY_SCRATCH_MISROUTED saved_r0={} live_r0={} ends={} frame_unchanged=true source=test-io target_timing=false",
            selector,__qemu_svc_entry_live_r0.load(Ordering::Acquire),ENDS.load(Ordering::Relaxed));
    }
}

pub fn report() {
    let ends=ENDS.load(Ordering::Relaxed);
    assert!(ends>0);
    assert_eq!(__qemu_svc_entry_live_r0.load(Ordering::Acquire),0);
    hprintln!("TIMING_SVC_ENTRY_SCRATCH ends={} live_r0=0 saved_r0=251 frame_unchanged=true source=test-io target_timing=false",ends);
}
