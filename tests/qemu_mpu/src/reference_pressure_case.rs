#![forbid(unsafe_code)]
pub const WINDOWS:u32=10;
pub const WINDOW:u32=1000;
pub const DURATION:u32=WINDOWS*WINDOW;
pub const HOLD:u32=400;
pub const PERIOD:u32=40;
pub const DRAIN:u32=2000;
pub const OUTSTANDING:usize=8;
pub const PAYLOAD:usize=128;
pub const COMMAND_BYTES:usize=PAYLOAD+6;
pub const BAD_BYTES:usize=194;
pub const BURST_LINES:usize=12;
pub fn burst_slot(elapsed:u32,lines:usize,rx_pending:usize,tx_waiting:bool)->bool{
    elapsed<HOLD&&lines<BURST_LINES&&rx_pending==0&&tx_waiting&&
        elapsed%PERIOD!=0&&elapsed%PERIOD!=PERIOD/2
}
pub fn held(elapsed:u32)->bool{elapsed<DURATION&&elapsed%WINDOW<HOLD}
pub fn stat(index:usize)->bool{index%4==0}
pub fn body(index:usize,bytes:&mut[u8;PAYLOAD]){
    bytes.fill(b'x');bytes[..8].copy_from_slice(b"REFLOAD_");
    for digit in 0..8{bytes[8+digit]=b"0123456789ABCDEF"[(index>>((7-digit)*4))&15];}
}
pub fn command(index:usize,bytes:&mut[u8;COMMAND_BYTES])->usize{
    if stat(index){bytes[..5].copy_from_slice(b"STAT\n");5}
    else{let mut payload=[0;PAYLOAD];body(index,&mut payload);bytes[..5].copy_from_slice(b"ECHO ");bytes[5..5+PAYLOAD].copy_from_slice(&payload);bytes[COMMAND_BYTES-1]=b'\n';COMMAND_BYTES}
}
pub fn health_line(text:&str)->bool{["health: ","health_sample: ","health_task ","diag: health ","diag: trace ","diag: task "].iter().any(|p|text.starts_with(p))}
