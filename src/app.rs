#![forbid(unsafe_code)]

use core::fmt::Write;
use core::sync::atomic::{AtomicU32, Ordering};

use crate::app_protocol::{
    self, CncCommand, CncLinkCommand, LedCommand, LineAssembler, LineAssemblerEvent, ParseError,
    ParsedCommand,
};
use crate::cnc_sender;
use crate::device::uart;
use crate::ipc::mqueue::{MsgQueueError, SyncMsgQueue};
use crate::kernel;
use crate::log;
use crate::platform;
use crate::sync::mutex::IrqMutex;

const MAX_LINE_LEN: usize = app_protocol::MAX_LINE_LEN;
const CMD_POOL_DEPTH: usize = 8;
#[cfg(board_f103)]
const HEARTBEAT_TIMEOUT_MS: u32 = 60_000;
#[cfg(not(board_f103))]
const HEARTBEAT_TIMEOUT_MS: u32 = 1_000;
#[cfg(board_f103)]
const WAIT_TIMEOUT: Option<u32> = None;
#[cfg(not(board_f103))]
const WAIT_TIMEOUT: Option<u32> = Some(200);
const HEALTH_PERIOD_MS: u32 = 250;
#[cfg(board_f103)]
const HEALTH_REPORT_MS: u32 = 30_000;
#[cfg(not(board_f103))]
const HEALTH_REPORT_MS: u32 = 5_000;
const STACK_WARNING_WORDS: usize = 64;
#[cfg(board_f103)]
const RX_BURST_MAX: usize = 32;
#[cfg(board_f103)]
const CMD_BURST_MAX: usize = 8;
#[cfg(board_f103)]
const TX_BURST_DRAIN_THRESHOLD: usize = 64;
#[cfg(board_f103)]
const PRIORITY_CMD: u8 = 2;
#[cfg(board_f103)]
const PRIORITY_RX: u8 = 3;
#[cfg(board_f103)]
const PRIORITY_TX: u8 = 1;
#[cfg(board_f103)]
const PRIORITY_HEALTH: u8 = 5;
#[cfg(board_f103)]
const PRIORITY_SENDER: u8 = 4;
#[cfg(not(board_f103))]
const PRIORITY_CMD: u8 = 1;
#[cfg(not(board_f103))]
const PRIORITY_RX: u8 = 2;
#[cfg(not(board_f103))]
const PRIORITY_TX: u8 = 3;
#[cfg(not(board_f103))]
const PRIORITY_HEALTH: u8 = 4;
#[cfg(not(board_f103))]
const PRIORITY_SENDER: u8 = 5;

#[derive(Clone, Copy)]
struct CommandSlot {
    in_use: bool,
    len: usize,
    bytes: [u8; MAX_LINE_LEN],
}

impl CommandSlot {
    const fn new() -> Self {
        Self {
            in_use: false,
            len: 0,
            bytes: [0; MAX_LINE_LEN],
        }
    }
}

static CMD_POOL: IrqMutex<[CommandSlot; CMD_POOL_DEPTH]> =
    IrqMutex::new([const { CommandSlot::new() }; CMD_POOL_DEPTH]);
static CMD_QUEUE: SyncMsgQueue<CMD_POOL_DEPTH> = SyncMsgQueue::new();

static LINE_DROPS: AtomicU32 = AtomicU32::new(0);
static CMD_DROPS: AtomicU32 = AtomicU32::new(0);

pub struct DefaultAppStacks {
    pub rx: &'static mut [u32],
    pub cmd: &'static mut [u32],
    pub tx: &'static mut [u32],
    pub health: &'static mut [u32],
    pub sender: &'static mut [u32],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DefaultAppTaskSet {
    pub rx: usize,
    pub cmd: usize,
    pub tx: usize,
    pub health: usize,
    pub sender: usize,
}

impl DefaultAppTaskSet {
    pub const fn as_array(self) -> [usize; 5] {
        [self.rx, self.cmd, self.tx, self.health, self.sender]
    }
}

