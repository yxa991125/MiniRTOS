#![allow(dead_code)]
#[path = "../../src/task/domain.rs"]
mod domain;
#[path = "../../src/task/service_policy.rs"]
mod service_policy;
#[path = "../../src/task/syscall_abi.rs"]
mod syscall_abi;
#[path = "../../src/task/user_buffer.rs"]
mod user_buffer;
#[path = "../../src/task/wait.rs"]
mod wait;

use domain::{F411_DOMAINS, Region};
use syscall_abi::{Error, ErrorCode as Code, Operation as Op, Reply, Request};
use user_buffer::{Access, validate};
use wait::Wait;

#[test]
fn rpc_submit_zero_wrapper_and_raw_zero_mode_preserve_nonblocking_contract(){
    let poll=syscall_abi::encode_send(0x2001_0010,3,0x80,Wait::Poll).unwrap();
    let zero=syscall_abi::encode_send(0x2001_0010,3,0x80,Wait::For(0)).unwrap();assert_eq!(zero,poll);
    let mut raw_zero=zero;raw_zero[12..16].copy_from_slice(&1u32.to_le_bytes());
    let expected=Request::RpcSubmit{address:0x2001_0010,len:3,opcode:0x80,wait:Wait::Poll};
    assert_eq!(Request::decode(Op::RpcSubmit,&poll),Ok(expected));assert_eq!(Request::decode(Op::RpcSubmit,&raw_zero),Ok(expected));
}

#[test]
fn rpc_accept_zero_wrapper_is_poll_but_raw_zero_mode_also_decodes_to_poll() {
    let poll=syscall_abi::encode_receive(0x2001_0010,204,Wait::Poll).unwrap();
    let zero=syscall_abi::encode_receive(0x2001_0010,204,Wait::For(0)).unwrap();
    assert_eq!(zero,poll);
    let mut raw_zero=zero;raw_zero[8..12].copy_from_slice(&1u32.to_le_bytes());
    let expected=Request::RpcAccept{address:0x2001_0010,capacity:204,wait:Wait::Poll};
    assert_eq!(Request::decode(Op::RpcAccept,&poll),Ok(expected));
    assert_eq!(Request::decode(Op::RpcAccept,&raw_zero),Ok(expected));
}

const FLASH: Region = Region {
    start: 0x0800_0000,
    size: 512 * 1024,
};
const LIVE: Region = Region {
    start: 0x2001_7F00,
    size: 104,
};

#[test]
fn stack_sampling_reuses_diagnostic_authority_and_fixed_pid_output_words() {
    assert_eq!(
        Op::StackSample.permission(),
        Some(service_policy::Operation::TaskDiagnostics)
    );
    assert_eq!(
        syscall_abi::operation(Op::StackSample.selector()),
        Ok(Op::StackSample)
    );
    let mut bytes = [0; 8];
    bytes[..4].copy_from_slice(&2u32.to_le_bytes());
    bytes[4..].copy_from_slice(&0x20018020u32.to_le_bytes());
    assert_eq!(
        Request::decode(Op::StackSample, &bytes),
        Ok(Request::StackSample {
            pid: 2,
            address: 0x20018020
        })
    );
    assert!(Request::decode(Op::StackSample, &bytes[..7]).is_err());
}

