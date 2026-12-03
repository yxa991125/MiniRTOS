#![allow(dead_code)]
#[path = "../../src/task/domain.rs"]
mod domain;
#[path = "../../src/task/wait.rs"]
mod wait;

use wait::{CompleteError, Outcome, Wait, WaitError, WaitKey, WaitKind, WaitTable};

#[test]
fn pending_bits_track_only_successful_transitions_including_bit_31() {
    let mut table = WaitTable::<32>::new();
    assert!(!table.has_pending());
    assert_eq!(table.begin(0, SIGNAL, Wait::Poll, 0, 0), Err(WaitError::WouldBlock));
    assert_eq!(table.pending_mask(), 0);
    let a = table.begin(31, SIGNAL, Wait::For(2), u32::MAX, 0).unwrap();
    let b = table.begin(2, SIGNAL, Wait::Forever, 0, 0).unwrap();
    assert_eq!(table.pending_mask(), 0x8000_0004);
    assert!(table.has_pending());
    assert_eq!(table.pending_count(), 2);
    assert_eq!(table.begin(2, SIGNAL, Wait::Forever, 0, 0), Err(WaitError::Busy));
    assert_eq!(table.select_with_priorities(SIGNAL, 0, || [1; 32]), Some(a));
    assert_eq!(table.pending_mask(), 0x8000_0004);
    assert!(table.expire(31, 0).is_none());
    assert_eq!(table.expire(31, 1).unwrap().ticket(), a);
    assert_eq!(table.pending_mask(), 4);
    assert_eq!(table.select_with_priorities(SIGNAL, 1, || panic!("single waiter")), Some(b));
    assert_eq!(table.finish(a, SIGNAL, Outcome::Granted, 1), Err(CompleteError::StaleTicket));
    assert_eq!(table.pending_mask(), 4);
    table.finish(b, SIGNAL, Outcome::Cancelled, 1).unwrap();
    assert_eq!(table.pending_mask(), 0);
    assert_eq!(table.pending_count(), 0);
    assert!(!table.has_pending());
}

#[test]
fn deferred_priorities_are_not_read_for_zero_or_one_eligible_waiter() {
    let mut table = WaitTable::<8>::new();
    assert_eq!(table.select_with_priorities(SIGNAL, 0, || panic!("empty priority read")), None);
    let first = table.begin(5, SIGNAL, Wait::For(4), u32::MAX-1, 10).unwrap();
    let other = WaitKey { object: 2, ..SIGNAL };
    table.begin(0, other, Wait::Forever, 0, 20).unwrap();
    table.begin(2, SIGNAL, Wait::For(1), u32::MAX-1, 30).unwrap();
    let stats = table.stats();
    assert_eq!(table.select_with_priorities(SIGNAL, u32::MAX, || panic!("single priority read")), Some(first));
    assert_eq!(table.select_with_priorities(SIGNAL, 2, || panic!("expired priority read")), None);
    assert_eq!(table.stats(), stats);
    assert_eq!(table.pending_count(), 3);
}

#[test]
fn deferred_competition_keeps_priority_and_fifo_with_one_snapshot() {
    let mut table = WaitTable::<8>::new();
    let calls = core::cell::Cell::new(0);
    for pid in [6, 2, 5, 0, 7, 4, 1, 3] {
        table.begin(pid, SIGNAL, Wait::Forever, 0, pid).unwrap();
    }
    for priorities in [[u8::MAX;8], [0,1,2,3,4,5,6,7], [3,1,2,1,4,0,0,2]] {
        let before = calls.get();
        let actual = table.select_with_priorities(SIGNAL, 0, || {
            calls.set(calls.get()+1);
            priorities
        });
        assert_eq!(actual, table.select(SIGNAL, 0, &priorities));
        assert_eq!(calls.get(), before+1);
    }
}

