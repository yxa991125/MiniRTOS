mod production {
    include!("../../../../src/log.rs");
    pub(crate) fn boundary_logger_held() -> bool {
        crate::sync::mutex::boundary_held(&LOG_LOCK)
    }
}
pub use production::*;
pub(crate) use production::boundary_logger_held;

pub(crate) fn fault_write_record(record:&crate::task::fault::Record,
    privilege:Option<crate::task::domain::TaskPrivilege>) {
    crate::trusted_boundary::record_published(record);
    production::fault_write_record(record,privilege);
    crate::trusted_boundary::diagnostic_returned();
}
