#![forbid(unsafe_code)]
pub const COUNT:usize=12;
pub const WAIT_TICKS:u32=20;
pub const WRAP_SEED:u32=u32::MAX-15;
pub const DEPTH:usize=8;
pub const MAX_PAYLOAD:usize=512;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind{Send,Packet,Raw,Log}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Case(pub usize);
impl Case{
    pub fn new(index:usize)->Option<Self>{(index<COUNT).then_some(Self(index))}
    pub fn parse(command:&[u8])->Option<Self>{
        let digits=command.strip_prefix(b"queue-wrap ")?;
        if digits.is_empty()||digits.len()>2||(digits.len()>1&&digits[0]==b'0'){return None;}
        let mut value=0;for digit in digits{if !digit.is_ascii_digit(){return None;}value=value*10+(digit-b'0')as usize;}
        Self::new(value)
    }
    pub fn kind(self)->Kind{match self.0/3{0=>Kind::Send,1=>Kind::Packet,2=>Kind::Raw,_=>Kind::Log}}
    pub fn name(self)->&'static str{match self.kind(){Kind::Send=>"send",Kind::Packet=>"packet",Kind::Raw=>"raw",Kind::Log=>"log"}}
    pub fn operation(self)->u32{match self.kind(){Kind::Send=>6,Kind::Packet=>7,Kind::Raw=>22,Kind::Log=>20}}
    pub fn slot(self)->usize{usize::from(self.kind()==Kind::Log)}
    pub fn edge(self,round:usize)->i32{assert!(round<2);if round==0{self.0 as i32%3-1}else{-1}}
    pub fn success(self,round:usize)->bool{self.edge(round)==-1}
    pub fn status(self,round:usize)->u32{if self.success(round){0}else if self.kind()==Kind::Send{15}else{8}}
    pub fn value(self,round:usize)->u32{if self.success(round)&&self.kind()!=Kind::Send{3}else{0}}
    pub fn timed_out(self)->u32{u32::from(!self.success(0))}
    pub fn queued_after(self,round:usize)->u32{
        if self.kind()==Kind::Send{DEPTH as u32-1+u32::from(self.success(round))}else{u32::from(!self.success(round))}
    }
    pub fn payload(self,round:usize)->[u8;3]{assert!(round<2);[0x71,round as u8,0xA3]}
    pub fn tag(self,round:usize)->u32{assert!(round<2);0xAA00+round as u32}
    pub fn filler_tag(round:usize,rank:usize)->u32{assert!(round<2&&rank<DEPTH);0xF000+round as u32*16+rank as u32}
    pub fn filler(round:usize,rank:usize)->[u8;3]{assert!(round<2&&rank<DEPTH);[0xF0,round as u8,rank as u8]}
    pub fn totals(self)->u32{if self.kind()==Kind::Send{(DEPTH*2+2)as u32-self.timed_out()}else{2}}
}