/// Stable boot-facing registration entry for the default application.
pub fn register_default_app(stacks: DefaultAppStacks) -> Option<DefaultAppTaskSet> {
    let cmd_pid = kernel::create_task(kernel::TaskSpec::trusted(
        app_cmd_task,
        0,
        stacks.cmd,
        PRIORITY_CMD,
    ))
    .ok()?;
    let rx_pid = kernel::create_task(kernel::TaskSpec::trusted(
        uart_rx_task,
        0,
        stacks.rx,
        PRIORITY_RX,
    ))
    .ok()?;
    let tx_pid = kernel::create_task(kernel::TaskSpec::trusted(
        uart_tx_task,
        0,
        stacks.tx,
        PRIORITY_TX,
    ))
    .ok()?;
    let health_pid = kernel::create_task(kernel::TaskSpec::trusted(
        health_task,
        0,
        stacks.health,
        PRIORITY_HEALTH,
    ))
    .ok()?;
    #[cfg(feature = "board-f103c8-bluepill")]
    let sender_pid = usize::MAX;
    #[cfg(not(feature = "board-f103c8-bluepill"))]
    let sender_pid = kernel::create_task(kernel::TaskSpec::trusted(
        cnc_sender::sender_task,
        0,
        stacks.sender,
        PRIORITY_SENDER,
    ))
    .ok()?;
    let _ = kernel::register_task_heartbeat(rx_pid, HEARTBEAT_TIMEOUT_MS);
    let _ = kernel::register_task_heartbeat(cmd_pid, HEARTBEAT_TIMEOUT_MS);
    let _ = kernel::register_task_heartbeat(tx_pid, HEARTBEAT_TIMEOUT_MS);
    let _ = kernel::register_task_heartbeat(health_pid, HEARTBEAT_TIMEOUT_MS);
    #[cfg(not(feature = "board-f103c8-bluepill"))]
    let _ = kernel::register_task_heartbeat(sender_pid, HEARTBEAT_TIMEOUT_MS);

    Some(DefaultAppTaskSet {
        rx: rx_pid,
        cmd: cmd_pid,
        tx: tx_pid,
        health: health_pid,
        sender: sender_pid,
    })
}

