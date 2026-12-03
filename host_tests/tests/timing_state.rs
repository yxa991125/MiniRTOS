#[path = "../../src/task/timing_state.rs"]
mod timing;

use timing::*;

#[test]
fn reference_layout_keeps_every_configured_task_and_rejects_the_next_slot() {
    let mut bank = ReadyBank::new();
    let count = if cfg!(feature = "lse-reference") { 4 } else { 5 };
    assert_eq!(APP_TASKS, count);
    assert_eq!(core::mem::size_of::<ReadyBank>(), 168 * count + 40);
    for index in 0..count {
        bank.bind(index, 1).unwrap();
        bank.publish(index, 1, 1).unwrap();
        bank.selected(index, 1, 2).unwrap();
        bank.first_svc(index, 1, 3).unwrap();
    }
    assert_eq!(bank.readiness().observed_tasks, count as u32);
    assert!(bank.readiness().drained_without_faults);
    assert_eq!(bank.bind(count, 1), Err(Error::InvalidSlot));
}

#[test]
fn handler_cycle_word_fits_existing_mask_bank() {
    assert_eq!(core::mem::size_of::<MaskBank>(),112);
    assert_eq!(core::mem::size_of::<[MaskBank;MASK_CONTEXTS]>(),672);
    assert_eq!(MaskBank::new().handler_cycle_maxima(),(0,0));
    assert_eq!(HANDLER_CYCLES_OFFSET,108);
}

#[test]
fn handler_immediate_and_rejected_share_only_their_maximum() {
    let mut bank=MaskBank::new();
    for (cycles,outcome) in [(1,0),(300,1),(299,0),(2,1)] {
        bank.record_handler(cycles,outcome).unwrap();
    }
    assert_eq!(bank.handler_cycle_maxima(),(300,0));
    assert_eq!(bank.histogram().count(),0);
    assert!(bank.faults().is_clear());
    assert!(!bank.active() && !bank.publishing());
}

#[test]
fn handler_wait_registration_has_an_independent_maximum() {
    let mut bank=MaskBank::new();
    for (cycles,outcome) in [(65534,2),(1,0),(60000,2),(500,1)] {
        bank.record_handler(cycles,outcome).unwrap();
    }
    assert_eq!(bank.handler_cycle_maxima(),(500,65534));
}

#[test]
fn handler_invalid_cycle_values_do_not_modify_any_bank_state() {
    let mut bank=MaskBank::new();
    bank.record_handler(700,0).unwrap();
    bank.record_handler(800,2).unwrap();
    for outcome in 0..=2 {
        for cycles in [0,65535,65536,u32::MAX] {
            let before=format!("{bank:?}");
            let expected=if cycles==0 {Error::CounterStopped}else{Error::SpanTooLong};
            assert_eq!(bank.record_handler(cycles,outcome),Err(expected));
            assert_eq!(format!("{bank:?}"),before);
        }
    }
}

#[test]
fn handler_invalid_outcomes_are_not_treated_as_returned_or_blocked() {
    let mut bank=MaskBank::new();
    for outcome in [3,4,255,u32::MAX] {
        assert_eq!(bank.record_handler(100,outcome),Err(Error::InvalidOutcome));
        assert_eq!(bank.handler_cycle_maxima(),(0,0));
    }
}

#[test]
fn handler_all_valid_cycles_match_the_original_packed_update() {
    for (low,high) in [(0,0),(1,65534),(32768,32767),(65534,65534)] {
        for outcome in 0..=2 {
            let shift=if outcome==2 {16}else{0};
            let original=(high<<16)|low;
            for cycles in 1..65535 {
                let mut bank=MaskBank::new();
                if low!=0 {bank.record_handler(low,0).unwrap();}
                if high!=0 {bank.record_handler(high,2).unwrap();}
                let expected=if cycles>((original>>shift)&0xffff) {
                    (original&!(0xffff<<shift))|(cycles<<shift)
                } else {original};
                bank.record_handler(cycles,outcome).unwrap();
                assert_eq!(bank.handler_cycle_maxima(),(expected&0xffff,expected>>16));
            }
        }
    }
}

