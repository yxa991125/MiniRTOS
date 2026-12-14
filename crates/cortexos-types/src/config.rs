//! Fixed kernel storage budgets. These are capacities, not wire-format sizes.

// The core scheduler selects the task bound using its existing bench feature.
pub const NORMAL_MAX_TASKS: usize = 8;
pub const BENCH_MAX_TASKS: usize = 40;
pub const MAX_PRIORITY: usize = 8;
pub const TIMEOUT_WHEEL_SIZE: usize = 256;
pub const SOFT_TIMER_SLOTS: usize = 16;

pub const MAX_SERVICE_OBJECTS: usize = 16;
pub const MAX_RPC_SERVICES: usize = 2;
pub const RPC_MAX_PAYLOAD: usize = 192;
pub const MESSAGE_MAX_PAYLOAD: usize = 512;
pub const MESSAGE_MAX_DEPTH: usize = 8;

// Five reference channels. Only the seven-channel test policy needs more.
pub const MESSAGE_POOL_BYTES: usize = 9_824;
pub const MESSAGE_POOL_SLOTS: usize = 28;
#[cfg(feature = "message-fixture")]
pub const FIXTURE_MESSAGE_POOL_BYTES: usize = 11_552;
#[cfg(feature = "message-fixture")]
pub const FIXTURE_MESSAGE_POOL_SLOTS: usize = 37;
