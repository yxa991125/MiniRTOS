#![forbid(unsafe_code)]

pub const ROLES: [&str; 5] = ["command", "rx", "tx", "health", "sender"];
pub const COUNT: usize = 42;
pub const MAGIC: u32 = 0x4358_0100;

#[derive(Clone, Copy)]
pub struct Case { pub role: usize, pub index: usize }
impl Case {
    pub fn new(role: usize, index: usize) -> Option<Self> {
        (role < 5 && index < if role == 2 {10} else {8}).then_some(Self {role,index})
    }
    pub fn name(self) -> &'static str {
        match self.index {0=>"yield",1=>"signal-wait",2=>"signal-give",3=>"rx-ready",
            4=>"drain",5=>"log-inspect",6=>"probe-scalar",7=>"legacy-now",8=>"raw-log",_=>"raw-mailbox"}
    }
    pub fn selector(self) -> u32 {
        if self.index==7 {3} else {MAGIC | match self.index {0=>3,1=>4,2=>5,3=>15,4=>18,5=>21,6=>240,_=>22}}
    }
    pub fn handle(self) -> u32 {
        match self.index {0..=2=>0xC001_0700,3..=4=>0xC001_0301,5|8=>0xC001_0609,
            9=>0xC001_0207,_=>0}
    }
    pub fn request_bytes(self) -> usize {
        match self.index {1|3|5=>8,4|6=>4,8|9=>16,_=>0}
    }
    pub fn status(self) -> u32 {
        match self.index {1|2|8=>5,6=>2,7=>u32::MAX,_=>3}
    }
}

pub const REQUEST_COUNT: usize = 46;
// Wire operation, normal role, handle, exact outer request size. Host tests
// independently compare this table with the actual ABI and normal policy.
const REQUEST_OPERATIONS: [(u8, usize, u32, usize); 23] = [
    (1, 0, 0xC001_0700, 0),
    (2, 0, 0xC001_0700, 4),
    (6, 1, 0xC001_0205, 20),
    (7, 0, 0xC001_0205, 16),
    (8, 0, 0xC001_0205, 0),
    (9, 0, 0xC001_0206, 20),
    (10, 1, 0xC001_020A, 16),
    (11, 1, 0xC001_020B, 12),
    (12, 0, 0xC001_0207, 20),
    (13, 1, 0xC001_0301, 16),
    (14, 2, 0xC001_0301, 16),
    (16, 2, 0xC001_0301, 12),
    (17, 1, 0xC001_0301, 8),
    (19, 1, 0xC001_0609, 8),
    (20, 2, 0xC001_0609, 16),
    (22, 2, 0xC001_0208, 16),
    (23, 3, 0xC001_0504, 0),
    (24, 3, 0xC001_0504, 0),
    (25, 3, 0xC001_0504, 8),
    (26, 3, 0xC001_0504, 8),
    (27, 0, 0xC001_0403, 4),
    (28, 0, 0xC001_0403, 4),
    (29, 3, 0xC001_0504, 8),
];

#[derive(Clone, Copy)]
pub struct RequestCase { pub index: usize }
impl RequestCase {
    pub fn new(index: usize) -> Option<Self> {
        (index < REQUEST_COUNT).then_some(Self { index })
    }
    pub fn for_role(role: usize, ordinal: usize) -> Option<Self> {
        (0..REQUEST_COUNT).filter_map(Self::new).filter(|c| c.role() == role).nth(ordinal)
    }
    pub fn operation(self) -> u8 { REQUEST_OPERATIONS[self.index / 2].0 }
    pub fn role(self) -> usize { REQUEST_OPERATIONS[self.index / 2].1 }
    pub fn handle(self) -> u32 { REQUEST_OPERATIONS[self.index / 2].2 }
    pub fn request_bytes(self) -> usize { REQUEST_OPERATIONS[self.index / 2].3 }
    pub fn selector(self) -> u32 { MAGIC | self.operation() as u32 }
    pub fn is_length(self) -> bool { self.index % 2 == 0 }
    pub fn name(self) -> &'static str { if self.is_length() { "length" } else { "pointer" } }
    pub fn supplied_bytes(self) -> usize { self.request_bytes() + usize::from(self.is_length()) }
    pub fn status(self) -> u32 { if self.is_length() || self.request_bytes() == 0 { 6 } else { 7 } }
    pub fn detail(self) -> u32 { if self.is_length() { self.request_bytes() as u32 } else { 0 } }
}