#[test]
fn handler_invalid_outcome_precedes_cycle_errors_without_changing_maxima() {
    let mut bank=MaskBank::new();
    bank.record_handler(65534,0).unwrap();
    bank.record_handler(65534,2).unwrap();
    for outcome in [3,255,u32::MAX] {
        for cycles in [0,1,65534,65535,65536,u32::MAX] {
            assert_eq!(bank.record_handler(cycles,outcome),Err(Error::InvalidOutcome));
            assert_eq!(bank.handler_cycle_maxima(),(65534,65534));
        }
    }
}

#[test]
fn completed_ready_response_ignores_unused_time_without_mutating_accounting() {
    let mut b=ReadyBank::new();
    b.bind(0,1).unwrap();
    b.publish(0,1,1).unwrap();
    b.selected(0,1,2).unwrap();
    assert_eq!(b.first_svc(0,1,3).unwrap(),Some(3));
    let before=format!("{b:?}");
    for unused in [0,2,3,u64::MAX] {
        assert_eq!(b.first_svc(0,1,unused).unwrap(),None);
        assert_eq!(format!("{b:?}"),before);
    }
    assert!(b.readiness().drained_without_faults);
}

#[test]
fn no_pending_ready_response_does_not_waive_slot_or_generation_validation() {
    let mut b=ReadyBank::new();
    b.bind(0,1).unwrap();
    assert_eq!(b.first_svc(0,1,0).unwrap(),None);
    assert_eq!(b.first_svc(0,2,0),Err(Error::StaleGeneration));
    assert_eq!(b.first_svc(1,1,0),Err(Error::Unbound));
    assert_eq!(b.first_svc(APP_TASKS,1,0),Err(Error::InvalidSlot));
    assert!(!b.faults().is_clear());
}

#[test]
fn completion_irq_context_does_not_alias_uart_or_svc() {
    assert_eq!(MaskContext::from_exception(22),Some(MaskContext::Completion));
    assert_eq!(MaskContext::Completion as usize,6);
    for exception in [0,11,14,15,53,54] {
        assert_ne!(MaskContext::from_exception(exception),Some(MaskContext::Completion));
    }
}

#[test]
fn reference_mask_layout_reuses_only_the_unavailable_uart1_bank() {
    let contexts=[0,11,15,14,22,54];
    let mut seen=[false;MASK_CONTEXTS];
    for (expected,exception) in contexts.into_iter().enumerate() {
        let context=MaskContext::from_exception(exception).unwrap();
        assert_eq!(context.bank_index(true),Some(expected));
        assert!(!seen[expected]);
        seen[expected]=true;
    }
    assert!(seen.into_iter().all(|v|v));
    assert_eq!(MaskContext::Uart1.bank_index(true),None);
    assert_eq!(MaskContext::Completion.bank_index(false),None);
    for (expected,exception) in [0,11,15,14,53,54].into_iter().enumerate() {
        assert_eq!(MaskContext::from_exception(exception).unwrap().bank_index(false),Some(expected));
    }
    assert_eq!(core::mem::size_of::<[MaskBank;MASK_CONTEXTS]>(),672);
}

fn stamp(us: u64) -> Stamp { Stamp { micros: us, cycles: (us * 84) as u32 } }
fn scale() -> Scale { Scale::for_hz(84_000_000).unwrap() }
fn record_mask(bank: &mut MaskBank, start: Stamp, end: Stamp) -> Result<Sample, Error> {
    bank.begin(0, start)?;
    let taken=bank.take_before_enable(1)?;
    bank.record(taken, end, scale())
}

#[test]
fn bank_owned_start_matches_the_checked_copy_protocol_across_cycle_rollover() {
    let mut copied=MaskBank::new();let mut owned=MaskBank::new();
    for i in 0..5000u64 {
        let start=stamp(51_130_000+i*101);let end=stamp(start.micros+1+(i%200));
        copied.begin(0,start).unwrap();owned.begin(0,start).unwrap();
        let taken=copied.take_before_enable(1).unwrap();
        owned.open_publication(1).unwrap();
        assert_eq!(copied.record(taken,end,scale()),owned.record_end(end,scale()));
        assert_eq!(copied,owned);
    }
}