#[test]
fn health_and_control_wire_rejects_forged_identity_and_lossy_numeric_arguments() {
    use service_policy::Operation as Grant;
    for (op, grant) in [
        (Op::HeartbeatOwn, Grant::HeartbeatOwn),
        (Op::WatchdogFeed, Grant::WatchdogFeed),
        (Op::HealthRead, Grant::HealthRead),
        (Op::TaskDiagnostics, Grant::TaskDiagnostics),
        (Op::LedSet, Grant::LedSet),
        (Op::PwmSet, Grant::PwmSet),
    ] {
        assert_eq!(syscall_abi::operation(op.selector()), Ok(op));
        assert_eq!(op.permission(), Some(grant));
    }
    assert_eq!(
        Request::decode(Op::HeartbeatOwn, &[]),
        Ok(Request::HeartbeatOwn)
    );
    assert_eq!(
        Request::decode(Op::WatchdogFeed, &[]),
        Ok(Request::WatchdogFeed)
    );
    assert!(Request::decode(Op::HeartbeatOwn, &1u32.to_le_bytes()).is_err());
    for value in [0u32, 1, 2] {
        assert_eq!(
            Request::decode(Op::LedSet, &value.to_le_bytes()),
            Ok(Request::LedSet(value))
        );
    }
    for value in [0u32, 100] {
        assert_eq!(
            Request::decode(Op::PwmSet, &value.to_le_bytes()),
            Ok(Request::PwmSet(value))
        );
    }
    for value in [101u32, 256, u32::MAX] {
        assert_eq!(
            Request::decode(Op::PwmSet, &value.to_le_bytes()),
            Err(Error::new(Code::InvalidArgument))
        );
    }
    assert_eq!(
        Request::decode(Op::LedSet, &3u32.to_le_bytes()),
        Err(Error::new(Code::InvalidArgument))
    );
    let bytes = [1u32.to_le_bytes(), 0x20018020u32.to_le_bytes()].concat();
    assert_eq!(
        Request::decode(Op::HealthRead, &bytes),
        Ok(Request::HealthRead {
            kind: 1,
            address: 0x20018020
        })
    );
    assert_eq!(
        Request::decode(Op::TaskDiagnostics, &bytes),
        Ok(Request::TaskDiagnostics {
            pid: 1,
            address: 0x20018020
        })
    );
}

#[test]
fn output_operations_have_distinct_log_rights_and_raw_queue_receive_keeps_existing_right() {
    use service_policy::Operation as Grant;
    let span = syscall_abi::encode_receive(0x20018020, 512, Wait::For(7)).unwrap();
    assert_eq!(
        Request::decode(Op::LogSubmit, &span[..8]),
        Ok(Request::LogSubmit {
            address: 0x20018020,
            len: 512
        })
    );
    assert_eq!(
        Request::decode(Op::LogInspect, &span[..8]),
        Ok(Request::LogInspect {
            address: 0x20018020,
            capacity: 512
        })
    );
    assert_eq!(
        Request::decode(Op::LogDrain, &span),
        Ok(Request::LogDrain {
            address: 0x20018020,
            capacity: 512,
            wait: Wait::For(7)
        })
    );
    assert_eq!(
        Request::decode(Op::QueueReceiveBytes, &span),
        Ok(Request::QueueReceiveBytes {
            address: 0x20018020,
            capacity: 512,
            wait: Wait::For(7)
        })
    );
    for (op, grant) in [
        (Op::LogSubmit, Grant::LogSubmit),
        (Op::LogDrain, Grant::LogDrain),
        (Op::LogInspect, Grant::LogInspect),
        (Op::QueueReceiveBytes, Grant::QueueReceive),
    ] {
        assert_eq!(syscall_abi::operation(op.selector()), Ok(op));
        assert_eq!(op.permission(), Some(grant));
        assert_eq!(
            Request::decode(op, &[0; 1]),
            Err(Error::detail(
                Code::InvalidArgument,
                op.request_bytes() as u32
            ))
        );
    }
    let mut bad = span;
    bad[8..12].copy_from_slice(&3u32.to_le_bytes());
    for op in [Op::LogDrain, Op::QueueReceiveBytes] {
        assert_eq!(
            Request::decode(op, &bad),
            Err(Error::new(Code::InvalidArgument))
        );
    }
}

