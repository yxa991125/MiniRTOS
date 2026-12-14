//! Publish a single fault record before attempting any diagnostic I/O.
#[cfg(all(target_arch = "arm", feature = "mpu"))]
use cortexos_types::domain::TaskPrivilege;
pub use cortexos_types::fault::*;

pub static RECORD: Store = Store::new();

#[cfg(all(target_arch = "arm", feature = "mpu"))]
pub fn capture(
    sp: usize,
    exc_return: u32,
    write: impl FnOnce(&Record, Option<TaskPrivilege>),
) -> ! {
    use crate::mpu as hardware;
    use cortexos_core::scheduler;

    cortex_m::interrupt::disable();
    let Some(claim) = RECORD.claim() else {
        loop {
            cortex_m::asm::nop();
        }
    };
    let registers = hardware::fault_registers();
    let cfsr = registers.cfsr;
    let pc = if sp & 3 == 0
        && thread_frame_bytes(exc_return, cfsr)
            .is_some_and(|bytes| scheduler::current_stack_contains(sp, bytes))
    {
        Some(unsafe { ((sp + 24) as *const u32).read_volatile() })
    } else {
        None
    };
    let pid = scheduler::current_pid();
    let privilege = scheduler::current_privilege();
    let arena = match privilege {
        Some(TaskPrivilege::Protected(domain)) => Some([
            domain.arena.start as u32,
            domain.arena.size as u32,
            domain.permissions,
        ]),
        _ => None,
    };
    let record = Record::new(
        registers,
        exc_return,
        sp as u32,
        pid.map(|pid| pid as u32),
        arena,
        pc,
    );
    claim.publish(record);
    write(&record, privilege);
    loop {
        cortex_m::asm::nop();
    }
}
