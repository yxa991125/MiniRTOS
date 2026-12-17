//! Main-SRAM profile explicitly shared by the Nucleo and C63A.
//! The C63A's additional CCM is intentionally outside this profile.
use cortexos_types::domain::{Domain, MemoryTopology, Region};

pub const PROTECTED_TOPOLOGY: MemoryTopology = MemoryTopology {
    flash: Region {
        start: 0x0800_0000,
        size: 512 * 1024,
    },
    kernel_ram: Region {
        start: 0x2000_0000,
        size: 64 * 1024,
    },
    user_ram: Region {
        start: 0x2001_0000,
        size: 56 * 1024,
    },
    msp: Region {
        start: 0x2001_E000,
        size: 8 * 1024,
    },
    extra_ro_device: None,
};

/// TIM2, exposed read-only exclusively by the protected benchmark.
pub const BENCH_TIMER_REGION: Region = Region {
    start: 0x4000_0000,
    size: 1024,
};

/// Reserved, command, health, RX, TX. Stack budgets include the guard.
pub const PROTECTED_DOMAINS: [Domain; 5] = {
    let base = PROTECTED_TOPOLOGY.user_ram.start;
    [
        Domain::from_arena(base, 32 * 1024, 8 * 1024).unwrap(),
        Domain::from_arena(base + 32 * 1024, 8 * 1024, 4 * 1024).unwrap(),
        Domain::from_arena(base + 40 * 1024, 8 * 1024, 4 * 1024).unwrap(),
        Domain::from_arena(base + 48 * 1024, 4 * 1024, 2 * 1024).unwrap(),
        Domain::from_arena(base + 52 * 1024, 4 * 1024, 2 * 1024).unwrap(),
    ]
};

/// Command, RX, TX, health.
pub const REFERENCE_DOMAINS: [Domain; 4] = [
    PROTECTED_DOMAINS[1],
    PROTECTED_DOMAINS[3],
    PROTECTED_DOMAINS[4],
    PROTECTED_DOMAINS[2],
];
/// P4 uses only the first 4 KiB of the reserved 32 KiB arena.
pub const REFERENCE_DOMAINS_P4: [Domain; 5] = [
    REFERENCE_DOMAINS[0],
    REFERENCE_DOMAINS[1],
    REFERENCE_DOMAINS[2],
    REFERENCE_DOMAINS[3],
    Domain::from_arena(PROTECTED_DOMAINS[0].arena.start, 4 * 1024, 2 * 1024).unwrap(),
];
/// Driver, peer.
pub const BENCH_DOMAINS: [Domain; 2] = [PROTECTED_DOMAINS[1], PROTECTED_DOMAINS[2]];

const _: () = {
    assert!(PROTECTED_TOPOLOGY.extra_ro_device.is_none());
    assert!(
        PROTECTED_TOPOLOGY
            .with_extra_ro_device(BENCH_TIMER_REGION)
            .valid()
    );
    let mut i = 0;
    while i < PROTECTED_DOMAINS.len() {
        let arena = PROTECTED_DOMAINS[i].arena;
        assert!(
            PROTECTED_TOPOLOGY
                .user_ram
                .contains(arena.start, arena.size)
        );
        if i > 0 {
            assert!(PROTECTED_DOMAINS[i - 1].arena.end().unwrap() <= arena.start);
        }
        i += 1;
    }
};