#[test]
fn competing_channel_keys_share_the_deferred_snapshot_during_completion() {
    let mut table = WaitTable::<8>::new();
    let send = WaitKey { kind: WaitKind::QueueSend, ..SIGNAL };
    let receive = WaitKey { kind: WaitKind::QueueReceive, ..SIGNAL };
    for (pid,key) in [(4,send),(2,receive),(6,send),(0,receive)] {
        table.begin(pid,key,Wait::Forever,0,pid).unwrap();
    }
    let queries = core::cell::Cell::new(0);
    let original = [5,4,3,2,1,0,1,2];
    let mut cached = None;
    let mut priorities = || *cached.get_or_insert_with(|| {
        queries.set(queries.get()+1);
        original
    });
    for key in [receive,send,receive,send,receive,send] {
        let expected = table.select(key,0,&original);
        assert_eq!(table.select_with_priorities(key,0,&mut priorities),expected);
        if let Some(ticket) = expected {
            table.finish(ticket,key,Outcome::Granted,0).unwrap();
        }
    }
    assert_eq!(queries.get(),1);
    assert_eq!(table.pending_count(),0);
    assert_eq!(table.stats().granted,4);
}

#[test]
fn trusted_delivery_priority_changes_require_the_original_eager_snapshot() {
    for with_hook in [false,true] {
        let mut table = WaitTable::<8>::new();
        let receive = WaitKey { kind: WaitKind::QueueReceive, ..SIGNAL };
        let send = WaitKey { kind: WaitKind::QueueSend, ..SIGNAL };
        table.begin(0,receive,Wait::Forever,0,0).unwrap();
        let older = table.begin(2,send,Wait::Forever,0,2).unwrap();
        let later = table.begin(3,send,Wait::Forever,0,3).unwrap();
        let mut source = [0,1,2,3,4,5,6,7];
        let original = source;
        let mut cached = with_hook.then_some(source);
        let first = table.select_with_priorities(receive,0,|| *cached.get_or_insert(source)).unwrap();
        table.finish(first,receive,Outcome::Granted,0).unwrap();
        if with_hook {
            // Trusted TaskUnblock callback changes priorities after this delivery.
            source[2]=7;
            source[3]=0;
        }
        let selected = table.select_with_priorities(send,0,|| *cached.get_or_insert(source));
        assert_eq!(selected,Some(older));
        assert_eq!(selected,table.select(send,0,&original));
        if with_hook {
            assert_eq!(table.select(send,0,&source),Some(later));
        }
    }
}

#[test]
fn eligibility_checks_exact_ticket_kind_and_strict_deadline_without_consumption() {
    let mut table = WaitTable::<1>::new();
    let key = WaitKey {
        object: 2,
        kind: WaitKind::Reply,
    };
    let ticket = table.begin(0, key, Wait::For(2), 10, 0).unwrap();
    assert!(table.eligible(ticket, key, 11));
    assert!(!table.eligible(ticket, key, 12));
    assert!(!table.eligible(
        ticket,
        WaitKey {
            kind: WaitKind::Signal,
            ..key
        },
        11
    ));
    assert_eq!(table.pending_count(), 1);
    table.expire(0, 12).unwrap();
    let next = table.begin(0, key, Wait::Forever, 13, 0).unwrap();
    assert!(!table.eligible(ticket, key, 13));
    assert!(table.eligible(next, key, 13));
}

const SIGNAL: WaitKey = WaitKey {
    object: 1,
    kind: WaitKind::Signal,
};

#[test]
fn max_priority_ties_preserve_registration_order_not_pid_order() {
    let mut table = WaitTable::<8>::new();
    for pid in (0..8).rev() {
        table.begin(pid, SIGNAL, Wait::Forever, 0, pid).unwrap();
    }
    for expected in (0..8).rev() {
        let ticket = table.select(SIGNAL, 0, &[u8::MAX; 8]).unwrap();
        assert_eq!(ticket.pid(), expected);
        table.finish(ticket, SIGNAL, Outcome::Granted, 0).unwrap();
    }
}

