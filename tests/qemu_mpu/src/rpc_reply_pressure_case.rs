//! Explicit post-submission reply pressure, separate from full-queue submission.
pub const REPEATS:usize=2000;
pub const PHASES:usize=REPEATS*2;
pub const CYCLES:u32=160_000;

pub const fn id(pair:usize,phase:usize)->u32{(pair*2+phase+1) as u32}
pub const fn stale(pair:usize,timeouts:u32)->u32{(3+timeouts)*(pair as u32+1)+pair as u32}
