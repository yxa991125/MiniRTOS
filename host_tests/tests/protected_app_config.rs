#![allow(dead_code)]
#[path = "../../src/task/domain.rs"]
mod domain;
#[path = "../../src/task/health.rs"]
mod health;
#[path = "../../src/task/message.rs"]
mod message;
#[path = "../../src/task/rpc.rs"]
mod rpc;
#[path = "../../src/task/service_policy.rs"]
mod service_policy;
#[path = "../../src/task/syscall_abi.rs"]
mod syscall_abi;
#[path = "../../src/task/uart.rs"]
mod uart;
#[path = "../../src/task/wait.rs"]
mod wait;
mod kernel {
    pub const MAX_TASKS: usize = 8;
    pub use crate::health::HealthSpec;
    pub use crate::message::ChannelSpec;
    pub use crate::rpc::RpcSpec;
    pub use crate::service_policy::{
        Handle, MAX_SERVICE_OBJECTS, ObjectKind as ServiceObjectKind,
        Operation as ServiceOperation, PolicyBuilder as ServicePolicyBuilder,
        PolicyError as ServicePolicyError,
    };
    pub use crate::uart::{Port as UartPort, UartSpec};
    pub type ServicePolicy = crate::service_policy::Policy<16, 8>;
}
#[path = "../../src/protected_app_config.rs"]
mod protected_app_config;
use protected_app_config::*;
use service_policy::{Handle, ObjectKind as Kind, Operation as Op, PolicyError};
#[path = "../../tests/qemu_mpu/src/normal_abi_cases.rs"]
mod normal_abi_cases;
#[path = "../../tests/qemu_mpu/src/normal_snapshot_cases.rs"]
mod normal_snapshot_cases;
#[path = "../../tests/qemu_mpu/src/normal_rpc_cases.rs"]
mod normal_rpc_cases;
#[path = "../../tests/qemu_mpu/src/normal_io_cases.rs"]
mod normal_io_cases;
#[path = "../../tests/qemu_mpu/src/normal_scalar_cases.rs"]
mod normal_scalar_cases;
#[path = "../../src/timer/systick.rs"]
mod scalar_systick;
#[path = "../../src/task/user_buffer.rs"]
mod user_buffer;

const OPS: [Op; 27] = [
    Op::SignalWait,
    Op::SignalGive,
    Op::QueueSend,
    Op::QueueReceive,
    Op::QueueInspect,
    Op::UartRead,
    Op::UartWrite,
    Op::UartWaitRx,
    Op::UartWaitTx,
    Op::UartStats,
    Op::UartDrain,
    Op::LedSet,
    Op::PwmSet,
    Op::HealthRead,
    Op::TaskDiagnostics,
    Op::WatchdogFeed,
    Op::HeartbeatOwn,
    Op::LogSubmit,
    Op::LogDrain,
    Op::ClockNow,
    Op::ClockSleep,
    Op::ClockYield,
    Op::RpcSubmit,
    Op::RpcAccept,
    Op::RpcReply,
    Op::RpcWait,
    Op::LogInspect,
];
const KINDS: [Kind; 12] = [
    Kind::Clock,
    Kind::Uart,
    Kind::Uart,
    Kind::Controls,
    Kind::Health,
    Kind::MessageQueue,
    Kind::MessageQueue,
    Kind::MessageQueue,
    Kind::MessageQueue,
    Kind::Log,
    Kind::MessageQueue,
    Kind::MessageQueue,
];

// This expected role table is intentionally independent of the builder loops.
fn expected(role: usize, slot: usize, op: Op) -> bool {
    if matches!(
        (slot, op),
        (0, Op::ClockNow | Op::ClockSleep) | (4, Op::HeartbeatOwn)
    ) {
        return true;
    }
    let allow: &[(usize, Op)] = match role {
        0 => &[
            (1, Op::UartStats),
            (3, Op::LedSet),
            (3, Op::PwmSet),
            (4, Op::HealthRead),
            (4, Op::TaskDiagnostics),
            (5, Op::QueueReceive),
            (5, Op::QueueInspect),
            (6, Op::RpcSubmit),
            (7, Op::RpcWait),
            (8, Op::QueueSend),
            (9, Op::LogSubmit),
            (10, Op::RpcSubmit),
            (11, Op::RpcWait),
        ],
        1 => &[
            (1, Op::UartStats),
            (1, Op::UartRead),
            (5, Op::QueueSend),
            (9, Op::LogSubmit),
            (10, Op::RpcAccept),
            (11, Op::RpcReply),
        ],
        2 => &[
            (1, Op::UartWrite),
            (1, Op::UartWaitTx),
            (8, Op::QueueReceive),
            (9, Op::LogDrain),
        ],
        3 => &[
            (1, Op::UartStats),
            (4, Op::HealthRead),
            (4, Op::TaskDiagnostics),
            (4, Op::WatchdogFeed),
            (5, Op::QueueInspect),
            (9, Op::LogSubmit),
            (10, Op::RpcSubmit),
            (11, Op::RpcWait),
        ],
        4 => &[
            (1, Op::UartStats),
            (2, Op::UartRead),
            (2, Op::UartWrite),
            (2, Op::UartStats),
            (6, Op::RpcAccept),
            (7, Op::RpcReply),
            (8, Op::QueueSend),
            (9, Op::LogSubmit),
        ],
        _ => &[],
    };
    allow.contains(&(slot, op))
}
fn permutations(mut check: impl FnMut([usize; 5])) -> usize {
    let mut count = 0;
    for a in 1..8 {
        for b in 1..8 {
            for c in 1..8 {
                for d in 1..8 {
                    for e in 1..8 {
                        let ids = [a, b, c, d, e];
                        if TaskIds::new(ids).is_ok() {
                            check(ids);
                            count += 1;
                        }
                    }
                }
            }
        }
    }
    count
}

