#![forbid(unsafe_code)]
pub const REPEATS: usize = 2000;
pub const PHASES: usize = 2 * REPEATS;
pub const CYCLES: u32 = 160_000;

pub fn phase(index: usize) -> Option<usize> {
    (index < PHASES).then_some(index % 2)
}
