// Arena-owned normal Sender loop. All I/O implementations execute in Thread mode.
#![forbid(unsafe_code)]
use crate::{
    cnc_engine::{SENDER_TICK_MS, SenderIo},
    cnc_rpc,
    cnc_state::{SenderPrivate, SenderTransport},
    kernel::{ServiceError, ServiceErrorCode},
};
#[cfg(feature = "mpu")]
#[path = "sender_worker_services.rs"]
pub(crate) mod services;

pub(crate) const REQUEST_BATCH: usize = 4;
pub(crate) const RX_BATCH: usize = 2;
pub(crate) const PACKET_BYTES: usize = 12 + cnc_rpc::PAYLOAD_BYTES;

#[derive(Clone, Copy)]
pub(crate) struct Incoming {
    pub id: u32,
    pub opcode: u32,
    pub len: usize,
}
pub(crate) trait Io: SenderIo {
    fn heartbeat(&mut self) -> Result<(), ServiceError>;
    fn now(&mut self) -> Result<u32, ServiceError>;
    fn sleep(&mut self, ms: u32) -> Result<(), ServiceError>;
    fn refresh(&mut self) -> Result<(), ServiceError>;
    fn accept(&mut self, packet: &mut [u8; PACKET_BYTES])
    -> Result<Option<Incoming>, ServiceError>;
    // false means the client abandoned its reply, not that business should repeat.
    fn reply(&mut self, id: u32, bytes: &[u8]) -> Result<bool, ServiceError>;
    fn read(&mut self, bytes: &mut [u8; 64]) -> Result<usize, ServiceError>;
    fn check(&mut self) -> Result<(), ServiceError>;
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) struct Step {
    pub requests: u8,
    pub abandoned: u8,
    pub rx_bytes: u16,
}
#[inline(never)]
fn serve(state: &mut SenderPrivate, io: &mut impl Io) -> Result<Option<bool>, ServiceError> {
    let mut packet = [0; PACKET_BYTES];
    let Some(message) = io.accept(&mut packet)? else {
        return Ok(None);
    };
    if message.id == 0 || message.len > cnc_rpc::PAYLOAD_BYTES {
        return Err(ServiceError::new(ServiceErrorCode::Protocol));
    }
    let now = io.now()?;
    let mut response = [0; cnc_rpc::PAYLOAD_BYTES];
    let n = cnc_rpc::dispatch(
        state,
        message.opcode,
        &packet[12..12 + message.len],
        now,
        io,
        &mut response,
    );
    io.check()?;
    io.reply(message.id, &response[..n]).map(Some)
}
#[inline(never)]
fn receive(state: &mut SenderPrivate, io: &mut impl Io) -> Result<u16, ServiceError> {
    if SenderTransport::from_code(state.transport_code) != SenderTransport::CncUart {
        return Ok(0);
    }
    let mut bytes = [0; 64];
    let mut total = 0;
    for _ in 0..RX_BATCH {
        let n = io.read(&mut bytes)?;
        if n > bytes.len() {
            return Err(ServiceError::new(ServiceErrorCode::Protocol));
        }
        if n == 0 {
            break;
        }
        let now = io.now()?;
        for &byte in &bytes[..n] {
            state.engine().receive_byte(byte, now);
        }
        total += n as u16;
    }
    Ok(total)
}
pub(crate) fn cycle(state: &mut SenderPrivate, io: &mut impl Io) -> Result<Step, ServiceError> {
    io.heartbeat()?;
    io.refresh()?;
    let mut step = Step::default();
    for _ in 0..REQUEST_BATCH {
        match serve(state, io)? {
            None => break,
            Some(replied) => {
                step.requests += 1;
                step.abandoned += u8::from(!replied);
                io.heartbeat()?;
            }
        }
    }
    step.rx_bytes = receive(state, io)?;
    let now = io.now()?;
    {
        let mut engine = state.engine();
        engine.poll_status(now, io);
        engine.stream_lines(now, io);
        engine.finalize_abort(now, io);
        engine.handle_timeouts(now);
    }
    io.check()?;
    io.heartbeat()?;
    // Bound continuous requests/RX/streaming too, not only the empty path.
    io.sleep(SENDER_TICK_MS)?;
    Ok(step)
}
pub(crate) fn run(state: &'static mut SenderPrivate, io: &mut impl Io) -> ! {
    state.runtime_online = true;
    loop {
        cycle(state, io).expect("Sender task service configuration failed");
    }
}
