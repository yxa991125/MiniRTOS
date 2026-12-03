#![forbid(unsafe_code)]
pub const COUNT: usize = 6;
pub const WAIT_TICKS: u32 = 20;
pub const WRAP_SEED: u32 = u32::MAX - 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Program { pub first: usize, pub end: usize }
impl Program {
    pub const fn full() -> Self { Self { first: 0, end: COUNT } }
    pub fn wrapping(index: usize) -> Option<Self> {
        if index >= 3 { return None; }
        Some(Self { first: index * 2, end: index * 2 + 2 })
    }
    pub fn parse_wrap(command: &[u8]) -> Option<Self> {
        let digit = command.strip_prefix(b"rpc-wrap ")?;
        match digit { [b'0'..=b'2'] => Self::wrapping((digit[0] - b'0') as usize), _ => None }
    }
    pub fn phases(self) -> usize { self.end - self.first }
    pub fn boundaries(self) -> usize { self.phases() / 2 }
    pub fn deferred(self) -> usize { usize::from(self.first <= 2 && self.end > 2) }
    pub fn timed_out(self) -> u32 {
        (self.first..self.end).filter(|i| !Case(*i).success()).count() as u32
    }
    pub fn stale(self) -> u32 { self.boundaries() as u32 * 3 + self.timed_out() }
}

#[derive(Clone, Copy)]
pub struct TickAudit { pub last: u32, pub ticks: u32, pub wraps: u32, pub valid: bool }
impl TickAudit {
    pub const fn new() -> Self { Self::from_seed(WRAP_SEED) }
    pub const fn from_seed(seed:u32) -> Self { Self { last: seed, ticks: 0, wraps: 0, valid: true } }
    pub fn observe(&mut self, tick: u32) {
        self.valid &= tick == self.last.wrapping_add(1);
        self.wraps += u32::from(self.last == u32::MAX && tick == 0);
        self.ticks += 1;
        self.last = tick;
    }
}
#[derive(Clone,Copy)]
pub struct Case(pub usize);
impl Case {
    pub fn new(index:usize)->Option<Self>{(index<COUNT).then_some(Self(index))}
    pub fn recovery(self)->bool {self.0%2==1}
    pub fn edge(self)->i32 {if self.recovery(){-1}else{(self.0/2) as i32-1}}
    pub fn event(self,deadline:u32)->u32 {deadline.wrapping_add(self.edge() as u32)}
    pub fn success(self)->bool {self.edge()==-1}
    pub fn length(self)->usize {if self.recovery(){4}else{8}}
    pub fn client_status(self)->u32 {if self.success(){0}else{17}}
    pub fn server_status(self)->u32 {if self.success(){0}else{18}}
}
pub fn payload(case:Case,count:u32,out:&mut [u8;8])->usize {
    *out=[0xA0+case.0 as u8,count as u8,0x11,0x22,0x33,0x44,0x55,0x66];
    case.length()
}