#[test]
fn bank_owned_publication_requires_a_masked_active_outer_epoch() {
    let mut b=MaskBank::new();
    assert_eq!(b.open_publication(1),Err(Error::MaskNotActive));
    b.begin(0,stamp(10)).unwrap();
    assert_eq!(b.open_publication(0),Err(Error::InvalidMask));
    assert!(b.active() && !b.publishing());
    b.open_publication(1).unwrap();
    assert!(!b.active() && b.publishing());
    assert_eq!(b.open_publication(1),Err(Error::MaskNotActive));
    b.record_end(stamp(11),scale()).unwrap();
    assert_eq!(b.histogram().count(),1);
    assert!(!b.faults().is_clear());
}

#[test]
fn bank_owned_end_cannot_publish_before_open_or_publish_twice() {
    let mut b=MaskBank::new();b.begin(0,stamp(10)).unwrap();
    assert_eq!(b.record_end(stamp(11),scale()),Err(Error::MaskNotActive));
    b.open_publication(1).unwrap();
    b.record_end(stamp(12),scale()).unwrap();
    assert_eq!(b.record_end(stamp(13),scale()),Err(Error::MaskNotActive));
    assert_eq!(b.histogram().count(),1);
}

#[test]
fn bank_owned_start_survives_nested_masks_and_pending_publication_rejection() {
    let mut b=MaskBank::new();b.begin(0,stamp(10)).unwrap();
    assert_eq!(b.begin(1,stamp(1000)),Ok(false));
    b.open_publication(1).unwrap();
    assert_eq!(b.begin(0,stamp(1001)),Err(Error::MaskPublicationPending));
    assert_eq!(b.record_end(stamp(14),scale()).unwrap().wall_delta_us,4);
}

#[test]
fn bank_owned_end_preserves_bad_clock_failure_and_unfinished_epoch() {
    let mut b=MaskBank::new();b.begin(0,stamp(10)).unwrap();
    b.open_publication(1).unwrap();
    assert_eq!(b.record_end(stamp(9),scale()),Err(Error::ClockReversed));
    assert!(b.publishing());assert_eq!(b.histogram().count(),0);
    b.record_end(stamp(12),scale()).unwrap();
    assert!(!b.faults().is_clear());
}
fn ready() -> ReadyBank {
    let mut bank = ReadyBank::new();
    for slot in 0..APP_TASKS { bank.bind(slot, 1).unwrap(); }
    bank
}

#[test]
fn fixed_geometry_leaves_room_for_wrapper_state_without_changing_task_arenas() {
    assert!(core::mem::size_of::<StorageLayout>() <= 4000);
    assert!(core::mem::align_of::<StorageLayout>() <= 8);
    assert_eq!(core::mem::size_of::<Histogram>(), 72);
}

#[test]
fn only_integral_nonzero_cycle_scales_are_accepted() {
    assert!(Scale::for_hz(0).is_none());
    assert!(Scale::for_hz(83_999_999).is_none());
    assert!(Scale::for_hz(84_000_000).is_some());
}

#[test]
fn stopped_cycles_and_reversed_wall_clock_are_rejected() {
    assert_eq!(Sample::processing(stamp(20), stamp(10), scale()), Err(Error::ClockReversed));
    assert_eq!(Sample::processing(stamp(0), stamp(0), scale()), Err(Error::CounterStopped));
}

#[test]
fn processing_cannot_alias_a_long_wait_into_a_short_cycle_delta() {
    assert_eq!(Sample::processing(stamp(0), stamp(1_000_001), scale()), Err(Error::SpanTooLong));
    assert_eq!(Sample::processing(stamp(0), Stamp { micros: u64::MAX, cycles: 1 }, scale()), Err(Error::SpanTooLong));
}

#[test]
fn cycle_wrap_is_valid_only_inside_the_bounded_extended_wall_interval() {
    let value=Sample::processing(Stamp { micros: 0, cycles: u32::MAX-41 }, Stamp { micros: 1, cycles: 42 }, scale()).unwrap();
    assert_eq!(value.cycles, 84);
    assert_eq!(value.upper_us, 2);
}

