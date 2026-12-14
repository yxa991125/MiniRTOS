//! Use the production adapter over the QEMU device modules.
#[path = "../../../crates/cortexos-bsp/src/platform/backend.rs"]
mod devices;
pub use devices::BoardPlatform as Platform;

impl cortexos_types::backend::ConsoleBackend for Platform {
    fn boot_write_bytes(bytes: &[u8]) {
        #[cfg(cortexos_case = "fault-matrix")]
        crate::uart_io::boot_write_bytes(bytes);
        #[cfg(not(cortexos_case = "fault-matrix"))]
        crate::log::emergency_write_str(core::str::from_utf8(bytes).unwrap());
    }
    fn log_bytes(bytes: &[u8]) -> usize {
        #[cfg(cortexos_case = "fault-matrix")]
        {
            crate::device::uart::log_bytes(bytes)
        }
        #[cfg(not(cortexos_case = "fault-matrix"))]
        {
            Self::boot_write_bytes(bytes);
            bytes.len()
        }
    }
    fn fault_write_bytes(bytes: &[u8], remaining: &mut u32) -> bool {
        #[cfg(cortexos_case = "fault-matrix")]
        {
            crate::uart_io::fault_write_bytes(bytes, remaining)
        }
        #[cfg(not(cortexos_case = "fault-matrix"))]
        {
            let _ = (bytes, remaining);
            panic!("unexpected hardware fault output")
        }
    }
}

#[cfg(feature = "mpu-probe")]
#[path = "deadline_probe.rs"]
mod deadline_probe;

impl cortexos_services::protection::PlatformBackend for Platform {
    #[cfg(feature = "mpu-reference")]
    fn probe_fast_irq_in_svc() {
        crate::reference_fixture::probe_fast_irq_in_svc();
    }

    #[cfg(feature = "mpu-probe")]
    fn registered(
        ticket: cortexos_types::wait::Ticket,
        key: cortexos_types::wait::WaitKey,
        wait: cortexos_types::wait::Wait,
        now: u32,
    ) {
        deadline_probe::registered(ticket, key, wait, now);
    }
    #[cfg(feature = "mpu-probe")]
    fn before_expire(now: u32) {
        deadline_probe::before_expire(now);
    }
    #[cfg(feature = "mpu-probe")]
    fn after_expire(now: u32) {
        deadline_probe::after_expire(now);
    }

    #[cfg(feature = "mpu-probe")]
    fn probe(
        cs: &cortexos_arch_cm::critical::CriticalSection,
        operation: u32,
        argument: u32,
    ) -> u32 {
        use cortexos_core::scheduler;
        use cortexos_services::protection::*;
        use cortexos_types::wait::WaitTable;
        match operation {
            PROBE_DEADLINE_ARM => deadline_probe::arm(argument),
            PROBE_DEADLINE_INFO => deadline_probe::info(argument),
            PROBE_DEADLINE_FINISH => deadline_probe::finish(argument),
            PROBE_WAIT_STATS => {
                let waits = cortexos_isolation::gate::WAITS.borrow(cs).borrow();
                let stats = waits.stats();
                match argument {
                    0 => stats.started,
                    1 => stats.granted,
                    2 => stats.timed_out,
                    3 => stats.cancelled,
                    4 => waits.pending_count() as u32,
                    5 => scheduler::trace_counters().context_switches,
                    6 => stats.failed,
                    7 => fixture::stale_reply_count_in(cs),
                    _ => INVALID,
                }
            }
            PROBE_RESULT => {
                deadline_probe::report();
                crate::log::emergency_write_fmt(format_args!(
                    "MPU_RPC_STATS stale_replies={}\r\n",
                    fixture::stale_reply_count_in(cs)
                ));
                let (stats, pending) = {
                    let waits = cortexos_isolation::gate::WAITS.borrow(cs).borrow();
                    (waits.stats(), waits.pending_count())
                };
                crate::log::emergency_write_fmt(format_args!(
                    "MPU_WAIT_STATS started={} granted={} timed_out={} cancelled={} pending={} table_bytes={} switches={} failed={}\r\n",
                    stats.started,
                    stats.granted,
                    stats.timed_out,
                    stats.cancelled,
                    pending,
                    core::mem::size_of::<WaitTable<{ scheduler::MAX_TASKS }>>(),
                    scheduler::trace_counters().context_switches,
                    stats.failed
                ));
                crate::log::probe_result(argument)
            }

            _ => DENIED,
        }
    }
}
