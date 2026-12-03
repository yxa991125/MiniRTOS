#![forbid(unsafe_code)]
pub const COUNT: usize = 6;
pub const WAIT_TICKS: u32 = 20;
pub const REQUEST_DEPTH: usize = 2;
pub const REQUEST_BYTES: usize = 16;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Mode { Finite, Forever, Poll, Zero }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Case(pub usize);
impl Case {
    pub fn new(index:usize)->Option<Self>{(index<COUNT).then_some(Self(index))}
    pub fn parse(command:&[u8])->Option<Self>{match command.strip_prefix(b"rpc-submit ")? {
        [digit @ b'0'..=b'5']=>Self::new((digit-b'0') as usize),_=>None,
    }}
    pub fn mode(self)->Mode{match self.0{0..=2=>Mode::Finite,3=>Mode::Forever,4=>Mode::Poll,_=>Mode::Zero}}
    pub fn immediate(self)->bool{self.0>=4}
    pub fn phases(self)->usize{if self.immediate(){1}else{2}}
    pub fn recovery(self,round:usize)->bool{self.immediate()||round==1}
    pub fn finite(self,round:usize)->bool{self.recovery(round)||self.mode()!=Mode::Forever}
    pub fn offset(self,round:usize)->u32{if !self.finite(round){35}else if self.recovery(round){19}else{19+self.0 as u32}}
    pub fn status(self,round:usize)->u32{if !self.recovery(round)&&matches!(self.0,1|2){15}else{0}}
    pub fn primary_id(self,round:usize)->u32{if self.immediate(){if self.0==5{5}else{4}}else{3+round as u32*3}}
    pub fn fill_id(self,round:usize,rank:usize)->u32{1+round as u32*3+rank as u32}
    pub fn opcode(self,round:usize)->u32{0x80+u32::from(self.recovery(round))}
    pub fn timed_out(self)->u32{u32::from(matches!(self.0,1|2))}
    pub fn declined(self)->usize{match self.0{1|2|4=>1,5=>2,_=>0}}
    pub fn started(self)->u32{self.phases() as u32*3}
    pub fn stale(self)->u32{if self.immediate(){3+self.declined() as u32}else{7}}
    pub fn deferred(self)->usize{usize::from(self.0==1)}
}
