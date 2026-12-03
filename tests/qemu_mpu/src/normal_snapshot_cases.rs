#![forbid(unsafe_code)]
pub const GROUPS:usize=12;
pub const COUNT:usize=144;
pub const POSITIVES:usize=24;
const START:[usize;13]=[0,14,26,37,49,60,72,86,98,109,121,132,144];
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Case{pub index:usize}
impl Case{
    pub fn new(index:usize)->Option<Self>{(index<COUNT).then_some(Self{index})}
    pub fn for_group(group:usize,ordinal:usize)->Option<Self>{(group<GROUPS&&ordinal<START[group+1]-START[group]).then(||Self{index:START[group]+ordinal})}
    pub fn group(self)->usize{(0..GROUPS).find(|g|self.index<START[g+1]).unwrap()}
    pub fn kind(self)->usize{self.index-START[self.group()]}
    pub fn form(self)->usize{self.group()%6}
    pub fn role(self)->usize{if self.group()<6{0}else{3}}
    pub fn operation(self)->u8{[17,25,25,26,26,29][self.form()]}
    pub fn selector(self)->u32{0x4358_0100|self.operation()as u32}
    pub fn handle(self)->u32{if self.form()==0{0xC001_0301}else{0xC001_0504}}
    pub fn bytes(self)->usize{[40,52,36,64,32,32][self.form()]}
    pub fn field(self)->usize{usize::from(self.form()!=0)}
    pub fn argument(self)->u32{
        if self.kind()>=11{return match self.form(){0=>[0,39,41][self.kind()-11],1=>2,3=>u32::MAX-1,5=>8,_=>unreachable!()};}
        [40,0,1,0,u32::MAX,0][self.form()]
    }
    pub fn valid_argument(self)->u32{[40,0,1,0,u32::MAX,0][self.form()]}
    pub fn status(self)->u32{if self.kind()<11{7}else{6}}
    pub fn detail(self)->u32{if self.kind()>=11&&self.form()==0{40}else{0}}
    pub fn frame_offset(self)->Option<usize>{match self.kind(){9=>Some(8),10=>Some(136),_=>None}}
    pub fn name(self)->&'static str{match self.kind(){
        0=>"null",1=>"one",2=>"kernel",3=>"peer",4=>"guard",5=>"mmio",6=>"cross-end",7=>"wrap",8=>"flash-output",9=>"live-frame",10=>"saved-prefix",
        _=>match self.form(){0=>["zero-size","short-size","long-size"][self.kind()-11],1=>"bad-kind",_=>"bad-pid"},
    }}
    pub fn address(self,start:usize,size:usize,guard:usize,local:usize,frame:usize)->usize{
        if self.kind()>=11{return local;}if let Some(offset)=self.frame_offset(){return(frame+32).checked_sub(offset).unwrap();}
        match self.kind(){0=>0,1=>1,2=>0x2000_0000,3=>0x2001_0000,4=>guard,5=>0x4000_0000,6=>start+size-1,7=>0xFFFF_FFF0,_=>0x0800_0000}
    }
    pub fn wire(self,address:usize,positive:bool)->[u8;8]{
        let argument=if positive{self.valid_argument()}else{self.argument()};let address=u32::try_from(address).unwrap();
        let words=if self.field()==0{[address,argument]}else{[argument,address]};let mut wire=[0;8];
        for(word,value)in wire.chunks_exact_mut(4).zip(words){word.copy_from_slice(&value.to_le_bytes());}wire
    }
}
