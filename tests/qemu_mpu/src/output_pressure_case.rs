#![forbid(unsafe_code)]
use core::fmt;
pub const EPOCHS:usize=512;
pub const RECORD_BYTES:usize=512;
pub const RELIABLE:usize=16;
pub const ACCEPTED:usize=8;
pub const ATTEMPTS:usize=12;
pub const RECORDS:usize=RELIABLE+ACCEPTED;
pub const HOLD:u32=25;
pub const CYCLES:u32=160_000;
pub const OBSERVER_MS:u32=8;
const ABC:&str="ABCDEFGHIJKLMNOPQRSTUVWXYZ";
pub const fn expected(epoch:usize,position:usize)->(u8,u32){
    assert!(position<RECORDS);
    if position<8{(b'R',(epoch*RELIABLE+position+1)as u32)}
    else if position==8{(b'D',(epoch*ATTEMPTS+1)as u32)}
    else if position<17{(b'R',(epoch*RELIABLE+position)as u32)}
    else{(b'D',(epoch*ATTEMPTS+position-15)as u32)}
}
pub fn byte(kind:u8,id:u32,offset:usize)->u8{
    match offset{
        0=>kind,1..=8=>b"0123456789ABCDEF"[((id>>(4*(8-offset)))&15)as usize],9=>b':',
        10..=509=>ABC.as_bytes()[(offset-10+id as usize%26+usize::from(kind==b'D')*13)%26],510=>b'\r',511=>b'\n',_=>panic!("record offset"),
    }
}
pub fn header(bytes:&[u8])->Option<(u8,u32)>{
    if bytes.len()<10||!matches!(bytes[0],b'R'|b'D')||bytes[9]!=b':'{return None;}
    let mut id=0;
    for &b in &bytes[1..9]{let n=match b{b'0'..=b'9'=>b-b'0',b'A'..=b'F'=>b-b'A'+10,_=>return None};id=id*16+n as u32;}
    Some((bytes[0],id))
}
pub struct Text{pub kind:u8,pub id:u32}
impl fmt::Display for Text{
    fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{
        write!(f,"{}{:08X}:",self.kind as char,self.id)?;
        let mut remaining=500;let mut at=(self.id as usize%26+usize::from(self.kind==b'D')*13)%26;
        while remaining!=0{let n=remaining.min(26-at);f.write_str(&ABC[at..at+n])?;remaining-=n;at=0;}
        Ok(())
    }
}