#[test]
fn both_timer_quantization_and_cpu_ceiling_are_conservative() {
    let sample=Sample::processing(stamp(0), Stamp { micros: 99, cycles: 8401 }, scale()).unwrap();
    assert_eq!(sample.upper_us, 101);
    assert_eq!(sample.wall_delta_us, 99);
    let sample=Sample::processing(stamp(0), stamp(100), scale()).unwrap();
    assert_eq!(sample.upper_us, 101);
}

#[test]
fn cpu_dominant_and_wall_dominant_outliers_are_kept() {
    let mut bank=MaskBank::new();
    record_mask(&mut bank, stamp(0), Stamp { micros: 1, cycles: 100 * 84 + 1 }).unwrap();
    record_mask(&mut bank, stamp(0), Stamp { micros: 150, cycles: 84 }).unwrap();
    assert_eq!(bank.histogram().count(), 2);
    assert_eq!(bank.histogram().exceeded(), 2);
    assert_eq!(bank.histogram().maximum(), 151);
    assert_eq!(bank.largest().wall_delta_us, 150);
    assert!(!bank.faults().is_clear());
}

#[test]
fn svc_counts_return_rejection_and_block_registration_separately() {
    let mut bank=SvcBank::new();
    for outcome in [Outcome::Returned, Outcome::Rejected, Outcome::Blocked] {
        bank.record(29, outcome, stamp(0), stamp(5), scale()).unwrap();
    }
    let entry=bank.class(29);
    assert_eq!(entry.histogram().count(), 3);
    assert_eq!((entry.returned(), entry.rejected(), entry.blocked()), (1, 1, 1));
    assert_eq!(bank.class(1).histogram().count(), 0);
    assert_eq!(bank.largest().operation, 29);
    assert!(bank.faults().is_clear());
}

#[test]
fn unknown_opcodes_share_only_a_rejected_bucket_and_never_index_memory() {
    let mut bank=SvcBank::new();
    for op in [0, 30, 240, u32::MAX] {
        bank.record(op, Outcome::Rejected, stamp(0), stamp(5), scale()).unwrap();
    }
    assert_eq!(bank.class(0).histogram().count(), 4);
    assert_eq!(bank.class(0).rejected(), 4);
    assert_eq!(bank.record(u32::MAX, Outcome::Returned, stamp(0), stamp(1), scale()), Err(Error::UnknownOperation));
    assert_eq!(bank.class(0).histogram().count(), 4);
    assert_eq!(bank.faults().rejected_samples(), 1);
}

#[test]
fn invalid_samples_are_sticky_and_not_inserted_as_zero_latency() {
    let mut bank=MaskBank::new();
    bank.begin(0, stamp(5)).unwrap();
    let start=bank.take_before_enable(1).unwrap();
    assert_eq!(bank.record(start, stamp(1), scale()), Err(Error::ClockReversed));
    assert!(bank.publishing());
    bank.record(start, stamp(6), scale()).unwrap();
    assert_eq!(bank.histogram().count(), 1);
    assert_eq!(bank.faults().rejected_samples(), 1);
    assert!(!bank.faults().is_clear());
}

#[test]
fn percentiles_are_bin_intervals_not_invented_exact_values() {
    let mut bank=MaskBank::new();
    assert_eq!(bank.histogram().percentile_range(99), None);
    for us in [1, 2, 4, 8, 16, 32, 64, 128, 32_768] {
        record_mask(&mut bank, stamp(0), stamp(us)).unwrap();
    }
    assert_eq!(bank.histogram().percentile_range(50), Some((16, 31)));
    assert_eq!(bank.histogram().percentile_range(99), Some((32_768, u32::MAX)));
    assert_eq!(bank.histogram().percentile_range(0), None);
    assert_eq!(bank.histogram().percentile_range(101), None);
    for i in 0..BINS { assert!(Histogram::bin_range(i).is_some()); }
    assert_eq!(Histogram::bin_range(BINS), None);
}

#[test]
fn mask_contexts_are_fixed_and_fatal_or_unknown_contexts_are_not_normal_samples() {
    let contexts=[0, 11, 15, 14, 53, 54].map(|e| MaskContext::from_exception(e).unwrap() as usize);
    assert_eq!(contexts, [0, 1, 2, 3, 4, 5]);
    for e in [1, 2, 3, 4, 5, 6, 12, 52, 55, u32::MAX] { assert!(MaskContext::from_exception(e).is_none()); }
}

