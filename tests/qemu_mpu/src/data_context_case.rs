#![forbid(unsafe_code)]
pub const FORMS:usize=7;
pub const ROWS:usize=52;
pub const OPERATIONS:[u8;FORMS]=[7,22,20,13,10,12,21];
pub const BYTES:[usize;FORMS]=[11,3,3,3,15,11,24];
pub const HANDLES:[u32;FORMS]=[0xC0010204,0xC0010204,0xC0010605,0xC0010303,0xC0010206,0xC0010209,0xC0010605];
pub const GPR:[u32;8]=[0x52000000,0x52010101,0x52020202,0x52030303,0x52040404,0x52050505,0x52060606,0x52070707];
pub fn fp(index:usize)->u32{0x3E100000+index as u32*0x10101}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Case(pub u8);
impl Case{
    pub fn parse(bytes:&[u8])->Option<Self>{Self::parse_kind(bytes,false)}
    pub fn parse_kind(bytes:&[u8],errors:bool)->Option<Self>{let prefix:&[u8]=if errors{b"data-errors "}else{b"data-context "};let i=bytes.strip_prefix(prefix)?;
        (i.len()==1&&i[0]>=b'0'&&i[0]<=b'3').then(||Self(i[0]-b'0'))}
    pub const fn floating(self)->bool{self.0&2!=0}
    pub const fn padding(self)->usize{(self.0 as usize&1)*4}
    pub const fn hardware(self)->usize{if self.floating(){104}else{32}}
    pub const fn control(self)->u32{if self.floating(){7}else{3}}
    pub const fn exc_return(self)->u32{if self.floating(){0xFFFFFFED}else{0xFFFFFFFD}}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Row(pub usize);
impl Row{
    pub fn new(index:usize)->Option<Self>{(index<ROWS).then_some(Self(index))}
    pub const fn form(self)->usize{if self.0<48{self.0/8}else{6}}
    pub const fn phase(self)->usize{if self.0<48{self.0%8/4}else{0}}
    pub const fn edge(self)->usize{self.0%4}
    pub const fn legal(self)->bool{self.edge()%2==0}
    pub const fn blocked(self)->bool{self.phase()==1&&self.legal()}
    pub const fn bytes(self)->usize{BYTES[self.form()]}
    pub const fn operation(self)->u8{OPERATIONS[self.form()]}
    pub const fn handle(self)->u32{HANDLES[self.form()]}
    pub const fn field(self)->usize{if self.form()==5{1}else{0}}
    pub const fn request_bytes(self)->usize{if self.form()==5{20}else if self.form()==6{8}else{16}}
    pub const fn mode(self)->(u32,u32){if self.phase()==0{(0,0)}else if self.edge()<2{(1,100)}else{(2,0)}}
    pub const fn data(self)->[u8;3]{[self.0 as u8,0x5A,0xC3]}
    pub const fn tag(self)->u32{0xAB00+self.0 as u32}
    pub const fn opcode(self)->u32{0xD000+self.0 as u32}
    pub const fn status(self)->u32{if self.legal(){0}else{7}}
    pub const fn value(self)->u32{if !self.legal(){0}else if self.form()==6{24}else{3}}
    pub fn target(self,c:Case,frame:usize)->Option<usize>{match self.edge(){
        0=>frame.checked_sub(104+self.bytes()),1=>frame.checked_sub(103+self.bytes()),
        2=>frame.checked_add(c.hardware()+c.padding()),_=>frame.checked_add(c.hardware()+c.padding()-1)}}
    pub fn request(self,id:u32)->[u32;5]{let(m,t)=self.mode();if self.form()==5{[id,0,self.bytes()as u32,m,t]}else{[0,self.bytes()as u32,m,t,0]}}
}
#[repr(C)]
pub struct Packet{
    pub context:u32,pub index:u32,pub floating:u32,pub padding:u32,pub selector:u32,pub handle:u32,
    pub bytes:u32,pub field:u32,pub request_bytes:u32,pub request:[u32;5],pub output:u32,
    pub status:u32,pub value:u32,pub control:u32,pub sp:u32,pub gpr:[u32;8],pub fp:[u32;33],pub copied:[u8;32],pub recoveries:u32,
}
