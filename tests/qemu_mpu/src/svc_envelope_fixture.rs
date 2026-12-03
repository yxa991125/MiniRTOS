//! Read-only protocol observations around the real target SVC, with test I/O.
use core::sync::atomic::{AtomicBool,AtomicU32,Ordering};
use cortex_m_semihosting::hprintln;
use cortexos_timing_runtime as observer;
use observer::timing_window::{CAPTURE,DRAIN,FROZEN};
use crate::task::{domain::TaskPrivilege,scheduler};

static CALLS:AtomicU32=AtomicU32::new(0);
static ADMITTED:AtomicU32=AtomicU32::new(0);
static RETURNED:AtomicU32=AtomicU32::new(0);
static REJECTED:AtomicU32=AtomicU32::new(0);
static BLOCKED:AtomicU32=AtomicU32::new(0);
static FROZEN_CALLS:AtomicU32=AtomicU32::new(0);
static ROLES:AtomicU32=AtomicU32::new(0);
static FROZEN_WORD:AtomicU32=AtomicU32::new(0);
static FROZEN_HANDLER:[AtomicU32;2]=[const{AtomicU32::new(0)};2];
static FROZEN_WITNESS:[AtomicU32;4]=[const{AtomicU32::new(0)};4];
static FROZEN_ZERO_SWITCH:[AtomicU32;3]=[const{AtomicU32::new(0)};3];
static FROZEN_DEFERRED:[AtomicU32;9]=[const{AtomicU32::new(0)};9];
static REPORTED:AtomicBool=AtomicBool::new(false);
static POST_TARGET:[AtomicU32;4]=[const{AtomicU32::new(0)};4];
static TARGET_PC:[AtomicU32;4]=[const{AtomicU32::new(0)};4];
static SWITCHES:AtomicU32=AtomicU32::new(0);
static SWITCH_PSP:AtomicU32=AtomicU32::new(0);
static SWITCH_PC:AtomicU32=AtomicU32::new(0);
static SWITCH_FROM:AtomicU32=AtomicU32::new(0);
static SWITCH_TO:AtomicU32=AtomicU32::new(0);
static SWITCH_OUTCOME:AtomicU32=AtomicU32::new(0);

pub struct Observed { bit:u32,slot:usize,admitted:bool,frozen:bool }

pub fn before(sp:*mut u32,exc:u32)->Observed {
    crate::task::critical::free(|_| {
        assert_eq!(exc,0xffff_fffd);
        assert!(scheduler::current_stack_contains(sp as usize,32));
        assert_eq!(unsafe{sp.add(4).read()},3,"target did not receive the task-side sentinel");
        let Some(TaskPrivilege::Protected(domain))=scheduler::current_privilege() else {panic!("not protected")};
        let slot=crate::reference_app_config::DOMAINS.iter().position(|d|*d==domain).unwrap();
        // Worker order is command/RX/TX/health; the timing bank retains the
        // physical arena order command/health/RX/TX.
        let bank=crate::kernel::F411_DOMAINS[1..].iter().position(|d|*d==domain).unwrap();
        let bit=1<<(24+bank);
        POST_TARGET[slot].store(0,Ordering::Relaxed);
        TARGET_PC[slot].store(unsafe{sp.add(6).read()},Ordering::Relaxed);
        let phase=observer::envelope_phase();
        let word=observer::test_envelope_word();
        #[cfg(feature="svc-entry-scratch")]
        if word&observer::envelope_state::INVALID!=0 {crate::svc_entry_scratch::rejection(word)}
        assert_eq!(word&observer::envelope_state::INVALID,0);
        let admitted=word&bit!=0;
        if admitted {
            assert!(matches!(phase,CAPTURE|DRAIN));
            ADMITTED.fetch_add(1,Ordering::Relaxed);
            ROLES.fetch_or(1<<slot,Ordering::Relaxed);
        }
        if phase==FROZEN {
            assert_eq!(word&0x0f00_0000,0);
            let old=FROZEN_WORD.load(Ordering::Relaxed);
            if old==0 {
                assert!(word>0);FROZEN_WORD.store(word,Ordering::Relaxed);
                let (immediate,blocked)=observer::test_svc_handler_maxima();
                FROZEN_HANDLER[0].store(immediate,Ordering::Relaxed);
                FROZEN_HANDLER[1].store(blocked,Ordering::Relaxed);
                let w=observer::envelope_witness();
                assert_eq!(w.cycles,word);
                let z=observer::envelope_zero_switch_witness();
                assert!(z.samples==0 || (z.cycles()>0 && z.cycles()<=word));
                for (field,value) in FROZEN_ZERO_SWITCH.iter().zip([z.cycles_slot,z.ticks,z.samples]) {
                    field.store(value,Ordering::Relaxed);
                }
                for (field,value) in FROZEN_WITNESS.iter().zip([w.cycles,w.ticks,w.slot,w.switches]) {
                    field.store(value,Ordering::Relaxed);
                }
                let deferred=observer::deferred_words();
                assert!(deferred[..8].iter().all(|n|*n==0));
                assert!(deferred[8]>0 && deferred[8]<=word);
                for (field,value) in FROZEN_DEFERRED.iter().zip(deferred) {
                    field.store(value,Ordering::Relaxed);
                }
            } else {
                assert_eq!(word,old,"frozen envelope changed");
                assert_eq!(observer::test_svc_handler_maxima(),(
                    FROZEN_HANDLER[0].load(Ordering::Relaxed),FROZEN_HANDLER[1].load(Ordering::Relaxed)));
                let w=observer::envelope_witness();
                assert_eq!([w.cycles,w.ticks,w.slot,w.switches],
                    core::array::from_fn(|i|FROZEN_WITNESS[i].load(Ordering::Relaxed)));
                let z=observer::envelope_zero_switch_witness();
                assert_eq!([z.cycles_slot,z.ticks,z.samples],
                    core::array::from_fn(|i|FROZEN_ZERO_SWITCH[i].load(Ordering::Relaxed)));
                assert_eq!(observer::deferred_words(),
                    core::array::from_fn(|i|FROZEN_DEFERRED[i].load(Ordering::Relaxed)));
            }
        }
        CALLS.fetch_add(1,Ordering::Relaxed);
        Observed{bit,slot,admitted,frozen:phase==FROZEN}
    })
}