fn uart_rx_task(_arg: usize) -> ! {
    #[cfg(not(board_f103))]
    let _ = kernel::register_current_heartbeat(HEARTBEAT_TIMEOUT_MS);
    let mut assembler = LineAssembler::<MAX_LINE_LEN>::new();
    let mut last_rx_errors = uart::stats().rx_errors;

    loop {
        #[cfg(board_f103)]
        {
            let mut processed = 0usize;
            while processed < RX_BURST_MAX {
                let Some(byte) = uart::read_byte() else {
                    break;
                };
                processed += 1;

                let rx_errors = uart::stats().rx_errors;
                if rx_errors != last_rx_errors {
                    // If hardware reported a receive error during the current command,
                    // discard the whole line instead of trying to parse damaged bytes.
                    if assembler.has_partial_line() {
                        assembler.drop_current_line();
                        LINE_DROPS.fetch_add(1, Ordering::Relaxed);
                        app_log_line(format_args!("ERR line_drop"));
                    }
                    last_rx_errors = rx_errors;
                }

                match assembler.push_byte(byte) {
                    LineAssemblerEvent::None => {}
                    LineAssemblerEvent::Dropped => {
                        LINE_DROPS.fetch_add(1, Ordering::Relaxed);
                        app_log_line(format_args!("ERR line_drop"));
                    }
                    LineAssemblerEvent::Line(line) => {
                        if !enqueue_command(line.as_bytes()) {
                            CMD_DROPS.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
            }

            // Polling mode on F103 should only stay runnable while a full burst
            // was drained, which implies there may still be backlog. If we
            // drained less than the burst size, the backlog is exhausted and
            // this task must sleep to avoid starving lower-priority work.
            if processed < RX_BURST_MAX {
                kernel::sleep_ms(1);
            }
        }

        #[cfg(not(board_f103))]
        {
            let _ = uart::wait_for_rx(WAIT_TIMEOUT);
            uart::clear_rx_event();

            while let Some(byte) = uart::read_byte() {
                let rx_errors = uart::stats().rx_errors;
                if rx_errors != last_rx_errors {
                    // Drop a partially assembled command if the UART reports
                    // damage before the rest of that command arrives.
                    if assembler.has_partial_line() {
                        assembler.drop_current_line();
                        LINE_DROPS.fetch_add(1, Ordering::Relaxed);
                        app_log_line(format_args!("ERR line_drop"));
                    }
                    last_rx_errors = rx_errors;
                }

                match assembler.push_byte(byte) {
                    LineAssemblerEvent::None => {}
                    LineAssemblerEvent::Dropped => {
                        LINE_DROPS.fetch_add(1, Ordering::Relaxed);
                        app_log_line(format_args!("ERR line_drop"));
                    }
                    LineAssemblerEvent::Line(line) => {
                        if !enqueue_command(line.as_bytes()) {
                            CMD_DROPS.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
            }
        }

        let _ = kernel::task_heartbeat();
    }
}

fn app_cmd_task(_arg: usize) -> ! {
    #[cfg(not(board_f103))]
    let _ = kernel::register_current_heartbeat(HEARTBEAT_TIMEOUT_MS);
    let mut local = [0u8; MAX_LINE_LEN];

    loop {
        #[cfg(board_f103)]
        {
            let mut processed = 0usize;
            while processed < CMD_BURST_MAX {
                let Some(slot_idx) = CMD_QUEUE.recv() else {
                    break;
                };
                processed += 1;
                if let Some(len) = take_command(slot_idx, &mut local) {
                    handle_command(&local[..len]);
                }
            }

            // A partial burst means the command queue is drained. Sleep to let
            // RX/TX tasks run instead of busy-polling at a higher priority.
            if processed < CMD_BURST_MAX {
                kernel::sleep_ms(1);
            }
        }

        #[cfg(not(board_f103))]
        {
            let mut did_work = false;
            while let Some(slot_idx) = CMD_QUEUE.recv() {
                did_work = true;
                if let Some(len) = take_command(slot_idx, &mut local) {
                    handle_command(&local[..len]);
                }
            }

            if !did_work {
                kernel::sleep_ms(1);
            }
        }

        let _ = kernel::task_heartbeat();
    }
}

fn uart_tx_task(_arg: usize) -> ! {
    #[cfg(not(board_f103))]
    let _ = kernel::register_current_heartbeat(HEARTBEAT_TIMEOUT_MS);

    loop {
        #[cfg(board_f103)]
        {
            let drained = uart::drain_tx();
            // Only keep spinning while a full drain burst was consumed, which
            // suggests TX backlog remains. Otherwise yield the CPU.
            if drained < TX_BURST_DRAIN_THRESHOLD {
                kernel::sleep_ms(1);
            }
        }

        #[cfg(not(board_f103))]
        {
            let _ = uart::wait_for_tx(WAIT_TIMEOUT);
            uart::clear_tx_event();
            let _ = uart::drain_tx();
        }

        let _ = kernel::task_heartbeat();
    }
}

fn health_task(_arg: usize) -> ! {
    let _ = kernel::register_current_heartbeat(HEARTBEAT_TIMEOUT_MS);
    let mut last_report = kernel::now_ticks();
    let mut last_diag = kernel::now_ticks();

    loop {
        kernel::sleep_ms(HEALTH_PERIOD_MS);
        let _ = kernel::task_heartbeat();
        let _ = kernel::feed_watchdog_if_healthy();

        let now = kernel::now_ticks();
        let health = kernel::system_health();

        if now.wrapping_sub(last_report) >= HEALTH_REPORT_MS {
            last_report = now;
            let queue_len = CMD_QUEUE.len();
            let uart_stats = uart::stats();
            app_log_line(format_args!(
                "health: uptime={}ms reset={} wd={} feeds={} live={} hb={} stale={} stack_warn={} rx={} tx={} rxov={} txov={} rxerr={} txerr={} txrec={} line_drop={} cmd_drop={} queue={}",
                kernel::now_ms(),
                health.reset_reason.as_str(),
                health.watchdog_enabled,
                health.watchdog_feeds,
                health.live_tasks,
                health.registered_heartbeats,
                health.stale_tasks,
                health.stack_warning_tasks,
                health.uart_rx_bytes,
                health.uart_tx_bytes,
                health.uart_rx_overflows,
                health.uart_tx_overflows,
                health.uart_rx_errors,
                uart_stats.tx_errors,
                uart_stats.tx_recovers,
                LINE_DROPS.load(Ordering::Relaxed),
                CMD_DROPS.load(Ordering::Relaxed),
                queue_len,
            ));

            if queue_len > 0 {
                let mut task_ids = [usize::MAX; kernel::MAX_TASKS];
                let count = kernel::list_tasks(&mut task_ids);
                for &pid in task_ids.iter().take(count) {
                    if let Some(task) = kernel::task_diagnostics(pid) {
                        app_log_line(format_args!(
                            "health_task pid={} state={:?} prio={} wake={} timeout={} hb_age={}",
                            task.pid,
                            task.state,
                            task.priority,
                            task.wake_tick,
                            task.has_timeout,
                            task.heartbeat_age_ticks,
                        ));
                    }
                }
            }
        }

        if (health.stale_tasks != 0 || health.stack_warning_tasks != 0)
            && now.wrapping_sub(last_diag) >= HEALTH_REPORT_MS
        {
            last_diag = now;
            kernel::log_diagnostics();
        }
    }
}

fn enqueue_command(bytes: &[u8]) -> bool {
    let Some(slot_idx) = alloc_command_slot(bytes) else {
        return false;
    };

    match CMD_QUEUE.send(slot_idx) {
        Ok(()) => true,
        Err(MsgQueueError::Full) => {
            free_command_slot(slot_idx);
            false
        }
    }
}

fn alloc_command_slot(bytes: &[u8]) -> Option<usize> {
    CMD_POOL.lock(|pool| {
        for (idx, slot) in pool.iter_mut().enumerate() {
            if !slot.in_use {
                slot.in_use = true;
                slot.len = bytes.len();
                slot.bytes[..bytes.len()].copy_from_slice(bytes);
                return Some(idx);
            }
        }
        None
    })
}

fn take_command(slot_idx: usize, out: &mut [u8; MAX_LINE_LEN]) -> Option<usize> {
    CMD_POOL.lock(|pool| {
        let slot = pool.get_mut(slot_idx)?;
        if !slot.in_use {
            return None;
        }

        let len = slot.len.min(MAX_LINE_LEN);
        out[..len].copy_from_slice(&slot.bytes[..len]);
        slot.in_use = false;
        slot.len = 0;
        Some(len)
    })
}

fn free_command_slot(slot_idx: usize) {
    CMD_POOL.lock(|pool| {
        if let Some(slot) = pool.get_mut(slot_idx) {
            slot.in_use = false;
            slot.len = 0;
        }
    });
}

fn handle_command(line: &[u8]) {
    let Ok(text) = str::from_utf8(line) else {
        return;
    };

    match app_protocol::parse_command(text) {
        Ok(ParsedCommand::Ping) => app_log_line(format_args!("PONG")),
        Ok(ParsedCommand::Echo(arg)) => app_log_line(format_args!("{}", arg)),
        Ok(ParsedCommand::Led(cmd)) => handle_led_command(cmd),
        Ok(ParsedCommand::Pwm(percent)) => handle_pwm_command(percent),
        Ok(ParsedCommand::Stat) => emit_stat_report(),
        Ok(ParsedCommand::Cnc(cmd)) => handle_cnc_command(cmd),
        Err(ParseError::Empty) => {}
        Err(ParseError::Unknown) => {
            if !try_handle_bridge_grbl_response(text) {
                app_log_line(format_args!("ERR unknown"));
            }
        }
        Err(ParseError::InvalidLed) => app_log_line(format_args!("ERR led")),
        Err(ParseError::InvalidPwm) => app_log_line(format_args!("ERR pwm")),
        Err(ParseError::InvalidCnc) => {
            if !try_handle_bridge_grbl_response(text) {
                app_log_line(format_args!("ERR cnc"));
            }
        }
    }
}

fn try_handle_bridge_grbl_response(text: &str) -> bool {
    if cnc_sender::transport() != cnc_sender::SenderTransport::Bridge {
        return false;
    }

    let line = text.trim();
    let looks_like_grbl = line.eq_ignore_ascii_case("ok")
        || line.starts_with("error:")
        || line.starts_with('<')
        || line.starts_with("[MSG:")
        || line.starts_with("[VER:")
        || line.starts_with("[OPT:")
        || line.starts_with("Grbl ");

    if !looks_like_grbl {
        return false;
    }

    if let Err(err) = cnc_sender::inject_response_line(line) {
        app_log_line(format_args!("ERR {}", err.as_str()));
    } else {
        app_log_line(format_args!("OK"));
    }
    true
}

fn handle_led_command(command: LedCommand) {
    let ok = match command {
        LedCommand::On => platform::controls::set_led(true),
        LedCommand::Off => platform::controls::set_led(false),
        LedCommand::Toggle => platform::controls::toggle_led(),
    };

    if !ok {
        app_log_line(format_args!("ERR led_unavailable"));
    } else {
        app_log_line(format_args!("OK"));
    }
}

fn handle_pwm_command(percent: u8) {
    if !platform::controls::set_pwm_percent(percent) {
        app_log_line(format_args!("ERR pwm_unavailable"));
    } else {
        app_log_line(format_args!("OK"));
    }
}

fn emit_stat_report() {
    let health = kernel::system_health();
    let uart_stats = uart::stats();
    let sender_state = cnc_sender::current_state();
    let sender_machine = cnc_sender::current_machine_state();
    let sender_loading = cnc_sender::is_loading();
    let sender_runtime_online = cnc_sender::runtime_online();
    let sender_job_lines = cnc_sender::job_line_count();
    let sender_sent_lines = cnc_sender::sent_line_count();
    let sender_acked_lines = cnc_sender::acked_line_count();
    let sender_inflight_bytes = cnc_sender::inflight_byte_count();
    let sender_inflight_lines = cnc_sender::inflight_line_count();
    let sender_error_count = cnc_sender::error_count();
    let sender_last_error = cnc_sender::last_error_code();
    let sender_last_response_len = cnc_sender::last_response_len();
    let sender_transport = cnc_sender::transport();

    app_log_line(format_args!(
        "STAT uptime={}ms reset={} wd={} feeds={} live={} hb={} stale={} stack_warn={} rx={} tx={} rxov={} txov={} rxerr={} txerr={} txrec={} rx_pending={} tx_pending={} line_drop={} cmd_drop={} queue={}",
        kernel::now_ms(),
        health.reset_reason.as_str(),
        health.watchdog_enabled,
        health.watchdog_feeds,
        health.live_tasks,
        health.registered_heartbeats,
        health.stale_tasks,
        health.stack_warning_tasks,
        health.uart_rx_bytes,
        health.uart_tx_bytes,
        health.uart_rx_overflows,
        health.uart_tx_overflows,
        health.uart_rx_errors,
        uart_stats.tx_errors,
        uart_stats.tx_recovers,
        uart_stats.rx_pending,
        uart_stats.tx_pending,
        LINE_DROPS.load(Ordering::Relaxed),
        CMD_DROPS.load(Ordering::Relaxed),
        CMD_QUEUE.len(),
    ));
    app_log_line(format_args!(
        "CNC state={} machine={} loading={} runtime={} link={}",
        sender_state.as_str(),
        sender_machine.as_str(),
        sender_loading,
        if sender_runtime_online {
            "online"
        } else {
            "offline"
        },
        sender_transport.as_str(),
    ));
    if sender_runtime_online {
        app_log_line(format_args!(
            "CNC lines={} sent={} acked={} inflight={} inflight_lines={}",
            sender_job_lines,
            sender_sent_lines,
            sender_acked_lines,
            sender_inflight_bytes,
            sender_inflight_lines,
        ));
        app_log_line(format_args!(
            "CNC errors={} last_error={} last_resp_len={}",
            sender_error_count, sender_last_error as u32, sender_last_response_len as u32,
        ));
    } else {
        app_log_line(format_args!(
            "CNC lines={} sender=offline",
            sender_job_lines
        ));
    }

    let mut task_ids = [usize::MAX; kernel::MAX_TASKS];
    let count = kernel::list_tasks(&mut task_ids);
    for &pid in task_ids.iter().take(count) {
        if let Some(task) = kernel::task_diagnostics(pid) {
            let stack_warn = task.stack_free_low_water_words <= STACK_WARNING_WORDS;
            app_log_line(format_args!(
                "TASK pid={} state={:?} prio={}/{} runtime={} stack_used={}/{}w stack_free_low={}w hb={} age={} timeout={} stale={} warn={}",
                task.pid,
                task.state,
                task.priority,
                task.base_priority,
                task.runtime_ticks,
                task.stack_used_high_water_words,
                task.stack_size_words,
                task.stack_free_low_water_words,
                task.heartbeat_registered,
                task.heartbeat_age_ticks,
                task.heartbeat_timeout_ticks,
                task.heartbeat_stale,
                stack_warn,
            ));
        }
    }
}

fn app_log_line(args: core::fmt::Arguments<'_>) {
    let _ = log::with_logger(|tx| {
        let _ = tx.write_fmt(args);
        let _ = tx.write_str("\r\n");
    });
}

fn handle_cnc_command(command: CncCommand<'_>) {
    match command {
        CncCommand::Clear => {
            if let Err(err) = cnc_sender::clear_job() {
                app_log_line(format_args!("ERR {}", err.as_str()));
            } else {
                app_log_line(format_args!("OK"));
            }
        }
        CncCommand::LoadBegin => {
            if let Err(err) = cnc_sender::begin_load() {
                app_log_line(format_args!("ERR {}", err.as_str()));
            } else {
                app_log_line(format_args!("OK"));
            }
        }
        CncCommand::LoadLine(raw) => match cnc_sender::load_line(raw) {
            Ok(_) => app_log_line(format_args!("OK")),
            Err(err) => app_log_line(format_args!("ERR {}", err.as_str())),
        },
        CncCommand::LoadEnd => {
            if let Err(err) = cnc_sender::end_load() {
                app_log_line(format_args!("ERR {}", err.as_str()));
            } else {
                app_log_line(format_args!("OK"));
            }
        }
        CncCommand::Start => {
            if let Err(err) = cnc_sender::start() {
                app_log_line(format_args!("ERR {}", err.as_str()));
            } else {
                app_log_line(format_args!("OK"));
            }
        }
        CncCommand::StartNoReset => {
            if let Err(err) = cnc_sender::start_without_reset() {
                app_log_line(format_args!("ERR {}", err.as_str()));
            } else {
                app_log_line(format_args!("OK"));
            }
        }
        CncCommand::Pause => {
            if let Err(err) = cnc_sender::pause() {
                app_log_line(format_args!("ERR {}", err.as_str()));
            } else {
                app_log_line(format_args!("OK"));
            }
        }
        CncCommand::Resume => {
            if let Err(err) = cnc_sender::resume() {
                app_log_line(format_args!("ERR {}", err.as_str()));
            } else {
                app_log_line(format_args!("OK"));
            }
        }
        CncCommand::Abort => {
            if let Err(err) = cnc_sender::abort() {
                app_log_line(format_args!("ERR {}", err.as_str()));
            } else {
                app_log_line(format_args!("OK"));
            }
        }
        CncCommand::Link(link) => handle_cnc_link_command(link),
        CncCommand::Rx(raw) => {
            if let Err(err) = cnc_sender::inject_response_line(raw) {
                app_log_line(format_args!("ERR {}", err.as_str()));
            } else {
                app_log_line(format_args!("OK"));
            }
        }
        CncCommand::Stat => emit_cnc_stat_report(),
    }
}

fn handle_cnc_link_command(command: CncLinkCommand) {
    match command {
        CncLinkCommand::Uart => {
            cnc_sender::set_transport(cnc_sender::SenderTransport::CncUart);
            app_log_line(format_args!("OK"));
        }
        CncLinkCommand::Bridge => {
            cnc_sender::set_transport(cnc_sender::SenderTransport::Bridge);
            app_log_line(format_args!("OK"));
        }
        CncLinkCommand::Stat => {
            app_log_line(format_args!(
                "CNC link={}",
                cnc_sender::transport().as_str()
            ));
        }
    }
}

fn emit_cnc_stat_report() {
    let state = cnc_sender::current_state();
    let machine_state = cnc_sender::current_machine_state();
    let loading = cnc_sender::is_loading();
    let runtime_online = cnc_sender::runtime_online();
    let job_lines = cnc_sender::job_line_count();
    let sent_lines = cnc_sender::sent_line_count();
    let acked_lines = cnc_sender::acked_line_count();
    let inflight_bytes = cnc_sender::inflight_byte_count();
    let inflight_lines = cnc_sender::inflight_line_count();
    let error_count = cnc_sender::error_count();
    let last_error_code = cnc_sender::last_error_code();
    let last_response_len = cnc_sender::last_response_len();
    let transport = cnc_sender::transport();

    let _ = log::with_logger(|tx| {
        let _ = tx.write_str("CNC state=");
        let _ = tx.write_str(state.as_str());
        let _ = tx.write_str(" machine=");
        let _ = tx.write_str(machine_state.as_str());
        let _ = tx.write_str(" loading=");
        let _ = tx.write_str(if loading { "1" } else { "0" });
        let _ = tx.write_str(" runtime=");
        let _ = tx.write_str(if runtime_online { "online" } else { "offline" });
        let _ = tx.write_str(" link=");
        let _ = tx.write_str(transport.as_str());
        let _ = tx.write_str("\r\n");

        let _ = tx.write_str("CNC lines=");
        let _ = write_decimal(tx, job_lines);
        if runtime_online {
            let _ = tx.write_str(" sent=");
            let _ = write_decimal(tx, sent_lines);
            let _ = tx.write_str(" acked=");
            let _ = write_decimal(tx, acked_lines);
            let _ = tx.write_str(" inflight=");
            let _ = write_decimal(tx, inflight_bytes);
            let _ = tx.write_str(" inflight_lines=");
            let _ = write_decimal(tx, inflight_lines);
            let _ = tx.write_str("\r\n");

            let _ = tx.write_str("CNC errors=");
            let _ = write_decimal(tx, error_count as usize);
            let _ = tx.write_str(" last_error=");
            let _ = write_decimal(tx, last_error_code as usize);
            let _ = tx.write_str(" last_resp_len=");
            let _ = write_decimal(tx, last_response_len);
        } else {
            let _ = tx.write_str(" sender=offline");
        }
        let _ = tx.write_str("\r\n");
    });
}

fn app_log_str_line(s: &str) {
    let _ = log::with_logger(|tx| {
        let _ = tx.write_str(s);
        let _ = tx.write_str("\r\n");
    });
}

fn write_decimal(tx: &mut log::Logger, mut value: usize) -> core::fmt::Result {
    let mut digits = [0u8; 20];
    let mut len = digits.len();

    if value == 0 {
        return tx.write_str("0");
    }

    while value != 0 {
        len -= 1;
        digits[len] = b'0' + (value % 10) as u8;
        value /= 10;
    }

    match str::from_utf8(&digits[len..]) {
        Ok(text) => tx.write_str(text),
        Err(_) => Err(core::fmt::Error),
    }
}
