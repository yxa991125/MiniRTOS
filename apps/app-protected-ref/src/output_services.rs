// Task-side only: formatting finishes before the first copy service call.
#![forbid(unsafe_code)]
use super::{PortError, RECORD_BYTES, RecordError, Stream, TxTransport};
use crate::kernel::{self, Handle, ServiceError, ServiceErrorCode, Wait};
use core::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputError {
    Format(RecordError),
    Service(ServiceError),
}

pub fn reliable_line(
    handle: Handle,
    buffer: &mut [u8],
    args: fmt::Arguments<'_>,
    wait: Wait,
) -> Result<(), OutputError> {
    let bytes = super::line(buffer, args).map_err(OutputError::Format)?;
    kernel::queue_send(handle, 0, bytes, wait).map_err(OutputError::Service)
}

pub fn diagnostic_line(
    handle: Handle,
    buffer: &mut [u8],
    args: fmt::Arguments<'_>,
) -> Result<bool, OutputError> {
    let bytes = super::line(buffer, args).map_err(OutputError::Format)?;
    kernel::log_submit(handle, bytes).map_err(OutputError::Service)
}

pub struct ServiceTx {
    pub reliable: Handle,
    pub diagnostic: Handle,
    pub uart: Handle,
}

pub(crate) fn port_error(error: ServiceError) -> PortError {
    match error.code {
        ServiceErrorCode::TimedOut
        | ServiceErrorCode::TimeoutNotSubmitted
        | ServiceErrorCode::NotReady => PortError::WouldBlock,
        ServiceErrorCode::DeviceUnavailable => PortError::Unavailable,
        _ => PortError::Protocol,
    }
}

impl TxTransport for ServiceTx {
    fn receive(
        &mut self,
        stream: Stream,
        out: &mut [u8; RECORD_BYTES],
    ) -> Result<usize, PortError> {
        match stream {
            Stream::Reliable => kernel::queue_receive_bytes(self.reliable, out, Wait::Poll),
            Stream::Diagnostic => kernel::log_drain(self.diagnostic, out, Wait::Poll),
        }
        .map_err(port_error)
    }

    fn submit(&mut self, bytes: &[u8]) -> Result<(), PortError> {
        kernel::uart_write(self.uart, bytes, Wait::Poll)
            .map(|_| ())
            .map_err(port_error)
    }
}