#[test]
fn selection_matches_public_eligibility_model_across_10000_tables() {
    let mut seed = 0x5968_12f3u32;
    let mut random = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    for round in 0..10000 {
        let mut table = WaitTable::<8>::new();
        let start = if round % 2 == 0 { u32::MAX - 6 } else { random() };
        let mut order = [0, 1, 2, 3, 4, 5, 6, 7];
        for i in (1..8).rev() {
            order.swap(i, random() as usize % (i + 1));
        }
        let mut priorities = [0; 8];
        for pid in order {
            let value = random();
            priorities[pid] = if round % 4 == 0 { u8::MAX } else { (value % 8) as u8 };
            if value & 7 == 0 { continue }
            let key = WaitKey { object: (value % 3) as usize,
                kind: if value & 2 == 0 { WaitKind::Signal } else { WaitKind::QueueReceive } };
            let wait = if value & 1 == 0 { Wait::Forever } else { Wait::For(value % 12 + 1) };
            table.begin(pid, key, wait, start, pid).unwrap();
        }
        for offset in [0u32, 1, 5, 6, 7, 12, 13] {
            let now = start.wrapping_add(offset);
            for object in 0..3 {
                for kind in [WaitKind::Signal, WaitKind::QueueReceive, WaitKind::Reply] {
                    let key = WaitKey { object, kind };
                    let expected = (0..8)
                        .filter_map(|pid| table.ticket(pid))
                        .filter(|ticket| table.eligible(*ticket, key, now))
                        .min_by_key(|ticket| (priorities[ticket.pid()], ticket.sequence()));
                    assert_eq!(table.select(key, now, &priorities), expected);
                    let queries = core::cell::Cell::new(0);
                    let eligible = (0..8).filter_map(|pid| table.ticket(pid))
                        .filter(|ticket| table.eligible(*ticket,key,now)).count();
                    let stats = table.stats();
                    assert_eq!(table.select_with_priorities(key,now,|| {
                        queries.set(queries.get()+1);
                        priorities
                    }),expected);
                    assert_eq!(queries.get(),usize::from(eligible>1));
                    assert_eq!(table.stats(),stats);
                }
            }
        }
    }
}

#[test]
fn waiting_storage_is_fixed_by_task_count_not_request_count() {
    assert!(core::mem::size_of::<WaitTable<8>>() <= 512);
    let mut table = WaitTable::<8>::new();
    for pid in 0..8 {
        table.begin(pid, SIGNAL, Wait::Forever, 0, pid).unwrap();
    }
    assert_eq!(table.pending_count(), 8);
    for pid in 0..8 {
        let ticket = table.ticket(pid).unwrap();
        table.finish(ticket, SIGNAL, Outcome::Granted, 0).unwrap();
    }
    assert_eq!(table.pending_count(), 0);
    assert_eq!(table.stats().started, table.stats().granted);
}

#[test]
fn poll_zero_finite_and_invalid_durations_leave_no_records_or_identity_gaps() {
    let mut table = WaitTable::<2>::new();
    for (wait, error) in [
        (Wait::Poll, WaitError::WouldBlock),
        (Wait::For(0), WaitError::WouldBlock),
        (Wait::For(0x8000_0000), WaitError::InvalidTimeout),
        (Wait::For(u32::MAX), WaitError::InvalidTimeout),
    ] {
        assert_eq!(table.begin(0, SIGNAL, wait, 7, 123), Err(error));
        assert_eq!(table.pending_count(), 0);
    }
    assert_eq!(table.stats().started, 0);
    assert_eq!(
        table
            .begin(0, SIGNAL, Wait::Forever, 7, 123)
            .unwrap()
            .sequence(),
        1
    );
    assert_eq!(Wait::For(0).raw(), Ok(0));
    assert_eq!(Wait::from_raw(0), Ok(Wait::Poll));
    assert_eq!(Wait::from_raw(u32::MAX), Ok(Wait::Forever));
    assert_eq!(Wait::from_raw(0x8000_0000), Err(WaitError::InvalidTimeout));
}

#[test]
fn one_active_wait_per_task_rejects_replacement_and_capacity_overflow() {
    let mut table = WaitTable::<2>::new();
    let first = table.begin(0, SIGNAL, Wait::Forever, 10, 123).unwrap();
    assert_eq!(
        table.begin(0, SIGNAL, Wait::For(1), 10, 456),
        Err(WaitError::Busy)
    );
    assert_eq!(table.ticket(0), Some(first));
    table.begin(1, SIGNAL, Wait::Forever, 10, 789).unwrap();
    assert_eq!(
        table.begin(2, SIGNAL, Wait::Forever, 10, 123),
        Err(WaitError::InvalidTask)
    );
    assert_eq!(table.pending_count(), 2);
    let done = table.finish(first, SIGNAL, Outcome::Granted, 10).unwrap();
    assert_eq!(done.context(), 123);
    assert_eq!(
        table
            .begin(0, SIGNAL, Wait::Forever, 10, 456)
            .unwrap()
            .sequence(),
        3
    );
    assert_eq!(table.stats().started, 3);
    assert_eq!(
        WaitTable::<0>::new().begin(0, SIGNAL, Wait::Forever, 0, 0),
        Err(WaitError::InvalidTask)
    );
}

