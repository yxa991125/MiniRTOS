#[path = "../../tests/qemu_mpu/src/uart_multi_case.rs"]
mod cases;
use cases::{Case,Kind};

#[test]
fn selection_order_is_not_pid_order_and_covers_both_priority_and_fifo() {
    assert_eq!(cases::COUNT,8);assert_eq!(cases::WAIT,100);assert!(Case::new(8).is_none());
    for i in 0..8 {
        let c=Case::new(i).unwrap();assert!(!c.name().is_empty());
        if i<4 {assert_eq!((c.policy(),c.enrolled(),c.granted()),("priority",[2,3],[3,2]));}
        else {assert_eq!((c.policy(),c.enrolled(),c.granted()),("fifo",[5,4],[5,4]));}
    }
}
#[test]
fn readiness_is_shared_but_read_and_write_consume_one_resource() {
    for i in 0..8 {let c=Case::new(i).unwrap();
        assert_eq!(c.value(),u32::from(matches!(c.kind(),Kind::Read|Kind::Write)));
        assert_eq!(c.consuming(),matches!(i%4,0|1));assert_eq!(c.tx(),i%2==1);
        assert_eq!(c.byte(1),c.byte(0)+1);
    }
}
#[test]
fn transmitted_payloads_retain_exact_filler_and_selected_writer_order() {
    let mut count=0;let mut sum=0;
    for i in 0..8 {let c=Case::new(i).unwrap();for j in 0..c.wire_bytes(){
        let b=c.wire_byte(j);if j<1024 {assert_eq!(b,0x5A);}
        else {assert_eq!(b,0x30+(c.granted()[j-1024]-2) as u8);}
        count+=1;sum+=b as u32;
    }}
    assert_eq!((count,sum),(4100,368838));
}

#[test]
fn mixed_waiters_freeze_observation_consumption_and_unsatisfied_head() {
    use cases::MixedCase;
    assert_eq!(cases::MIXED_COUNT, 8);
    assert!(MixedCase::new(8).is_none());
    let expected = [
        ([Kind::Read, Kind::RxReady], vec![1, 2]),
        ([Kind::RxReady, Kind::Read], vec![2]),
        ([Kind::Write, Kind::Write], vec![0, 1, 2]),
        ([Kind::Write, Kind::TxReady], vec![0, 1, 2]),
        ([Kind::TxReady, Kind::Write], vec![0, 2]),
        ([Kind::TxReady, Kind::TxReady], vec![0, 2]),
    ];
    for (index, (kinds, completions)) in expected.into_iter().enumerate() {
        let c = MixedCase::new(index).unwrap();
        assert!(!c.name().is_empty());
        assert_eq!(c.kinds(), kinds);
        assert_eq!((0..c.pulses()).map(|p| c.completed(p)).collect::<Vec<_>>(), completions);
        for rank in 0..2 {
            assert!(c.delivered_offset(rank) < cases::WAIT);
            assert_eq!(c.values()[rank], match kinds[rank] {
                Kind::Write => c.lengths()[rank] as u32, Kind::Read => 1, _ => 0,
            });
        }
        if c.tx() { assert_eq!(c.released(0), 1); assert_eq!(c.released(1), 511); }
    }
}

#[test]
fn mixed_wire_and_ring_budgets_preserve_full_512_byte_write() {
    use cases::MixedCase;
    let mut bytes = 0;
    let mut sum = 0;
    let expected_ring = [vec![0, 1], vec![0], vec![1023, 1024, 1024],
        vec![1023, 1024, 1023], vec![1023, 513], vec![1023, 512]];
    for (index, rings) in expected_ring.into_iter().enumerate() {
        let c = MixedCase::new(index).unwrap();
        assert_eq!((0..c.pulses()).map(|p| c.ring_after(p)).collect::<Vec<_>>(), rings);
        let mut pending = if c.tx() {1024} else {0};
        let mut granted = 0;
        for pulse in 0..c.pulses() {
            if c.tx() { pending -= c.released(pulse); } else { pending += 1; }
            for rank in granted..c.completed(pulse) {
                match c.kinds()[rank] {
                    Kind::Write => pending += c.lengths()[rank], Kind::Read => pending -= 1, _ => (),
                }
            }
            granted = c.completed(pulse);
            assert_eq!(pending, c.ring_after(pulse));
        }
        assert_eq!(granted, 2);
        for i in 0..c.wire_bytes() { bytes += 1; sum += c.wire_byte(i) as u32; }
    }
    assert_eq!((bytes, sum), (5122, 472270));
}

#[test]
fn expired_head_cases_keep_full_deadlines_and_exclude_its_payload() {
    use cases::MixedCase;
    let mut bytes=0;let mut checksum=0;
    for index in 6..8 {
        let c=MixedCase::new(index).unwrap();assert!(c.expires());
        assert_eq!(c.lengths(),[512,1]);assert_eq!(cases::WAIT,100);
        assert_eq!(c.values(),if index==6 {[0,1]}else{[0,0]});
        assert_eq!(c.arrival(),index==7);
        for pulse in 0..c.pulses() {
            assert_eq!(c.released(pulse),1);assert_eq!(c.completed(pulse),0);assert_eq!(c.ring_after(pulse),1023);
        }
        assert_eq!(c.delivered_offset(0),if index==6 {5}else{8});
        assert_eq!(c.delivered_offset(1),c.delivered_offset(0));
        assert_eq!(c.wire_bytes(),1025);
        for i in 0..c.wire_bytes() {
            let byte=c.wire_byte(i);assert_ne!(byte,c.writer_byte(0));bytes+=1;checksum+=byte as u32;
        }
    }
    assert_eq!((bytes,checksum),(2050,184594));
}
