//! Q-only safe forwarding; records are copied after every production mutation.
#![forbid(unsafe_code)]
use core::{cell::RefCell,ops::Deref};
use cortex_m::interrupt::{free,Mutex};
use crate::task::{message,service_policy};
#[path="../../../src/task/rpc.rs"]
mod model;
pub use model::*;
struct Observed{current:[Option<Call>;8],saved:[Option<Call>;8],configured:bool}
static OBSERVED:Mutex<RefCell<Observed>>=Mutex::new(RefCell::new(Observed{current:[None;8],saved:[None;8],configured:false}));
#[repr(transparent)]
pub struct RpcTable<const S:usize,const T:usize>(model::RpcTable<S,T>);
impl<const S:usize,const T:usize> RpcTable<S,T>{
    pub const fn new()->Self{Self(model::RpcTable::new())}
    fn publish(&self){assert_eq!((S,T),(2,8));free(|cs|{let mut observed=OBSERVED.borrow(cs).borrow_mut();
        for(pid,call)in observed.current.iter_mut().enumerate(){*call=self.0.call(pid);}
    });}
    pub fn configure(&mut self,specs:&[RpcSpec]){
        self.0.configure(specs);self.publish();free(|cs|{let mut observed=OBSERVED.borrow(cs).borrow_mut();assert!(!observed.configured);observed.configured=true;});
    }
    pub fn reserve(&mut self,client:usize,slot:usize,opcode:u32)->Result<RequestId,RpcError>{let result=self.0.reserve(client,slot,opcode);self.publish();result}
    pub fn submitted(&mut self,client:usize,id:RequestId){self.0.submitted(client,id);self.publish();}
    pub fn accepted(&mut self,server:usize,slot:usize,id:RequestId)->Result<(),RpcError>{let result=self.0.accepted(server,slot,id);self.publish();result}
    pub fn replied(&mut self,client:usize){self.0.replied(client);self.publish();}
    pub fn clear(&mut self,client:usize,id:RequestId)->Result<Call,RpcError>{let result=self.0.clear(client,id);self.publish();result}
}
// No DerefMut: a new production mutator must be explicitly forwarded/observed.
impl<const S:usize,const T:usize> Deref for RpcTable<S,T>{type Target=model::RpcTable<S,T>;fn deref(&self)->&Self::Target{&self.0}}
pub fn capture(){free(|cs|{let mut observed=OBSERVED.borrow(cs).borrow_mut();assert!(observed.configured);
    for pid in 0..8{observed.saved[pid]=observed.current[pid];}
});}
pub fn unchanged()->bool{free(|cs|{let observed=OBSERVED.borrow(cs).borrow();observed.configured&&observed.current==observed.saved})}
pub fn clean()->bool{free(|cs|{let observed=OBSERVED.borrow(cs).borrow();observed.configured&&observed.current.iter().all(Option::is_none)})}
