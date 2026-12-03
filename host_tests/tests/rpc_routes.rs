#![allow(dead_code)]
#[path = "../../src/task/message.rs"]
mod message;
#[path = "../../src/task/rpc.rs"]
mod rpc;
#[path = "../../src/task/service_policy.rs"]
mod service_policy;
#[path = "../../tests/qemu_mpu/src/rpc_deadline_case.rs"]
mod rpc_deadline_case;
#[test]
fn reply_deadline_cases_pair_three_boundaries_with_distinct_fresh_recoveries(){
    use rpc_deadline_case::{Case,COUNT,WAIT_TICKS,payload};
    assert_eq!((COUNT,WAIT_TICKS),(6,20));
    let mut bodies=std::collections::BTreeSet::new();
    for index in 0..COUNT{
        let c=Case::new(index).unwrap();let mut bytes=[0;8];let len=payload(c,index as u32+1,&mut bytes);
        assert!(bodies.insert(bytes[..len].to_vec()));
        assert_eq!(c.recovery(),index%2==1);assert_eq!(c.edge(),if c.recovery(){-1}else{index as i32/2-1});
        assert_eq!(len,if c.recovery(){4}else{8});assert_eq!(c.client_status(),if c.success(){0}else{17});
        assert_eq!(c.server_status(),if c.success(){0}else{18});assert!(16>len);
    }
    assert!(Case::new(COUNT).is_none());
}
#[test]
fn reply_deadline_event_formula_wraps_without_moving_the_clock(){
    use rpc_deadline_case::Case;
    assert_eq!(Case::new(0).unwrap().event(0),u32::MAX);
    assert_eq!(Case::new(2).unwrap().event(0),0);
    assert_eq!(Case::new(4).unwrap().event(u32::MAX),0);
}
use message::{ChannelSpec, MessageBank, MessageError};
use rpc::{Phase, RequestId, RpcError, RpcSpec, RpcTable};
use service_policy::{ObjectKind, Operation, PolicyBuilder};
const SPEC: RpcSpec = RpcSpec {
    request: 0,
    reply: 1,
    server: 0,
    clients: 6,
};
const CHANNELS: [ChannelSpec; 2] = [
    ChannelSpec {
        slot: 0,
        depth: 8,
        max_payload: 192,
    },
    ChannelSpec {
        slot: 1,
        depth: 2,
        max_payload: 192,
    },
];
fn policy(extra: bool) -> service_policy::Policy<4, 4> {
    let mut p = PolicyBuilder::new();
    let request = p.define(0, ObjectKind::MessageQueue).unwrap();
    let reply = p.define(1, ObjectKind::MessageQueue).unwrap();
    p.grant(0, request, Operation::RpcAccept).unwrap();
    p.grant(0, reply, Operation::RpcReply).unwrap();
    for pid in [1, 2] {
        p.grant(pid, request, Operation::RpcSubmit).unwrap();
        p.grant(pid, reply, Operation::RpcWait).unwrap();
    }
    if extra {
        p.grant(1, reply, Operation::QueueReceive).unwrap();
    }
    p.finish()
}
fn table() -> RpcTable<2, 4> {
    let mut t = RpcTable::new();
    t.validate(&[SPEC], &CHANNELS, &policy(false)).unwrap();
    t.configure(&[SPEC]);
    t
}
fn bank() -> MessageBank<4, 10, 1920> {
    let mut b = MessageBank::new();
    b.configure(&CHANNELS).unwrap();
    rpc::install_mailboxes(&mut b, &[SPEC]);
    b
}
#[test]
fn explicit_routes_require_valid_phase_and_server() {
    let mut t = table();
    let id = t.reserve(1, 0, 55).unwrap();
    assert_ne!(id.raw(), 0);
    assert_eq!(RequestId::from_raw(0), None);
    assert_eq!(t.route(0, 1, id), Err(RpcError::Stale));
    t.submitted(1, id);
    assert_eq!(t.route(0, 1, id), Err(RpcError::Stale));
    assert_eq!(t.accepted(3, 0, id), Err(RpcError::Denied));
    t.accepted(0, 0, id).unwrap();
    assert_eq!(t.route(3, 1, id), Err(RpcError::Denied));
    let route = t.route(0, 1, id).unwrap();
    assert_eq!((route.client, route.index), (1, 0));
}
#[test]
fn boot_rejects_generic_queue_grants_on_reply_mailboxes() {
    let t = RpcTable::<2, 4>::new();
    assert!(t.validate(&[SPEC], &CHANNELS, &policy(false)).is_ok());
    assert_eq!(
        t.validate(&[SPEC], &CHANNELS, &policy(true)),
        Err(RpcError::Configuration)
    );
    assert_eq!(
        t.validate(&[], &CHANNELS, &policy(false)),
        Err(RpcError::Configuration)
    );
}
#[test]
fn invalid_last_binding_does_not_publish_any_endpoint() {
    let t = RpcTable::<2, 4>::new();
    let mut bad = SPEC;
    bad.reply = 0;
    assert_eq!(
        t.validate(&[SPEC, bad], &CHANNELS, &policy(false)),
        Err(RpcError::Configuration)
    );
    assert!(t.request(0).is_none());
    let mut channels = CHANNELS;
    channels[1].depth = 1;
    assert_eq!(
        t.validate(&[SPEC], &channels, &policy(false)),
        Err(RpcError::Configuration)
    );
}
#[test]
fn one_outstanding_call_is_enforced_and_ids_are_not_reused() {
    let mut t = table();
    assert_eq!(t.reserve(0, 0, 1), Err(RpcError::Denied));
    let a = t.reserve(1, 0, 1).unwrap();
    assert_eq!(t.reserve(1, 0, 2), Err(RpcError::Busy));
    t.clear(1, a).unwrap();
    let b = t.reserve(1, 0, 2).unwrap();
    assert!(b.raw() > a.raw());
    assert_eq!(t.clear(1, a), Err(RpcError::Stale));
    assert_eq!(t.call(1).unwrap().id, b);
}
#[test]
fn abandoned_committed_request_keeps_its_envelope_and_cannot_touch_new_call() {
    let mut t = table();
    let mut b = bank();
    let old = t.reserve(1, 0, 81).unwrap();
    b.send_meta(0, old.raw(), 81, b"committed").unwrap();
    t.submitted(1, old);
    t.clear(1, old).unwrap();
    let new = t.reserve(1, 0, 82).unwrap();
    let view = b.front(0, 204).unwrap();
    assert_eq!(
        (view.tag, view.extra, view.bytes),
        (old.raw(), 81, &b"committed"[..])
    );
    t.accepted(0, 0, old).unwrap();
    assert_eq!(t.call(1).unwrap().phase, Phase::Reserved);
    assert_eq!(t.route(0, 1, old), Err(RpcError::Stale));
    assert_eq!(t.call(1).unwrap().id, new);
}
#[test]
fn mailbox_clients_have_independent_cells_not_a_competing_fifo() {
    let mut b = bank();
    b.mailbox_write(1, 0, 1, b"first").unwrap();
    b.mailbox_write(1, 1, 2, b"second").unwrap();
    assert_eq!(b.mailbox_front(1, 1, 2, 200).unwrap().bytes, b"second");
    b.mailbox_take(1, 1, 2).unwrap();
    assert_eq!(b.mailbox_front(1, 0, 1, 200).unwrap().bytes, b"first");
    assert!(matches!(
        b.mailbox_front(1, 0, 2, 200),
        Err(MessageError::Empty)
    ));
    assert_eq!(b.stats(1).unwrap().queued, 1);
}
#[test]
fn mailbox_mode_and_short_buffers_cannot_consume_or_overwrite() {
    let mut b = bank();
    b.mailbox_write(1, 0, 7, b"short").unwrap();
    assert!(matches!(b.front(1, 200), Err(MessageError::WrongMode)));
    assert_eq!(b.pop(1), Err(MessageError::WrongMode));
    assert!(matches!(
        b.mailbox_front(1, 0, 7, 8),
        Err(MessageError::Short(13))
    ));
    assert_eq!(b.mailbox_write(1, 0, 8, b"bad"), Err(MessageError::Full));
    assert_eq!(b.mailbox_front(1, 0, 7, 200).unwrap().bytes, b"short");
    assert_eq!(b.stats(1).unwrap().queued, 1);
}
#[test]
fn duplicate_or_old_reply_cannot_route_into_a_new_call() {
    let mut t = table();
    let old = t.reserve(1, 0, 1).unwrap();
    t.submitted(1, old);
    t.accepted(0, 0, old).unwrap();
    t.replied(1);
    assert_eq!(t.route(0, 1, old), Err(RpcError::Stale));
    t.clear(1, old).unwrap();
    let new = t.reserve(1, 0, 1).unwrap();
    t.submitted(1, new);
    t.accepted(0, 0, new).unwrap();
    assert_eq!(t.route(0, 1, old), Err(RpcError::Stale));
    assert!(t.route(0, 1, new).is_ok());
}
#[test]
fn known_foreign_id_does_not_grant_reply_access() {
    let mut t = table();
    let id = t.reserve(1, 0, 1).unwrap();
    t.submitted(1, id);
    assert_eq!(t.waiting(2, 1, id), Err(RpcError::Stale));
    assert_eq!(t.waiting(1, 0, id), Err(RpcError::Stale));
}
#[test]
fn id_exhaustion_is_a_rejection_not_wrap_to_an_old_request() {
    let mut t = table();
    t.seed_identity_for_test(u32::MAX - 1);
    let id = t.reserve(1, 0, 1).unwrap();
    assert_eq!(id.raw(), u32::MAX);
    t.clear(1, id).unwrap();
    assert_eq!(t.reserve(1, 0, 1), Err(RpcError::Capacity));
    assert!(t.call(1).is_none());
}
#[test]
fn last_identity_keeps_busy_precedence_and_consumption_does_not_reopen_sequence() {
    let mut t = table();
    t.seed_identity_for_test(u32::MAX - 1);
    let last = t.reserve(1, 0, 0xA001).unwrap();
    assert_eq!(last.raw(), u32::MAX);
    assert_eq!(t.reserve(1, 0, 0xA002), Err(RpcError::Busy));
    assert_eq!(t.call(1).unwrap().phase, Phase::Reserved);
    t.submitted(1, last);
    t.accepted(0, 0, last).unwrap();
    t.replied(1);
    assert_eq!(t.clear(1, last).unwrap().phase, Phase::Replied);
    for opcode in [0xA003, 0xA004, 0xA005] {
        assert_eq!(t.reserve(1, 0, opcode), Err(RpcError::Capacity));
        assert!(t.call(1).is_none());
    }
    assert_eq!(t.waiting(1, 1, last), Err(RpcError::Stale));
}
#[test]
fn request_identity_exhaustion_is_global_across_services_and_clients() {
    let mut t = RpcTable::<2, 4>::new();
    let second = RpcSpec { request: 2, reply: 3, server: 3, clients: (1 << 1) | (1 << 2) };
    t.configure(&[SPEC, second]);
    t.seed_identity_for_test(u32::MAX - 1);
    let last = t.reserve(1, 0, 1).unwrap();
    assert_eq!(t.reserve(2, 2, 1), Err(RpcError::Capacity));
    assert!(t.call(2).is_none());
    assert_eq!(t.call(1).unwrap().id, last);
    t.submitted(1, last);
    t.accepted(0, 0, last).unwrap();
    t.replied(1);
    t.clear(1, last).unwrap();
    for client in [1, 2] {
        for slot in [0, 2] {
            assert_eq!(t.reserve(client, slot, 1), Err(RpcError::Capacity));
            assert!(t.call(client).is_none());
        }
    }
}
#[test]
fn request_header_is_explicit_and_rejects_invalid_lengths_and_ids() {
    let id = RequestId::from_raw(0x12345678).unwrap();
    let header = rpc::request_header(id, 3, 0);
    assert_eq!(&header[..4], &[0x78, 0x56, 0x34, 0x12]);
    let request = rpc::RpcRequest::decode(&header, 0).unwrap();
    assert_eq!((request.id, request.opcode, request.len), (id, 3, 0));
    assert!(rpc::RpcRequest::decode(&header, 1).is_none());
    assert!(rpc::RpcRequest::decode(&[0; 12], 0).is_none());
}
#[test]
fn routing_metadata_does_not_hide_a_per_call_payload_pool() {
    assert!(core::mem::size_of::<RpcTable<2, 8>>() <= 1024);
}
