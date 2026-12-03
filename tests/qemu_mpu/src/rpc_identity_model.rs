//! Q-only forwarding of real routing mutations, with one trusted boot seed.
#![forbid(unsafe_code)]
use core::{cell::RefCell, ops::Deref};
use cortex_m::interrupt::{free, Mutex};
use crate::task::{message, service_policy};
#[path = "../../../src/task/rpc.rs"]
mod model;
pub use model::*;

#[derive(Clone, Copy)]
pub struct Observation {
    pub seeds: usize,
    pub attempts: [Option<(u32, Result<RequestId, RpcError>)>; 5],
    pub attempt_count: usize,
    pub stages: [u32; 4],
    pub live_calls: usize,
}
static OBSERVED: Mutex<RefCell<Observation>> = Mutex::new(RefCell::new(Observation {
    seeds: 0, attempts: [None; 5], attempt_count: 0, stages: [0; 4], live_calls: 0,
}));

pub struct RpcTable<const S: usize, const T: usize>(model::RpcTable<S, T>);
impl<const S: usize, const T: usize> RpcTable<S, T> {
    pub const fn new() -> Self { Self(model::RpcTable::new()) }
    fn publish(&self) {
        free(|cs| OBSERVED.borrow(cs).borrow_mut().live_calls = (0..T).filter(|&p| self.0.call(p).is_some()).count());
    }
    pub fn configure(&mut self, specs: &[RpcSpec]) {
        assert!(!cortex_m::register::control::read().npriv().is_unprivileged());
        assert_eq!(crate::rpc_identity_fixture::exception(), 0);
        assert_eq!((S, T), (2, 8));
        assert_eq!(specs, &[RpcSpec { request: 0, reply: 1, server: 2, clients: 1 << 1 }]);
        self.0.configure(specs);
        self.0.seed_identity_for_test(u32::MAX - 1);
        free(|cs| {
            let mut o = OBSERVED.borrow(cs).borrow_mut();
            assert_eq!(o.seeds, 0);
            o.seeds = 1;
        });
        self.publish();
        cortex_m_semihosting::hprintln!("RPC_IDENTITY_START seed=4294967294 trusted_boot=true public_reset=false actors=2");
    }
    pub fn reserve(&mut self, client: usize, slot: usize, opcode: u32) -> Result<RequestId, RpcError> {
        assert_eq!((client, slot), (1, 0));
        let result = self.0.reserve(client, slot, opcode);
        free(|cs| {
            let mut o = OBSERVED.borrow(cs).borrow_mut();
            let index = o.attempt_count;
            o.attempts[index] = Some((opcode, result));
            o.attempt_count += 1;
        });
        self.publish();
        result
    }
    pub fn submitted(&mut self, client: usize, id: RequestId) {
        self.0.submitted(client, id);
        assert_eq!(client, 1);
        self.stage(0, id);
    }
    pub fn accepted(&mut self, server: usize, slot: usize, id: RequestId) -> Result<(), RpcError> {
        let result = self.0.accepted(server, slot, id);
        assert_eq!((server, slot), (2, 0));
        if result.is_ok() { self.stage(1, id); }
        result
    }
    pub fn replied(&mut self, client: usize) {
        let id = self.0.call(client).unwrap().id;
        self.0.replied(client);
        assert_eq!(client, 1);
        self.stage(2, id);
    }
    pub fn clear(&mut self, client: usize, id: RequestId) -> Result<Call, RpcError> {
        let result = self.0.clear(client, id);
        if let Ok(call) = result {
            assert_eq!((client, call.phase), (1, Phase::Replied));
            self.stage(3, id);
        }
        result
    }
    fn stage(&self, index: usize, id: RequestId) {
        free(|cs| {
            let mut o = OBSERVED.borrow(cs).borrow_mut();
            assert_eq!(o.stages[index], 0);
            o.stages[index] = id.raw();
        });
        self.publish();
    }
}
// As in the normal RPC observer, no DerefMut can bypass mutation forwarding.
impl<const S: usize, const T: usize> Deref for RpcTable<S, T> {
    type Target = model::RpcTable<S, T>;
    fn deref(&self) -> &Self::Target { &self.0 }
}
pub fn observation() -> Observation { free(|cs| *OBSERVED.borrow(cs).borrow()) }