#[test]
fn deadline_minus_one_grants_once_even_when_delivery_is_late() {
    let mut table = WaitTable::<1>::new();
    let ticket = table.begin(0, SIGNAL, Wait::For(10), 100, 123).unwrap();
    let completion = table.finish(ticket, SIGNAL, Outcome::Granted, 109).unwrap();
    assert!(table.expire(0, 115).is_none());
    assert_eq!(completion.outcome(), Outcome::Granted);
    assert_eq!(completion.context(), 123);
    assert_eq!(completion.ticket(), ticket);
    assert_eq!(
        table.finish(ticket, SIGNAL, Outcome::Granted, 115),
        Err(CompleteError::StaleTicket)
    );
    assert_eq!(table.stats().granted, 1);
    assert_eq!(table.stats().timed_out, 0);
}

#[test]
fn grant_or_cancel_at_or_after_deadline_times_out_without_expiry_scan() {
    for now in [110, 111, 200] {
        for requested in [Outcome::Granted, Outcome::Cancelled] {
            let mut table = WaitTable::<1>::new();
            let ticket = table.begin(0, SIGNAL, Wait::For(10), 100, 123).unwrap();
            assert_eq!(table.select(SIGNAL, now, &[1]), None);
            let completion = table.finish(ticket, SIGNAL, requested, now).unwrap();
            assert_eq!(completion.outcome(), Outcome::TimedOut);
            assert_eq!(table.stats().timed_out, 1);
            assert_eq!(table.stats().granted, 0);
            assert!(table.expire(0, now).is_none());
        }
    }
}

#[test]
fn early_timeout_and_wrong_object_have_no_side_effects() {
    let mut table = WaitTable::<1>::new();
    let ticket = table.begin(0, SIGNAL, Wait::For(10), 100, 123).unwrap();
    assert_eq!(
        table.finish(ticket, SIGNAL, Outcome::TimedOut, 109),
        Err(CompleteError::NotExpired)
    );
    assert_eq!(
        table.finish(
            ticket,
            WaitKey {
                object: 2,
                ..SIGNAL
            },
            Outcome::Granted,
            109
        ),
        Err(CompleteError::WrongObject)
    );
    assert_eq!(
        table.finish(
            ticket,
            WaitKey {
                kind: WaitKind::Reply,
                ..SIGNAL
            },
            Outcome::Granted,
            109
        ),
        Err(CompleteError::WrongObject)
    );
    assert_eq!(table.pending_count(), 1);
    assert_eq!(table.stats().granted, 0);
    assert_eq!(table.expire(0, 110).unwrap().outcome(), Outcome::TimedOut);
}

#[test]
fn stale_irq_reply_and_cancel_cannot_complete_the_next_wait() {
    let mut table = WaitTable::<1>::new();
    let old = table.begin(0, SIGNAL, Wait::For(1), 0, 123).unwrap();
    table.expire(0, 1).unwrap();
    let new = table.begin(0, SIGNAL, Wait::Forever, 1, 456).unwrap();
    for outcome in [Outcome::Granted, Outcome::TimedOut, Outcome::Cancelled] {
        assert_eq!(
            table.finish(old, SIGNAL, outcome, 1),
            Err(CompleteError::StaleTicket)
        );
        assert_eq!(table.ticket(0), Some(new));
    }
    assert_eq!(
        table
            .finish(new, SIGNAL, Outcome::Granted, 1)
            .unwrap()
            .context(),
        456
    );
    assert_eq!(table.pending_count(), 0);
}

