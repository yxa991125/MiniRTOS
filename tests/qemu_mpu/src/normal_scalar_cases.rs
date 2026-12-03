#![forbid(unsafe_code)]
pub const COUNT:usize=48;
pub const GROUPS:usize=9;
const START:[usize;10]=[0,4,10,15,24,28,32,38,44,48];
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Case{pub index:usize}
impl Case{
    pub fn new(index:usize)->Option<Self>{(index<COUNT).then_some(Self{index})}
    pub fn group(self)->usize{(0..GROUPS).find(|g|self.index<START[g+1]).unwrap()}
    pub fn kind(self)->usize{self.index-START[self.group()]}
    pub fn role(self)->usize{if self.group()==8{[0,1,2,4][self.kind()]}else{[0,0,0,2,0,3,0,0][self.group()]}}
    pub fn operation(self)->u8{[1,2,8,16,23,24,27,28,24][self.group()]}
    pub fn selector(self)->u32{0x4358_0100|self.operation()as u32}
    pub fn canonical(self)->u32{match self.operation(){1|2=>0xC001_0700,8=>0xC001_0205,16=>0xC001_0301,23|24=>0xC001_0504,_=>0xC001_0403}}
    pub fn bad_request(self)->bool{self.group()==8||self.kind()<4||(self.group()==2||self.group()==3)&&self.kind()==4}
    pub fn handle(self)->u32{let h=self.canonical();if self.group()==8{return h;}match self.kind(){
        0=>h^0x0001_0000,1=>(h&!255)|255,2=>h^0x100,
        3=>if matches!(self.operation(),1|2){0xC001_0504}else{0xC001_0700},
        4 if self.group()==2=>0xC001_0208,4 if self.group()==3=>0xC001_0302,_=>h,
    }}
    pub fn request_bytes(self)->usize{match self.operation(){2|27|28=>4,16=>12,_=>0}}
    pub fn words(self)->[u32;3]{match(self.operation(),self.kind()){
        (2,4)=>[0x8000_0000,0,0],(2,5)=>[u32::MAX,0,0],
        (16,5)=>[0,0,0],(16,6)=>[513,0,0],(16,7)=>[1,3,0],(16,8)=>[1,1,0x8000_0000],
        (27,4)=>[3,0,0],(28,4)=>[101,0,0],(27|28,5)=>[u32::MAX,0,0],_=>[0;3],
    }}
    pub fn status(self)->u32{if self.group()==8{return 3;}match self.kind(){0|1=>4,2|3=>5,4 if self.group()==2||self.group()==3=>3,_=>6}}
    pub fn detail(self)->u32{if self.group()==3&&matches!(self.kind(),5|6){512}else{0}}
    pub fn name(self)->&'static str{if self.group()==8{return "nonmanager";}match self.kind(){
        0=>"prefix",1=>"slot",2=>"kind-tag",3=>"object-kind",4 if self.group()==2||self.group()==3=>"direction",
        _=>match self.operation(){2=>if self.kind()==4{"half-range"}else{"max-ms"},16=>match self.kind(){5=>"zero-space",6=>"long-space",7=>"wait-mode",_=>"wait-range"},_=>if self.kind()==4{"upper-plus-one"}else{"max-value"}},
    }}
    pub fn wire(self)->[u8;12]{let mut bytes=[0;12];for(w,v)in bytes.chunks_exact_mut(4).zip(self.words()){w.copy_from_slice(&v.to_le_bytes());}bytes}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Positive{pub index:usize}
impl Positive{
    pub fn new(index:usize)->Option<Self>{(index<14).then_some(Self{index})}
    pub fn role(self)->usize{if (9..13).contains(&self.index){2}else{0}}
    pub fn operation(self)->u8{match self.index{0=>1,1=>8,2|13=>23,3..=5=>27,6..=8=>28,_=>16}}
    pub fn selector(self)->u32{0x4358_0100|self.operation()as u32}
    pub fn handle(self)->u32{match self.operation(){1=>0xC001_0700,8=>0xC001_0205,23=>0xC001_0504,16=>0xC001_0301,_=>0xC001_0403}}
    pub fn request_bytes(self)->usize{match self.operation(){27|28=>4,16=>12,_=>0}}
    pub fn words(self)->[u32;3]{match self.index{3=>[0;3],4=>[1,0,0],5=>[2,0,0],7=>[100,0,0],9=>[1,0,0],10=>[512,0,0],11=>[512,2,0],12=>[1,1,1],_=>[0;3]}}
    pub fn wire(self)->[u8;12]{let mut bytes=[0;12];for(w,v)in bytes.chunks_exact_mut(4).zip(self.words()){w.copy_from_slice(&v.to_le_bytes());}bytes}
}
