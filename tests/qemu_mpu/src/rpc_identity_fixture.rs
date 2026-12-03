//! Real unprivileged RPC SVCs at the final request ID; no new syscall operation.
use crate::task::{domain::{Domain, F411_DOMAINS}, image::BootImage, protection as gate,
    rpc::{RequestId, RpcError, RpcSpec}, service_policy::{Handle, MAX_SERVICE_OBJECTS, ObjectKind, Operation, PolicyBuilder},
    syscall_abi::{Error, ErrorCode}, wait::Wait};
const REQUEST: Handle = Handle::from_raw(0xC001_0200);
const REPLY: Handle = Handle::from_raw(0xC001_0201);
const CLOCK: Handle = Handle::from_raw(0xC001_0702);
const PAYLOAD: [u8; 4] = [0xA5, 0x5A, 0xC3, 0x3C];
#[repr(C)]
struct ClientState { source: [u8; 4], packet: [u8; 16] }
#[repr(C)]
struct ServerState { effects: u32, packet: [u8; 16] }

pub(super) fn exception() -> u32 {
    let value: u32;
    unsafe { core::arch::asm!("mrs {0}, ipsr", out(reg) value, options(nostack, nomem, preserves_flags)); }
    value
}
fn thread() {
    let control = cortex_m::register::control::read();
    assert!(control.npriv().is_unprivileged() && control.spsel().is_psp());
    assert!(gate::is_unprivileged_thread());
}
fn client(state: &'static mut ClientState) -> ! {
    thread();
    state.source = PAYLOAD;
    let id = gate::rpc_submit(REQUEST, 0xA001, &state.source, Wait::Poll).unwrap();
    assert_eq!(id.raw(), u32::MAX);
    state.source.fill(0);
    assert_eq!(gate::rpc_submit(REQUEST, 0xA002, &state.source, Wait::Poll), Err(Error::new(ErrorCode::Busy)));
    let reply = gate::rpc_wait_reply(REPLY, id, &mut state.packet, Wait::For(20)).unwrap();
    assert_eq!(reply.tag, id.raw());
    assert_eq!(reply.payload(&state.packet), Some(&1u32.to_le_bytes()[..]));
    assert_eq!(gate::rpc_wait_reply(REPLY, id, &mut state.packet, Wait::Poll), Err(Error::new(ErrorCode::StaleRequest)));
    for (opcode, wait) in [(0xA003, Wait::Poll), (0xA004, Wait::For(1)), (0xA005, Wait::Forever)] {
        assert_eq!(gate::rpc_submit(REQUEST, opcode, &state.source, wait), Err(Error::new(ErrorCode::Capacity)));
    }
    // Let the server finish its reply call, and require a real SysTick/PendSV.
    gate::clock_sleep(CLOCK, 1).unwrap();
    thread();
    assert_eq!(reply.payload(&state.packet), Some(&1u32.to_le_bytes()[..]));
    gate::call(gate::PROBE_RESULT, 0, 0, 0);
    panic!("result returned")
}
fn server(state: &'static mut ServerState) -> ! {
    thread();
    let request = gate::rpc_accept(REQUEST, &mut state.packet, Wait::Poll).unwrap();
    assert_eq!((request.id.raw(), request.opcode), (u32::MAX, 0xA001));
    assert_eq!(request.payload(&state.packet), Some(&PAYLOAD[..]));
    state.effects += 1;
    assert_eq!(state.effects, 1);
    gate::rpc_reply(REPLY, request.id, &state.effects.to_le_bytes()).unwrap();
    loop { gate::clock_sleep(CLOCK, 1000).unwrap(); }
}
pub fn run() -> ! {
    let prepared = crate::kernel::prepare_start_with_systick().unwrap();
    let mut client_domain = F411_DOMAINS[1];
    let mut server_domain = F411_DOMAINS[3];
    client_domain.permissions = Domain::PROBE | Domain::CLOCK;
    server_domain.permissions = Domain::PROBE | Domain::CLOCK;
    let images = [unsafe { BootImage::zeroed(client_domain, 1, client).unwrap() },
                  unsafe { BootImage::zeroed(server_domain, 2, server).unwrap() }];
    let pids = crate::task::scheduler::preview_boot_images(&images).unwrap();
    assert_eq!(pids, [1, 2]);
    let mut b = PolicyBuilder::<MAX_SERVICE_OBJECTS, 8>::new();
    b.define(0, ObjectKind::MessageQueue).unwrap();
    b.define(1, ObjectKind::MessageQueue).unwrap();
    b.define(2, ObjectKind::Clock).unwrap();
    for (pid, handle, operation) in [(1, REQUEST, Operation::RpcSubmit), (1, REPLY, Operation::RpcWait),
        (2, REQUEST, Operation::RpcAccept), (2, REPLY, Operation::RpcReply),
        (1, CLOCK, Operation::ClockSleep), (2, CLOCK, Operation::ClockSleep)] {
        b.grant(pid, handle, operation).unwrap();
    }
    let channels = [gate::ChannelSpec { slot: 0, depth: 1, max_payload: 4 },
                    gate::ChannelSpec { slot: 1, depth: 1, max_payload: 4 }];
    let specs = [RpcSpec { request: 0, reply: 1, server: 2, clients: 1 << 1 }];
    gate::create_boot_system_with_rpc(&images, &pids, b.finish(), &channels, &specs).unwrap();
    crate::trusted_stack::assert_boundary("rpc-identity");
    crate::kernel::start_prepared(prepared)
}
pub fn emit() -> bool {
    let o = crate::rpc_identity_model::observation();
    let last = RequestId::from_raw(u32::MAX).unwrap();
    let expected = [Some((0xA001, Ok(last))), Some((0xA002, Err(RpcError::Busy))),
        Some((0xA003, Err(RpcError::Capacity))), Some((0xA004, Err(RpcError::Capacity))),
        Some((0xA005, Err(RpcError::Capacity)))];
    let (queues, zero, stats, pending) = gate::rpc_identity_storage();
    let tick = crate::timer::systick::now();
    let switches = crate::task::scheduler::trace_counters().context_switches;
    let valid = o.seeds==1 && o.attempt_count==5 && o.attempts==expected && o.stages==[u32::MAX; 4]
        && o.live_calls==0 && queues==[0, 0] && zero && pending==0
        && (stats.started,stats.granted,stats.timed_out,stats.failed)==(1,1,0,0) && tick>0 && switches>=4;
    cortex_m_semihosting::hprintln!("RPC_IDENTITY_COMMIT id={} client=1 service=0 opcode=40961 submitted=1", o.stages[0]);
    cortex_m_semihosting::hprintln!("RPC_IDENTITY_EXECUTION id={} server=2 accepted=1 response_counter=1 client_checked=true", o.stages[1]);
    cortex_m_semihosting::hprintln!("RPC_IDENTITY_CONSUME id={} replied=1 consumed=1 client=1", o.stages[3]);
    cortex_m_semihosting::hprintln!("RPC_IDENTITY_RESULT last=4294967295 attempts={} busy=1 capacity=3 active={} queue={} mailbox={} copies_zero={} pending={} started={} granted={} timed_out={} failed={} tick={} switches={} valid={}",
        o.attempt_count,o.live_calls,queues[0],queues[1],zero,pending,stats.started,stats.granted,stats.timed_out,stats.failed,tick,switches,valid);
    valid
}
