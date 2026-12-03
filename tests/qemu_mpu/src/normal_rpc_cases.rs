#![forbid(unsafe_code)]
pub const GROUPS:usize=10;
pub const COUNT:usize=141;
const START:[usize;11]=[0,12,24,36,52,68,79,90,107,124,141];
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Case{pub index:usize}
impl Case{
    pub fn new(index:usize)->Option<Self>{(index<COUNT).then_some(Self{index})}
    pub fn for_group(group:usize,ordinal:usize)->Option<Self>{(group<GROUPS&&ordinal<START[group+1]-START[group]).then(||Self{index:START[group]+ordinal})}
    pub fn group(self)->usize{(0..GROUPS).find(|g|self.index<START[g+1]).unwrap()}
    pub fn kind(self)->usize{self.index-START[self.group()]}
    pub fn role(self)->usize{[0,0,3,4,1,4,1,0,0,3][self.group()]}
    pub fn operation(self)->u8{[9,9,9,10,10,11,11,12,12,12][self.group()]}
    pub fn selector(self)->u32{0x4358_0100|self.operation()as u32}
    pub fn handle(self)->u32{[0xC001_0206,0xC001_020A,0xC001_020A,0xC001_0206,0xC001_020A,0xC001_0207,0xC001_020B,0xC001_0207,0xC001_020B,0xC001_020B][self.group()]}
    pub fn input(self)->bool{matches!(self.operation(),9|11)}
    pub fn field(self)->usize{usize::from(self.operation()>=11)}
    pub fn request_bytes(self)->usize{match self.operation(){9|12=>20,10=>16,_=>12}}
    pub fn limit(self)->usize{[192,16,16,192,16,192,32,192,32,32][self.group()]}
    pub fn header(self)->usize{if self.operation()==10{12}else{8}}
    pub fn range_count(self)->usize{if self.input(){9}else{11}}
    pub fn extra(self)->Option<usize>{self.kind().checked_sub(self.range_count())}
    pub fn length(self)->usize{
        match(self.operation(),self.extra()){
            (9|11,Some(0))=>self.limit()+1,
            (10|12,Some(0))=>0,(10|12,Some(1))=>self.header()-1,
            (10|12,Some(2))=>self.header()+193,
            _=>if self.input(){3}else{64},
        }
    }
    pub fn status(self)->u32{if self.extra().is_none(){7}else if !self.input()&&self.extra().unwrap()<2{14}else{6}}
    pub fn detail(self)->u32{match(self.operation(),self.extra()){
        (9|11,Some(0))=>self.limit()as u32,(10|12,Some(0|1))=>self.header()as u32,
        (10|12,Some(2))=>(self.header()+192)as u32,_=>0,
    }}
    pub fn frame_offset(self)->Option<usize>{
        if self.kind()==if self.input(){8}else{9}{Some(8)}else if !self.input()&&self.kind()==10{Some(136)}else{None}
    }
    pub fn name(self)->&'static str{
        if let Some(extra)=self.extra(){return match self.operation(){
            9=>["too-long","wait-mode","wait-range"][extra],
            10=>["zero-cap","short-cap","long-cap","wait-mode","wait-range"][extra],
            11=>["too-long","zero-id"][extra],
            _=>["zero-cap","short-cap","long-cap","zero-id","wait-mode","wait-range"][extra],
        };}
        if self.input(){["null","one","kernel","peer","guard","mmio","cross-end","wrap","live-frame"][self.kind()]}
        else{["null","one","kernel","peer","guard","mmio","cross-end","wrap","flash-output","live-frame","saved-prefix"][self.kind()]}
    }
    pub fn address(self,start:usize,size:usize,guard:usize,local:usize,frame:usize)->usize{
        if self.extra().is_some(){return local;}if let Some(offset)=self.frame_offset(){return(frame+32).checked_sub(offset).unwrap();}
        match self.kind(){0=>0,1=>1,2=>0x2000_0000,3=>if start==0x2001_0000{0x2001_8000}else{0x2001_0000},
            4=>guard,5=>0x4000_0000,6=>start+size-1,7=>0xFFFF_FFFE,_=>0x0800_0000}
    }
    pub fn words(self,address:usize)->[u32;5]{
        let address=u32::try_from(address).unwrap();let n=self.length()as u32;
        let mut w=match self.operation(){9=>[address,n,0xCAFE,0,0],10=>[address,n,0,0,0],11=>[1,address,n,0,0],_=>[1,address,n,0,0]};
        match(self.operation(),self.extra()){
            (9,Some(1))|(12,Some(4))=>w[3]=3,
            (9,Some(2))|(12,Some(5))=>{w[3]=1;w[4]=0x8000_0000;},
            (10,Some(3))=>w[2]=3,(10,Some(4))=>{w[2]=1;w[3]=0x8000_0000;},
            (11,Some(1))|(12,Some(3))=>w[0]=0,_=>{},
        }w
    }
    pub fn wire(self,address:usize)->[u8;20]{let mut bytes=[0;20];for(w,v)in bytes.chunks_exact_mut(4).zip(self.words(address)){w.copy_from_slice(&v.to_le_bytes());}bytes}
}