pub fn after(sp:*mut u32,seen:Observed) {
    crate::task::critical::free(|_| {
        let outcome=unsafe{sp.add(4).read()};
        assert!(outcome<=2,"target did not publish its actual outcome");
        let word=observer::test_envelope_word();
        if seen.admitted {
            assert_eq!(word&seen.bit!=0,outcome!=2,"blocking did not release ownership");
            let count=match outcome{0=>&RETURNED,1=>&REJECTED,_=>&BLOCKED};
            count.fetch_add(1,Ordering::Relaxed);
            if outcome!=2 {POST_TARGET[seen.slot].store(1+outcome,Ordering::Relaxed);}
        }
        if seen.frozen {
            assert_eq!(observer::envelope_phase(),FROZEN);
            assert_eq!(word,FROZEN_WORD.load(Ordering::Relaxed));
            FROZEN_CALLS.fetch_add(1,Ordering::Relaxed);
        }
    });
}

pub fn switched(to:usize,from:usize) {
    if to==from {return}
    crate::task::critical::free(|_| {
        let Some(TaskPrivilege::Protected(domain))=scheduler::task_privilege(from) else {return};
        let Some(slot)=crate::reference_app_config::DOMAINS.iter().position(|d|*d==domain) else {return};
        let state=POST_TARGET[slot].load(Ordering::Relaxed);
        if state==0 {return}
        let bank=crate::kernel::F411_DOMAINS[1..].iter().position(|d|*d==domain).unwrap();
        if observer::test_envelope_word()&(1<<(24+bank))==0 {return}
        // PendSV has saved the outgoing software context, but has not yet
        // installed the selected PSP. Observe, never alter, its hardware frame.
        let psp:usize;
        unsafe{core::arch::asm!("mrs {0}, psp",out(reg)psp,options(nostack,nomem,preserves_flags));}
        assert!(domain.stack_contains(psp,32));
        let frame=psp as *const u32;
        let pc=unsafe{frame.add(6).read_volatile()};
        if pc!=TARGET_PC[slot].load(Ordering::Relaxed) {return}
        assert_eq!(unsafe{frame.add(7).read_volatile()}&0x0100_01ff,0x0100_0000);
        let outcome=unsafe{frame.add(4).read_volatile()};
        assert_eq!(outcome,state-1);
        assert!(outcome<2);
        let instruction=pc.checked_sub(2).unwrap() as usize;
        assert!(crate::task::protection::flash().contains(instruction,2));
        assert_eq!(unsafe{(instruction as *const u16).read_volatile()},0xdf01);
        if SWITCHES.fetch_add(1,Ordering::Relaxed)==0 {
            SWITCH_PSP.store(psp as u32,Ordering::Relaxed);
            SWITCH_PC.store(pc,Ordering::Relaxed);
            SWITCH_FROM.store(from as u32,Ordering::Relaxed);
            SWITCH_TO.store(to as u32,Ordering::Relaxed);
            SWITCH_OUTCOME.store(outcome,Ordering::Relaxed);
        }
    });
}