#[test]
fn uart_wire_operations_use_explicit_spans_waits_and_direction_permissions() {
    use service_policy::Operation as Grant;
    let span = syscall_abi::encode_receive(0x20018020, 64, Wait::For(5)).unwrap();
    assert_eq!(
        Request::decode(Op::UartRead, &span),
        Ok(Request::UartRead {
            address: 0x20018020,
            capacity: 64,
            wait: Wait::For(5)
        })
    );
    assert_eq!(
        Request::decode(Op::UartWrite, &span),
        Ok(Request::UartWrite {
            address: 0x20018020,
            len: 64,
            wait: Wait::For(5)
        })
    );
    assert_eq!(
        Request::decode(
            Op::UartWaitRx,
            &syscall_abi::encode_wait(Wait::Forever).unwrap()
        ),
        Ok(Request::UartWaitRx(Wait::Forever))
    );
    let mut tx = [0; 12];
    tx[..4].copy_from_slice(&512u32.to_le_bytes());
    tx[4..].copy_from_slice(&syscall_abi::encode_wait(Wait::For(5)).unwrap());
    assert_eq!(
        Request::decode(Op::UartWaitTx, &tx),
        Ok(Request::UartWaitTx {
            space: 512,
            wait: Wait::For(5)
        })
    );
    assert_eq!(
        Request::decode(Op::UartStats, &span[..8]),
        Ok(Request::UartStats {
            address: 0x20018020,
            capacity: 64
        })
    );
    assert_eq!(
        Request::decode(Op::UartDrain, &64u32.to_le_bytes()),
        Ok(Request::UartDrain(64))
    );
    for (op, grant) in [
        (Op::UartRead, Grant::UartRead),
        (Op::UartWrite, Grant::UartWrite),
        (Op::UartWaitRx, Grant::UartWaitRx),
        (Op::UartWaitTx, Grant::UartWaitTx),
        (Op::UartStats, Grant::UartStats),
        (Op::UartDrain, Grant::UartDrain),
    ] {
        assert_eq!(op.permission(), Some(grant));
    }
}

#[test]
fn uart_malformed_wait_fields_are_not_reinterpreted_as_forever() {
    let mut span = syscall_abi::encode_receive(0x20018020, 1, Wait::For(1)).unwrap();
    span[12..].copy_from_slice(&u32::MAX.to_le_bytes());
    for op in [Op::UartRead, Op::UartWrite] {
        assert_eq!(
            Request::decode(op, &span),
            Err(Error::new(Code::InvalidArgument))
        );
    }
    let mut wait = [0; 12];
    wait[..4].copy_from_slice(&1u32.to_le_bytes());
    wait[4..8].copy_from_slice(&2u32.to_le_bytes());
    wait[8..12].copy_from_slice(&1u32.to_le_bytes());
    assert_eq!(
        Request::decode(Op::UartWaitTx, &wait),
        Err(Error::new(Code::InvalidArgument))
    );
}

#[test]
fn output_must_not_overlap_the_future_pendsv_software_context() {
    for offset in [4, 40, 104] {
        assert_eq!(
            validate(
                F411_DOMAINS[0],
                FLASH,
                LIVE,
                LIVE.start - offset,
                4,
                Access::Write,
                1
            ),
            Err(Error::new(Code::BadAddress))
        );
    }
    assert!(
        validate(
            F411_DOMAINS[0],
            FLASH,
            LIVE,
            LIVE.start - 108,
            4,
            Access::Write,
            1
        )
        .is_ok()
    );
}

