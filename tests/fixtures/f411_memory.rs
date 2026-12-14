//! Pinned F411 probe/QEMU contract, independent of the selected production BSP.
pub use cortexos_types::domain::*;

pub const TOPOLOGY: MemoryTopology = MemoryTopology {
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

pub const F411_DOMAINS: [Domain; 5] = [
    Domain::from_arena(0x2001_0000, 32768, 8192).unwrap(),
    Domain::from_arena(0x2001_8000, 8192, 4096).unwrap(),
    Domain::from_arena(0x2001_A000, 8192, 4096).unwrap(),
    Domain::from_arena(0x2001_C000, 4096, 2048).unwrap(),
    Domain::from_arena(0x2001_D000, 4096, 2048).unwrap(),
];

const _: () = assert!(TOPOLOGY.valid());
