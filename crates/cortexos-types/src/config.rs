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

// Check the unified dependency features, not just the top-level app flags.
#[cfg(any(
    all(feature = "route-a-bench-l", feature = "route-a-bench-h"),
    all(feature = "route-a-ref", feature = "route-a-ref-p4"),
    all(
        any(feature = "route-a-bench-l", feature = "route-a-bench-h"),
        any(feature = "route-a-ref", feature = "route-a-ref-p4"),
    ),
))]
compile_error!("Route A profiles are mutually exclusive");

#[cfg(all(
    any(feature = "bench", feature = "message-fixture"),
    any(
        feature = "route-a-bench-l",
        feature = "route-a-bench-h",
        feature = "route-a-ref",
        feature = "route-a-ref-p4",
    ),
))]
compile_error!("Route A profiles cannot override bench or message-fixture storage");

// Untuned products and the tuned four-task reference share the same pool.
const MESSAGE_POOL: (usize, usize) = if cfg!(feature = "route-a-bench-l") {
    (11, 2_592)
} else if cfg!(feature = "route-a-bench-h") {
    (14, 2_992)
} else if cfg!(feature = "route-a-ref-p4") {
    (31, 10_224)
} else {
    (28, 9_824)
};
pub const MESSAGE_POOL_SLOTS: usize = MESSAGE_POOL.0;
pub const MESSAGE_POOL_BYTES: usize = MESSAGE_POOL.1;
#[cfg(feature = "message-fixture")]
pub const FIXTURE_MESSAGE_POOL_BYTES: usize = 11_552;
#[cfg(feature = "message-fixture")]
pub const FIXTURE_MESSAGE_POOL_SLOTS: usize = 37;

#[cfg(test)]
#[test]
fn selected_pool_matches_channel_budget() {
    let expected = if cfg!(feature = "message-fixture") {
        (37, 11_552)
    } else {
        let (slots, bytes) = if cfg!(any(
            feature = "route-a-bench-l",
            feature = "route-a-bench-h"
        )) {
            (4 + 4 + 2 + 1, 4 * 512 + 4 * 64 + 2 * 96 + 96)
        } else {
            (8 + 8 + 8 + 2 + 2, 8 * 192 + 16 * 512 + 2 * 16 + 2 * 32)
        };
        if cfg!(any(feature = "route-a-bench-h", feature = "route-a-ref-p4")) {
            (slots + 3, bytes + 2 * 192 + 16)
        } else {
            (slots, bytes)
        }
    };
    assert_eq!(
        (crate::message::POOL_SLOTS, crate::message::POOL_BYTES),
        expected
    );
}