#[test]
fn finite_deadlines_wrap_and_forever_never_expires() {
    let mut table = WaitTable::<2>::new();
    let ticket = table
        .begin(0, SIGNAL, Wait::For(4), u32::MAX - 2, 123)
        .unwrap();
    let forever = table
        .begin(1, SIGNAL, Wait::Forever, u32::MAX - 2, 456)
        .unwrap();
    for now in [u32::MAX - 2, u32::MAX - 1, u32::MAX, 0] {
        assert!(table.expire(0, now).is_none());
        assert!(table.expire(1, now).is_none());
    }
    assert_eq!(table.expire(0, 1).unwrap().ticket(), ticket);
    assert!(table.expire(1, 0x8000_0000).is_none());
    assert_eq!(
        table.finish(forever, SIGNAL, Outcome::TimedOut, u32::MAX),
        Err(CompleteError::NotExpired)
    );
    assert_eq!(
        table
            .finish(forever, SIGNAL, Outcome::Granted, 3)
            .unwrap()
            .outcome(),
        Outcome::Granted
    );
    let max = table
        .begin(0, SIGNAL, Wait::For(i32::MAX as u32), 10, 789)
        .unwrap();
    assert!(
        table
            .expire(0, 10u32.wrapping_add(i32::MAX as u32 - 1))
            .is_none()
    );
    assert_eq!(
        table
            .expire(0, 10u32.wrapping_add(i32::MAX as u32))
            .unwrap()
            .ticket(),
        max
    );
}

#[test]
fn waiter_selection_uses_live_priority_then_non_reused_fifo_order() {
    let mut table = WaitTable::<4>::new();
    let first = table.begin(2, SIGNAL, Wait::Forever, 0, 1).unwrap();
    let second = table.begin(1, SIGNAL, Wait::Forever, 0, 2).unwrap();
    let third = table.begin(0, SIGNAL, Wait::Forever, 0, 3).unwrap();
    let other = WaitKey {
        kind: WaitKind::QueueReceive,
        ..SIGNAL
    };
    let fourth = table.begin(3, other, Wait::Forever, 0, 4).unwrap();
    assert_eq!(table.select(SIGNAL, 0, &[2, 2, 2, 0]), Some(first));
    assert_eq!(table.select(SIGNAL, 0, &[1, 2, 2, 0]), Some(third));
    assert_eq!(table.select(SIGNAL, 0, &[2, 1, 2, 0]), Some(second));
    assert_eq!(table.select(other, 0, &[2, 2, 2, 0]), Some(fourth));
    table.finish(first, SIGNAL, Outcome::Granted, 0).unwrap();
    assert_eq!(table.select(SIGNAL, 0, &[2, 2, 2, 0]), Some(second));
}

#[test]
fn batch_expiry_returns_each_completion_once_and_preserves_other_waits() {
    let mut table = WaitTable::<4>::new();
    for pid in 0..3 {
        table
            .begin(pid, SIGNAL, Wait::For(1), 5, 100 + pid)
            .unwrap();
    }
    table.begin(3, SIGNAL, Wait::Forever, 5, 103).unwrap();
    for pid in 0..3 {
        assert_eq!(table.expire(pid, 6).unwrap().context(), 100 + pid);
        assert!(table.expire(pid, 6).is_none());
    }
    assert!(table.expire(3, 6).is_none());
    assert_eq!(table.stats().timed_out, 3);
    assert_eq!(table.pending_count(), 1);
}

#[test]
fn cancel_and_grant_have_a_single_winner_before_deadline() {
    for first in [Outcome::Cancelled, Outcome::Granted] {
        let mut table = WaitTable::<1>::new();
        let ticket = table.begin(0, SIGNAL, Wait::For(10), 0, 123).unwrap();
        assert_eq!(
            table.finish(ticket, SIGNAL, first, 5).unwrap().outcome(),
            first
        );
        assert_eq!(
            table.finish(ticket, SIGNAL, Outcome::Granted, 5),
            Err(CompleteError::StaleTicket)
        );
        assert_eq!(
            table.finish(ticket, SIGNAL, Outcome::Cancelled, 5),
            Err(CompleteError::StaleTicket)
        );
        assert_eq!(table.stats().cancelled + table.stats().granted, 1);
    }
}

#[test]
fn failed_service_completion_is_unique_and_deadline_still_wins() {
    for now in [9, 10] {
        let mut table = WaitTable::<1>::new();
        let ticket = table.begin(0, SIGNAL, Wait::For(10), 0, 123).unwrap();
        let completion = table.finish(ticket, SIGNAL, Outcome::Failed, now).unwrap();
        assert_eq!(
            completion.outcome(),
            if now == 9 {
                Outcome::Failed
            } else {
                Outcome::TimedOut
            }
        );
        assert_eq!(table.stats().failed, if now == 9 { 1 } else { 0 });
        assert_eq!(
            table.finish(ticket, SIGNAL, Outcome::Granted, now),
            Err(CompleteError::StaleTicket)
        );
    }
}

