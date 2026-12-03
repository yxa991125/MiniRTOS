#![forbid(unsafe_code)]

pub const COUNT: usize = 12;
pub const WAIT_TICKS: u32 = 20;
pub const WRAP_SEED:u32=u32::MAX-15;
pub const REWAIT_COUNT: usize = 4;
pub const REWAIT_TX_BYTES: u32 = 2052;
pub const REWAIT_CHECKSUM: u32 = 184587;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Read, Write, RxReady, TxReady }
#[derive(Clone, Copy)]
pub struct Case(pub usize);
impl Case {
    pub fn new(index: usize) -> Option<Self> { (index < COUNT).then_some(Self(index)) }
    pub fn kind(self) -> Kind {
        match self.0 / 3 { 0 => Kind::Read, 1 => Kind::Write, 2 => Kind::RxReady, _ => Kind::TxReady }
    }
    pub fn name(self) -> &'static str {
        match self.kind() { Kind::Read => "read", Kind::Write => "write", Kind::RxReady => "rx-ready", Kind::TxReady => "tx-ready" }
    }
    pub fn edge(self) -> i32 { (self.0 % 3) as i32 - 1 }
    pub fn event(self, deadline: u32) -> u32 { deadline.wrapping_add(self.edge() as u32) }
    pub fn success(self) -> bool { self.0 % 3 == 0 }
    pub fn tx(self) -> bool { matches!(self.kind(), Kind::Write | Kind::TxReady) }
    pub fn status(self) -> u32 { if self.success() {0} else if self.kind() == Kind::Write {15} else {8} }
    pub fn value(self) -> u32 {
        if !self.success() {0} else { match self.kind() { Kind::Read => 1, Kind::Write => 4, _ => 0 } }
    }
    pub fn io_after(self) -> usize {
        if self.tx() {960 + if self.kind() == Kind::Write && self.success() {4} else {0}}
        else if self.kind() == Kind::Read && self.success() {0} else {1}
    }
}

#[derive(Clone, Copy)]
pub struct RewaitCase(pub usize);
impl RewaitCase {
    pub fn new(index:usize)->Option<Self> {(index<REWAIT_COUNT).then_some(Self(index))}
    pub fn kind(self)->Kind {Case(self.0*3).kind()}
    pub fn name(self)->&'static str {Case(self.0*3).name()}
    pub fn tx(self)->bool {Case(self.0*3).tx()}
    pub fn old_status(self)->u32 {if self.kind()==Kind::Write {15}else{8}}
    pub fn value(self)->u32 {Case(self.0*3).value()}
    pub fn wire_bytes(self)->usize {if self.tx(){1024+if self.kind()==Kind::Write{4}else{0}}else{0}}
    pub fn wire_byte(self,index:usize)->u8 {
        assert!(index<self.wire_bytes());
        if index<1024 {0x5A}else{b"NEW!"[index-1024]}
    }
    pub fn late_byte(self)->u8 {0xD0+self.0 as u8}
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct WrapCase(pub usize);
impl WrapCase {
    pub fn new(index:usize)->Option<Self>{(index<COUNT).then_some(Self(index))}
    pub fn parse(command:&[u8])->Option<Self>{
        let digits=command.strip_prefix(b"uart-wrap ")?;
        if digits.is_empty()||digits.len()>2||(digits.len()>1&&digits[0]==b'0'){return None;}
        let mut index=0;
        for digit in digits{if !digit.is_ascii_digit(){return None;}index=index*10+(digit-b'0') as usize;}
        Self::new(index)
    }
    pub fn phase(self,phase:usize)->Option<Case>{match phase{0=>Some(Case(self.0)),1=>Some(Case(self.0/3*3)),_=>None}}
    pub fn kind(self)->Kind{Case(self.0).kind()}
    pub fn timed_out(self)->u32{u32::from(!Case(self.0).success())}
    pub fn wire_bytes(self)->usize{match self.kind(){Kind::Write=>2056,Kind::TxReady=>2048,_=>0}}
    pub fn wire_byte(self,index:usize)->u8{
        assert!(index<self.wire_bytes());let phase_bytes=if self.kind()==Kind::Write{1028}else{1024};
        let offset=index%phase_bytes;
        if offset<1024{0x5A}else if index<phase_bytes&&!Case(self.0).success(){b"NEXT"[offset-1024]}else{b"EDGE"[offset-1024]}
    }
    pub fn checksum(self)->u32{(0..self.wire_bytes()).map(|i|self.wire_byte(i) as u32).sum()}
}
