#![forbid(unsafe_code)]
pub const COUNT:usize=4;
pub const WAIT_TICKS:u32=20;
pub const WRAP_SEED:u32=u32::MAX-15;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Case(pub usize);
impl Case{
    pub fn new(index:usize)->Option<Self>{(index<COUNT).then_some(Self(index))}
    pub fn parse(command:&[u8])->Option<Self>{let digits=command.strip_prefix(b"wait-wrap ")?;if digits.len()!=1||!digits[0].is_ascii_digit(){return None;}Self::new((digits[0]-b'0')as usize)}
    pub fn sleep(self)->bool{self.0==3}
    pub fn name(self)->&'static str{if self.sleep(){"sleep"}else{"signal"}}
    pub fn operation(self)->u32{if self.sleep(){2}else{4}}
    pub fn edge(self,round:usize)->i32{assert!(round<2);if self.sleep(){0}else if round==0{self.0 as i32-1}else{-1}}
    pub fn success(self,round:usize)->bool{self.sleep()||self.edge(round)==-1}
    pub fn status(self,round:usize)->u32{if self.success(round){0}else{8}}
    pub fn timed_out(self)->u32{u32::from(!self.success(0))}
    pub fn waits(self)->u32{if self.sleep(){0}else{2}}
    pub fn gives(self)->usize{if self.sleep(){0}else{6}}
    pub fn wakes(self)->usize{if self.sleep(){2}else{0}}
}