#[test]
fn seeded_ten_thousand_completion_races_conserve_results_and_identities() {
    const SEED: u32 = 0xC027_1023;
    let mut random = SEED;
    let mut table = WaitTable::<1>::new();
    let mut previous = None;
    for round in 0..10_000u32 {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        let start = u32::MAX.wrapping_sub(round * 17);
        let deadline = start.wrapping_add(3);
        let ticket = table
            .begin(0, SIGNAL, Wait::For(3), start, round as usize)
            .unwrap();
        if let Some(old) = previous {
            assert_eq!(
                table.finish(old, SIGNAL, Outcome::Granted, start),
                Err(CompleteError::StaleTicket)
            );
        }
        let offset = random % 3;
        let now = deadline.wrapping_sub(1).wrapping_add(offset);
        let expected = if offset == 0 {
            Outcome::Granted
        } else {
            Outcome::TimedOut
        };
        let completion = if random & 8 != 0 && offset != 0 {
            let completion = table.expire(0, now).unwrap();
            assert_eq!(
                table.finish(ticket, SIGNAL, Outcome::Granted, now),
                Err(CompleteError::StaleTicket)
            );
            completion
        } else {
            table.finish(ticket, SIGNAL, Outcome::Granted, now).unwrap()
        };
        assert_eq!(
            completion.outcome(),
            expected,
            "seed={SEED:#x} round={round}"
        );
        assert_eq!(completion.context(), round as usize);
        assert!(table.expire(0, now).is_none());
        assert_eq!(table.pending_count(), 0);
        assert_eq!(table.stats().granted + table.stats().timed_out, round + 1);
        previous = Some(ticket);
    }
    assert_eq!(table.stats().started, 10_000);
    assert_eq!(table.stats().cancelled, 0);
}

#[test]
fn eight_wait_slots_reuse_mixed_completions_across_wrap_without_stale_delivery() {
    let mut table = WaitTable::<8>::new();
    let start = u32::MAX - 15;
    let deadline = start.wrapping_add(32);
    let old: [_; 8] = core::array::from_fn(|pid| {
        let duration = if pid % 4 == 1 { 32 } else { 33 };
        table.begin(pid, SIGNAL, Wait::For(duration), start, pid).unwrap()
    });
    assert_eq!(table.pending_count(), 8);
    assert_eq!(table.begin(8, SIGNAL, Wait::Forever, start, 8), Err(WaitError::InvalidTask));
    let mut current = old;
    for pid in 0..8 {
        let outcome = [Outcome::Granted, Outcome::TimedOut, Outcome::Cancelled, Outcome::Failed][pid % 4];
        let now = deadline;
        let done = table.finish(old[pid], SIGNAL, outcome, now).unwrap();
        assert_eq!((done.outcome(), done.context()), (outcome, pid));
        assert_eq!(table.pending_count(), 7);
        current[pid] = table.begin(pid, SIGNAL, Wait::Forever, now, pid + 8).unwrap();
        assert_ne!(current[pid], old[pid]);
        assert_eq!(table.finish(old[pid], SIGNAL, Outcome::Granted, now), Err(CompleteError::StaleTicket));
        assert_eq!(table.ticket(pid), Some(current[pid]));
        assert_eq!(table.pending_count(), 8);
    }
    let stats = table.stats();
    assert_eq!((stats.started, stats.granted, stats.timed_out, stats.cancelled, stats.failed), (16, 2, 2, 2, 2));
    assert_eq!(stats.started, stats.granted + stats.timed_out + stats.cancelled + stats.failed + table.pending_count() as u32);
    for pid in 0..8 {
        assert!(table.expire(pid, deadline + 1).is_none());
        let done = table.finish(current[pid], SIGNAL, Outcome::Granted, deadline + 1).unwrap();
        assert_eq!(done.context(), pid + 8);
    }
    assert_eq!(table.pending_count(), 0);
    let stats = table.stats();
    assert_eq!((stats.started, stats.granted, stats.timed_out, stats.cancelled, stats.failed), (16, 10, 2, 2, 2));
}