#[test]
fn every_role_assignment_has_exact_grants_and_no_authority_for_unused_slots() {
    let count = permutations(|pids| {
        let m = Manifest::new(TaskIds::new(pids).unwrap());
        let policy = m.policy().unwrap();
        for pid in 0..8 {
            let role = pids.iter().position(|&p| p == pid);
            assert_eq!(policy.has_grants(pid), role.is_some());
            for (slot, &kind) in KINDS.iter().enumerate() {
                assert_eq!(policy.kind_at(slot), Some(kind));
                let handle = Handle::from_raw(0xC001_0000 | ((kind as u32) << 8) | slot as u32);
                for op in OPS {
                    let result = policy.authorize(pid, handle, op);
                    assert_eq!(
                        result.is_ok(),
                        role.is_some_and(|r| expected(r, slot, op)),
                        "ids={pids:?} pid={pid} slot={slot} op={op:?}"
                    );
                }
            }
        }
        for slot in 12..16 {
            assert_eq!(policy.kind_at(slot), None);
        }
    });
    assert_eq!(count, 2520);
}

#[test]
fn routing_and_health_bind_to_actual_identities_for_every_assignment() {
    assert_eq!(
        permutations(|pids| {
            let ids = TaskIds::new(pids).unwrap();
            let m = Manifest::new(ids);
            let policy = m.policy().unwrap();
            let members = pids.into_iter().fold(0, |mask, pid| mask | (1 << pid));
            assert_eq!(ids.as_array(), pids);
            assert_eq!(
                (
                    ids.command(),
                    ids.rx(),
                    ids.tx(),
                    ids.health(),
                    ids.sender()
                ),
                (pids[0], pids[1], pids[2], pids[3], pids[4])
            );
            assert_eq!(ids.members(), members);
            assert_eq!(
                m.health,
                health::HealthSpec {
                    slot: 4,
                    members,
                    manager: pids[3],
                    heartbeat_ms: 1000,
                    watchdog_ms: Some(1500)
                }
            );
            assert!(m.health.validate(&policy, members));
            assert!(!m.health.validate(&policy, members | 1));
            assert_eq!(
                m.rpcs[0],
                rpc::RpcSpec {
                    request: 6,
                    reply: 7,
                    server: pids[4],
                    clients: 1 << pids[0]
                }
            );
            assert_eq!(
                m.rpcs[1],
                rpc::RpcSpec {
                    request: 10,
                    reply: 11,
                    server: pids[1],
                    clients: (1 << pids[0]) | (1 << pids[3])
                }
            );
            assert_eq!(
                rpc::RpcTable::<2, 8>::new().validate(&m.rpcs, &CHANNELS, &policy),
                Ok(())
            );
        }),
        2520
    );
}

#[test]
fn invalid_idle_duplicate_and_out_of_range_principals_are_rejected_before_shifts() {
    for index in 0..5 {
        for bad in [0, 8, 31, 32, usize::MAX] {
            let mut ids = [1, 2, 3, 4, 5];
            ids[index] = bad;
            assert_eq!(TaskIds::new(ids), Err(PolicyError::InvalidPrincipal));
        }
        for other in 0..5 {
            if index != other {
                let mut ids = [1, 2, 3, 4, 5];
                ids[index] = ids[other];
                assert_eq!(TaskIds::new(ids), Err(PolicyError::InvalidPrincipal));
            }
        }
    }
    assert!(
        Manifest::new(TaskIds::new([7, 6, 5, 4, 3]).unwrap())
            .policy()
            .is_ok()
    );
}

#[test]
fn exact_manifest_budget_fills_existing_pool_without_new_payload_storage() {
    assert_eq!(CHANNELS.iter().map(|s| s.depth).sum::<usize>(), 37);
    assert_eq!(
        CHANNELS
            .iter()
            .map(|s| s.depth * s.max_payload)
            .sum::<usize>(),
        11552
    );
    assert_eq!(
        CHANNELS,
        [
            message::ChannelSpec {
                slot: 5,
                depth: 8,
                max_payload: 192
            },
            message::ChannelSpec {
                slot: 6,
                depth: 8,
                max_payload: 192
            },
            message::ChannelSpec {
                slot: 7,
                depth: 1,
                max_payload: 192
            },
            message::ChannelSpec {
                slot: 8,
                depth: 8,
                max_payload: 512
            },
            message::ChannelSpec {
                slot: 9,
                depth: 8,
                max_payload: 512
            },
            message::ChannelSpec {
                slot: 10,
                depth: 2,
                max_payload: 16
            },
            message::ChannelSpec {
                slot: 11,
                depth: 2,
                max_payload: 32
            },
        ]
    );
    let mut bank = message::MessageBank::<16, 37, 11552>::new();
    assert_eq!(bank.configure(&CHANNELS), Ok(()));
    let payload = [0xA5; 512];
    for spec in CHANNELS {
        for tag in 0..spec.depth {
            assert_eq!(
                bank.send(spec.slot, tag as u32, &payload[..spec.max_payload]),
                Ok(())
            );
        }
        assert_eq!(bank.stats(spec.slot).unwrap().queued, spec.depth);
        assert_eq!(
            bank.send(spec.slot, 0, &payload[..spec.max_payload]),
            Err(message::MessageError::Full)
        );
        assert_eq!(bank.stats(spec.slot).unwrap().queued, spec.depth);
    }
    let mut too_large = CHANNELS;
    too_large[6].depth = 3;
    assert_eq!(
        message::MessageBank::<16, 37, 11552>::new().validate_specs(&too_large),
        Err(message::MessageError::Capacity)
    );
}

