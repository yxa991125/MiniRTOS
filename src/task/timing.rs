//! Kernel adapter: descriptors stay here; the observer sees static arena keys.
pub(crate) use cortexos_timing_runtime::{ready_start,ready_commit,selected,valid_svc,
    runtime,tick_masked,svc_report};
#[cfg(cortexos_timing_fixture)]
pub(crate) use cortexos_timing_runtime::frozen;
#[cfg(cortexos_timing_fixture)]
pub(crate) use cortexos_timing_runtime::context_mask_count;
#[cfg(cortexos_timing_fixture)]
pub(crate) use cortexos_timing_runtime::{svc_cost_max_cycles,test_svc_cost_publication};
#[cfg(cortexos_timing_fixture)]
pub(crate) use cortexos_timing_runtime::{svc_published_max_cycles,test_svc_published_publication};
use super::domain::{TaskPrivilege,F411_DOMAINS};

#[inline(always)]
pub(crate) fn key(privilege:&TaskPrivilege)->usize {
    match privilege {TaskPrivilege::Trusted=>0,TaskPrivilege::Protected(d)=>d.arena.start}
}

pub(crate) fn begin(){
    #[cfg(feature="mpu-svc-stages")]
    cortexos_timing_runtime::stages::calibrate();
    let domains = if cfg!(feature="mpu-reference") && !cfg!(feature="mpu-queue-cost") {&F411_DOMAINS[1..]} else {&F411_DOMAINS[..]};
    for (index,d) in domains.iter().enumerate(){
        cortexos_timing_runtime::validate_layout(index,d.arena.start,d.arena.size,
            d.stack.start,d.stack.size,d.permissions);
    }
    cortexos_timing_runtime::begin();
}