#[test]
fn rpc_requests_use_explicit_id_address_length_and_wait_words() {
    let reply = syscall_abi::encode_rpc_reply(0x12345678, 0x20010001, 192).unwrap();
    assert_eq!(&reply[..4], &[0x78, 0x56, 0x34, 0x12]);
    assert_eq!(
        Request::decode(Op::RpcReply, &reply),
        Ok(Request::RpcReply {
            id: 0x12345678,
            address: 0x20010001,
            len: 192
        })
    );
    let wait = syscall_abi::encode_rpc_wait(9, 0x20010001, 200, Wait::For(7)).unwrap();
    assert_eq!(
        Request::decode(Op::RpcWait, &wait),
        Ok(Request::RpcWait {
            id: 9,
            address: 0x20010001,
            capacity: 200,
            wait: Wait::For(7)
        })
    );
    let submit = syscall_abi::encode_send(0x20010001, 192, 55, Wait::Forever).unwrap();
    assert_eq!(
        Request::decode(Op::RpcSubmit, &submit),
        Ok(Request::RpcSubmit {
            address: 0x20010001,
            len: 192,
            opcode: 55,
            wait: Wait::Forever
        })
    );
    let accept = syscall_abi::encode_receive(0x20010001, 204, Wait::Poll).unwrap();
    assert_eq!(
        Request::decode(Op::RpcAccept, &accept),
        Ok(Request::RpcAccept {
            address: 0x20010001,
            capacity: 204,
            wait: Wait::Poll
        })
    );
}

#[test]
fn rpc_reply_direct_encoding_preserves_all_words_without_a_wait_field() {
    for id in [0, 1, 0x1234_5678, u32::MAX] {
        for address in [0, 1, 0x2001_0001, u32::MAX] {
            for len in [0, 1, 192, u32::MAX] {
                let reply = syscall_abi::encode_rpc_reply(id, address as usize, len as usize).unwrap();
                let send = syscall_abi::encode_send(address as usize, len as usize, 0, Wait::Poll).unwrap();
                assert_eq!(&reply[..4], &id.to_le_bytes());
                assert_eq!(&reply[4..], &send[..8]);
                assert_eq!(Request::decode(Op::RpcReply, &reply), Ok(Request::RpcReply {
                    id, address: address as usize, len: len as usize,
                }));
            }
        }
    }
}

#[test]
#[cfg(target_pointer_width = "64")]
fn rpc_reply_direct_encoding_rejects_truncation_with_address_error_precedence() {
    let overflow = u32::MAX as usize + 1;
    assert_eq!(syscall_abi::encode_rpc_reply(1, overflow, 0), Err(Error::new(Code::BadAddress)));
    assert_eq!(syscall_abi::encode_rpc_reply(1, 0, overflow), Err(Error::new(Code::InvalidArgument)));
    assert_eq!(syscall_abi::encode_rpc_reply(1, overflow, overflow), Err(Error::new(Code::BadAddress)));
}

#[test]
fn rpc_wait_rejects_malformed_modes_and_host_pointer_truncation() {
    let mut bytes = syscall_abi::encode_rpc_wait(1, 0, 200, Wait::Poll).unwrap();
    bytes[12..16].copy_from_slice(&3u32.to_le_bytes());
    assert_eq!(
        Request::decode(Op::RpcWait, &bytes),
        Err(Error::new(Code::InvalidArgument))
    );
    #[cfg(target_pointer_width = "64")]
    {
        assert_eq!(
            syscall_abi::encode_rpc_reply(1, u32::MAX as usize + 1, 0),
            Err(Error::new(Code::BadAddress))
        );
        assert_eq!(
            syscall_abi::encode_rpc_wait(1, 0, u32::MAX as usize + 1, Wait::Poll),
            Err(Error::new(Code::InvalidArgument))
        );
    }
}