#[test]
fn one_ready_epoch_has_separate_selection_and_conservative_response() {
    let mut bank=ready();
    assert!(bank.publish(0, 1, 100).unwrap());
    assert_eq!(bank.selected(0, 1, 105).unwrap(), 6);
    assert_eq!(bank.first_svc(0, 1, 110).unwrap(), Some(11));
    assert_eq!(bank.first_svc(0, 1, 111).unwrap(), None);
    assert_eq!(bank.task(0).unwrap().selected().count(), 1);
    assert_eq!(bank.task(0).unwrap().responded().count(), 1);
    assert!(bank.readiness().drained_without_faults);
}

#[test]
fn duplicate_ready_does_not_rebase_an_older_epoch() {
    let mut bank=ready();
    bank.publish(0, 1, 10).unwrap();
    assert!(!bank.publish(0, 1, 19_999).unwrap());
    assert_eq!(bank.selected(0, 1, 20_010).unwrap(), 20_001);
    assert_eq!(bank.first_svc(0, 1, 20_011).unwrap(), Some(20_002));
    assert_eq!(bank.totals().published, 1);
    assert!(!bank.readiness().drained_without_faults);
}

#[test]
fn preemption_preserves_response_start_but_records_each_selection() {
    let mut bank=ready();
    bank.publish(0, 1, 0).unwrap();
    bank.selected(0, 1, 5).unwrap();
    bank.publish(0, 1, 9).unwrap();
    assert_eq!(bank.selected(0, 1, 15).unwrap(), 7);
    assert_eq!(bank.first_svc(0, 1, 20).unwrap(), Some(21));
    assert_eq!(bank.totals().published, 2);
    assert_eq!(bank.totals().responses_started, 1);
    assert_eq!(bank.totals().coalesced, 1);
    assert_eq!(bank.task(0).unwrap().selected().count(), 2);
    assert_eq!(bank.task(0).unwrap().responded().count(), 1);
    assert!(bank.readiness().drained_without_faults);
}

#[test]
fn a_new_response_after_a_marker_does_not_reuse_an_old_timestamp() {
    let mut bank=ready();
    for start in [0, 1_000_000] {
        bank.publish(0, 1, start).unwrap();
        bank.selected(0, 1, start+5).unwrap();
        assert_eq!(bank.first_svc(0, 1, start+10).unwrap(), Some(11));
    }
    assert_eq!(bank.totals().responses_started, 2);
    assert_eq!(bank.totals().coalesced, 0);
    assert!(bank.readiness().drained_without_faults);
}

#[test]
fn all_pending_epochs_remain_visible_at_capture() {
    let mut bank=ready();
    bank.publish(0, 1, 0).unwrap();
    bank.publish(1, 1, 0).unwrap();
    bank.selected(1, 1, 1).unwrap();
    assert_eq!((bank.readiness().queued, bank.readiness().responses), (1, 2));
    assert!(bank.readiness().conserved);
    assert!(!bank.readiness().drained_without_faults);
}

#[test]
fn original_deadline_is_checked_without_waiting_for_a_task_marker() {
    let mut bank=ready();
    bank.publish(0, 1, 0).unwrap();
    bank.selected(0, 1, 1).unwrap();
    assert_eq!(bank.check_deadlines(19_999).unwrap(), 0);
    assert_eq!(bank.check_deadlines(20_000).unwrap(), 1);
    assert_eq!(bank.check_deadlines(20_001).unwrap(), 0);
    assert_eq!(bank.totals().overdue, 1);
    bank.publish(0, 1, 21_000).unwrap();
    assert_eq!(bank.check_deadlines(22_000).unwrap(), 0);
    bank.selected(0, 1, 22_001).unwrap();
    assert_eq!(bank.first_svc(0, 1, 22_002).unwrap(), Some(22_003));
    assert_eq!(bank.task(0).unwrap().responded().exceeded(), 1);
}

