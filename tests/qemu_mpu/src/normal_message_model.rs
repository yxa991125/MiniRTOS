//! Q-only statistics observation, without pointers or new task authority.
#![forbid(unsafe_code)]
use core::{cell::RefCell,ops::{Deref,DerefMut}};
use cortex_m::interrupt::{free,Mutex};
#[path="../../../src/task/message.rs"]
mod model;
pub use model::*;
static LOG_STATS:Mutex<RefCell<Option<ChannelStats>>>=Mutex::new(RefCell::new(None));
#[repr(transparent)]
pub struct MessageBank<const O:usize,const S:usize,const B:usize>(model::MessageBank<O,S,B>);
impl<const O:usize,const S:usize,const B:usize> MessageBank<O,S,B>{
    pub const fn new()->Self{Self(model::MessageBank::new())}
    pub fn stats(&self,slot:usize)->Result<ChannelStats,MessageError>{let result=self.0.stats(slot);
        if slot==9{if let Ok(stats)=result{free(|cs|*LOG_STATS.borrow(cs).borrow_mut()=Some(stats));}}result
    }
}
impl<const O:usize,const S:usize,const B:usize> Deref for MessageBank<O,S,B>{type Target=model::MessageBank<O,S,B>;fn deref(&self)->&Self::Target{&self.0}}
impl<const O:usize,const S:usize,const B:usize> DerefMut for MessageBank<O,S,B>{fn deref_mut(&mut self)->&mut Self::Target{&mut self.0}}
pub fn log_stats()->ChannelStats{free(|cs|LOG_STATS.borrow(cs).borrow().unwrap())}