#[test]
fn handles_ports_and_health_permissions_match_frozen_roles_not_bearer_tokens() {
    let handles = [
        CLOCK, APP, CNC, CONTROLS, HEALTH, COMMANDS, SREQ, SREP, OUT, LOG, RREQ, RREP,
    ];
    let m = Manifest::new(TaskIds::new([2, 3, 4, 5, 6]).unwrap());
    let policy = m.policy().unwrap();
    for (slot, handle) in handles.into_iter().enumerate() {
        assert_eq!(
            handle.raw(),
            0xC001_0000 | ((KINDS[slot] as u32) << 8) | slot as u32
        );
        for op in OPS {
            assert!(policy.authorize(1, handle, op).is_err());
        }
    }
    assert_eq!(
        UARTS,
        [
            uart::UartSpec {
                slot: 1,
                port: uart::Port::App
            },
            uart::UartSpec {
                slot: 2,
                port: uart::Port::Cnc
            }
        ]
    );
    assert_eq!(policy.authorize(5, HEALTH, Op::WatchdogFeed), Ok(4));
    for pid in [0, 1, 2, 3, 4, 6, 7] {
        assert_eq!(
            policy.authorize(pid, HEALTH, Op::WatchdogFeed),
            Err(PolicyError::Denied)
        );
    }
}

#[test]
fn wire_aliases_preserve_actual_normal_authority_even_when_a_worker_does_not_call_them() {
    use syscall_abi::Operation as Call;
    assert_eq!(Call::QueueReceiveBytes.permission(), Some(Op::QueueReceive));
    assert_eq!(Call::StackSample.permission(), Some(Op::TaskDiagnostics));
    let count = permutations(|pids| {
        let policy = Manifest::new(TaskIds::new(pids).unwrap()).policy().unwrap();
        for pid in 0..8 {
            let role = pids.iter().position(|&p| p == pid);
            for (slot, kind) in KINDS.into_iter().enumerate() {
                let handle = Handle::from_raw(0xC001_0000 | ((kind as u32) << 8) | slot as u32);
                for call in [Call::QueueReceiveBytes, Call::StackSample] {
                    let permission = call.permission().unwrap();
                    assert_eq!(
                        policy.authorize(pid, handle, permission).is_ok(),
                        role.is_some_and(|r| expected(r, slot, permission)),
                        "ids={pids:?} pid={pid} slot={slot} call={call:?}"
                    );
                }
            }
        }
        // Command uses packet receive/task info, but these wire aliases are
        // intentionally also authorized on its existing queue/health objects.
        assert!(policy.authorize(pids[0], COMMANDS, Call::QueueReceiveBytes.permission().unwrap()).is_ok());
        assert!(policy.authorize(pids[0], HEALTH, Call::StackSample.permission().unwrap()).is_ok());
        assert!(policy.authorize(pids[2], LOG, Call::QueueReceiveBytes.permission().unwrap()).is_err());
        assert!(policy.authorize(pids[2], SREP, Call::QueueReceiveBytes.permission().unwrap()).is_err());
    });
    assert_eq!(count, 2520);
}

#[test]
fn normal_abi_denial_cases_match_actual_selectors_handles_and_normal_policy() {
    use syscall_abi::Operation as Call;
    let calls=[Call::ClockYield,Call::SignalWait,Call::SignalGive,Call::UartWaitRx,
        Call::UartDrain,Call::LogInspect,Call::ProbeScalar,Call::ClockNow,Call::QueueReceiveBytes,Call::QueueReceiveBytes];
    let handles=[CLOCK,CLOCK,CLOCK,APP,APP,LOG,Handle::from_raw(0),Handle::from_raw(0),LOG,SREP];
    let m=Manifest::new(TaskIds::new([7,6,5,4,3]).unwrap());let p=m.policy().unwrap();
    for role in 0..5 {for index in 0..if role==2 {10}else{8} {
        let c=normal_abi_cases::Case::new(role,index).unwrap();assert!(!c.name().is_empty());
        assert_eq!(c.handle(),handles[index].raw());
        if index==7 {assert_eq!((c.selector(),c.request_bytes(),c.status()),(3,0,u32::MAX));continue;}
        assert_eq!(c.selector(),calls[index].selector());assert_eq!(c.request_bytes(),calls[index].request_bytes());
        if index==6 {assert_eq!(c.status(),2);continue;}
        let result=p.authorize([7,6,5,4,3][role],handles[index],calls[index].permission().unwrap());
        assert_eq!(result,Err(if c.status()==5 {PolicyError::WrongType}else{PolicyError::Denied}));
    }}
}