#[test]
fn stale_ids_and_unselected_markers_do_not_consume_pending_records() {
    let mut bank=ready();
    bank.publish(0, 1, 10).unwrap();
    assert_eq!(bank.first_svc(0, 1, 11), Err(Error::NotSelected));
    assert_eq!(bank.selected(0, 2, 11), Err(Error::StaleGeneration));
    assert_eq!(bank.readiness().queued, 1);
    bank.selected(0, 1, 12).unwrap();
    bank.publish(0, 1, 13).unwrap();
    assert_eq!(bank.first_svc(0, 1, 14), Err(Error::NotSelected));
    assert_eq!(bank.readiness().responses, 1);
    assert!(bank.readiness().conserved);
}

#[test]
fn retirement_is_explicit_cancellation_not_successful_latency() {
    let mut bank=ready();
    bank.publish(0, 1, 0).unwrap();
    bank.retire(0, 1).unwrap();
    assert_eq!(bank.totals().cancelled_queued, 1);
    assert_eq!(bank.totals().cancelled_response, 1);
    assert!(bank.readiness().conserved);
    assert!(!bank.readiness().drained_without_faults);
    assert_eq!(bank.bind(0, 1), Err(Error::InvalidGeneration));
    bank.bind(0, 2).unwrap();
    assert_eq!(bank.publish(0, 1, 1), Err(Error::StaleGeneration));
    bank.publish(0, 2, 1).unwrap();
    bank.selected(0, 2, 2).unwrap();
    bank.first_svc(0, 2, 3).unwrap();
    assert!(bank.readiness().conserved);
}

#[test]
fn maximum_generation_never_wraps_back_to_a_stale_task() {
    let mut bank=ReadyBank::new();
    bank.bind(0, u32::MAX).unwrap();
    bank.retire(0, u32::MAX).unwrap();
    for next in [0, 1, u32::MAX] { assert_eq!(bank.bind(0, next), Err(Error::InvalidGeneration)); }
}

#[test]
fn invalid_slots_and_duplicate_selection_are_explicit_errors() {
    let mut bank=ready();
    assert_eq!(bank.bind(APP_TASKS, 1), Err(Error::InvalidSlot));
    assert_eq!(bank.publish(APP_TASKS, 1, 0), Err(Error::InvalidSlot));
    assert_eq!(bank.bind(0, 2), Err(Error::AlreadyBound));
    assert_eq!(bank.selected(0, 1, 0), Err(Error::NotQueued));
    assert_eq!(ReadyBank::new().publish(0, 1, 0), Err(Error::Unbound));
}

#[test]
fn backwards_time_does_not_clear_a_pending_epoch_or_accept_partial_deadline_updates() {
    let mut bank=ready();
    bank.publish(0, 1, 0).unwrap();
    bank.publish(1, 1, 30_000).unwrap();
    assert_eq!(bank.check_deadlines(20_000), Err(Error::ClockReversed));
    assert_eq!(bank.totals().overdue, 0);
    assert_eq!(bank.selected(1, 1, 29_999), Err(Error::ClockReversed));
    assert_eq!(bank.readiness().queued, 2);
}

#[test]
fn extended_wall_timestamp_crosses_the_raw_timer_wrap_without_shortening_a_wait() {
    let mut bank=ready();
    let start=u64::from(u32::MAX)-10;
    bank.publish(0, 1, start).unwrap();
    bank.selected(0, 1, start+20).unwrap();
    assert_eq!(bank.first_svc(0, 1, start+30).unwrap(), Some(31));
    assert!(bank.readiness().drained_without_faults);
}

#[test]
fn fixed_seed_interleavings_conserve_all_five_tasks() {
    let mut bank=ready();
    let mut seed=0x4110_0029u32;
    let mut now=0u64;
    for _ in 0..10_000 {
        seed=seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let slot=(seed as usize)%APP_TASKS;
        bank.publish(slot, 1, now).unwrap();
        assert!(!bank.publish(slot, 1, now+1).unwrap());
        bank.selected(slot, 1, now+2).unwrap();
        if seed & 1 != 0 {
            bank.publish(slot, 1, now+3).unwrap();
            bank.selected(slot, 1, now+4).unwrap();
        }
        bank.first_svc(slot, 1, now+5).unwrap();
        now+=10;
        assert!(bank.readiness().conserved);
    }
    assert_eq!(bank.totals().responses_completed, 10_000);
    assert!(bank.readiness().drained_without_faults);
}

