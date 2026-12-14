#![forbid(unsafe_code)]
use super::{Io, WAIT_MS};
use crate::{
    kernel::{self, Handle, ServiceError, Wait},
    output::{
        PortError, RECORD_BYTES, Stream, TxTransport,
        services::{ServiceTx, port_error},
    },
};

pub(crate) struct ServiceIo {
    pub tx: ServiceTx,
    pub clock: Handle,
    pub health: Handle,
}
fn wait() -> Wait {
    Wait::For(((WAIT_MS as u64 * kernel::TICK_HZ as u64) / 1000) as u32)
}
impl TxTransport for ServiceIo {
    fn receive(
        &mut self,
        stream: Stream,
        out: &mut [u8; RECORD_BYTES],
    ) -> Result<usize, PortError> {
        self.tx.receive(stream, out)
    }
    fn submit(&mut self, bytes: &[u8]) -> Result<(), PortError> {
        self.tx.submit(bytes)
    }
}
impl Io for ServiceIo {
    fn heartbeat(&mut self) -> Result<(), ServiceError> {
        kernel::heartbeat_own(self.health)
    }
    fn sleep(&mut self, ms: u32) -> Result<(), ServiceError> {
        kernel::clock_sleep(self.clock, ms)
    }
    fn wait_record(
        &mut self,
        stream: Stream,
        out: &mut [u8; RECORD_BYTES],
    ) -> Result<usize, PortError> {
        // Wait on the preferred stream, including the diagnostic turn after 8.
        match stream {
            Stream::Reliable => kernel::queue_receive_bytes(self.tx.reliable, out, wait()),
            Stream::Diagnostic => kernel::log_drain(self.tx.diagnostic, out, wait()),
        }
        .map_err(port_error)
    }
    fn wait_space(&mut self, bytes: usize) -> Result<(), PortError> {
        kernel::uart_wait_tx(self.tx.uart, bytes, wait()).map_err(port_error)
    }
}
