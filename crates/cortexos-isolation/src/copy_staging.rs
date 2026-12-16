//! The policy and the per-PID partitions are immutable after boot.
#![forbid(unsafe_code)]

#[cfg(target_arch = "arm")]
use cortexos_core::scheduler::MAX_TASKS;
#[cfg(not(target_arch = "arm"))]
use cortexos_types::config::NORMAL_MAX_TASKS as MAX_TASKS;
use cortexos_types::{
    message::ChannelSpec,
    service_policy::{MAX_SERVICE_OBJECTS, Operation, Policy},
    uart::UartSpec,
};

#[cfg(not(any(
    feature = "route-a-bench-l",
    feature = "route-a-bench-h",
    feature = "route-a-ref",
    feature = "route-a-ref-p4",
)))]
mod layout {
    use super::MAX_TASKS;

    pub(super) const TUNED: bool = false;

    #[repr(transparent)]
    pub struct CopyStaging([[u8; 512]; MAX_TASKS]);

    impl CopyStaging {
        pub const fn new() -> Self {
            Self([[0; 512]; MAX_TASKS])
        }

        pub const fn cap(pid: usize) -> usize {
            if pid < MAX_TASKS { 512 } else { 0 }
        }

        pub fn slice(&self, pid: usize, len: usize) -> Option<&[u8]> {
            self.0.get(pid)?.get(..len)
        }

        pub fn slice_mut(&mut self, pid: usize, len: usize) -> Option<&mut [u8]> {
            self.0.get_mut(pid)?.get_mut(..len)
        }
    }
}

#[cfg(any(
    feature = "route-a-bench-l",
    feature = "route-a-bench-h",
    feature = "route-a-ref",
    feature = "route-a-ref-p4",
))]
mod layout {
    use super::MAX_TASKS;
    use core::ops::Range;

    pub(super) const TUNED: bool = true;

    const CAPS: [usize; MAX_TASKS] = if cfg!(feature = "route-a-ref-p4") {
        [0, 512, 192, 512, 16, 16, 0, 0]
    } else if cfg!(feature = "route-a-ref") {
        [0, 512, 192, 512, 16, 0, 0, 0]
    } else {
        [0, 512, 512, 0, 0, 0, 0, 0]
    };
    const OFFSETS: [usize; MAX_TASKS + 1] = {
        let mut offsets = [0; MAX_TASKS + 1];
        let mut pid = 0;
        while pid < MAX_TASKS {
            offsets[pid + 1] = offsets[pid] + CAPS[pid];
            pid += 1;
        }
        offsets
    };
    const TOTAL: usize = OFFSETS[MAX_TASKS];

    #[repr(transparent)]
    pub struct CopyStaging([u8; TOTAL]);

    impl CopyStaging {
        pub const fn new() -> Self {
            Self([0; TOTAL])
        }

        pub const fn cap(pid: usize) -> usize {
            if pid < MAX_TASKS { CAPS[pid] } else { 0 }
        }

        fn range(pid: usize, len: usize) -> Option<Range<usize>> {
            if pid >= MAX_TASKS || len > CAPS[pid] {
                return None;
            }
            let start = OFFSETS[pid];
            Some(start..start + len)
        }

        pub fn slice(&self, pid: usize, len: usize) -> Option<&[u8]> {
            self.0.get(Self::range(pid, len)?)
        }

        pub fn slice_mut(&mut self, pid: usize, len: usize) -> Option<&mut [u8]> {
            self.0.get_mut(Self::range(pid, len)?)
        }
    }
}

pub use layout::CopyStaging;

impl CopyStaging {
    /// Only pending records created after a successful slice_mut can own bytes.
    pub fn clear(&mut self, pid: usize, len: usize) {
        self.slice_mut(pid, len)
            .expect("validated pending copy")
            .fill(0);
    }

