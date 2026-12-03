#![forbid(unsafe_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Case { pub index:u8 }
pub const COUNT:u8=4;
pub const ROUNDS:u32=64;
impl Case {
    pub const fn from_index(index:u8)->Option<Self> {if index<COUNT {Some(Self{index})}else{None}}
    pub fn parse(command:&[u8])->Option<Self> {
        let digit=command.strip_prefix(b"irq-context ")?;
        if digit.len()!=1 || !digit[0].is_ascii_digit(){return None;}
        Self::from_index(digit[0]-b'0')
    }
    pub const fn floating(self)->bool {self.index&2!=0}
    pub const fn padding(self)->u32 {if self.index&1!=0 {4}else{0}}
    pub const fn bytes(self)->u32 {if self.floating(){104}else{32}}
    pub const fn name(self)->&'static str {
        match self.index {0=>"basic-aligned",1=>"basic-padded",2=>"fp-aligned",_=>"fp-padded"}
    }
}
pub const fn gpr(role:u32,index:usize)->u32 {
    (if role==1 {0x41000000u32}else{0x52000000}).wrapping_add(index as u32*0x10101)
}
pub const fn fp(index:usize)->u32 {0x3F100000u32.wrapping_add(index as u32*0x10101)}
pub const fn kernel_fp(index:usize)->u32 {0x71000000u32.wrapping_add(index as u32*0x10101)}
#[derive(Clone, Copy)]
#[repr(C)]
pub struct State {
    pub initial:[u32;8],
    pub initial_fp:[u32;33],
    pub actual:[u32;8],
    pub actual_fp:[u32;33],
    pub rounds:u32,
    pub irq_seen:u32,
    pub control:u32,
    pub status:u32,
    pub forged:u32,
    pub padding:u32,
    pub initial_control:u32,
    pub argument:u32,
}
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Packet {
    pub before_msp:u32,
    pub after_msp:u32,
    pub entry_sp:u32,
    pub exc_return:u32,
    pub xpsr:u32,
    pub active:u32,
    pub ipsr:u32,
    pub count:u32,
    pub control_before:u32,
    pub fp_after:[u32;17],
    pub thread_parent:u32,
    pub pid:u32,
    pub rejected:u32,
    pub expected_count:u32,
}
const _: ()=assert!(core::mem::size_of::<State>()==360);
const _: ()=assert!(core::mem::offset_of!(State,actual)==164);
const _: ()=assert!(core::mem::offset_of!(State,actual_fp)==196);
const _: ()=assert!(core::mem::offset_of!(State,rounds)==328);
const _: ()=assert!(core::mem::offset_of!(State,irq_seen)==332);
const _: ()=assert!(core::mem::offset_of!(State,initial_control)==352);
const _: ()=assert!(core::mem::size_of::<Packet>()==120);
const _: ()=assert!(core::mem::offset_of!(Packet,fp_after)==36);
const _: ()=assert!(core::mem::offset_of!(Packet,expected_count)==116);
