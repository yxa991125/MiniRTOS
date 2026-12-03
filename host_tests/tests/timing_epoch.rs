//! Atomic clock state and interleavings; no hardware frequency claim.
#![allow(dead_code)]
#[path = "../../src/arch/cortex_m/timing_epoch.rs"]
mod epoch;
use epoch::*;
use std::cell::Cell;

struct Reads<W, C> { wall: W, cpu: C }
impl<W: Fn() -> u32, C: Fn() -> u32> Counters for Reads<W, C> {
    fn micros(&self) -> u32 { (self.wall)() }
    fn cycles(&self) -> u32 { (self.cpu)() }
}
fn fixed(raw: u32) -> impl Counters { Reads { wall: move || raw, cpu: || 84 } }
fn clock(raw: u32) -> Clock { let c = Clock::new(); c.initialize(|| raw).unwrap(); c }

#[test]
fn inactive_readers_never_touch_the_counter() {
    let c = Clock::new();
    let io = Reads { wall: || panic!("uninstalled source read"), cpu: || panic!("uninstalled cycles read") };
    assert_eq!(c.capture(&io, Endpoint::Start), Err(Error::NotStarted));
    assert_eq!(c.checkpoint(&io), Err(Error::NotStarted));
}
#[test]
fn installation_publishes_once_and_readers_cannot_poison_its_intermediate_state() {
    let c = Clock::new();
    c.initialize(|| { assert_eq!(c.capture(&fixed(1), Endpoint::Start), Err(Error::NotStarted)); 12 }).unwrap();
    assert_eq!(c.capture(&fixed(13), Endpoint::End).unwrap().micros, 13);
    assert_eq!(c.initialize(|| panic!("duplicate installer ran")), Err(Error::AlreadyStarted));
}
#[test]
fn failure_during_installation_cannot_be_replaced_by_active_publication() {
    let c = Clock::new();
    assert_eq!(c.initialize(|| { c.fail(); 0 }), Err(Error::Failed));
    assert_eq!(c.capture(&fixed(1), Endpoint::Start), Err(Error::Failed));
    assert_eq!(c.initialize(|| panic!("retrying a failed boot")), Err(Error::AlreadyStarted));
}
#[test]
fn basic_start_and_end_have_exact_fixed_read_counts() {
    let c = clock(0); let reads = Cell::new(0); let cycles = Cell::new(0);
    let io = Reads { wall: || { reads.set(reads.get()+1); reads.get() },
        cpu: || { cycles.set(cycles.get()+1); 77 } };
    assert_eq!(c.capture(&io, Endpoint::Start).unwrap(), Capture { micros: 1, cycles: 77 });
    assert_eq!((reads.get(),cycles.get()), (2,1));
    assert_eq!(c.capture(&io, Endpoint::End).unwrap().micros, 4);
    assert_eq!((reads.get(),cycles.get()), (4,2));
}
#[test]
fn bracket_keeps_interrupt_delay_instead_of_selecting_a_fast_retry() {
    let c = clock(0); let raw = Cell::new(10);
    let io = Reads { wall: || raw.get(), cpu: || { raw.set(500); 42 } };
    assert_eq!(c.capture(&io, Endpoint::Start).unwrap().micros, 10);
    raw.set(10);
    assert_eq!(c.capture(&io, Endpoint::End).unwrap().micros, 500);
}
#[test]
fn first_reader_can_cross_coarse_boundary_before_the_writer() {
    let c = clock(QUANTUM-10);
    assert_eq!(c.capture(&fixed(QUANTUM+1), Endpoint::End).unwrap().micros, u64::from(QUANTUM+1));
    c.checkpoint(&fixed(QUANTUM+1)).unwrap();
    assert_eq!(c.capture(&fixed(QUANTUM+2), Endpoint::Start).unwrap().micros, u64::from(QUANTUM+2));
}
#[test]
fn reader_preempted_by_one_anchor_publication_needs_no_retry() {
    let c = clock(QUANTUM-10); let first = Cell::new(true);
    let io = Reads { wall: || {
        if first.replace(false) { c.checkpoint(&fixed(QUANTUM+2)).unwrap(); }
        QUANTUM+3
    }, cpu: || 4 };
    assert_eq!(c.capture(&io, Endpoint::End).unwrap().micros, u64::from(QUANTUM+3));
}
#[test]
fn higher_priority_reader_can_preempt_the_single_writer_before_publication() {
    let c = clock(QUANTUM-10); let observed = Cell::new(0);
    let io = Reads { wall: || {
        observed.set(c.capture(&fixed(QUANTUM+1), Endpoint::End).unwrap().micros);
        QUANTUM+2
    }, cpu: || 0 };
    c.checkpoint(&io).unwrap();
    assert_eq!(observed.get(), u64::from(QUANTUM+1));
    assert_eq!(c.capture(&fixed(QUANTUM+3), Endpoint::End).unwrap().micros, u64::from(QUANTUM+3));
}
#[test]
fn raw_32_bit_wrap_extends_instead_of_restarting_the_boot_clock() {
    let c = clock(u32::MAX-5);
    assert_eq!(c.capture(&fixed(3), Endpoint::End).unwrap().micros, (1u64<<32)+3);
    c.checkpoint(&fixed(3)).unwrap();
    assert_eq!(c.capture(&fixed(4), Endpoint::End).unwrap().micros, (1u64<<32)+4);
}
#[test]
fn two_hour_reference_crosses_a_full_timer_wrap_with_regular_checkpoints() {
    let c = clock(0);
    for ms in 1..=7_200_000u64 {
        let micros = ms * 1000;
        c.checkpoint(&fixed(micros as u32)).unwrap();
        if ms % 65_537 == 0 || ms == 7_200_000 {
            assert_eq!(c.capture(&fixed(micros as u32), Endpoint::End).unwrap().micros, micros);
        }
    }
}
#[test]
fn stopped_and_missed_checkpoint_fail_sticky_without_reinitialization() {
    for raw in [5, 5+QUANTUM, 4] {
        let c = clock(5);
        assert!(c.checkpoint(&fixed(raw)).is_err());
        assert_eq!(c.capture(&fixed(6), Endpoint::End), Err(Error::Failed));
        assert_eq!(c.initialize(|| 0), Err(Error::AlreadyStarted));
    }
}
#[test]
fn stale_reader_fails_even_before_two_coarse_units_have_elapsed() {
    let c = clock(0);
    assert_eq!(c.capture(&fixed(QUANTUM), Endpoint::Start), Err(Error::Gap));
    assert_eq!(c.capture(&fixed(1), Endpoint::Start), Err(Error::Failed));
}
#[test]
fn maximum_supported_checkpoint_gap_is_exclusive_and_wrap_safe() {
    let c = clock(0); c.checkpoint(&fixed(QUANTUM-1)).unwrap();
    let c = clock(u32::MAX-10); c.checkpoint(&fixed(QUANTUM-12)).unwrap();
}
#[test]
fn preemption_before_first_wall_read_hits_the_stale_checkpoint_guard() {
    let c = clock(QUANTUM-5); let first = Cell::new(true);
    let io = Reads { wall: || {
        if first.replace(false) {
            c.checkpoint(&fixed(2*QUANTUM-6)).unwrap();
            c.checkpoint(&fixed(2*QUANTUM)).unwrap();
        }
        2*QUANTUM
    }, cpu: || 8 };
    assert_eq!(c.capture(&io, Endpoint::End), Err(Error::Gap));
}
#[test]
fn multi_anchor_publication_between_wall_reads_fails_as_interrupted() {
    let c = clock(QUANTUM-5); let raw = Cell::new(QUANTUM-4);
    let io = Reads { wall: || raw.get(), cpu: || {
        c.checkpoint(&fixed(2*QUANTUM-6)).unwrap();
        c.checkpoint(&fixed(2*QUANTUM)).unwrap();
        raw.set(2*QUANTUM); 4
    }};
    assert_eq!(c.capture(&io, Endpoint::End), Err(Error::Interrupted));
}
#[test]
fn counter_reset_between_sandwich_reads_fails() {
    let c = clock(0); let raw = Cell::new(100);
    let io = Reads { wall: || raw.get(), cpu: || { raw.set(50); 1 } };
    assert_eq!(c.capture(&io, Endpoint::Start), Err(Error::Interrupted));
}
#[test]
fn preempting_fault_cannot_be_erased_by_the_writer_finishing_its_stores() {
    let c = clock(1);
    let io = Reads { wall: || { c.fail(); 2 }, cpu: || 3 };
    assert_eq!(c.checkpoint(&io), Err(Error::Failed));
    assert_eq!(c.capture(&fixed(3), Endpoint::End), Err(Error::Failed));
}
#[test]
fn fault_during_capture_prevents_delivery_of_its_pre_fault_values() {
    let c = clock(1);
    let io = Reads { wall: || 2, cpu: || { c.fail(); 3 } };
    assert_eq!(c.capture(&io, Endpoint::End), Err(Error::Failed));
}