#[test]
fn nested_masks_keep_the_original_start_until_the_outer_enable() {
    let mut bank=MaskBank::new();
    assert!(bank.begin(0, stamp(0)).unwrap());
    assert!(!bank.begin(1, stamp(50)).unwrap());
    assert!(!bank.begin(1, stamp(90)).unwrap());
    assert!(bank.active());
    let start=bank.take_before_enable(1).unwrap();
    assert_eq!(start, stamp(0));
    assert!(!bank.active());
    // Actual register enabling and the second timestamp belong to the backend.
    assert_eq!(bank.record(start, stamp(100), scale()).unwrap().upper_us, 101);
    assert_eq!(bank.histogram().exceeded(), 1);
}

#[test]
fn untracked_mask_invalid_primask_and_duplicate_enable_are_sticky_failures() {
    let mut bank=MaskBank::new();
    assert_eq!(bank.begin(1, stamp(0)), Err(Error::UntrackedMask));
    assert_eq!(bank.begin(2, stamp(0)), Err(Error::InvalidMask));
    bank.begin(0, stamp(0)).unwrap();
    assert_eq!(bank.begin(0, stamp(1)), Err(Error::MaskAlreadyActive));
    assert_eq!(bank.take_before_enable(0), Err(Error::InvalidMask));
    assert!(bank.active());
    assert_eq!(bank.take_before_enable(1).unwrap(), stamp(0));
    assert_eq!(bank.take_before_enable(1), Err(Error::MaskNotActive));
    assert_ne!(bank.faults().flags(), 0);
}

#[test]
fn independent_context_banks_can_hold_distinct_outer_masks() {
    let mut banks=[const { MaskBank::new() }; MASK_CONTEXTS];
    for (index, bank) in banks.iter_mut().enumerate() {
        bank.begin(0, stamp(index as u64)).unwrap();
    }
    for (index, bank) in banks.iter_mut().enumerate().rev() {
        let start=bank.take_before_enable(1).unwrap();
        assert_eq!(start.micros, index as u64);
        bank.record(start, stamp(10), scale()).unwrap();
        assert_eq!(bank.histogram().count(), 1);
        assert!(bank.faults().is_clear());
    }
}

#[test]
fn draining_is_not_full_task_coverage_or_a_zero_sample_performance_pass() {
    let mut bank=ready();
    assert!(bank.readiness().drained_without_faults);
    assert_eq!(bank.readiness().observed_tasks, 0);
    bank.publish(0, 1, 0).unwrap();
    bank.selected(0, 1, 1).unwrap();
    bank.first_svc(0, 1, 2).unwrap();
    assert!(bank.readiness().drained_without_faults);
    assert_eq!(bank.readiness().observed_tasks, 1);
}

#[test]
fn long_ready_intervals_and_reversed_duplicate_timestamps_cannot_disappear() {
    let mut bank=ready();
    bank.publish(0, 1, 50).unwrap();
    assert_eq!(bank.publish(0, 1, 49), Err(Error::ClockReversed));
    assert_eq!(bank.selected(0, 1, u64::from(u32::MAX)+50), Err(Error::SpanTooLong));
    assert_eq!(bank.readiness().queued, 1);
    assert_eq!(bank.readiness().responses, 1);
    assert!(bank.readiness().conserved);
}

#[test]
fn all_svc_operation_classes_and_every_histogram_bucket_remain_distinct() {
    let mut bank=SvcBank::new();
    for operation in 1..30 {
        bank.record(operation, Outcome::Returned, stamp(0), stamp(u64::from(operation)), scale()).unwrap();
    }
    for operation in 1..30 {
        assert_eq!(bank.class(operation).histogram().count(), 1);
        assert_eq!(bank.class(operation).histogram().maximum(), operation+1);
    }
    let mut bank=MaskBank::new();
    for bit in 0..BINS {
        let upper=if bit==0 {1}else{1u64<<bit};
        record_mask(&mut bank, stamp(0), Stamp { micros: upper-1, cycles: 1 }).unwrap();
    }
    assert!(bank.histogram().bins().iter().all(|&n| n==1));
}