#[test]
fn normal_abi_has_exactly_42_rows_and_never_uses_prototype_completion() {
    let mut count=0;assert_eq!(normal_abi_cases::ROLES.len(),5);
    for role in 0..5 {for index in 0..12 {
        if let Some(c)=normal_abi_cases::Case::new(role,index) {
            count+=1;assert_ne!(c.selector(),7);assert!(c.request_bytes()<=20);
        }
    }}
    assert_eq!(count,normal_abi_cases::COUNT);assert_eq!(count,42);
    assert!(normal_abi_cases::Case::new(5,0).is_none());
}

#[test]
fn normal_abi_request_errors_use_actual_abi_sizes_and_existing_normal_grants() {
    use syscall_abi::Operation as Call;
    use normal_abi_cases::RequestCase;
    let calls=[Call::ClockNow,Call::ClockSleep,Call::QueueSend,Call::QueueReceive,Call::QueueInspect,
        Call::RpcSubmit,Call::RpcAccept,Call::RpcReply,Call::RpcWait,Call::UartRead,Call::UartWrite,
        Call::UartWaitTx,Call::UartStats,Call::LogSubmit,Call::LogDrain,Call::QueueReceiveBytes,
        Call::HeartbeatOwn,Call::WatchdogFeed,Call::HealthRead,Call::TaskDiagnostics,
        Call::LedSet,Call::PwmSet,Call::StackSample];
    let roles=[0,0,1,0,0,0,1,1,0,1,2,2,1,1,2,2,3,3,3,3,0,0,3];
    let handles=[CLOCK,CLOCK,COMMANDS,COMMANDS,COMMANDS,SREQ,RREQ,RREP,SREP,APP,APP,APP,
        APP,LOG,LOG,OUT,HEALTH,HEALTH,HEALTH,HEALTH,CONTROLS,CONTROLS,HEALTH];
    for (i,call) in calls.into_iter().enumerate() {for variant in 0..2 {
        let c=RequestCase::new(i*2+variant).unwrap();
        assert_eq!(c.operation(),call as u8);assert_eq!(c.selector(),call.selector());
        assert_eq!(c.request_bytes(),call.request_bytes());assert_eq!(c.role(),roles[i]);
        assert_eq!(c.handle(),handles[i].raw());assert_eq!(c.is_length(),variant==0);
        assert_eq!(c.supplied_bytes(),call.request_bytes()+usize::from(variant==0));
        assert_eq!(c.status(),if variant==0 || call.request_bytes()==0 {
            syscall_abi::ErrorCode::InvalidArgument as u32
        }else{syscall_abi::ErrorCode::BadAddress as u32});
        assert_eq!(c.detail(),if variant==0 {call.request_bytes() as u32}else{0});
    }}
    let count=permutations(|pids| {
        let policy=Manifest::new(TaskIds::new(pids).unwrap()).policy().unwrap();
        for (i,call) in calls.into_iter().enumerate() {
            assert!(policy.authorize(pids[roles[i]],handles[i],call.permission().unwrap()).is_ok());
        }
    });
    assert_eq!(count,2520);
}

#[test]
fn normal_abi_request_errors_have_unique_role_order_and_exact_error_counts() {
    use normal_abi_cases::{RequestCase,REQUEST_COUNT};
    assert_eq!(REQUEST_COUNT,46);let mut seen=[false;46];let mut errors=[0;2];
    for (role,count) in [16,12,8,10,0].into_iter().enumerate() {
        for ordinal in 0..count {
            let c=RequestCase::for_role(role,ordinal).unwrap();
            assert_eq!(c.role(),role);assert!(!seen[c.index]);seen[c.index]=true;
            errors[(c.status()-6) as usize]+=1;
            assert_eq!(c.name(),if c.is_length(){"length"}else{"pointer"});
        }
        assert!(RequestCase::for_role(role,count).is_none());
    }
    assert!(seen.into_iter().all(|x|x));assert_eq!(errors,[27,19]);
    assert!(RequestCase::new(46).is_none());assert!(RequestCase::new(usize::MAX).is_none());
    assert!(RequestCase::for_role(5,0).is_none());
}

