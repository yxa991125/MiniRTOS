// Normal TX loop: one private record, bounded waits and explicit lower-priority time.
#![forbid(unsafe_code)]

use crate::{
    kernel::ServiceError,
    output::{PortError, Progress, RECORD_BYTES, Stream, TxState, TxTransport},
};
#[cfg(feature = "mpu")]
#[path = "tx_worker_services.rs"]
pub(crate) mod services;

pub(crate) const WAIT_MS: u32 = 20;
pub(crate) const COMMIT_BATCH: u8 = 4;
pub(crate) const BATCH_SLEEP_MS: u32 = 1;

pub(crate) trait Io: TxTransport {
    fn heartbeat(&mut self) -> Result<(), ServiceError>;
    fn sleep(&mut self, ms: u32) -> Result<(), ServiceError>;
    fn wait_record(
        &mut self,
        stream: Stream,
        out: &mut [u8; RECORD_BYTES],
    ) -> Result<usize, PortError>;
    fn wait_space(&mut self, bytes: usize) -> Result<(), PortError>;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Service(ServiceError),
    Port(PortError),
}
impl From<ServiceError> for Error {
    fn from(error: ServiceError) -> Self {
        Self::Service(error)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    IdleWait,
    SpaceWait,
    Staged,
    Committed(Stream),
    Backoff,
}
pub(crate) struct Worker {
    tx: TxState,
    batch: u8,
}
impl Worker {
    pub const fn new() -> Self {
        Self {
            tx: TxState::new(),
            batch: 0,
        }
    }
    pub fn pending_len(&self) -> Option<usize> {
        self.tx.pending_len()
    }
    pub fn cycle(
        &mut self,
        record: &mut [u8; RECORD_BYTES],
        io: &mut impl Io,
    ) -> Result<Step, Error> {
        io.heartbeat()?;
        let result = match self.tx.step(record, io) {
            Ok(Progress::Committed(stream)) => {
                self.batch += 1;
                if self.batch == COMMIT_BATCH {
                    // A yield alone does not give lower-priority Sender/Health CPU time.
                    io.sleep(BATCH_SLEEP_MS)?;
                    self.batch = 0;
                }
                Ok(Step::Committed(stream))
            }
            Ok(Progress::Idle) => {
                let stream = self.tx.preferred_stream();
                match io.wait_record(stream, record) {
                    Ok(len) => self.tx.stage(stream, len).map(|_| Step::Staged),
                    Err(PortError::WouldBlock) => Ok(Step::IdleWait),
                    Err(e) => Err(e),
                }
            }
            Ok(Progress::Pending) => {
                let len = self
                    .tx
                    .pending_len()
                    .ok_or(Error::Port(PortError::Protocol))?;
                io.wait_space(len).map(|_| Step::SpaceWait).or_else(|e| {
                    if e == PortError::WouldBlock {
                        Ok(Step::SpaceWait)
                    } else {
                        Err(e)
                    }
                })
            }
            Err(e) => Err(e),
        };
        let step = match result {
            Ok(step) => step,
            Err(PortError::Unavailable) => {
                io.sleep(WAIT_MS)?;
                Step::Backoff
            }
            Err(e) => return Err(Error::Port(e)),
        };
        // Do not reset the batch for a readiness hint: that call may not block.
        io.heartbeat()?;
        Ok(step)
    }
}
pub(crate) fn run(record: &'static mut [u8; RECORD_BYTES], io: &mut impl Io) -> ! {
    let mut worker = Worker::new();
    loop {
        worker
            .cycle(record, io)
            .expect("TX task service configuration failed");
    }
}
