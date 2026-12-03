#![forbid(unsafe_code)]
use super::{Incoming, Io, PACKET_BYTES};
use crate::{
    cnc_engine::{SendError, SenderIo},
    cnc_state::SenderTransport,
    kernel::{self, Handle, RequestId, ServiceError, ServiceErrorCode as E, Wait},
    output,
};

pub(crate) struct ServiceIo {
    request: Handle,
    reply: Handle,
    reliable: Handle,
    app: Handle,
    cnc: Handle,
    clock: Handle,
    health: Handle,
    app_ready: bool,
    cnc_ready: bool,
    fatal: Option<ServiceError>,
    output: [u8; 192],
}
impl ServiceIo {
    pub const fn new(
        request: Handle,
        reply: Handle,
        reliable: Handle,
        app: Handle,
        cnc: Handle,
        clock: Handle,
        health: Handle,
    ) -> Self {
        Self {
            request,
            reply,
            reliable,
            app,
            cnc,
            clock,
            health,
            app_ready: false,
            cnc_ready: false,
            fatal: None,
            output: [0; 192],
        }
    }
    fn output_result(&mut self, result: Result<(), ServiceError>) -> Result<(), SendError> {
        result.map_err(|error| match error.code {
            E::NotReady | E::TimedOut | E::TimeoutNotSubmitted => SendError::WouldBlock,
            E::DeviceUnavailable => SendError::Unavailable,
            _ => {
                self.fatal = Some(error);
                SendError::Unavailable
            }
        })
    }
    fn ready_port(handle: Handle) -> Result<bool, ServiceError> {
        match kernel::uart_stats(handle) {
            Ok(snapshot) => Ok(snapshot.ready),
            Err(e) if e.code == E::DeviceUnavailable => Ok(false),
            Err(e) => Err(e),
        }
    }
}
impl SenderIo for ServiceIo {
    fn ready(&self, transport: SenderTransport) -> bool {
        match transport {
            SenderTransport::CncUart => self.cnc_ready,
            SenderTransport::Bridge => self.app_ready,
        }
    }
    fn line(
        &mut self,
        transport: SenderTransport,
        sequence: u32,
        line: &[u8],
    ) -> Result<(), SendError> {
        let bytes = match transport {
            SenderTransport::CncUart if line.len() < self.output.len() => {
                self.output[..line.len()].copy_from_slice(line);
                self.output[line.len()] = b'\r';
                &self.output[..line.len() + 1]
            }
            SenderTransport::Bridge => output::bridge_line(&mut self.output, sequence, line)
                .map_err(|_| SendError::Unavailable)?,
            _ => return Err(SendError::Unavailable),
        };
        let result = match transport {
            SenderTransport::CncUart => kernel::uart_write(self.cnc, bytes, Wait::Poll).map(|_| ()),
            SenderTransport::Bridge => kernel::queue_send(self.reliable, 0, bytes, Wait::Poll),
        };
        self.output_result(result)
    }
    fn realtime(
        &mut self,
        transport: SenderTransport,
        sequence: u32,
        byte: u8,
    ) -> Result<(), SendError> {
        let result = match transport {
            SenderTransport::CncUart => {
                kernel::uart_write(self.cnc, &[byte], Wait::Poll).map(|_| ())
            }
            SenderTransport::Bridge => {
                let bytes = output::bridge_realtime(&mut self.output, sequence, byte)
                    .map_err(|_| SendError::Unavailable)?;
                kernel::queue_send(self.reliable, 0, bytes, Wait::Poll)
            }
        };
        self.output_result(result)
    }
}
impl Io for ServiceIo {
    fn heartbeat(&mut self) -> Result<(), ServiceError> {
        kernel::heartbeat_own(self.health)
    }
    fn now(&mut self) -> Result<u32, ServiceError> {
        // Sender's wrapping millisecond arithmetic assumes the frozen 1 kHz clock.
        const {
            assert!(kernel::TICK_HZ == 1000);
        }
        kernel::clock_now(self.clock)
    }
    fn sleep(&mut self, ms: u32) -> Result<(), ServiceError> {
        kernel::clock_sleep(self.clock, ms)
    }
    fn refresh(&mut self) -> Result<(), ServiceError> {
        self.app_ready = Self::ready_port(self.app)?;
        self.cnc_ready = Self::ready_port(self.cnc)?;
        Ok(())
    }
    fn accept(
        &mut self,
        packet: &mut [u8; PACKET_BYTES],
    ) -> Result<Option<Incoming>, ServiceError> {
        match kernel::rpc_accept(self.request, packet, Wait::Poll) {
            Ok(r) => Ok(Some(Incoming {
                id: r.id.raw(),
                opcode: r.opcode,
                len: r.len,
            })),
            Err(e) if matches!(e.code, E::NotReady | E::TimedOut) => Ok(None),
            Err(e) => Err(e),
        }
    }
    fn reply(&mut self, id: u32, bytes: &[u8]) -> Result<bool, ServiceError> {
        let id = RequestId::from_raw(id).ok_or(ServiceError::new(E::Protocol))?;
        match kernel::rpc_reply(self.reply, id, bytes) {
            Ok(()) => Ok(true),
            Err(e) if e.code == E::StaleRequest => Ok(false),
            Err(e) => Err(e),
        }
    }
    fn read(&mut self, bytes: &mut [u8; 64]) -> Result<usize, ServiceError> {
        match kernel::uart_read(self.cnc, bytes, Wait::Poll) {
            Ok(n) => Ok(n),
            Err(e) if matches!(e.code, E::NotReady | E::TimedOut | E::DeviceUnavailable) => Ok(0),
            Err(e) => Err(e),
        }
    }
    fn check(&mut self) -> Result<(), ServiceError> {
        self.fatal.take().map_or(Ok(()), Err)
    }
}