#[test]
fn normal_queue_inner_cases_use_actual_abi_and_unchanged_normal_authority() {
    use normal_abi_cases::QueueCase;
    use syscall_abi::{Operation as Call,Request};
    let calls=[Call::QueueSend,Call::QueueSend,Call::QueueReceive,Call::QueueReceiveBytes,Call::QueueReceive];
    let roles=[0,1,0,2,2];let handles=[OUT,COMMANDS,COMMANDS,OUT,OUT];
    assert_eq!(CHANNELS.iter().find(|s|s.slot==5).unwrap().max_payload,192);
    assert_eq!(CHANNELS.iter().find(|s|s.slot==8).unwrap().max_payload,512);
    assert_eq!((message::MAX_PAYLOAD,message::HEADER_BYTES),(512,8));
    let count=permutations(|pids| {
        let policy=Manifest::new(TaskIds::new(pids).unwrap()).policy().unwrap();
        for group in 0..5 {assert!(policy.authorize(pids[roles[group]],handles[group],calls[group].permission().unwrap()).is_ok());}
    });assert_eq!(count,2520);
    for group in 0..5 {for ordinal in 0..if group<2 {10}else{14} {
        let c=QueueCase::for_group(group,ordinal).unwrap();let call=calls[group];
        assert_eq!(c.group(),group);assert_eq!(c.kind(),ordinal);assert_eq!(c.role(),roles[group]);
        assert_eq!(c.handle(),handles[group].raw());assert_eq!(c.selector(),call.selector());
        assert_eq!(c.request_bytes(),call.request_bytes());assert!(!c.name().is_empty());
        if c.sending() {
            let wire=syscall_abi::encode_send(0x2001_8020,c.length(),c.tag(),wait::Wait::Poll).unwrap();
            assert!(matches!(Request::decode(call,&wire),Ok(Request::QueueSend {address:0x2001_8020,len,tag,wait:wait::Wait::Poll}) if len==c.length() && tag==c.tag()));
        } else {
            let wire=syscall_abi::encode_receive(0x2001_8020,c.length(),wait::Wait::Poll).unwrap();
            let decoded=Request::decode(call,&wire).unwrap();
            let (address,capacity,mode)=match decoded {Request::QueueReceive {address,capacity,wait}|Request::QueueReceiveBytes {address,capacity,wait}=>(address,capacity,wait),_=>panic!("wrong decode")};
            assert_eq!((address,capacity,mode),(0x2001_8020,c.length(),wait::Wait::Poll));
        }
    }}
}

#[test]
fn normal_queue_ranges_limits_and_unique_rows_match_the_frozen_contract() {
    use domain::{F411_DOMAINS,Region};use normal_abi_cases::{QueueCase,QUEUE_COUNT};
    use syscall_abi::{Error,ErrorCode};
    let mut seen=[false;62];let mut counts=[0;3];
    for group in 0..5 {
        let d=F411_DOMAINS[[1,3,1,4,4][group]];let frame=d.stack.start+512;let local=d.arena.start+128;
        for ordinal in 0..if group<2 {10}else{14} {
            let c=QueueCase::for_group(group,ordinal).unwrap();assert!(!seen[c.index]);seen[c.index]=true;
            let address=c.address(d.arena.start,d.arena.size,d.guard().start,local,frame);
            if !c.local() {
                counts[0]+=1;assert_eq!((c.status(),c.detail()),(ErrorCode::BadAddress as u32,0));
                assert_eq!(user_buffer::validate(d,Region {start:0x0800_0000,size:512*1024},Region {start:frame,size:32},
                    address,c.length(),if c.sending(){user_buffer::Access::Read}else{user_buffer::Access::Write},1),Err(Error::new(ErrorCode::BadAddress)));
                if c.frame_offset()==Some(136){assert_eq!(address,frame-user_buffer::PENDSV_SOFTWARE_BYTES);}
                if c.kind()==6 {assert!(d.writable(address,4));assert!(!d.writable(address,8));}
                if c.kind()==7 {assert!((address as u32).checked_add(c.length() as u32).is_none());}
            } else if c.status()==ErrorCode::InvalidArgument as u32 {
                counts[1]+=1;let max=if c.sending(){[512,192][group]}else if group==3 {512}else{520};
                assert_eq!((c.length(),c.detail()),(max+1,max as u32));
            } else {
                counts[2]+=1;assert_eq!(c.status(),ErrorCode::BufferTooSmall as u32);
                let required=if group==2 {if ordinal==11 {8}else{200}}else if group==3 {if ordinal==12 {3}else{512}}else {if ordinal==11 {8}else{520}};
                assert_eq!(c.detail(),required);assert!(c.length()<required as usize);
            }
        }
        assert!(QueueCase::for_group(group,if group<2 {10}else{14}).is_none());
    }
    assert_eq!(QUEUE_COUNT,62);assert!(seen.into_iter().all(|x|x));assert_eq!(counts,[51,5,6]);
    assert!(QueueCase::new(62).is_none());assert!(QueueCase::new(usize::MAX).is_none());
    assert!(QueueCase::for_group(5,0).is_none());assert!(QueueCase::for_group(usize::MAX,0).is_none());
}

