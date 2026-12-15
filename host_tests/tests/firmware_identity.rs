use cortexos_types::firmware_identity as id;

#[test]
fn modes_are_exclusive_and_protection_does_not_silently_fall_back() {
    for bits in 0..16 {
        let f = id::Features {
            mpu: bits & 1 != 0,
            bench: bits & 2 != 0,
            reference: bits & 4 != 0,
            protected_bench: bits & 8 != 0,
        };
        let expected = match bits {
            0 => Some(id::TRUSTED_APP),
            2 => Some(id::BENCH),
            5 => Some(id::PROTECTED_REFERENCE),
            13 => Some(id::PROTECTED_BENCH),
            _ => None,
        };
        assert_eq!(id::role(f), expected, "feature bits {bits}");
    }
}

#[test]
fn exact_little_endian_schema_and_flags_distinguish_reference_and_bench() {
    let bytes = id::encode(1, id::PROTECTED_BENCH, 0).unwrap();
    let words: Vec<_> = bytes.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
    assert_eq!(words, [0x43584944, 1, 32, 1, 19, 0, 7, 0]);
    assert_eq!(id::flags(id::TRUSTED_APP), Some(1));
    assert_eq!(id::flags(0), None);
    assert_eq!(id::flags(id::PROTECTED_REFERENCE), Some(3));
    assert_eq!(id::flags(id::REFERENCE_FAULT_PROBE), Some(7));
    assert_eq!(id::flags(id::CONTEXT_PROBE), Some(7));
    assert_eq!(id::flags(id::STARTUP_PROBE), Some(7));
    assert_eq!(id::flags(id::UART_DEADLINE_PROBE), Some(7));
    assert_eq!(id::flags(id::PROTECTED_BENCH), Some(7));
    assert_eq!(id::flags(20), None);
}

#[test]
fn board_and_probe_variant_combinations_are_explicit() {
    for board in 0..=6 {
        for role in 0..=20 {
            for variant in 0..=70 {
                let supported = match board {
                        1 => true,
                        2 => matches!(role, 1 | 2 | 11 | 19),
                        3 => matches!(role, 1 | 11 | 19),
                        _ => false,
                    }
                    && match role {
                        1 | 2 | 11 | 19 => variant == 0,
                        14 => (1..=69).contains(&variant),
                        15 | 16 => (1..=10).contains(&variant),
                        17 => (1..=12).contains(&variant),
                        _ => false,
                    };
                assert_eq!(id::encode(board, role, variant).is_some(), supported,
                    "board={board} role={role} variant={variant}");
            }
        }
    }
}

#[test]
fn discovery_encodes_board_three_without_trusted_bench_or_probes() {
    for (role, flags) in [(id::TRUSTED_APP, 1), (id::PROTECTED_REFERENCE, 3), (id::PROTECTED_BENCH, 7)] {
        let bytes = id::encode(3, role, 0).unwrap();
        let words: Vec<_> = bytes.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
        assert_eq!(words, [0x43584944, 1, 32, 3, role, 0, flags, 0]);
    }
    assert!(id::encode(3, id::BENCH, 0).is_none());
    for role in 14..=17 {
        assert!(id::encode(3, role, 1).is_none());
    }
}

#[test]
fn protected_modes_retain_distinct_schema_ids() {
    let bytes = id::encode(1, id::PROTECTED_REFERENCE, 0).unwrap();
    let words: Vec<_> = bytes.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
    assert_eq!(words, [0x43584944, 1, 32, 1, 11, 0, 3, 0]);
    assert_ne!(Some(bytes), id::encode(1, id::PROTECTED_BENCH, 0));
}

#[test]
fn c63a_roles_use_board_two_and_never_encode_probes() {
    for (role, flags) in [(id::TRUSTED_APP, 1), (id::BENCH, 1),
        (id::PROTECTED_REFERENCE, 3), (id::PROTECTED_BENCH, 7)] {
        let bytes = id::encode(2, role, 0).unwrap();
        let words: Vec<_> = bytes.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
        assert_eq!(words, [0x43584944, 1, 32, 2, role, 0, flags, 0]);
    }
    for role in 14..=17 {
        assert!(id::encode(1, role, 1).is_some());
        assert!(id::encode(2, role, 1).is_none());
    }
}