pub const QUEUE_COUNT: usize = 62;
const QUEUE_STARTS: [usize; 6] = [0,10,20,34,48,62];
#[derive(Clone, Copy)]
pub struct QueueCase { pub index: usize }
impl QueueCase {
    pub fn new(index: usize) -> Option<Self> { (index<QUEUE_COUNT).then_some(Self {index}) }
    pub fn for_group(group: usize, ordinal: usize) -> Option<Self> {
        (group<5 && ordinal<QUEUE_STARTS[group+1]-QUEUE_STARTS[group])
            .then(||Self {index:QUEUE_STARTS[group]+ordinal})
    }
    pub fn group(self) -> usize { (0..5).find(|g|self.index<QUEUE_STARTS[g+1]).unwrap() }
    pub fn kind(self) -> usize { self.index-QUEUE_STARTS[self.group()] }
    pub fn role(self) -> usize { [0,1,0,2,2][self.group()] }
    pub fn operation(self) -> u8 { [6,6,7,22,7][self.group()] }
    pub fn selector(self) -> u32 { MAGIC|self.operation() as u32 }
    pub fn handle(self) -> u32 { [0xC001_0208,0xC001_0205,0xC001_0205,0xC001_0208,0xC001_0208][self.group()] }
    pub fn sending(self) -> bool { self.group()<2 }
    pub fn request_bytes(self) -> usize { if self.sending(){20}else{16} }
    pub fn name(self) -> &'static str {
        let k=self.kind();
        if k<8 {return ["null","one","kernel","peer","guard","mmio","cross-end","wrap"][k]}
        if self.sending() {return if k==8 {"live-frame"}else{"maximum-plus-one"}}
        match k {8=>"flash-output",9=>"live-frame",10=>"saved-prefix",11=>if self.group()==3 {"maximum-plus-one"}else{"short-prefix"},
            12=>if self.group()==3 {"short-head"}else{"maximum-plus-one"},_=>"short-maximum"}
    }
    pub fn frame_offset(self) -> Option<usize> {
        if self.kind()==if self.sending(){8}else{9} {Some(8)}
        else if !self.sending() && self.kind()==10 {Some(136)}else{None}
    }
    pub fn length(self) -> usize {
        if self.sending() {if self.kind()==9 {[513,193][self.group()]}else{8}}
        else {match self.kind() {11=>if self.group()==3 {513}else{7},12=>if self.group()==3 {2}else{521},
            13=>if self.group()==2 {199}else if self.group()==3 {511}else{519},_=>8}}
    }
    pub fn local(self) -> bool { self.kind()>=if self.sending(){9}else{11} }
    pub fn address(self, arena_start:usize, arena_size:usize, guard:usize, local:usize, frame:usize) -> usize {
        if self.local(){return local}
        if let Some(offset)=self.frame_offset(){return (frame+32).checked_sub(offset).unwrap()}
        match self.kind() {0=>0,1=>1,2=>0x2000_0000,3=>0x2001_0000,4=>guard,5=>0x4000_0000,
            6=>arena_start+arena_size-4,7=>0xFFFF_FFFC,_=>0x0800_0000}
    }
    pub fn tag(self) -> u32 { 0x514D_0000|self.index as u32 }
    pub fn status(self) -> u32 {
        if !self.local(){7}else if self.sending() || self.kind()==if self.group()==3 {11}else{12} {6}else{14}
    }
    pub fn detail(self) -> u32 {
        if self.status()==7 {0}else if self.sending() {[512,192][self.group()]}
        else if self.status()==6 {if self.group()==3 {512}else{520}}
        else if self.kind()==11 {8}else if self.group()==2 {200}
        else if self.group()==3 {if self.kind()==12 {3}else{512}}else{520}
    }
}
