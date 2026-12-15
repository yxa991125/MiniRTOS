//! F303VC: 40 KiB main SRAM, with the exception stack in separate CCM.
use cortexos_types::domain::{Domain, MemoryTopology, Region};

pub const PROTECTED_TOPOLOGY: MemoryTopology = MemoryTopology {
    flash: Region {
        start: 0x0800_0000,
        size: 256 * 1024,
    },
    kernel_ram: Region {
        start: 0x2000_0000,
        size: 24 * 1024,
    },
    user_ram: Region {
        start: 0x2000_6000,
        size: 16 * 1024,
    },
    msp: Region {
        start: 0x1000_0000,
        size: 8 * 1024,
    },
    extra_ro_device: None,
};

pub const BENCH_TIMER_REGION: Region = Region {
    start: 0x4000_0000,
    size: 1024,
};

// The two roles are separate images. Each partitions all of USER, with the
// high half of each arena dedicated to the task stack (including its guard).
const fn partition<const N: usize>() -> [Domain; N] {
    let user = PROTECTED_TOPOLOGY.user_ram;
    let size = user.size / N;
    assert!(user.contains(user.start, size));
    let mut domains = [Domain::from_arena(user.start, size, size / 2).unwrap(); N];
    let mut i = 1;
    while i < N {
        let start = domains[i - 1].arena.end().unwrap();
        domains[i] = Domain::from_arena(start, size, size / 2).unwrap();
        assert!(!domains[i - 1].arena.overlaps(domains[i].arena));
        assert!(user.contains(start, size));
        i += 1;
    }
    assert!(domains[N - 1].arena.end().unwrap() == user.end().unwrap());
    domains
}

/// Command, RX, TX, health.
pub const REFERENCE_DOMAINS: [Domain; 4] = partition();
/// Driver, peer.
pub const BENCH_DOMAINS: [Domain; 2] = partition();

const _: () = {
    assert!(PROTECTED_TOPOLOGY.valid());
    assert!(
        PROTECTED_TOPOLOGY
            .with_extra_ro_device(BENCH_TIMER_REGION)
            .valid()
    );
};