#[test]
fn overlapping_reference_timelines_match_latency_and_conservation() {
    let mut bank=ready();
    let mut queued=[None; APP_TASKS];
    let mut responding=[None; APP_TASKS];
    let mut selected=[Vec::<u32>::new(),Vec::new(),Vec::new(),Vec::new(),Vec::new()];
    let mut responses=[Vec::<u32>::new(),Vec::new(),Vec::new(),Vec::new(),Vec::new()];
    let mut seed=0x8A29_4110u32;
    for now in 0..10_000u64 {
        seed=seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let slot=((seed>>16) as usize)%APP_TASKS;
        match (seed>>8)%3 {
            0 => {
                let fresh=queued[slot].is_none();
                assert_eq!(bank.publish(slot, 1, now).unwrap(),fresh);
                if fresh {
                    queued[slot]=Some(now);
                    if responding[slot].is_none() { responding[slot]=Some(now); }
                }
            }
            1 if queued[slot].is_some() => {
                let since=queued[slot].take().unwrap();
                let upper=(now-since+1) as u32;
                assert_eq!(bank.selected(slot, 1, now).unwrap(),upper);
                selected[slot].push(upper);
            }
            2 if queued[slot].is_none() => {
                let expected=responding[slot].take().map(|since| (now-since+1) as u32);
                assert_eq!(bank.first_svc(slot, 1, now).unwrap(),expected);
                if let Some(upper)=expected { responses[slot].push(upper); }
            }
            _ => (),
        }
        bank.check_deadlines(now).unwrap();
        assert!(bank.readiness().conserved);
    }
    for slot in 0..APP_TASKS {
        if let Some(since)=queued[slot].take() {
            let upper=(10_000-since+1) as u32;
            assert_eq!(bank.selected(slot,1,10_000).unwrap(),upper);
            selected[slot].push(upper);
        }
        if let Some(since)=responding[slot].take() {
            let upper=(10_001-since+1) as u32;
            assert_eq!(bank.first_svc(slot,1,10_001).unwrap(),Some(upper));
            responses[slot].push(upper);
        }
        let task=bank.task(slot).unwrap();
        assert_eq!(task.selected().count(),selected[slot].len() as u64);
        assert_eq!(task.responded().count(),responses[slot].len() as u64);
        assert_eq!(task.selected().maximum(),*selected[slot].iter().max().unwrap());
        assert_eq!(task.responded().maximum(),*responses[slot].iter().max().unwrap());
    }
    assert_eq!(bank.readiness().observed_tasks,APP_TASKS as u32);
    assert!(bank.readiness().drained_without_faults);
}

#[test]
fn an_enabled_but_not_published_mask_interval_is_still_pending() {
    let mut bank=MaskBank::new();
    bank.begin(0, stamp(0)).unwrap();
    assert!(bank.active());
    let taken=bank.take_before_enable(1).unwrap();
    assert!(!bank.active());
    assert!(bank.publishing());
    assert_eq!(bank.histogram().count(), 0);
    assert_eq!(bank.begin(0, stamp(1)), Err(Error::MaskPublicationPending));
    assert_eq!(bank.record(stamp(1), stamp(2), scale()), Err(Error::StaleMaskSample));
    assert!(bank.publishing());
    bank.record(taken, stamp(3), scale()).unwrap();
    assert!(!bank.publishing());
    assert_eq!(bank.histogram().count(), 1);
    assert!(!bank.faults().is_clear());
}

#[test]
fn a_mask_sample_cannot_be_published_twice_or_before_capture() {
    let mut bank=MaskBank::new();
    assert_eq!(bank.record(stamp(0),stamp(1),scale()), Err(Error::MaskNotActive));
    bank.begin(0,stamp(0)).unwrap();
    assert_eq!(bank.record(stamp(0),stamp(1),scale()), Err(Error::MaskNotActive));
    assert!(bank.active());
    let taken=bank.take_before_enable(1).unwrap();
    bank.record(taken,stamp(1),scale()).unwrap();
    assert_eq!(bank.record(taken,stamp(2),scale()), Err(Error::MaskNotActive));
    assert_eq!(bank.histogram().count(),1);
}