#[test]
fn discarded_ready_stamp_still_detects_a_fault_hidden_by_later_good_endpoints() {
    let observed = clock(0);
    let skipped = clock(0);
    assert_eq!(observed.capture(&fixed(90), Endpoint::Start).unwrap().micros, 90);
    assert_eq!(skipped.capture(&fixed(90), Endpoint::Start).unwrap().micros, 90);
    let raw = Cell::new(100);
    let broken = Reads {
        wall: || raw.get(),
        cpu: || { raw.set(50); 123 },
    };
    // valid_svc samples before first_svc decides whether it needs the time.
    // Discarding that time does not discard its sticky clock-health check.
    assert_eq!(observed.capture(&broken, Endpoint::End), Err(Error::Interrupted));
    assert_eq!(observed.capture(&fixed(200), Endpoint::End), Err(Error::Failed));
    assert_eq!(skipped.capture(&fixed(200), Endpoint::End).unwrap().micros, 200);
}

#[test]
fn discarded_healthy_end_capture_is_real_work_but_not_a_free_removable_check() {
    let c = clock(0);
    let wall_reads = Cell::new(0);
    let cpu_reads = Cell::new(0);
    let io = Reads {
        wall: || { wall_reads.set(wall_reads.get()+1); 100 },
        cpu: || { cpu_reads.set(cpu_reads.get()+1); 8400 },
    };
    let _unused = c.capture(&io, Endpoint::End).unwrap();
    assert_eq!((wall_reads.get(),cpu_reads.get()), (2,1));
    assert_eq!(c.capture(&fixed(101), Endpoint::End).unwrap().micros, 101);
}