#[test]
fn queue_requests_round_trip_explicit_little_endian_fields() {
    for wait in [Wait::Poll, Wait::For(0), Wait::For(17), Wait::Forever] {
        let canonical = if wait == Wait::For(0) {
            Wait::Poll
        } else {
            wait
        };
        let send = syscall_abi::encode_send(0x2001_0023, 192, 0xFEDC_BA98, wait).unwrap();
        assert_eq!(
            &send[..12],
            &[0x23, 0, 1, 0x20, 192, 0, 0, 0, 0x98, 0xBA, 0xDC, 0xFE]
        );
        assert_eq!(
            Request::decode(Op::QueueSend, &send),
            Ok(Request::QueueSend {
                address: 0x2001_0023,
                len: 192,
                tag: 0xFEDC_BA98,
                wait: canonical,
            })
        );
        let receive = syscall_abi::encode_receive(0x2001_4001, 200, wait).unwrap();
        assert_eq!(
            Request::decode(Op::QueueReceive, &receive),
            Ok(Request::QueueReceive {
                address: 0x2001_4001,
                capacity: 200,
                wait: canonical,
            })
        );
    }
    assert_eq!(
        Request::decode(Op::QueueInspect, &[]),
        Ok(Request::QueueInspect)
    );
}

#[test]
fn queue_requests_reject_invalid_wait_encodings_before_service_mutation() {
    for (mode, ticks) in [
        (0u32, 1u32),
        (2, 1),
        (3, 0),
        (1, 0x8000_0000),
        (u32::MAX, 0),
    ] {
        let mut send = syscall_abi::encode_send(0x2001_0020, 192, 0, Wait::Poll).unwrap();
        send[12..16].copy_from_slice(&mode.to_le_bytes());
        send[16..].copy_from_slice(&ticks.to_le_bytes());
        assert_eq!(
            Request::decode(Op::QueueSend, &send),
            Err(Error::new(Code::InvalidArgument))
        );
        let mut receive = syscall_abi::encode_receive(0x2001_0020, 200, Wait::Poll).unwrap();
        receive[8..12].copy_from_slice(&mode.to_le_bytes());
        receive[12..].copy_from_slice(&ticks.to_le_bytes());
        assert_eq!(
            Request::decode(Op::QueueReceive, &receive),
            Err(Error::new(Code::InvalidArgument))
        );
    }
    for wait in [Wait::For(0x8000_0000), Wait::For(u32::MAX)] {
        assert_eq!(
            syscall_abi::encode_send(0, 0, 0, wait),
            Err(Error::new(Code::InvalidArgument))
        );
        assert_eq!(
            syscall_abi::encode_receive(0, 8, wait),
            Err(Error::new(Code::InvalidArgument))
        );
    }
}

#[test]
#[cfg(target_pointer_width = "64")]
fn queue_encoding_never_truncates_host_addresses_or_lengths_to_arm_words() {
    let overflow = u32::MAX as usize + 1;
    assert_eq!(
        syscall_abi::encode_send(overflow, 0, 0, Wait::Poll),
        Err(Error::new(Code::BadAddress))
    );
    assert_eq!(
        syscall_abi::encode_receive(overflow, 8, Wait::Poll),
        Err(Error::new(Code::BadAddress))
    );
    assert_eq!(
        syscall_abi::encode_send(0, overflow, 0, Wait::Poll),
        Err(Error::new(Code::InvalidArgument))
    );
    assert_eq!(
        syscall_abi::encode_receive(0, overflow, Wait::Poll),
        Err(Error::new(Code::InvalidArgument))
    );
}

#[test]
fn all_scalar_values_are_distinct_from_status_including_old_sentinels() {
    for value in [
        0,
        1,
        0x8000_0000,
        u32::MAX - 3,
        u32::MAX - 2,
        u32::MAX - 1,
        u32::MAX,
    ] {
        assert_eq!(Reply::success(value).decode(), Ok(value));
        assert_eq!(
            Reply::error(Error::detail(Code::Denied, value)).decode(),
            Err(Error::detail(Code::Denied, value))
        );
    }
}

#[test]
fn wire_error_tags_are_checked_instead_of_transmuted() {
    for raw in 1..=21 {
        let code = Code::from_raw(raw).unwrap();
        assert_eq!(code as u32, raw);
        assert_eq!(
            Reply {
                status: raw,
                value: 77
            }
            .decode(),
            Err(Error::detail(code, 77))
        );
    }
    for raw in [0, 22, 255, u32::MAX] {
        assert_eq!(Code::from_raw(raw), None);
    }
    assert_eq!(
        Reply {
            status: 99,
            value: u32::MAX
        }
        .decode(),
        Err(Error::detail(Code::Protocol, 99))
    );
}

