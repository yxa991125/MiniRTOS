#![allow(dead_code)]
#[path = "../../src/task/domain.rs"]
mod domain;
#[path = "../../src/arch/cortex_m/mpu_region.rs"]
mod mpu_region;
use domain::{Domain, Region, reached};

fn fixture() -> Domain {
    Domain {
        arena: Region {
            start: 0x2001_0000,
            size: 32768,
        },
        stack: Region {
            start: 0x2001_6000,
            size: 8192,
        },
        permissions: Domain::CLOCK | Domain::ECHO,
    }
}

#[test]
fn region_encoding_and_alignment() {
    for power in 5..=30 {
        let region = Region {
            start: 0,
            size: 1 << power,
        };
        assert!(region.valid());
        assert_eq!(region.size_encoding(), Some((power - 1) * 2));
    }
    for size in [0, 1, 16, 31, 33, 1000] {
        assert!(!Region { start: 0, size }.valid());
    }
    assert!(
        !Region {
            start: 33,
            size: 32
        }
        .valid()
    );
}

#[test]
fn full_range_and_overflow_checks() {
    let r = Region {
        start: 0x1000,
        size: 0x1000,
    };
    assert!(r.contains(0x1000, 0x1000));
    assert!(r.contains(0x2000, 0));
    assert!(!r.contains(0x2000, 1));
    assert!(!r.contains(0x0FFF, 2));
    assert!(!r.contains(usize::MAX - 2, 8));
    assert!(
        !Region {
            start: usize::MAX - 15,
            size: 32
        }
        .valid()
    );
}

#[test]
fn overlap_is_symmetric_and_adjacent_is_allowed() {
    let a = Region {
        start: 0x1000,
        size: 0x1000,
    };
    let b = Region {
        start: 0x2000,
        size: 0x1000,
    };
    let c = Region {
        start: 0x1800,
        size: 0x1000,
    };
    assert!(!a.overlaps(b));
    assert!(a.overlaps(c) && c.overlaps(a));
    assert!(a.overlaps(a));
}

#[test]
fn private_stack_guard_is_not_user_accessible() {
    let d = fixture();
    assert!(d.valid());
    assert!(d.writable(d.arena.start, 100));
    assert!(!d.writable(d.stack.start, 1));
    assert!(!d.writable(d.stack.start - 1, 2));
    assert!(!d.writable(d.stack.start + 31, 2));
    assert!(d.stack_contains(d.stack.start + 32, d.stack.size - 32));
    assert!(!d.stack_contains(d.arena.start, 32));
    assert!(!d.writable(d.arena.end().unwrap(), 1));
    assert!(!d.writable(usize::MAX, 2));
}

#[test]
fn invalid_stack_and_rights_are_rejected() {
    let mut d = fixture();
    d.stack.start = 0x2000_0000;
    assert!(!d.valid());
    d = fixture();
    d.permissions |= 0x8000;
    assert!(!d.valid());
    assert!(!d.writable(d.arena.start, 4));
}

#[test]
fn strict_deadline_includes_boundary_and_wrap() {
    assert!(!reached(9, 10));
    assert!(reached(10, 10));
    assert!(reached(11, 10));
    assert!(!reached(u32::MAX - 1, 2));
    assert!(reached(2, 2));
    assert!(reached(3, 2));
    assert!(reached(1, u32::MAX));
}

#[test]
fn f411_budget_is_exact_aligned_and_disjoint() {
    let domains = domain::F411_DOMAINS;
    assert_eq!(
        domains.iter().map(|d| d.arena.size).sum::<usize>(),
        56 * 1024
    );
    assert_eq!(
        domains.iter().map(|d| d.stack.size).collect::<Vec<_>>(),
        [8192, 4096, 4096, 2048, 2048]
    );
    let user_ram = Region {
        start: 0x2001_0000,
        size: 56 * 1024,
    };
    for (i, d) in domains.iter().enumerate() {
        assert!(d.valid());
        assert!(user_ram.contains(d.arena.start, d.arena.size));
        for other in &domains[..i] {
            assert!(!d.arena.overlaps(other.arena));
        }
    }
    assert_eq!(domains.last().unwrap().arena.end(), Some(0x2001_E000));
}

#[test]
fn arm_region_attributes_deny_execution_and_background_access() {
    use mpu_region::{Access, encode};
    assert_eq!(
        encode(0x0800_0000, 512 * 1024, Access::ReadExecute),
        Some((0x0800_0000, 0x0608_0025))
    );
    assert_eq!(
        encode(0x2001_0000, 32 * 1024, Access::ReadWrite),
        Some((0x2001_0000, 0x1308_001D))
    );
    assert_eq!(
        encode(0x2001_6000, 32, Access::NoAccess),
        Some((0x2001_6000, 0x1000_0009))
    );
    assert!(encode(0x2001_0001, 32, Access::ReadWrite).is_none());
    assert!(encode(0x2001_0000, 31, Access::ReadWrite).is_none());
}
