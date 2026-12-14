#![forbid(unsafe_code)]

use super::{Io, RPC_PHASE_MS, RxError};
use crate::{
    kernel::{
        self, Handle, HealthSnapshot, ServiceError, StackSample, TaskInfo, UartSnapshot, Wait,
    },
    rx_stats::{self, Snapshot as RxSnapshot},
};

pub(crate) struct ServiceIo {
    pub clock: Handle,
    pub health: Handle,
    pub uart: Handle,
    pub commands: Handle,
    pub rx_request: Handle,
    pub rx_reply: Handle,
    pub log: Handle,
}

impl Io for ServiceIo {
    fn now(&mut self) -> Result<u32, ServiceError> {
        kernel::clock_now(self.clock)
    }
    fn sleep(&mut self, ms: u32) -> Result<(), ServiceError> {
        kernel::clock_sleep(self.clock, ms)
    }
    fn heartbeat(&mut self) -> Result<(), ServiceError> {
        kernel::heartbeat_own(self.health)
    }
    fn feed(&mut self) -> Result<bool, ServiceError> {
        kernel::watchdog_feed(self.health)
    }
    fn health(&mut self) -> Result<HealthSnapshot, ServiceError> {
        kernel::health_snapshot(self.health)
    }
    fn tasks(&mut self, ids: &mut [u32; 8]) -> Result<usize, ServiceError> {
        kernel::health_list_tasks(self.health, ids)
    }
    fn sample(&mut self, pid: u32) -> Result<StackSample, ServiceError> {
        kernel::health_sample_stack(self.health, pid)
    }
    fn task(&mut self, pid: u32) -> Result<TaskInfo, ServiceError> {
        kernel::health_task_info(self.health, pid)
    }
    fn trace(&mut self) -> Result<[u32; 9], ServiceError> {
        kernel::health_trace(self.health)
    }
    fn uart(&mut self) -> Result<UartSnapshot, ServiceError> {
        kernel::uart_stats(self.uart)
    }
    fn queued(&mut self) -> Result<u32, ServiceError> {
        kernel::queue_inspect(self.commands)
    }
    fn rx(&mut self) -> Result<RxSnapshot, RxError> {
        let phase_ticks = ((RPC_PHASE_MS as u64 * kernel::TICK_HZ as u64) / 1000) as u32;
        let id = rx_stats::services::submit(self.rx_request, Wait::For(phase_ticks))
            .map_err(RxError::Service)?;
        // The two phases have independent 100 ms blocking caps, not one implicit
        // end-to-end deadline. Refresh our heartbeat between them as well.
        kernel::heartbeat_own(self.health).map_err(RxError::Service)?;
        rx_stats::services::receive(self.rx_reply, id, Wait::For(phase_ticks)).map_err(
            |e| match e {
                rx_stats::services::ClientError::Service(e) => RxError::Service(e),
                rx_stats::services::ClientError::Rejected => RxError::Rejected,
                rx_stats::services::ClientError::InvalidResponse => RxError::InvalidResponse,
            },
        )
    }
    fn log(&mut self, bytes: &[u8]) -> Result<bool, ServiceError> {
        kernel::log_submit(self.log, bytes)
    }
}
