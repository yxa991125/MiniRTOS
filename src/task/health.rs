#![forbid(unsafe_code)]
use super::service_policy::{Handle, ObjectKind, Operation, Policy};
pub const HEARTBEAT_MS: u32 = 1000;
pub const WATCHDOG_MS: u32 = 1500;
pub const HEALTH_BYTES: usize = 52;
pub const TASK_BYTES: usize = 64;
pub const TRACE_BYTES: usize = 36;
pub const LIST_BYTES: usize = 32;
pub const LIST_TASKS: u32 = u32::MAX;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum LedAction {
    Off = 0,
    On = 1,
    Toggle = 2,
}

pub fn heartbeat_fresh(registered: bool, last: u32, timeout: u32, now: u32) -> bool {
    registered && now.wrapping_sub(last) <= timeout
}

pub fn validate_controls<const O: usize, const T: usize>(
    policy: &Policy<O, T>,
    led_ready: bool,
    pwm_ready: bool,
) -> bool {
    (0..O)
        .filter(|&slot| policy.kind_at(slot) == Some(ObjectKind::Controls))
        .count()
        <= 1
        && (!policy.has_operation(Operation::LedSet) || led_ready)
        && (!policy.has_operation(Operation::PwmSet) || pwm_ready)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HealthSpec {
    pub slot: usize,
    pub members: u32,
    pub manager: usize,
    pub heartbeat_ms: u32,
    pub watchdog_ms: Option<u32>,
}
impl HealthSpec {
    pub fn validate<const O: usize, const T: usize>(
        &self,
        policy: &Policy<O, T>,
        protected: u32,
    ) -> bool {
        if T > 32
            || self.manager >= T
            || self.slot >= O
            || self.members == 0
            || self.members & 1 != 0
            || self.members != protected
            || (T < 32 && self.members >> T != 0)
            || self.members & (1 << self.manager) == 0
            || self.heartbeat_ms != HEARTBEAT_MS
            || !matches!(self.watchdog_ms, None | Some(WATCHDOG_MS))
            || policy.kind_at(self.slot) != Some(ObjectKind::Health)
        {
            return false;
        }
        let handle = Handle::from_raw(0xC001_0500 | self.slot as u32);
        for pid in 0..T {
            let member = self.members & (1 << pid) != 0;
            if member
                && policy
                    .authorize(pid, handle, Operation::HeartbeatOwn)
                    .is_err()
            {
                return false;
            }
            if policy
                .authorize(pid, handle, Operation::WatchdogFeed)
                .is_ok()
                != (pid == self.manager)
            {
                return false;
            }
        }
        (0..O)
            .filter(|&slot| policy.kind_at(slot) == Some(ObjectKind::Health))
            .count()
            == 1
    }
}
pub fn encode<const B: usize>(words: &[u32]) -> [u8; B] {
    assert_eq!(B, words.len() * 4);
    let mut bytes = [0; B];
    for (out, word) in bytes.chunks_exact_mut(4).zip(words) {
        out.copy_from_slice(&word.to_le_bytes());
    }
    bytes
}
pub fn decode<const N: usize>(bytes: &[u8]) -> Option<[u32; N]> {
    if bytes.len() != N * 4 {
        return None;
    }
    Some(core::array::from_fn(|i| {
        u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
    }))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HealthSnapshot {
    pub uptime_ticks: u32,
    pub live_tasks: u32,
    pub registered_heartbeats: u32,
    pub stale_tasks: u32,
    pub stack_warning_tasks: u32,
    pub reset_reason: u32,
    pub watchdog_enabled: bool,
    pub watchdog_feeds: u32,
    pub uart_rx_bytes: u32,
    pub uart_tx_bytes: u32,
    pub uart_rx_overflows: u32,
    pub uart_tx_overflows: u32,
    pub uart_rx_errors: u32,
}
impl HealthSnapshot {
    pub fn encode(self) -> [u8; HEALTH_BYTES] {
        encode(&[
            self.uptime_ticks,
            self.live_tasks,
            self.registered_heartbeats,
            self.stale_tasks,
            self.stack_warning_tasks,
            self.reset_reason,
            self.watchdog_enabled as u32,
            self.watchdog_feeds,
            self.uart_rx_bytes,
            self.uart_tx_bytes,
            self.uart_rx_overflows,
            self.uart_tx_overflows,
            self.uart_rx_errors,
        ])
    }
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let w = decode::<13>(bytes)?;
        if w[1] > 8 || w[2] > w[1] || w[3] > w[2] || w[4] > w[1] || w[5] > 7 || w[6] > 1 {
            return None;
        }
        Some(Self {
            uptime_ticks: w[0],
            live_tasks: w[1],
            registered_heartbeats: w[2],
            stale_tasks: w[3],
            stack_warning_tasks: w[4],
            reset_reason: w[5],
            watchdog_enabled: w[6] != 0,
            watchdog_feeds: w[7],
            uart_rx_bytes: w[8],
            uart_tx_bytes: w[9],
            uart_rx_overflows: w[10],
            uart_tx_overflows: w[11],
            uart_rx_errors: w[12],
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskInfo {
    pub pid: u32,
    pub state: u32,
    pub protected: bool,
    pub base_priority: u32,
    pub priority: u32,
    pub remaining_slice: u32,
    pub wake_tick: u32,
    pub has_timeout: bool,
    pub runtime_ticks: u32,
    pub stack_size_words: u32,
    pub stack_free_low_water_words: u32,
    pub stack_used_high_water_words: u32,
    pub heartbeat_registered: bool,
    pub heartbeat_timeout_ticks: u32,
    pub heartbeat_age_ticks: u32,
    pub heartbeat_stale: bool,
}
impl TaskInfo {
    pub fn encode(self) -> [u8; TASK_BYTES] {
        encode(&[
            self.pid,
            self.state,
            self.protected as u32,
            self.base_priority,
            self.priority,
            self.remaining_slice,
            self.wake_tick,
            self.has_timeout as u32,
            self.runtime_ticks,
            self.stack_size_words,
            self.stack_free_low_water_words,
            self.stack_used_high_water_words,
            self.heartbeat_registered as u32,
            self.heartbeat_timeout_ticks,
            self.heartbeat_age_ticks,
            self.heartbeat_stale as u32,
        ])
    }
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let w = decode::<16>(bytes)?;
        if w[0] >= 8
            || w[1] > 3
            || [2, 7, 12, 15].iter().any(|&i| w[i] > 1)
            || w[10] > w[9]
            || w[11] != w[9] - w[10]
            || (w[15] != 0 && w[12] == 0)
        {
            return None;
        }
        Some(Self {
            pid: w[0],
            state: w[1],
            protected: w[2] != 0,
            base_priority: w[3],
            priority: w[4],
            remaining_slice: w[5],
            wake_tick: w[6],
            has_timeout: w[7] != 0,
            runtime_ticks: w[8],
            stack_size_words: w[9],
            stack_free_low_water_words: w[10],
            stack_used_high_water_words: w[11],
            heartbeat_registered: w[12] != 0,
            heartbeat_timeout_ticks: w[13],
            heartbeat_age_ticks: w[14],
            heartbeat_stale: w[15] != 0,
        })
    }
}
