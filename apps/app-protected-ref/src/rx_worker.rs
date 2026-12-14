// Private RX framing and statistics service, bounded even under continuous input.
#![forbid(unsafe_code)]
use crate::{app_protocol::BorrowedLineEvent, app_state::RxPrivate, kernel::ServiceError};
#[cfg(feature = "mpu")]
#[path = "rx_worker_services.rs"]
pub(crate) mod services;
pub(crate) const CHUNK_BYTES: usize = crate::app_state::RX_INPUT_BYTES;
pub(crate) const IDLE_MS: u32 = 20;
pub(crate) trait Io {
    fn heartbeat(&mut self) -> Result<(), ServiceError>;
    fn sleep(&mut self, ms: u32) -> Result<(), ServiceError>;
    fn read(&mut self, bytes: &mut [u8; CHUNK_BYTES]) -> Result<usize, ServiceError>;
    fn command(&mut self, bytes: &[u8]) -> Result<bool, ServiceError>;
    fn line_drop(&mut self) -> Result<(), ServiceError>;
    fn stats(&mut self, state: &RxPrivate) -> Result<(), ServiceError>;
}
#[inline(never)]
fn input(state: &mut RxPrivate, io: &mut impl Io) -> Result<bool, ServiceError> {
    let n = match io.read(&mut state.input) {
        Ok(n) => n,
        Err(e) if e.code == crate::kernel::ServiceErrorCode::RxDiscontinuity => {
            state.rx_gap_events = state.rx_gap_events.saturating_add(1);
            if !state.assembler.is_dropping() {
                state.assembler.drop_current_line();
                state.record_line_drop();
                io.line_drop()?;
            }
            // A gap is progress; drain its following bytes on the next finite cycle.
            return Ok(true);
        }
        Err(e) => return Err(e),
    };
    if n > CHUNK_BYTES {
        return Err(crate::kernel::ServiceError::new(
            crate::kernel::ServiceErrorCode::Protocol,
        ));
    }
    // Copy one byte before borrowing the assembler; the unused scratch tail is
    // private but may contain a previous read and must never be replayed.
    for index in 0..n {
        let byte = state.input[index];
        match state.assembler.push_byte_borrowed(byte) {
            BorrowedLineEvent::None => {}
            BorrowedLineEvent::Dropped => {
                state.record_line_drop();
                io.line_drop()?;
            }
            BorrowedLineEvent::Line(line) => {
                if !io.command(line)? {
                    state.record_command_drop();
                }
            }
        }
    }
    Ok(n != 0)
}
pub(crate) fn cycle(state: &mut RxPrivate, io: &mut impl Io) -> Result<(), ServiceError> {
    io.heartbeat()?;
    io.stats(state)?;
    let progress = input(state, io)?;
    io.stats(state)?;
    io.heartbeat()?;
    io.sleep(if progress { 1 } else { IDLE_MS })
}
pub(crate) fn run(state: &'static mut RxPrivate, io: &mut impl Io) -> ! {
    loop {
        cycle(state, io).expect("RX task service configuration failed");
    }
}