#[test]
fn normal_snapshot_forms_preserve_authority_real_wire_types_and_frozen_sizes(){
    use normal_snapshot_cases::Case;use syscall_abi::{Operation as Call,Request};
    let calls=[Call::UartStats,Call::HealthRead,Call::HealthRead,Call::TaskDiagnostics,Call::TaskDiagnostics,Call::StackSample];
    let count=permutations(|pids|{let p=Manifest::new(TaskIds::new(pids).unwrap()).policy().unwrap();for group in 0..12{
        let c=Case::for_group(group,0).unwrap();assert!(p.authorize(pids[c.role()],Handle::from_raw(c.handle()),calls[c.form()].permission().unwrap()).is_ok());
    }});assert_eq!(count,2520);
    for group in 0..12{
        let c=Case::for_group(group,0).unwrap();let call=calls[c.form()];assert_eq!(c.selector(),call.selector());assert_eq!(call.request_bytes(),8);
        assert_eq!(c.bytes(),[uart::SNAPSHOT_BYTES,health::HEALTH_BYTES,health::TRACE_BYTES,health::TASK_BYTES,health::LIST_BYTES,32][c.form()]);
        for offset in 0..2{let address=0x2001_8020+offset;let request=Request::decode(call,&c.wire(address,true)).unwrap();
            assert_eq!(request,match c.form(){0=>Request::UartStats{address,capacity:40},1|2=>Request::HealthRead{kind:c.valid_argument(),address},3|4=>Request::TaskDiagnostics{pid:c.valid_argument(),address},_=>Request::StackSample{pid:0,address}});
        }
    }
}
#[test]
fn normal_snapshot_error_rows_cover_all_ranges_real_frame_offsets_and_scalar_limits(){
    use normal_snapshot_cases::{Case,COUNT};use domain::{F411_DOMAINS,Region};use syscall_abi::{Error,ErrorCode};
    let mut seen=[false;144];let mut counts=[0;2];let mut targets=0;
    for group in 0..12{let c=Case::for_group(group,0).unwrap();let d=F411_DOMAINS[if c.role()==0{1}else{2}];let frame=d.stack.start+1024;
        for ordinal in 0..14{let Some(c)=Case::for_group(group,ordinal)else{break;};assert!(!seen[c.index]);seen[c.index]=true;
            let address=c.address(d.arena.start,d.arena.size,d.guard().start,d.arena.start+128,frame);assert!(!c.name().is_empty());
            if ordinal<11{
                counts[0]+=1;assert_eq!((c.status(),c.detail()),(7,0));assert_eq!(user_buffer::validate(d,Region{start:0x0800_0000,size:512*1024},Region{start:frame,size:32},address,c.bytes(),user_buffer::Access::Write,1),Err(Error::new(ErrorCode::BadAddress)));
                if let Some(offset)=c.frame_offset(){targets+=1;assert_eq!(address as isize-frame as isize,32-offset as isize);assert!(d.writable(address,c.bytes()));}
                if ordinal==7{assert!((address as u32).checked_add(c.bytes()as u32).is_none());}
            }else{counts[1]+=1;assert_eq!(c.status(),6);assert_eq!(c.detail(),if c.form()==0{40}else{0});assert!(d.writable(address,c.bytes()));assert_ne!(c.argument(),c.valid_argument());}
        }
    }
    assert_eq!(COUNT,144);assert!(seen.into_iter().all(|x|x));assert_eq!((counts,targets),([132,12],24));
    assert!(Case::new(144).is_none());assert!(Case::new(usize::MAX).is_none());assert!(Case::for_group(12,0).is_none());assert!(Case::for_group(usize::MAX,0).is_none());
}

#[test]
fn normal_rpc_paths_use_real_selectors_limits_and_all_normal_identity_bindings(){
    use normal_rpc_cases::Case;use syscall_abi::{Operation as Call,Request};
    let count=permutations(|pids|{let policy=Manifest::new(TaskIds::new(pids).unwrap()).policy().unwrap();for group in 0..10{
        let c=Case::for_group(group,0).unwrap();let call=match c.operation(){9=>Call::RpcSubmit,10=>Call::RpcAccept,11=>Call::RpcReply,_=>Call::RpcWait};
        assert_eq!(c.selector(),call.selector());assert_eq!(c.request_bytes(),call.request_bytes());
        assert!(policy.authorize(pids[c.role()],Handle::from_raw(c.handle()),call.permission().unwrap()).is_ok());
        let slot=c.handle()as usize&255;assert_eq!(CHANNELS.iter().find(|s|s.slot==slot).unwrap().max_payload,c.limit());
        let wire=c.wire(0x2001_8040);let actual=Request::decode(call,&wire[..c.request_bytes()]).unwrap();
        assert_eq!(actual,match c.operation(){
            9=>Request::RpcSubmit{address:0x2001_8040,len:3,opcode:0xCAFE,wait:wait::Wait::Poll},
            10=>Request::RpcAccept{address:0x2001_8040,capacity:64,wait:wait::Wait::Poll},
            11=>Request::RpcReply{id:1,address:0x2001_8040,len:3},
            _=>Request::RpcWait{id:1,address:0x2001_8040,capacity:64,wait:wait::Wait::Poll},
        });
    }});assert_eq!(count,2520);
}

