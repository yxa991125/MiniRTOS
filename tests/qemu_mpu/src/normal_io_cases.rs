#![forbid(unsafe_code)]
pub const GROUPS:usize=9;
pub const COUNT:usize=123;
const START:[usize;10]=[0,17,34,47,62,73,84,95,106,123];
const INPUT_NAMES:&[&str]=&["null","one","kernel","peer","guard","mmio","cross-end","wrap","live-frame"];
const OUTPUT_NAMES:&[&str]=&["null","one","kernel","peer","guard","mmio","cross-end","wrap","flash-output","live-frame","saved-prefix"];
const READ_EXTRA:&[&str]=&["zero-size","too-long","wait-mode","wait-range","wait-for-denied","wait-forever-denied"];
const WRITE_EXTRA:&[&str]=&["too-long","empty-one","wait-mode","wait-range","wait-for-denied","wait-forever-denied"];
const LOG_EXTRA:&[&str]=&["too-long","empty-one"];
const DRAIN_EXTRA:&[&str]=&["too-long","wait-mode","wait-range","zero-cap","short-cap","empty-one"];
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Case{pub index:usize}
impl Case{
    pub fn new(index:usize)->Option<Self>{(index<COUNT).then_some(Self{index})}
    pub fn for_group(group:usize,ordinal:usize)->Option<Self>{(group<GROUPS&&ordinal<START[group+1]-START[group]).then(||Self{index:START[group]+ordinal})}
    pub fn group(self)->usize{(0..GROUPS).find(|g|self.index<START[g+1]).unwrap()}
    pub fn kind(self)->usize{self.index-START[self.group()]}
    pub fn role(self)->usize{[1,4,2,4,0,1,3,4,2][self.group()]}
    pub fn operation(self)->u8{[13,13,14,14,19,19,19,19,20][self.group()]}
    pub fn selector(self)->u32{0x4358_0100|self.operation()as u32}
    pub fn handle(self)->u32{[0xC001_0301,0xC001_0302,0xC001_0301,0xC001_0302,0xC001_0609,0xC001_0609,0xC001_0609,0xC001_0609,0xC001_0609][self.group()]}
    pub fn input(self)->bool{matches!(self.operation(),14|19)}
    pub fn limit(self)->usize{match self.operation(){13=>64,14 if self.group()==3=>192,_=>512}}
    pub fn range_count(self)->usize{if self.input(){9}else{11}}
    pub fn extra(self)->Option<usize>{self.kind().checked_sub(self.range_count())}
    pub fn request_bytes(self)->usize{if self.operation()==19{8}else{16}}
    pub fn name(self)->&'static str{
        if let Some(extra)=self.extra(){return match self.operation(){
            13=>READ_EXTRA[extra],14=>WRITE_EXTRA[extra],19=>LOG_EXTRA[extra],_=>DRAIN_EXTRA[extra],
        };}
        if self.input(){INPUT_NAMES[self.kind()]}else{OUTPUT_NAMES[self.kind()]}
    }
    pub fn length(self)->usize{match self.name(){"zero-size"|"zero-cap"|"empty-one"=>0,"too-long"=>self.limit()+1,"short-cap"=>511,_=>3}}
    pub fn status(self)->u32{match self.name(){
        "wait-for-denied"|"wait-forever-denied"=>3,"zero-cap"|"short-cap"=>14,
        "too-long"|"zero-size"|"wait-mode"|"wait-range"=>6,_=>7,
    }}
    pub fn detail(self)->u32{match self.name(){"too-long"|"zero-size"=>self.limit()as u32,"zero-cap"|"short-cap"=>512,_=>0}}
    pub fn frame_offset(self)->Option<usize>{if self.extra().is_some(){None}else if self.kind()==if self.input(){8}else{9}{Some(8)}else if !self.input()&&self.kind()==10{Some(136)}else{None}}
    pub fn address(self,start:usize,size:usize,guard:usize,local:usize,frame:usize)->usize{
        match self.name(){"empty-one"|"wait-for-denied"|"wait-forever-denied"=>return 1,"zero-cap"=>return 0,_=>{}}
        if self.extra().is_some(){return local;}if let Some(offset)=self.frame_offset(){return(frame+32).checked_sub(offset).unwrap();}
        match self.kind(){0=>0,1=>1,2=>0x2000_0000,3=>if start==0x2001_0000{0x2001_8000}else{0x2001_0000},4=>guard,5=>0x4000_0000,6=>start+size-1,7=>0xFFFF_FFFE,_=>0x0800_0000}
    }
    pub fn words(self,address:usize)->[u32;4]{let mut w=[u32::try_from(address).unwrap(),self.length()as u32,0,0];
        match self.name(){"wait-mode"=>w[2]=3,"wait-range"=>{w[2]=1;w[3]=0x8000_0000;},"wait-for-denied"=>{w[2]=1;w[3]=1;},"wait-forever-denied"=>w[2]=2,_=>{}}w
    }
    pub fn wire(self,address:usize)->[u8;16]{let mut wire=[0;16];for(w,v)in wire.chunks_exact_mut(4).zip(self.words(address)){w.copy_from_slice(&v.to_le_bytes());}wire}
}