#[test]
fn selectors_and_versions_are_explicit_not_reserved_raw_operations() {
    for op in [
        Op::ClockNow,
        Op::ClockSleep,
        Op::ClockYield,
        Op::SignalWait,
        Op::SignalGive,
        Op::QueueSend,
        Op::QueueReceive,
        Op::QueueInspect,
        Op::RpcSubmit,
        Op::RpcAccept,
        Op::RpcReply,
        Op::RpcWait,
        Op::UartRead,
        Op::UartWrite,
        Op::UartWaitRx,
        Op::UartWaitTx,
        Op::UartStats,
        Op::UartDrain,
        Op::ProbeScalar,
    ] {
        assert_eq!(syscall_abi::operation(op.selector()), Ok(op));
    }
    assert_eq!(Op::ClockNow.selector(), 0x4358_0101);
    assert_eq!(
        syscall_abi::operation(0x4358_0201),
        Err(Error::detail(Code::UnsupportedVersion, 2))
    );
    assert_eq!(
        syscall_abi::operation(0x4358_0100),
        Err(Error::new(Code::UnsupportedOperation))
    );
    assert_eq!(
        syscall_abi::operation(0x4358_01EF),
        Err(Error::new(Code::UnsupportedOperation))
    );
    assert!(!syscall_abi::is_versioned(1));
    assert!(!syscall_abi::is_versioned(0xC001_0101));
}

#[test]
fn each_native_operation_maps_to_its_own_policy_bit() {
    use service_policy::{ObjectKind, Operation as Permission, PolicyBuilder};
    let mut builder = PolicyBuilder::<2, 1>::new();
    let clock = builder.define(0, ObjectKind::Clock).unwrap();
    let signal = builder.define(1, ObjectKind::Signal).unwrap();
    builder.grant(0, clock, Permission::ClockNow).unwrap();
    builder.grant(0, signal, Permission::SignalWait).unwrap();
    let policy = builder.finish();
    assert_eq!(
        policy.authorize(0, clock, Op::ClockNow.permission().unwrap()),
        Ok(0)
    );
    assert!(
        policy
            .authorize(0, clock, Op::ClockSleep.permission().unwrap())
            .is_err()
    );
    assert!(
        policy
            .authorize(0, clock, Op::ClockYield.permission().unwrap())
            .is_err()
    );
    assert_eq!(
        policy.authorize(0, signal, Op::SignalWait.permission().unwrap()),
        Ok(1)
    );
    assert!(
        policy
            .authorize(0, signal, Op::SignalGive.permission().unwrap())
            .is_err()
    );
    assert_eq!(Op::ProbeScalar.permission(), None);
}

#[test]
fn request_lengths_and_little_endian_fields_are_canonical() {
    assert_eq!(Request::decode(Op::ClockNow, &[]), Ok(Request::ClockNow));
    assert_eq!(
        Request::decode(Op::ClockYield, &[]),
        Ok(Request::ClockYield)
    );
    assert_eq!(
        Request::decode(Op::SignalGive, &[]),
        Ok(Request::SignalGive)
    );
    assert_eq!(
        Request::decode(Op::ClockSleep, &[0x78, 0x56, 0x34, 0x12]),
        Ok(Request::ClockSleep(0x1234_5678))
    );
    assert_eq!(
        Request::decode(Op::ProbeScalar, &u32::MAX.to_le_bytes()),
        Ok(Request::ProbeScalar(u32::MAX))
    );
    for op in [
        Op::ClockNow,
        Op::ClockSleep,
        Op::ClockYield,
        Op::SignalWait,
        Op::SignalGive,
        Op::QueueSend,
        Op::QueueReceive,
        Op::QueueInspect,
        Op::RpcSubmit,
        Op::RpcAccept,
        Op::RpcReply,
        Op::RpcWait,
        Op::UartRead,
        Op::UartWrite,
        Op::UartWaitRx,
        Op::UartWaitTx,
        Op::UartStats,
        Op::UartDrain,
        Op::ProbeScalar,
    ] {
        assert!(op.request_bytes() <= syscall_abi::MAX_REQUEST_BYTES);
        for len in 0..=21 {
            if len != op.request_bytes() {
                assert_eq!(
                    Request::decode(op, &[0; 21][..len]),
                    Err(Error::detail(
                        Code::InvalidArgument,
                        op.request_bytes() as u32
                    ))
                );
            }
        }
    }
}

