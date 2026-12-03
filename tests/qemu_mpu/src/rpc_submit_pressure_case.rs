//! Repeated full-queue programs; failed reservations remain in the global ID stream.
use crate::rpc_submit_case::Case;
pub const REPEATS:usize=1000;
pub const CYCLES:u32=160_000;
pub const PARKED:u32=(1<<1)|(1<<3)|(1<<4);
pub fn stride(case:Case)->u32{case.primary_id(case.phases()-1)}
pub fn base(case:Case,pair:usize)->u32{stride(case)*pair as u32}
pub fn stale(case:Case,pair:usize)->u32{case.stale()*(pair as u32+1)+pair as u32}
