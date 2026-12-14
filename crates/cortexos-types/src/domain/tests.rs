use super::{Domain, MemoryTopology, Region};

const fn kib(start: usize, size: usize) -> Region {
    Region {
        start,
        size: size * 1024,
    }
}

const CONTIGUOUS: MemoryTopology = MemoryTopology {
    flash: kib(0x0800_0000, 512),
    kernel_ram: kib(0x2000_0000, 64),
    user_ram: kib(0x2001_0000, 56),
    msp: kib(0x2001_E000, 8),
    extra_ro_device: None,
};

const SMALL_CCM: MemoryTopology = MemoryTopology {
    flash: kib(0x0800_0000, 256),
    kernel_ram: kib(0x2000_0000, 24),
    user_ram: kib(0x2000_6000, 16),
    msp: kib(0x1000_0000, 8),
    extra_ro_device: None,
};

const LARGE_CCM: MemoryTopology = MemoryTopology {
    user_ram: kib(0x2001_0000, 64),
    msp: kib(0x1000_0000, 64),
    ..CONTIGUOUS
};

#[test]
fn contiguous_and_split_banks_accept_local_arenas() {
    for map in [CONTIGUOUS, SMALL_CCM, LARGE_CCM] {
        assert!(map.valid());
        assert!(map.with_extra_ro_device(kib(0x4000_0000, 1)).valid());
        let domain = Domain::from_arena(map.user_ram.start, 8192, 2048).unwrap();
        assert!(map.user_ram.contains(domain.arena.start, domain.arena.size));
        assert_eq!(domain.stack.end(), domain.arena.end());
        assert_eq!(domain.guard().start, map.user_ram.start + 6144);
        assert_eq!(domain.permissions, 0);
    }
}

#[test]
fn partitions_must_be_nonempty_disjoint_and_bounded() {
    let map = CONTIGUOUS;
    for bad in [kib(0, 0), kib(usize::MAX, 1), map.flash] {
        assert!(
            !MemoryTopology {
                kernel_ram: bad,
                ..map
            }
            .valid()
        );
        assert!(
            !MemoryTopology {
                user_ram: bad,
                ..map
            }
            .valid()
        );
        assert!(!MemoryTopology { msp: bad, ..map }.valid());
    }
    assert!(
        !MemoryTopology {
            user_ram: map.kernel_ram,
            ..map
        }
        .valid()
    );
    assert!(
        !MemoryTopology {
            msp: map.kernel_ram,
            ..map
        }
        .valid()
    );
    assert!(
        !MemoryTopology {
            msp: map.user_ram,
            ..map
        }
        .valid()
    );
}

#[test]
fn only_aligned_mpu_regions_may_be_shared() {
    let map = SMALL_CCM;
    for invalid in [kib(1, 1), kib(0, 3), Region { start: 0, size: 16 }] {
        assert!(
            !MemoryTopology {
                flash: invalid,
                ..map
            }
            .valid()
        );
        assert!(!map.with_extra_ro_device(invalid).valid());
    }
    for partition in [map.flash, map.kernel_ram, map.user_ram, map.msp] {
        assert!(!map.with_extra_ro_device(kib(partition.start, 1)).valid());
    }
}

#[test]
fn malformed_arenas_and_stacks_fail_without_wrapping() {
    for (start, size, stack) in [
        (1, 1024, 256),
        (0, 768, 256),
        (0, 1024, 384),
        (0, 1024, 64),
        (0, 1024, 2048),
        (usize::MAX - 1023, 1024, 256),
    ] {
        assert_eq!(Domain::from_arena(start, size, stack), None);
    }
}