#[test]
fn explicit_wait_modes_round_trip_without_a_forever_duration_collision() {
    for wait in [
        Wait::Poll,
        Wait::For(1),
        Wait::For(i32::MAX as u32),
        Wait::Forever,
    ] {
        assert_eq!(
            Request::decode(Op::SignalWait, &syscall_abi::encode_wait(wait).unwrap()),
            Ok(Request::SignalWait(wait))
        );
    }
    assert_eq!(
        syscall_abi::encode_wait(Wait::For(0)),
        syscall_abi::encode_wait(Wait::Poll)
    );
    assert_eq!(
        syscall_abi::encode_wait(Wait::For(u32::MAX)),
        Err(Error::new(Code::InvalidArgument))
    );
    assert_eq!(
        syscall_abi::encode_wait(Wait::Forever).unwrap(),
        [2, 0, 0, 0, 0, 0, 0, 0]
    );
}

#[test]
fn unknown_wait_modes_and_reserved_duration_fields_are_rejected() {
    for (mode, ticks) in [
        (0u32, 1u32),
        (2, 1),
        (1, 0x8000_0000),
        (1, u32::MAX),
        (3, 0),
        (u32::MAX, 0),
    ] {
        let mut bytes = [0; 8];
        bytes[..4].copy_from_slice(&mode.to_le_bytes());
        bytes[4..].copy_from_slice(&ticks.to_le_bytes());
        assert_eq!(
            Request::decode(Op::SignalWait, &bytes),
            Err(Error::new(Code::InvalidArgument))
        );
    }
}

#[test]
fn flash_input_and_owned_output_directions_are_not_interchangeable() {
    let domain = F411_DOMAINS[0];
    assert_eq!(
        validate(domain, FLASH, LIVE, FLASH.start, 4, Access::Read, 1),
        Ok(())
    );
    assert_eq!(
        validate(domain, FLASH, LIVE, FLASH.start, 4, Access::Write, 1),
        Err(Error::new(Code::BadAddress))
    );
    for access in [Access::Read, Access::Write] {
        assert_eq!(
            validate(domain, FLASH, LIVE, domain.arena.start, 192, access, 1),
            Ok(())
        );
    }
}

#[test]
fn full_buffer_checks_reject_end_crossings_and_integer_wrap() {
    let domain = F411_DOMAINS[0];
    let lower_frame = Region {
        start: LIVE.start - 256,
        ..LIVE
    };
    for (address, len) in [
        (domain.arena.end().unwrap() - 1, 2),
        (FLASH.end().unwrap() - 1, 2),
        (usize::MAX - 1, 4),
        (domain.arena.start, usize::MAX),
    ] {
        assert_eq!(
            validate(domain, FLASH, LIVE, address, len, Access::Read, 1),
            Err(Error::new(Code::BadAddress))
        );
    }
    assert_eq!(
        validate(
            domain,
            FLASH,
            lower_frame,
            domain.arena.end().unwrap() - 192,
            192,
            Access::Write,
            1
        ),
        Ok(())
    );
    assert_eq!(
        validate(
            domain,
            FLASH,
            lower_frame,
            domain.arena.end().unwrap() - 191,
            192,
            Access::Write,
            1
        ),
        Err(Error::new(Code::BadAddress))
    );
}

