#![forbid(unsafe_code)]

use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

use crate::cnc_engine::{Engine, SENDER_TICK_MS, SendError, SenderIo};
use crate::cnc_state::{ControlOp, JobStore, SenderCore};
use crate::device::{cnc_uart, uart};
use crate::ipc::mqueue::SyncMsgQueue;
use crate::sync::mutex::IrqMutex;
use crate::{kernel, log};

pub use crate::cnc_state::{
    LoadLineOutcome, MachineState, SenderCommandError, SenderSnapshot, SenderState, SenderStatus,
    SenderTransport,
};

const CONTROL_QUEUE_DEPTH: usize = 8;
static CONTROL_QUEUE: SyncMsgQueue<CONTROL_QUEUE_DEPTH> = SyncMsgQueue::new();
static CORE: IrqMutex<SenderCore> = IrqMutex::new(SenderCore::new());
static JOB: IrqMutex<JobStore> = IrqMutex::new(JobStore::new());
static RUNTIME_ONLINE: AtomicBool = AtomicBool::new(false);
static TRANSPORT: AtomicU8 = AtomicU8::new(SenderTransport::CncUart.code());
static BRIDGE_SEQ: AtomicU32 = AtomicU32::new(0);

// This adapter is trusted compatibility only. Protected tasks use arena-owned
// Engine state and copied services; they never enter these locks or closures.
fn with_engine<R>(f: impl FnOnce(&mut Engine<'_>) -> R) -> R {
    CORE.lock(|core| {
        JOB.lock(|job| {
            let mut sequence = BRIDGE_SEQ.load(Ordering::Relaxed);
            let mut engine = Engine {
                core,
                job,
                sequence: &mut sequence,
                online: runtime_online(),
                transport: transport(),
            };
            let result = f(&mut engine);
            BRIDGE_SEQ.store(sequence, Ordering::Relaxed);
            result
        })
    })
}

pub fn begin_load() -> Result<(), SenderCommandError> {
    with_engine(|e| e.begin_load())
}
pub fn clear_job() -> Result<(), SenderCommandError> {
    with_engine(|e| e.clear_job())
}
pub fn load_line(raw: &str) -> Result<LoadLineOutcome, SenderCommandError> {
    with_engine(|e| e.load_line(raw))
}
pub fn end_load() -> Result<(), SenderCommandError> {
    with_engine(|e| e.end_load())
}
pub fn set_transport(transport: SenderTransport) {
    TRANSPORT.store(transport.code(), Ordering::Release);
}
pub fn transport() -> SenderTransport {
    SenderTransport::from_code(TRANSPORT.load(Ordering::Acquire))
}
pub fn inject_response_line(raw: &str) -> Result<(), SenderCommandError> {
    with_engine(|e| e.inject_response(raw, kernel::now_ms()))
}

fn enqueue_control(op: ControlOp) -> Result<(), SenderCommandError> {
    with_engine(|e| e.validate_control(op, LegacyIo.ready(e.transport)))?;
    CONTROL_QUEUE
        .send(op as usize)
        .map_err(|_| SenderCommandError::ControlQueueFull)
}
pub fn start() -> Result<(), SenderCommandError> {
    enqueue_control(ControlOp::Start)
}
pub fn start_without_reset() -> Result<(), SenderCommandError> {
    enqueue_control(ControlOp::StartNoReset)
}
pub fn pause() -> Result<(), SenderCommandError> {
    enqueue_control(ControlOp::Pause)
}
pub fn resume() -> Result<(), SenderCommandError> {
    enqueue_control(ControlOp::Resume)
}
pub fn abort() -> Result<(), SenderCommandError> {
    enqueue_control(ControlOp::Abort)
}

pub fn snapshot() -> SenderSnapshot {
    with_engine(|e| e.snapshot())
}
pub fn status() -> SenderStatus {
    with_engine(|e| SenderStatus {
        state: e.core.state(),
        machine_state: e.core.machine_state(),
        loading: e.job.loading,
        job_lines: e.job.job_lines,
        sent_lines: e.core.next_send_line,
        acked_lines: e.core.acked_lines,
        inflight_bytes: e.core.inflight_total_bytes,
        inflight_lines: e.core.inflight_len,
        error_count: e.core.error_count,
        last_error_code: e.core.last_error_code,
        last_response_len: e.core.last_response_len,
    })
}
pub fn current_state() -> SenderState {
    CORE.lock(|c| c.state())
}
pub fn current_machine_state() -> MachineState {
    CORE.lock(|c| c.machine_state())
}
pub fn is_loading() -> bool {
    JOB.lock(|j| j.loading)
}
pub fn job_line_count() -> usize {
    JOB.lock(|j| j.job_lines)
}
pub fn sent_line_count() -> usize {
    CORE.lock(|c| c.next_send_line)
}
pub fn acked_line_count() -> usize {
    CORE.lock(|c| c.acked_lines)
}
pub fn inflight_byte_count() -> usize {
    CORE.lock(|c| c.inflight_total_bytes)
}
pub fn inflight_line_count() -> usize {
    CORE.lock(|c| c.inflight_len)
}
pub fn error_count() -> u32 {
    CORE.lock(|c| c.error_count)
}
pub fn last_error_code() -> u16 {
    CORE.lock(|c| c.last_error_code)
}
pub fn last_response_len() -> usize {
    CORE.lock(|c| c.last_response_len)
}
pub fn runtime_online() -> bool {
    RUNTIME_ONLINE.load(Ordering::Acquire)
}

pub fn sender_task(_arg: usize) -> ! {
    RUNTIME_ONLINE.store(true, Ordering::Release);
    let _ = kernel::register_current_heartbeat(1_000);
    loop {
        let now = kernel::now_ms();
        let mut did_work = false;
        while let Some(raw) = CONTROL_QUEUE.recv() {
            if let Some(op) = ControlOp::from_raw(raw) {
                did_work |= with_engine(|e| e.control(op, now, &mut LegacyIo).is_ok());
            }
        }
        if transport() == SenderTransport::CncUart {
            while let Some(byte) = cnc_uart::read_byte() {
                did_work = true;
                with_engine(|e| e.receive_byte(byte, now));
            }
        }
        did_work |= with_engine(|e| e.poll_status(now, &mut LegacyIo));
        did_work |= with_engine(|e| e.stream_lines(now, &mut LegacyIo));
        did_work |= with_engine(|e| e.finalize_abort(now, &mut LegacyIo));
        did_work |= with_engine(|e| e.handle_timeouts(now));
        if !did_work {
            if transport() == SenderTransport::CncUart {
                let _ = cnc_uart::wait_for_rx(Some(SENDER_TICK_MS));
                cnc_uart::clear_rx_event();
                kernel::sleep_ms(1);
            } else {
                kernel::sleep_ms(SENDER_TICK_MS);
            }
        }
        let _ = kernel::task_heartbeat();
    }
}

struct LegacyIo;
impl SenderIo for LegacyIo {
    fn ready(&self, transport: SenderTransport) -> bool {
        match transport {
            SenderTransport::CncUart => cnc_uart::is_ready(),
            SenderTransport::Bridge => uart::is_ready(),
        }
    }
    fn line(
        &mut self,
        transport: SenderTransport,
        sequence: u32,
        line: &[u8],
    ) -> Result<(), SendError> {
        let committed = match transport {
            SenderTransport::CncUart => {
                // Preserve the old trusted I/O boundary. This partial-write API
                // must not become the protected atomic UART service (N11).
                if cnc_uart::enqueue_tx_bytes(line) != line.len()
                    || cnc_uart::enqueue_tx_bytes(b"\r") != 1
                {
                    return Err(SendError::Unavailable);
                }
                let _ = cnc_uart::drain_tx();
                true
            }
            SenderTransport::Bridge => {
                let text = core::str::from_utf8(line).map_err(|_| SendError::Unavailable)?;
                log::with_logger(|tx| {
                    let _ = writeln!(tx, "CNCOUT LINE {} {}", sequence, text);
                })
                .is_some()
            }
        };
        if committed {
            Ok(())
        } else {
            Err(SendError::Unavailable)
        }
    }
    fn realtime(
        &mut self,
        transport: SenderTransport,
        sequence: u32,
        byte: u8,
    ) -> Result<(), SendError> {
        match transport {
            SenderTransport::CncUart => {
                let _ = cnc_uart::enqueue_tx_bytes(&[byte]);
                let _ = cnc_uart::drain_tx();
            }
            SenderTransport::Bridge => {
                let hex = b"0123456789ABCDEF";
                let hi = hex[(byte >> 4) as usize] as char;
                let lo = hex[(byte & 15) as usize] as char;
                let _ = log::with_logger(|tx| {
                    let _ = writeln!(tx, "CNCOUT RT {} {}{}", sequence, hi, lo);
                });
            }
        }
        // Legacy callers historically cannot observe realtime output failure.
        // Protected adapters must report backpressure instead (N11/N12).
        Ok(())
    }
}