pub fn verify_frozen()->bool {
    assert_eq!(observer::envelope_phase(),FROZEN);
    if FROZEN_CALLS.load(Ordering::Relaxed)==0 {return false}
    let word=observer::test_envelope_word();
    assert_eq!(word,FROZEN_WORD.load(Ordering::Relaxed));
    assert_eq!(word&!observer::envelope_state::MAX_CYCLES,0);
    assert!(word>0);
    let calls=CALLS.load(Ordering::Relaxed);
    let admitted=ADMITTED.load(Ordering::Relaxed);
    let returned=RETURNED.load(Ordering::Relaxed);
    let rejected=REJECTED.load(Ordering::Relaxed);
    let blocked=BLOCKED.load(Ordering::Relaxed);
    let frozen=FROZEN_CALLS.load(Ordering::Relaxed);
    assert_eq!(admitted,returned+rejected+blocked);
    assert!(returned>0 && blocked>0 && calls>=admitted+frozen);
    assert_eq!(ROLES.load(Ordering::Relaxed),15);
    assert!(!REPORTED.swap(true,Ordering::Relaxed));
    #[cfg(feature="svc-entry-scratch")]
    crate::svc_entry_scratch::report();
    let switches=SWITCHES.load(Ordering::Relaxed);
    assert!(switches>0,"no nonblocking return-to-END switch observed");
    let (immediate,wait)=observer::test_svc_handler_maxima();
    crate::reference_fixture::report_svc_view();
    assert!(immediate>0 && immediate<65535 && wait>0 && wait<65535);
    assert_eq!((immediate,wait),(FROZEN_HANDLER[0].load(Ordering::Relaxed),FROZEN_HANDLER[1].load(Ordering::Relaxed)));
    hprintln!("TIMING_SVC_HANDLER immediate={} wait={} frozen=true scope=handler-software complete_exception=false source=test-io target_timing=false",immediate,wait);
    hprintln!("TIMING_SVC_ENVELOPE_SWITCH count={} from={} to={} psp={} pc={} outcome={} site=target-return pending=true frame_checked=true source=test-io target_timing=false",
        switches,SWITCH_FROM.load(Ordering::Relaxed),SWITCH_TO.load(Ordering::Relaxed),
        SWITCH_PSP.load(Ordering::Relaxed),SWITCH_PC.load(Ordering::Relaxed),SWITCH_OUTCOME.load(Ordering::Relaxed));
    let w=observer::envelope_witness();
    assert_eq!(w.cycles,word);assert!(w.slot<4&&w.ticks<=1_000_000);
    let z=observer::envelope_zero_switch_witness();
    assert!(z.samples==0 || (z.cycles()>0 && z.cycles()<=word));
    assert_eq!([z.cycles_slot,z.ticks,z.samples],
        core::array::from_fn(|i|FROZEN_ZERO_SWITCH[i].load(Ordering::Relaxed)));
    hprintln!("TIMING_SVC_ENVELOPE_WITNESS maximum={} ticks={} slot={} switches={} frozen=true same_maximum=true source=test-io target_timing=false",
        w.cycles,w.ticks,w.slot,w.switches);
    let deferred=observer::deferred_words();
    assert_eq!(deferred,core::array::from_fn(|i|FROZEN_DEFERRED[i].load(Ordering::Relaxed)));
    assert!(deferred[..8].iter().all(|n|*n==0));
    hprintln!("TIMING_SVC_DEFERRED maximum={} pending=0 frozen=true paired=true immutable=true complete_exception=false source=test-io target_timing=false",deferred[8]);
    hprintln!("TIMING_SVC_ENVELOPE calls={} admitted={} returned={} rejected={} blocked={} frozen={} roles=15 maximum={} pending=0 immutable=true source=test-io target_timing=false",
        calls,admitted,returned,rejected,blocked,frozen,word);
    true
}