    pub fn fits(
        policy: &Policy<MAX_SERVICE_OBJECTS, MAX_TASKS>,
        channels: &[ChannelSpec],
        uarts: &[UartSpec],
    ) -> bool {
        // The uniform layout already covers every valid resource.
        if !layout::TUNED {
            return true;
        }
        // LogSubmit is poll-only: it drops on full and never stages a send.
        use Operation::{QueueSend, RpcReply, RpcSubmit, UartWrite};
        (0..MAX_TASKS).all(|pid| {
            let cap = Self::cap(pid);
            channels.iter().all(|c| {
                c.max_payload <= cap
                    || ![QueueSend, RpcSubmit, RpcReply]
                        .iter()
                        .any(|&op| policy.granted_at(pid, c.slot, op))
            }) && uarts
                .iter()
                .all(|u| u.port.write_limit() <= cap || !policy.granted_at(pid, u.slot, UartWrite))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cortexos_types::{service_policy::PolicyBuilder, uart::Port};

    #[test]
    fn partitions_are_exact_disjoint_and_clearable() {
        let (expected, total) = if cfg!(feature = "route-a-ref-p4") {
            ([0, 512, 192, 512, 16, 16, 0, 0], 1_248)
        } else if cfg!(feature = "route-a-ref") {
            ([0, 512, 192, 512, 16, 0, 0, 0], 1_232)
        } else if cfg!(any(
            feature = "route-a-bench-l",
            feature = "route-a-bench-h"
        )) {
            ([0, 512, 512, 0, 0, 0, 0, 0], 1_024)
        } else {
            ([512; MAX_TASKS], 512 * MAX_TASKS)
        };
        assert_eq!(size_of::<CopyStaging>(), total);
        let mut copies = CopyStaging::new();
        let mut offset = 0;
        for (pid, &cap) in expected.iter().enumerate() {
            assert_eq!(CopyStaging::cap(pid), cap);
            let bytes = copies.slice(pid, cap).unwrap();
            assert_eq!(bytes.len(), cap);
            assert_eq!(
                bytes.as_ptr() as usize,
                &copies as *const _ as usize + offset
            );
            assert!(bytes.iter().all(|&b| b == 0));
            copies.slice_mut(pid, cap).unwrap().fill(pid as u8 + 1);
            offset += cap;
            for len in [cap + 1, usize::MAX] {
                assert!(copies.slice(pid, len).is_none());
                assert!(copies.slice_mut(pid, len).is_none());
            }
        }
        assert_eq!(offset, size_of::<CopyStaging>());
        for (pid, &cap) in expected.iter().enumerate() {
            assert!(
                copies
                    .slice(pid, cap)
                    .unwrap()
                    .iter()
                    .all(|&b| b == pid as u8 + 1)
            );
            copies.clear(pid, cap);
            assert!(copies.slice(pid, cap).unwrap().iter().all(|&b| b == 0));
        }
        for pid in [MAX_TASKS, usize::MAX] {
            assert_eq!(CopyStaging::cap(pid), 0);
            assert!(copies.slice(pid, 0).is_none());
            assert!(copies.slice_mut(pid, 0).is_none());
        }
    }

    #[test]
    fn preflight_checks_only_outbound_grants_on_their_own_slots() {
        use Operation::*;
        let channels = [
            ChannelSpec {
                slot: 1,
                depth: 1,
                max_payload: 16,
            },
            ChannelSpec {
                slot: 2,
                depth: 1,
                max_payload: 192,
            },
        ];
        let uart = [UartSpec {
            slot: 3,
            port: Port::App,
        }];
        for (op, slot, required) in [
            (QueueSend, 2, 192),
            (RpcSubmit, 1, 16),
            (RpcReply, 2, 192),
            (QueueReceive, 2, 0),
            (UartWrite, 3, 512),
            (UartRead, 3, 0),
        ] {
            for pid in 0..MAX_TASKS {
                let mut b = PolicyBuilder::new();
                let handle = b.define(slot, op.kind()).unwrap();
                b.grant(pid, handle, op).unwrap();
                let policy = b.finish();
                assert_eq!(
                    CopyStaging::fits(&policy, &channels, &uart),
                    CopyStaging::cap(pid) >= required,
                    "{op:?} pid={pid}",
                );
            }
        }
    }
}
