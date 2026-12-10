#[path = "../../src/firmware_identity.rs"]
mod id;

#[test]
fn modes_are_exclusive_and_protection_does_not_silently_fall_back() {
    for bits in 0..512 {
        let f = id::Features { mpu: bits & 1 != 0, probe: bits & 2 != 0,
            layout: bits & 4 != 0, entry_layout: bits & 8 != 0,
            bench: bits & 16 != 0, uart: bits & 32 != 0, timing: bits & 64 != 0,
            reference: bits & 128 != 0, rx_latency: bits & 256 != 0 };
        let expected = match bits {
            0 => Some(id::TRUSTED_APP), 1 => Some(id::PROTECTED_APP),
            3 => Some(id::MPU_PROBE), 5 => Some(id::MPU_LAYOUT),
            13 => Some(id::MPU_ENTRY_LAYOUT), 16 => Some(id::BENCH),
            32 => Some(id::UART_PROBE), 65 => Some(id::PROTECTED_APP_TIMING),
            129 => Some(id::PROTECTED_REFERENCE), 193 => Some(id::REFERENCE_TIMING),
            385 => Some(id::REFERENCE_RX_LATENCY), _ => None,
        };
        assert_eq!(id::role(f), expected, "feature bits {bits}");
    }
}

#[test]
fn exact_little_endian_schema_and_flags_distinguish_runnable_and_audit() {
    let bytes = id::encode(1, id::MPU_ENTRY_LAYOUT, 0).unwrap();
    let words: Vec<_> = bytes.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
    assert_eq!(words, [0x43584944, 1, 32, 1, 6, 0, 14, 0]);
    assert_eq!(id::flags(id::MPU_PROBE), Some(7));
    assert_eq!(id::flags(id::PROTECTED_APP), Some(3));
    assert_eq!(id::flags(id::TRUSTED_APP), Some(1));
    assert_eq!(id::flags(0), None);
    assert_eq!(id::flags(id::PROTECTED_APP_TIMING), Some(7));
    assert_eq!(id::flags(id::TIMING_PROBE), Some(5));
    assert_eq!(id::flags(id::APP_ISOLATION_PROBE), Some(7));
    assert_eq!(id::flags(id::PROTECTED_REFERENCE), Some(3));
    assert_eq!(id::flags(id::REFERENCE_RX_LATENCY), Some(7));
    assert_eq!(id::flags(id::REFERENCE_TIMING), Some(7));
    assert_eq!(id::flags(id::REFERENCE_FAULT_PROBE), Some(7));
    assert_eq!(id::flags(id::CONTEXT_PROBE), Some(7));
    assert_eq!(id::flags(id::STARTUP_PROBE), Some(7));
    assert_eq!(id::flags(id::UART_DEADLINE_PROBE), Some(7));
    assert_eq!(id::flags(id::QUEUE_COST_PROBE), Some(7));
    assert_eq!(id::flags(id::PROTECTED_BENCH), Some(7));
    assert_eq!(id::flags(20), None);
}

#[test]
fn board_and_probe_variant_combinations_are_explicit() {
    for board in 0..=6 {
        for role in 0..=20 {
            for variant in 0..=70 {
                let supported = (1..=5).contains(&board) && (1..=19).contains(&role)
                    && (role == 1 || board == 1 && role != 3 || board != 1 && role == 3)
                    && match role { 4 => (1..=9).contains(&variant), 9 => (1..=6).contains(&variant), 10 => (1..=30).contains(&variant), 14 => (1..=69).contains(&variant), 15 => (1..=10).contains(&variant), 16 => (1..=10).contains(&variant), 17 => (1..=12).contains(&variant), 18 => (1..=3).contains(&variant), _ => variant == 0 };
                assert_eq!(id::encode(board, role, variant).is_some(), supported,
                    "board={board} role={role} variant={variant}");
            }
        }
    }
}

#[test]
fn reference_captures_have_distinct_identities_and_no_seventh_case() {
    let bytes = id::encode(1, id::TIMING_PROBE, 5).unwrap();
    let words: Vec<_> = bytes.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
    assert_eq!(words, [0x43584944, 1, 32, 1, 9, 5, 5, 0]);
    assert_ne!(Some(bytes), id::encode(1, id::TIMING_PROBE, 4));
    assert_ne!(Some(bytes), id::encode(1, id::TIMING_PROBE, 6));
    assert_eq!(id::encode(1, id::TIMING_PROBE, 7), None);
}
