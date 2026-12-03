#[path = "../../src/task/queue_cost_state.rs"]
#[allow(dead_code)]
mod model;
use model::*;

#[path = "../../src/task/domain.rs"]
#[allow(dead_code)]
mod domain;
#[path = "../../src/task/wait.rs"]
#[allow(dead_code)]
mod wait;

// Reproduce the fixture's ClockNow -> relative QueueSend registration gap
// with the real wait table. This does not claim a particular HIL interleaving.
fn simultaneous_expiry(read_tick: u32, registration_delays: [u32; 3]) -> Vec<usize> {
    use wait::{Wait, WaitKey, WaitKind, WaitTable};
    let key = WaitKey { object: 9, kind: WaitKind::QueueSend };
    let mut waits = WaitTable::<3>::new();
    let deadline = read_tick.wrapping_add(50);
    let relative = deadline.wrapping_sub(read_tick);
    let tickets = std::array::from_fn::<_, 3, _>(|pid| {
        waits.begin(pid, key, Wait::For(relative),
            read_tick.wrapping_add(registration_delays[pid]), pid).unwrap()
    });
    let mut due_per_tick = Vec::new();
    for offset in 0..=2 {
        let now = deadline.wrapping_add(offset);
        let due = tickets.iter().filter(|ticket| waits.ticket(ticket.pid()).is_some()
            && !waits.eligible(**ticket, key, now)).count();
        due_per_tick.push(due);
        // The dedicated fixture only defers the scan when all three are due.
        if due == 3 { break; }
        for pid in 0..3 { waits.expire(pid, now); }
    }
    due_per_tick
}

#[test]
fn common_relative_deadline_is_not_a_common_registration_deadline() {
    assert_eq!(simultaneous_expiry(100, [0, 0, 0]), [3]);
    assert_eq!(simultaneous_expiry(100, [0, 1, 0]), [2, 1, 0]);
    assert_eq!(simultaneous_expiry(100, [0, 1, 2]), [1, 1, 1]);
}

#[test]
fn fixture_expiry_gate_requires_equal_registration_skew_including_wrap() {
    for read_tick in [100, u32::MAX - 20] {
        for a in 0..=2 {
            for b in 0..=2 {
                for c in 0..=2 {
                    let counts = simultaneous_expiry(read_tick, [a, b, c]);
                    assert_eq!(counts.contains(&3), a == b && b == c,
                        "read={read_tick} skew={a},{b},{c} counts={counts:?}");
                }
            }
        }
    }
}

#[test]
fn absolute_auxiliary_deadline_survives_registration_skew_and_wrap() {
    use wait::{Wait, WaitKey, WaitKind, WaitTable};
    let key = WaitKey { object: 9, kind: WaitKind::QueueSend };
    for start in [100u32, u32::MAX - 20] {
        let deadline = start.wrapping_add(50);
        for a in 0..=2 {
            for b in 0..=2 {
                for c in 0..=2 {
                    let mut waits = WaitTable::<3>::new();
                    let tickets = std::array::from_fn::<_, 3, _>(|pid| {
                        let now = start.wrapping_add([a, b, c][pid]);
                        let remaining = auxiliary_remaining(deadline, now, 50).unwrap();
                        waits.begin(pid, key, Wait::For(remaining), now, pid).unwrap()
                    });
                    for ticket in tickets {
                        assert!(waits.eligible(ticket, key, deadline.wrapping_sub(1)));
                        assert!(waits.expire(ticket.pid(), deadline.wrapping_sub(1)).is_none());
                        assert!(!waits.eligible(ticket, key, deadline));
                        let completion = waits.expire(ticket.pid(), deadline).unwrap();
                        assert_eq!(completion.outcome(), wait::Outcome::TimedOut);
                        assert!(waits.expire(ticket.pid(), deadline).is_none());
                    }
                }
            }
        }
    }
}

#[test]
fn auxiliary_deadline_refuses_missed_extended_or_unbounded_waits() {
    for start in [100u32, u32::MAX - 20] {
        let deadline = start.wrapping_add(50);
        assert_eq!(auxiliary_remaining(deadline, start, 50), Some(50));
        assert_eq!(auxiliary_remaining(deadline, deadline.wrapping_sub(1), 50), Some(1));
        for now in [deadline, deadline.wrapping_add(1), start.wrapping_sub(1)] {
            assert_eq!(auxiliary_remaining(deadline, now, 50), None);
        }
        for sampled in [0, 49, 51, u32::MAX] {
            assert_eq!(auxiliary_remaining(deadline, start, sampled), None);
        }
    }
}

#[test]
fn finite_reachable_matrix() {
    let cases: Vec<_> = (0..CASES).map(|i| Case::decode(i).unwrap()).collect();
    assert_eq!(cases.len(), 32);
    for c in &cases {
        assert!(c.payload <= 512 && c.occupied <= 8 && c.peers() <= 3);
        assert!(!(c.receivers > 0 && c.occupied > 0));
        assert!(!(c.senders > 0 && c.occupied != 8));
    }
    assert_eq!(cases.iter().filter(|c| c.expired > 0).count(), 6);
    assert_eq!(cases.iter().filter(|c| c.blocks()).count(), 4);
    assert!(Case::decode(CASES).is_none());
    assert!(Case::decode(u32::MAX).is_none());
}

#[test]
fn all_conditions_are_distinct() {
    for a in 0..CASES {
        for b in a + 1..CASES {
            let mut x = Case::decode(a).unwrap();
            let y = Case::decode(b).unwrap();
            x.id = b;
            assert_ne!(x, y);
        }
    }
}

#[test]
fn correlated_state_rejects_mismatched_load_and_setup_calls() {
    for id in 0..CASES {
        let c = Case::decode(id).unwrap();
        let mut r = Record::new();
        r.case = id; r.sequence = 1; r.slot = TARGET as u32; r.tag = TARGET_TAG | 1;
        r.payload = c.payload; r.wait_kind = u32::from(c.timed);
        r.wait_ticks = if c.timed { 100 } else { 0 }; r.occupied = c.occupied;
        r.receivers = c.receivers; r.senders = c.senders; r.due = c.expired;
        assert!(r.state_matches(c));
        r.tag = 1; assert!(!r.state_matches(c));
        r.tag = TARGET_TAG | 1; r.payload += 1; assert!(!r.state_matches(c));
    }
}

#[test]
fn q_points_require_complete_unique_ordered_samples_and_allow_wrap() {
    let mut r = Record::new();
    assert!(r.q_deltas().is_none());
    for i in 0..7 { r.stamp(i, (u32::MAX - 5).wrapping_add(i as u32 * 3)); }
    assert_eq!(r.q_deltas(), Some([3; 6]));
    r.stamp(2, 0); assert!(r.q_deltas().is_none());
    let mut r = Record::new();
    for i in 0..7 { r.stamp(i, 20 - i as u32); }
    assert!(r.q_deltas().is_none());
}
