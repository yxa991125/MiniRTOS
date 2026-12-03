#![forbid(unsafe_code)]

pub const NAMES: [&str; 8] = [
    "last-image-overlap", "last-image-priority", "changed-identities",
    "last-channel", "last-rpc", "missing-uart", "health-members", "missing-watchdog",
];

pub fn name(index: usize) -> Option<&'static str> {
    NAMES.get(index).copied()
}