#[test]
fn normal_rpc_refusals_distinguish_input_output_headers_waits_ids_and_actual_frame_models(){
    use normal_rpc_cases::{Case,COUNT};use domain::{F411_DOMAINS,Region};use syscall_abi::{Error,ErrorCode,Operation as Call,Request};
    let mut seen=[false;141];let mut counts=[0;3];let mut targets=0;
    for group in 0..10{let first=Case::for_group(group,0).unwrap();let d=F411_DOMAINS[[1,3,4,2,0][first.role()]];let frame=d.stack.start+1024;
        for ordinal in 0..17{let Some(c)=Case::for_group(group,ordinal)else{break;};assert!(!seen[c.index]);seen[c.index]=true;
            let address=c.address(d.arena.start,d.arena.size,d.guard().start,d.arena.start+128,frame);
            if c.extra().is_none(){counts[0]+=1;assert_eq!((c.status(),c.detail()),(7,0));
                let result=user_buffer::validate(d,Region{start:0x0800_0000,size:512*1024},Region{start:frame,size:32},address,c.length(),if c.input(){user_buffer::Access::Read}else{user_buffer::Access::Write},1);
                assert_eq!(result,Err(Error::new(ErrorCode::BadAddress)));
                if let Some(offset)=c.frame_offset(){targets+=1;assert_eq!(address as isize-frame as isize,32-offset as isize);assert!(d.writable(address,c.length()));}
                if c.kind()==7{assert!((address as u32).checked_add(c.length()as u32).is_none());}
            }else if c.status()==14{counts[2]+=1;assert!(c.length()<c.header());assert_eq!(c.detail(),c.header()as u32);}
            else{counts[1]+=1;assert_eq!(c.status(),6);
                if c.name()=="long-cap"{assert_eq!(c.length(),c.header()+rpc::MAX_PAYLOAD+1);assert_eq!(c.detail()as usize,c.header()+rpc::MAX_PAYLOAD);}
                let call=match c.operation(){9=>Call::RpcSubmit,10=>Call::RpcAccept,11=>Call::RpcReply,_=>Call::RpcWait};let wire=c.wire(address);
                let decoded=Request::decode(call,&wire[..c.request_bytes()]);
                if c.name().starts_with("wait-"){assert_eq!(decoded,Err(Error::new(ErrorCode::InvalidArgument)));}else{assert!(decoded.is_ok());}
            }
        }
        // Nonlive future software-prefix input is allowed; Flash is readable.
        assert!(user_buffer::validate(d,Region{start:0x0800_0000,size:512*1024},Region{start:frame,size:32},frame-104,3,user_buffer::Access::Read,1).is_ok());
    }
    assert_eq!(COUNT,141);assert!(seen.into_iter().all(|v|v));assert_eq!((counts,targets),([100,31,10],15));
    assert!(Case::new(141).is_none());assert!(Case::new(usize::MAX).is_none());assert!(Case::for_group(10,0).is_none());assert!(Case::for_group(usize::MAX,0).is_none());
}

#[test]
fn normal_io_paths_bind_production_sizes_encoding_and_secondary_wait_authority(){
    use normal_io_cases::Case;use syscall_abi::{Operation as Call,Request};
    let count=permutations(|pids|{let p=Manifest::new(TaskIds::new(pids).unwrap()).policy().unwrap();for group in 0..9{
        let c=Case::for_group(group,0).unwrap();let call=match c.operation(){13=>Call::UartRead,14=>Call::UartWrite,19=>Call::LogSubmit,_=>Call::LogDrain};
        assert_eq!(c.selector(),call.selector());assert_eq!(c.request_bytes(),call.request_bytes());assert!(p.authorize(pids[c.role()],Handle::from_raw(c.handle()),call.permission().unwrap()).is_ok());
        assert_eq!(c.limit(),match c.operation(){13=>uart::READ_BYTES,14=>if group==3{uart::Port::Cnc.write_limit()}else{uart::Port::App.write_limit()},_=>CHANNELS.iter().find(|s|s.slot==9).unwrap().max_payload});
        if c.operation()==13||group==3{assert_eq!(p.authorize(pids[c.role()],Handle::from_raw(c.handle()),if c.operation()==13{Op::UartWaitRx}else{Op::UartWaitTx}),Err(PolicyError::Denied));}
        let wire=c.wire(0x2001_8040);let decoded=Request::decode(call,&wire[..c.request_bytes()]).unwrap();
        assert_eq!(decoded,match c.operation(){13=>Request::UartRead{address:0x2001_8040,capacity:3,wait:wait::Wait::Poll},14=>Request::UartWrite{address:0x2001_8040,len:3,wait:wait::Wait::Poll},19=>Request::LogSubmit{address:0x2001_8040,len:3},_=>Request::LogDrain{address:0x2001_8040,capacity:3,wait:wait::Wait::Poll}});
    }});assert_eq!(count,2520);
}

