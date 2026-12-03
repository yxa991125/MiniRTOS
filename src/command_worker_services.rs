#![forbid(unsafe_code)]
use super::{Io, PHASE_MS, SenderIo};
use crate::{
    app_protocol::LedCommand,
    cnc_rpc::{Request, Response},
    kernel::{
        self, Handle, HealthSnapshot, ServiceError, ServiceErrorCode as E, TaskInfo, UartSnapshot,
        Wait,
    },
    rx_stats,
};
pub(crate) struct SenderEndpoint {
    pub request: Handle,
    pub reply: Handle,
}
pub(crate) struct NoSender;
pub(crate) struct ServiceIo<S = SenderEndpoint> {
    pub commands: Handle,
    pub output: Handle,
    pub sender: S,
    pub rx_request: Handle,
    pub rx_reply: Handle,
    pub controls: Handle,
    pub health: Handle,
    pub uart: Handle,
    pub clock: Handle,
}
fn phase() -> Wait {
    const {
        assert!(kernel::TICK_HZ == 1000);
    }
    Wait::For(PHASE_MS)
}
fn protocol() -> ServiceError {
    ServiceError::new(E::Protocol)
}
impl<S> Io for ServiceIo<S> {
    fn heartbeat(&mut self) -> Result<(), ServiceError> {
        kernel::heartbeat_own(self.health)
    }
    fn sleep(&mut self, ms: u32) -> Result<(), ServiceError> {
        kernel::clock_sleep(self.clock, ms)
    }
    fn receive(&mut self, p: &mut [u8; 200], block: bool) -> Result<Option<usize>, ServiceError> {
        match kernel::queue_receive(
            self.commands,
            p,
            if block { Wait::For(20) } else { Wait::Poll },
        ) {
            Ok(r) if r.tag == 0 => Ok(Some(r.payload(p).ok_or(protocol())?.len())),
            Ok(_) => Err(protocol()),
            Err(e) if matches!(e.code, E::TimedOut | E::NotReady) => Ok(None),
            Err(e) => Err(e),
        }
    }
    fn output(&mut self, bytes: &[u8]) -> Result<(), ServiceError> {
        kernel::queue_send(self.output, 0, bytes, phase())
    }
    fn rx(&mut self) -> Result<rx_stats::Snapshot, ServiceError> {
        self.heartbeat()?;
        let submitted = rx_stats::services::submit(self.rx_request, phase());
        self.heartbeat()?;
        let id = submitted?;
        let result = rx_stats::services::receive(self.rx_reply, id, phase());
        self.heartbeat()?;
        result.map_err(|e| match e {
            rx_stats::services::ClientError::Service(e) if e.code != E::NotReady => e,
            _ => protocol(),
        })
    }
    fn led(&mut self, c: LedCommand) -> Result<(), ServiceError> {
        kernel::control_led(
            self.controls,
            match c {
                LedCommand::On => kernel::LedAction::On,
                LedCommand::Off => kernel::LedAction::Off,
                LedCommand::Toggle => kernel::LedAction::Toggle,
            },
        )
    }
    fn pwm(&mut self, p: u8) -> Result<(), ServiceError> {
        kernel::control_pwm(self.controls, p as u32)
    }
    fn health(&mut self) -> Result<HealthSnapshot, ServiceError> {
        kernel::health_snapshot(self.health)
    }
    #[cfg(feature = "mpu-lse-prepared")]
    fn timing_window(&mut self) -> Result<crate::timing_window_witness::Snapshot, ServiceError> {
        kernel::timing_window_snapshot(self.health)
    }
    fn uart(&mut self) -> Result<UartSnapshot, ServiceError> {
        kernel::uart_stats(self.uart)
    }
    fn queued(&mut self) -> Result<u32, ServiceError> {
        kernel::queue_inspect(self.commands)
    }
    fn tasks(&mut self, ids: &mut [u32; 8]) -> Result<usize, ServiceError> {
        kernel::health_list_tasks(self.health, ids)
    }
    fn task(&mut self, p: u32) -> Result<TaskInfo, ServiceError> {
        kernel::health_task_info(self.health, p)
    }
}
impl SenderIo for ServiceIo<SenderEndpoint> {
    fn sender(&mut self, r: Request<'_>, packet: &mut [u8; 200]) -> Result<Response, ServiceError> {
        self.heartbeat()?;
        let (op, n) = r
            .encode((&mut packet[..192]).try_into().map_err(|_| protocol())?)
            .map_err(|_| protocol())?;
        let submitted = kernel::rpc_submit(self.sender.request, op, &packet[..n], phase());
        self.heartbeat()?;
        let id = submitted?;
        let result = kernel::rpc_wait_reply(self.sender.reply, id, packet, phase());
        self.heartbeat()?;
        let message = match result {
            Err(e) if e.code == E::NotReady => return Err(protocol()),
            other => other?,
        };
        Response::decode(message.payload(packet).ok_or(protocol())?).map_err(|_| protocol())
    }
}