#[test]
fn guard_other_domains_kernel_and_mmio_are_rejected() {
    for address in [
        F411_DOMAINS[0].guard().start,
        F411_DOMAINS[1].arena.start,
        0x2000_0000,
        0x4000_0000,
    ] {
        for access in [Access::Read, Access::Write] {
            assert_eq!(
                validate(F411_DOMAINS[0], FLASH, LIVE, address, 4, access, 1),
                Err(Error::new(Code::BadAddress))
            );
        }
    }
}

#[test]
fn active_basic_extended_and_alignment_padding_ranges_are_protected() {
    let domain = F411_DOMAINS[0];
    for bytes in [32usize, 36, 104, 108] {
        let live = Region {
            start: LIVE.start,
            size: bytes,
        };
        for address in [live.start, live.end().unwrap() - 1] {
            for access in [Access::Read, Access::Write] {
                assert_eq!(
                    validate(domain, FLASH, live, address, 1, access, 1),
                    Err(Error::new(Code::BadAddress))
                );
            }
        }
        assert_eq!(
            validate(
                domain,
                FLASH,
                live,
                live.end().unwrap(),
                1,
                Access::Write,
                1
            ),
            Ok(())
        );
    }
}

#[test]
fn probe_scalar_r13_tail_is_a_complete_in_arena_live_request_span() {
    let domain=F411_DOMAINS[0];
    for bytes in [32usize,36,104,108] {
        let live=Region{start:LIVE.start,size:bytes};
        let r13=live.end().unwrap();let target=r13-8;
        assert!(domain.writable(target,4) && live.contains(target,4));
        assert_eq!(validate(domain,FLASH,live,target,4,Access::Read,1),Err(Error::new(Code::BadAddress)));
    }
    assert!(!domain.writable(0u32.wrapping_sub(8) as usize,4));
}

#[test]
fn uart_r13_target_is_inside_actual_basic_save_prefix_not_only_reserved_maximum() {
    let domain=F411_DOMAINS[1];let frame=domain.stack.start+256;
    let live=Region{start:frame,size:32};let r13=frame+32;
    let actual=Region{start:frame-40,size:40};
    let target=Region{start:r13-40,size:1};
    assert!(domain.writable(target.start,1) && actual.contains(target.start,1));
    assert!(!live.overlaps(target) && target.end().unwrap()<=frame);
    assert_eq!(validate(domain,FLASH,live,target.start,1,Access::Write,1),Err(Error::new(Code::BadAddress)));
    assert_eq!(validate(domain,FLASH,live,target.start,1,Access::Read,1),Ok(()));
    assert!(!actual.contains(r13-112,1));
}

#[test]
fn alignment_zero_length_and_invalid_domain_rules_are_explicit() {
    let domain = F411_DOMAINS[0];
    assert_eq!(
        validate(
            domain,
            FLASH,
            LIVE,
            domain.arena.start + 1,
            4,
            Access::Read,
            1
        ),
        Ok(())
    );
    for alignment in [0, 3, 4] {
        assert_eq!(
            validate(
                domain,
                FLASH,
                LIVE,
                domain.arena.start + 1,
                4,
                Access::Read,
                alignment
            ),
            Err(Error::new(Code::BadAddress))
        );
    }
    assert_eq!(validate(domain, FLASH, LIVE, 0, 0, Access::Read, 1), Ok(()));
    assert_eq!(
        validate(domain, FLASH, LIVE, 0, 4, Access::Read, 1),
        Err(Error::new(Code::BadAddress))
    );
    let mut invalid = domain;
    invalid.arena.start += 1;
    assert_eq!(
        validate(invalid, FLASH, LIVE, 0, 0, Access::Read, 1),
        Err(Error::new(Code::BadAddress))
    );
}
