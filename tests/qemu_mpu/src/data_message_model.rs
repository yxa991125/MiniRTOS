//! Test-only statistics copied from real reads, never a mutable bank alias.
#![forbid(unsafe_code)]
use core::{cell::RefCell,ops::{Deref,DerefMut}};
use cortex_m::interrupt::{Mutex,free};
#[path="../../../src/task/message.rs"] mod model;
pub use model::*;
static OBSERVED:Mutex<RefCell<[Option<ChannelStats>;16]>>=Mutex::new(RefCell::new([None;16]));
#[repr(transparent)]
pub struct MessageBank<const O:usize,const S:usize,const B:usize>(model::MessageBank<O,S,B>);
impl<const O:usize,const S:usize,const B:usize> MessageBank<O,S,B>{
    pub const fn new()->Self{Self(model::MessageBank::new())}
    pub fn stats(&self,slot:usize)->Result<ChannelStats,MessageError>{let result=self.0.stats(slot);
        if let Ok(stats)=result{free(|cs|OBSERVED.borrow(cs).borrow_mut()[slot]=Some(stats));}result}
}
impl<const O:usize,const S:usize,const B:usize> Deref for MessageBank<O,S,B>{type Target=model::MessageBank<O,S,B>;fn deref(&self)->&Self::Target{&self.0}}
impl<const O:usize,const S:usize,const B:usize> DerefMut for MessageBank<O,S,B>{fn deref_mut(&mut self)->&mut Self::Target{&mut self.0}}
pub fn stats()->[ChannelStats;6]{free(|cs|{let s=OBSERVED.borrow(cs).borrow();core::array::from_fn(|i|s[i+4].unwrap())})}