#[test]
fn normal_io_error_classes_keep_raw_zero_empty_inputs_and_frame_directions_distinct(){
    use normal_io_cases::{Case,COUNT};use domain::{F411_DOMAINS,Region};use syscall_abi::{Error,ErrorCode};
    let mut seen=[false;123];let mut counts=[0;4];let mut targets=0;
    for group in 0..9{let first=Case::for_group(group,0).unwrap();let d=F411_DOMAINS[[1,3,4,2,0][first.role()]];let frame=d.stack.start+1024;
        for ordinal in 0..17{let Some(c)=Case::for_group(group,ordinal)else{break;};assert!(!seen[c.index]);seen[c.index]=true;
            let address=c.address(d.arena.start,d.arena.size,d.guard().start,d.arena.start+128,frame);counts[match c.status(){7=>0,6=>1,3=>2,14=>3,_=>panic!()}]+=1;
            if c.status()==7{assert_eq!(user_buffer::validate(d,Region{start:0x0800_0000,size:512*1024},Region{start:frame,size:32},address,c.length(),if c.input(){user_buffer::Access::Read}else{user_buffer::Access::Write},1),Err(Error::new(ErrorCode::BadAddress)));
                if let Some(offset)=c.frame_offset(){targets+=1;assert!(d.writable(address,c.length()));assert_eq!(address as isize-frame as isize,32-offset as isize);}
                if c.name()=="wrap"{assert!((address as u32).checked_add(c.length()as u32).is_none());}
            }
            if c.status()==3{assert_eq!(address,1);assert!(matches!(c.operation(),13|14));assert!(c.words(address)[2]>0);}
            if c.status()==14{let mut bank=message::MessageBank::<1,8,4096>::new();bank.configure(&[message::ChannelSpec{slot:0,depth:8,max_payload:512}]).unwrap();bank.send(0,1,&[0xA5;512]).unwrap();
                let Err(message::MessageError::Short(n))=bank.front(0,c.length()+message::HEADER_BYTES)else{panic!("raw short head")};assert_eq!(n-message::HEADER_BYTES,512);assert_eq!(c.detail(),512);
            }
        }
    }
    assert_eq!(COUNT,123);assert!(seen.into_iter().all(|v|v));assert_eq!((counts,targets),([94,21,6,2],12));
    assert!(Case::new(123).is_none());assert!(Case::new(usize::MAX).is_none());assert!(Case::for_group(9,0).is_none());assert!(Case::for_group(usize::MAX,0).is_none());
}

#[test]
fn normal_scalar_rejections_bind_actual_policy_before_copy_and_decoder_limits(){
    use normal_scalar_cases::{Case,COUNT};use syscall_abi::{Operation as Call,Request,Error,ErrorCode};
    let count=permutations(|pids|{let policy=Manifest::new(TaskIds::new(pids).unwrap()).policy().unwrap();for index in 0..COUNT{
        let c=Case::new(index).unwrap();let op=syscall_abi::operation(c.selector()).unwrap();assert_eq!(op.request_bytes(),c.request_bytes());
        let authorization=policy.authorize(pids[c.role()],Handle::from_raw(c.handle()),op.permission().unwrap());
        if c.bad_request(){let code=match authorization.unwrap_err(){PolicyError::InvalidHandle=>4,PolicyError::WrongType=>5,PolicyError::Denied=>3,_=>panic!()};assert_eq!(code,c.status());}
        else{assert!(authorization.is_ok());let wire=c.wire();let decoded=Request::decode(op,&wire[..c.request_bytes()]);
            if c.operation()==2{let Request::ClockSleep(ms)=decoded.unwrap()else{panic!()};assert!(scalar_systick::ms_to_ticks(ms)>i32::MAX as u32);}
            else if c.operation()==16&&matches!(c.name(),"zero-space"|"long-space"){let Request::UartWaitTx{space,..}=decoded.unwrap()else{panic!()};assert!(space==0||space>uart::APP_WRITE_BYTES);assert_eq!(c.detail()as usize,uart::APP_WRITE_BYTES);}
            else{assert_eq!(decoded,Err(Error::new(ErrorCode::InvalidArgument)));}
        }
    }});assert_eq!(count,2520);
    let _=Call::ClockNow;
}

#[test]
fn normal_scalar_finite_classes_and_positive_wire_shapes_are_complete(){
    use normal_scalar_cases::{Case,Positive,COUNT};use syscall_abi::Request;
    let mut counts=[0;4];let mut seen=std::collections::BTreeSet::new();
    for index in 0..COUNT{let c=Case::new(index).unwrap();assert!(seen.insert((c.role(),c.selector(),c.handle(),c.request_bytes(),c.bad_request(),c.words())));counts[match c.status(){4=>0,5=>1,6=>2,3=>3,_=>panic!()}]+=1;}
    assert_eq!((COUNT,counts),(48,[16,16,10,6]));assert!(Case::new(48).is_none());assert!(Case::new(usize::MAX).is_none());
    let policy=Manifest::new(TaskIds::new([1,2,3,4,5]).unwrap()).policy().unwrap();
    for i in 0..14{let p=Positive::new(i).unwrap();let op=syscall_abi::operation(p.selector()).unwrap();assert_eq!(p.request_bytes(),op.request_bytes());assert!(policy.authorize([1,2,3,4,5][p.role()],Handle::from_raw(p.handle()),op.permission().unwrap()).is_ok());
        let wire=p.wire();let decoded=Request::decode(op,&wire[..p.request_bytes()]).unwrap();let w=p.words();
        assert_eq!(decoded,match p.operation(){1=>Request::ClockNow,8=>Request::QueueInspect,23=>Request::HeartbeatOwn,27=>Request::LedSet(w[0]),28=>Request::PwmSet(w[0]),_=>Request::UartWaitTx{space:w[0]as usize,wait:match w[1]{0=>wait::Wait::Poll,2=>wait::Wait::Forever,_=>wait::Wait::For(1)}}});
    }
    assert!(Positive::new(14).is_none());assert!(Positive::new(usize::MAX).is_none());
    assert_eq!(scalar_systick::TICK_HZ,1000);assert_eq!(scalar_systick::ms_to_ticks(0),0);assert_eq!(scalar_systick::ms_to_ticks(i32::MAX as u32),i32::MAX as u32);assert_eq!(scalar_systick::ms_to_ticks(0x8000_0000),0x8000_0000);
}
