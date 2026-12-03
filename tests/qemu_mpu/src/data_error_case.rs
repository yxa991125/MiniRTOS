#![forbid(unsafe_code)]
use crate::data_context_case::{self as base,Case};
pub const ROWS:usize=56;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Row(pub usize);
impl Row{
    pub fn new(index:usize)->Option<Self>{(index<ROWS).then_some(Self(index))}
    const fn base(self)->base::Row{base::Row(self.0)}
    pub const fn form(self)->usize{self.base().form()}
    pub const fn phase(self)->usize{self.base().phase()}
    pub const fn edge(self)->usize{self.base().edge()}
    pub const fn legal(self)->bool{self.base().legal()}
    pub const fn blocked(self)->bool{self.base().blocked()}
    pub const fn bytes(self)->usize{match self.form(){0=>10,1|2=>2,3=>3,4=>14,5=>10,_=>if self.0<52{23}else{25}}}
    pub const fn operation(self)->u8{self.base().operation()}
    pub const fn handle(self)->u32{self.base().handle()}
    pub const fn field(self)->usize{self.base().field()}
    pub const fn request_bytes(self)->usize{self.base().request_bytes()}
    pub const fn mode(self)->(u32,u32){if self.form()==3&&self.phase()==1{(1,2)}else{self.base().mode()}}
    pub const fn data(self)->[u8;3]{self.base().data()}
    pub const fn tag(self)->u32{self.base().tag()}
    pub const fn opcode(self)->u32{self.base().opcode()}
    pub const fn status(self)->u32{
        if self.form()==6{if self.0<52{14}else{6}}else if !self.legal(){7}else if self.form()==3{8}else{14}
    }
    pub const fn value(self)->u32{match self.status(){14=>match self.form(){0|5=>11,1|2=>3,4=>15,_=>24},6=>24,_=>0}}
    pub fn target(self,c:Case,frame:usize)->Option<usize>{match self.edge(){
        0=>frame.checked_sub(104+self.bytes()),1=>frame.checked_sub(103+self.bytes()),
        2=>frame.checked_add(c.hardware()+c.padding()),_=>frame.checked_add(c.hardware()+c.padding()-1)}}
    pub fn request(self,id:u32)->[u32;5]{let(m,t)=self.mode();if self.form()==5{[id,0,self.bytes()as u32,m,t]}else{[0,self.bytes()as u32,m,t,0]}}
}
