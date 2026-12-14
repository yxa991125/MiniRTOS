mod production {
    include!("../../../../apps/shared/log.rs");
    pub(crate) use cortexos_services::log::boundary_logger_held;
}
pub use production::*;
pub(crate) use production::boundary_logger_held;

pub(crate) fn fault_write_record(record:&crate::task::fault::Record,
    privilege:Option<crate::task::domain::TaskPrivilege>) {
    crate::trusted_boundary::record_published(record);
    production::fault_write_record(record,privilege);
    crate::trusted_boundary::diagnostic_returned();
}
