#[path = "../../tests/qemu_mpu/src/uart_pressure_case.rs"]
mod pressure;
#[path = "../../tests/qemu_mpu/src/uart_deadline_case.rs"]
mod cases;

#[test]
fn twelve_pressure_streams_conserve_actual_boundary_and_recovery_counts() {
    let mut edges = [0; 3];
    let mut started = 0;
    let mut granted = 0;
    let mut timed_out = 0;
    let mut wire = 0;
    let mut checksum = 0u64;
    let mut rx = 0;
    let mut class_waits = [0; 4];
    for index in 0..cases::COUNT {
        let plan = cases::WrapCase::new(index).unwrap();
        for ordinal in 0..pressure::PHASES {
            let item = plan.phase(pressure::phase(ordinal).unwrap()).unwrap();
            edges[(item.edge() + 1) as usize] += 1;
            started += 1;
            class_waits[index / 3] += 1;
            granted += usize::from(item.success());
            timed_out += usize::from(!item.success());
            rx += usize::from(!item.tx());
        }
        wire += plan.wire_bytes() * pressure::REPEATS;
        checksum += u64::from(plan.checksum()) * pressure::REPEATS as u64;
    }
    assert_eq!(pressure::PHASES, 4000);
    assert_eq!((started, granted, timed_out), (48_000, 32_000, 16_000));
    assert_eq!(class_waits, [12_000; 4]);
    assert!(class_waits.into_iter().all(|count| count >= 10_000));
    assert_eq!(edges, [32_000, 8_000, 8_000]);
    assert_eq!((wire, rx, checksum), (24_624_000, 24_000, 2_215_332_000));
    assert_eq!(pressure::phase(pressure::PHASES), None);
    assert_eq!(pressure::phase(usize::MAX), None);
    assert_eq!(pressure::CYCLES, 160_000);
}

#[test]
fn pressure_wire_repeats_whole_pairs_without_accepting_an_expired_edge() {
    for index in 0..cases::COUNT {
        let plan = cases::WrapCase::new(index).unwrap();
        let size = plan.wire_bytes();
        if size == 0 { continue; }
        for pair in [0, 1, pressure::REPEATS - 1] {
            for i in 0..size {
                let cumulative = pair * size + i;
                assert_eq!(plan.wire_byte(cumulative % size), plan.wire_byte(i));
            }
        }
        if index / 3 == 1 {
            let bytes: Vec<_> = (1024..1028).map(|i| plan.wire_byte(i)).collect();
            assert_eq!(&bytes, if index % 3 == 0 { b"EDGE" } else { b"NEXT" });
        }
    }
}
