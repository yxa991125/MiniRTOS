use crate::platform::Platform;
use cortexos_services::log;
#[cfg(feature = "mpu")]
pub(crate) use log::FAULT_POLL_BUDGET;
pub use log::init;

pub(crate) type Logger = log::Logger<Platform>;

pub fn with_logger<R>(f: impl FnOnce(&mut Logger) -> R) -> Option<R> {
    log::with_logger::<Platform, R>(f)
}
pub fn log_line(s: &str) {
    log::log_line::<Platform>(s)
}
pub fn emergency_write_str(s: &str) {
    log::emergency_write_str::<Platform>(s)
}
pub fn emergency_write_fmt(args: core::fmt::Arguments<'_>) {
    log::emergency_write_fmt::<Platform>(args)
}
pub fn emergency_log_line(s: &str) {
    log::emergency_log_line::<Platform>(s)
}
pub(crate) fn fault_write_fmt(args: core::fmt::Arguments<'_>) {
    log::fault_write_fmt::<Platform>(args)
}
#[cfg(feature = "mpu")]
pub(crate) fn fault_write_record(
    record: &crate::task::fault::Record,
    privilege: Option<crate::task::domain::TaskPrivilege>,
) {
    log::fault_write_record::<Platform>(record, privilege)
}
