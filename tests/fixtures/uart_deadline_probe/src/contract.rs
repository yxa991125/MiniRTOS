#![forbid(unsafe_code)]
#[path = "../../../qemu_mpu/src/uart_deadline_case.rs"]
pub mod shared;
pub use shared::{Case, Kind, WAIT_TICKS};

pub const CASES: [&str; 12] = [
    "read-before",
    "read-at",
    "read-after",
    "write-before",
    "write-at",
    "write-after",
    "rx-ready-before",
    "rx-ready-at",
    "rx-ready-after",
    "tx-ready-before",
    "tx-ready-at",
    "tx-ready-after",
];
pub const WORDS: usize = 64;
pub const INPUT: u8 = 0xD3;
pub const PREPARE_LIMIT: u32 = 2000;
pub const DRAIN_LIMIT: u32 = 2000;
pub fn named(name: &str) -> Option<Case> {
    CASES.iter().position(|value| *value == name).map(Case)
}
pub fn decode(variant: u32) -> Option<Case> {
    variant.checked_sub(1).and_then(|n| Case::new(n as usize))
}
pub fn operation(case: Case) -> u32 {
    match case.kind() {
        Kind::Read => 13,
        Kind::Write => 14,
        Kind::RxReady => 15,
        Kind::TxReady => 16,
    }
}
pub fn expected_wire(case: Case) -> u32 {
    if case.tx() {
        1024 + u32::from(case.kind() == Kind::Write && case.success()) * 4
    } else {
        0
    }
}
