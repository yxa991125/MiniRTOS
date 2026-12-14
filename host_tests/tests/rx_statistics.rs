#![allow(dead_code)]
#[path = "../../apps/app-protected-ref/src/app_protocol.rs"]
mod app_protocol;
#[path = "../../apps/app-protected-ref/src/app_state.rs"]
mod app_state;
#[path = "../../apps/app-protected-ref/src/rx_stats.rs"]
mod rx_stats;

use app_state::RxPrivate;
use rx_stats::*;

fn state() -> RxPrivate {
    RxPrivate {
        input: [0; app_state::RX_INPUT_BYTES],
        assembler: app_protocol::LineAssembler::new(),
        rx_gap_events: 99,
        line_drops: 3,
        command_drops: 2,
    }
}

#[test]
fn request_has_exact_version_opcode_and_reserved_bytes() {
    let request = Request.encode();
    assert_eq!(request, [1, 0, 0, 0]);
    assert_eq!(Request::decode(OPCODE, &request), Ok(Request));
    for opcode in [0, 2, u32::MAX] {
        assert_eq!(Request::decode(opcode, &request), Err(InvalidEncoding));
    }
    for offset in 0..REQUEST_BYTES {
        let mut bad = request;
        bad[offset] ^= 0x80;
        assert_eq!(Request::decode(OPCODE, &bad), Err(InvalidEncoding));
    }
    for len in 0..=REQUEST_LIMIT + 1 {
        if len != REQUEST_BYTES {
            assert_eq!(Request::decode(OPCODE, &vec![0; len]), Err(InvalidEncoding));
        }
    }
}

#[test]
fn snapshot_wire_is_little_endian_initialized_and_within_frozen_capacity() {
    let snapshot = Snapshot {
        line_drops: 0x1234_5678,
        command_drops: u32::MAX,
    };
    let response = Response::Snapshot(snapshot);
    let bytes = response.encode();
    assert_eq!(
        bytes,
        [
            1, 0, 0, 0, 0x78, 0x56, 0x34, 0x12, 255, 255, 255, 255, 0, 0, 0, 0
        ]
    );
    assert_eq!(Response::decode(&bytes), Ok(response));
    assert!(REQUEST_BYTES <= REQUEST_LIMIT && RESPONSE_BYTES <= RESPONSE_LIMIT);
}

#[test]
fn rejected_requests_have_canonical_reply_not_a_zero_healthy_snapshot() {
    let rx = state();
    for (opcode, bytes) in [
        (0, &[][..]),
        (OPCODE, &[2, 0, 0, 0][..]),
        (OPCODE, &[1, 0, 1, 0][..]),
    ] {
        let rejected = respond(&rx, opcode, bytes);
        assert_eq!(rejected, Response::Rejected);
        assert_eq!(Response::decode(&rejected.encode()), Ok(Response::Rejected));
    }
    assert_eq!(
        (rx.line_drops, rx.command_drops, rx.rx_gap_events),
        (3, 2, 99)
    );
}

#[test]
fn reply_decoder_rejects_truncation_trailing_bytes_unknown_status_and_dirty_reserved_fields() {
    let bytes = Response::Snapshot(Snapshot {
        line_drops: 1,
        command_drops: 2,
    })
    .encode();
    for len in 0..RESPONSE_BYTES {
        assert_eq!(Response::decode(&bytes[..len]), Err(InvalidEncoding));
    }
    let mut extra = bytes.to_vec();
    extra.push(0);
    assert_eq!(Response::decode(&extra), Err(InvalidEncoding));
    for offset in [0, 1, 2, 3, 12, 13, 14, 15] {
        let mut bad = bytes;
        bad[offset] = 0xff;
        assert_eq!(Response::decode(&bad), Err(InvalidEncoding));
    }
    for offset in 4..12 {
        let mut bad = Response::Rejected.encode();
        bad[offset] = 1;
        assert_eq!(Response::decode(&bad), Err(InvalidEncoding));
    }
}

#[test]
fn responses_are_owned_copies_and_do_not_reset_rx_business_state() {
    let mut rx = state();
    let before = respond(&rx, OPCODE, &Request.encode());
    rx.record_line_drop();
    rx.record_command_drop();
    assert_eq!(
        before,
        Response::Snapshot(Snapshot {
            line_drops: 3,
            command_drops: 2
        })
    );
    assert_eq!(
        respond(&rx, OPCODE, &Request.encode()),
        Response::Snapshot(Snapshot {
            line_drops: 4,
            command_drops: 3
        })
    );
    assert_eq!(rx.rx_gap_events, 99);
}

#[test]
fn private_drop_counters_saturate_without_wrapping() {
    let mut rx = state();
    rx.line_drops = u32::MAX - 1;
    rx.command_drops = u32::MAX;
    rx.record_line_drop();
    rx.record_line_drop();
    rx.record_command_drop();
    assert_eq!(
        respond(&rx, OPCODE, &Request.encode()),
        Response::Snapshot(Snapshot {
            line_drops: u32::MAX,
            command_drops: u32::MAX
        })
    );
}
