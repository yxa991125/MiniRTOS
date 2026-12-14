#![forbid(unsafe_code)]
use super::{CHUNK_BYTES, Io};
use crate::{
    app_state::RxPrivate,
    kernel::{self, Handle, ServiceError, ServiceErrorCode as E, Wait},
    rx_stats,
};
pub(crate) struct ServiceIo {
    pub uart: Handle,
    pub commands: Handle,
    pub clock: Handle,
    pub health: Handle,
    pub request: Handle,
    pub reply: Handle,
    pub log: Handle,
}
impl Io for ServiceIo {
    fn heartbeat(&mut self) -> Result<(), ServiceError> {
        kernel::heartbeat_own(self.health)
    }
    fn sleep(&mut self, ms: u32) -> Result<(), ServiceError> {
        kernel::clock_sleep(self.clock, ms)
    }
    fn read(&mut self, bytes: &mut [u8; CHUNK_BYTES]) -> Result<usize, ServiceError> {
        match kernel::uart_read(self.uart, bytes, Wait::Poll) {
            Ok(n) => Ok(n),
            Err(e) if matches!(e.code, E::TimedOut | E::NotReady | E::DeviceUnavailable) => Ok(0),
            Err(e) => Err(e),
        }
    }
    fn command(&mut self, bytes: &[u8]) -> Result<bool, ServiceError> {
        match kernel::queue_send(self.commands, 0, bytes, Wait::Poll) {
            Ok(()) => Ok(true),
            Err(e) if matches!(e.code, E::TimedOut | E::NotReady | E::TimeoutNotSubmitted) => {
                Ok(false)
            }
            Err(e) => Err(e),
        }
    }
    fn line_drop(&mut self) -> Result<(), ServiceError> {
        kernel::log_submit(self.log, b"ERR line_drop\r\n").map(|_| ())
    }
    fn stats(&mut self, state: &RxPrivate) -> Result<(), ServiceError> {
        match rx_stats::services::serve_one(state, self.request, self.reply, Wait::Poll) {
            Ok(_) => Ok(()),
            Err(e) if matches!(e.code, E::TimedOut | E::NotReady) => Ok(()),
            Err(e) => Err(e),
        }
    }
}
