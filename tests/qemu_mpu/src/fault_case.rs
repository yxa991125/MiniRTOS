#![forbid(unsafe_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Case { Usage, GuardStack, TableHeld, LoggerHeld, UartDisabled, UartBusy, ThreadMsp, HandlerMsp, BusPrecise, StaleAddresses,
    SpWrap, SpUnaligned, BasicTail, FpTail, BadReturnBasic, BadReturnFp,
    PendSvLegal, PendSvOutsideStack, NmiPublished }
pub const COUNT: u8 = 19;
pub const DEEP_MSP: u32 = 0x2001E100;
pub const DEEP_FRAME: u32 = DEEP_MSP - 32;
pub const BUS_TARGET: u32 = 0x60000000;
pub const STALE_MMFAR: u32 = 0xDEADBEE0;
pub const STALE_BFAR: u32 = 0xBAADF00C;
impl Case {
    pub const fn from_index(index:u8)->Option<Self> {
        Some(match index {0=>Self::Usage,1=>Self::GuardStack,2=>Self::TableHeld,
            3=>Self::LoggerHeld,4=>Self::UartDisabled,5=>Self::UartBusy,
            6=>Self::ThreadMsp,7=>Self::HandlerMsp,8=>Self::BusPrecise,
            9=>Self::StaleAddresses,10=>Self::SpWrap,11=>Self::SpUnaligned,
            12=>Self::BasicTail,13=>Self::FpTail,14=>Self::BadReturnBasic,
            15=>Self::BadReturnFp,16=>Self::PendSvLegal,17=>Self::PendSvOutsideStack,
            18=>Self::NmiPublished,_=>return None})
    }
    pub fn parse(command:&[u8])->Option<Self> {
        let digits=command.strip_prefix(b"fault-matrix ")?;
        let index=match digits {
            [digit] if digit.is_ascii_digit()=>digit-b'0',
            [b'1',digit @ b'0'..=b'8']=>10+digit-b'0',
            _=>return None,
        };
        Self::from_index(index)
    }
    pub const fn name(self)->&'static str {
        match self {Self::Usage=>"usage",Self::GuardStack=>"guard-stack",Self::TableHeld=>"table-held",
            Self::LoggerHeld=>"logger-held",Self::UartDisabled=>"uart-disabled",Self::UartBusy=>"uart-busy",
            Self::ThreadMsp=>"thread-msp",Self::HandlerMsp=>"handler-msp",
            Self::BusPrecise=>"bus-precise",Self::StaleAddresses=>"stale-addresses",
            Self::SpWrap=>"sp-wrap",Self::SpUnaligned=>"sp-unaligned",
            Self::BasicTail=>"basic-tail",Self::FpTail=>"fp-tail",
            Self::BadReturnBasic=>"bad-return-basic",Self::BadReturnFp=>"bad-return-fp",
            Self::PendSvLegal=>"pendsv-legal",Self::PendSvOutsideStack=>"pendsv-outside-stack",
            Self::NmiPublished=>"nmi-published"}
    }
    pub const fn trusted(self)->bool {matches!(self,Self::TableHeld|Self::LoggerHeld|Self::ThreadMsp|Self::HandlerMsp|Self::BusPrecise)}
    pub const fn injected(self)->bool {matches!(self,Self::SpWrap|Self::SpUnaligned|Self::BasicTail|Self::FpTail|Self::BadReturnBasic|Self::BadReturnFp)}
    pub const fn pendsv(self)->bool {matches!(self,Self::PendSvLegal|Self::PendSvOutsideStack)}
    pub fn fault_arguments(self,sp:u32,exc_return:u32,stack_end:u32)->(u32,u32) {
        match self {
            Self::SpWrap=>(0xFFFFFFFC,exc_return),
            Self::SpUnaligned=>(sp|1,exc_return),
            Self::BasicTail=>(stack_end.checked_sub(28).unwrap(),exc_return),
            Self::FpTail=>(stack_end.checked_sub(100).unwrap(),0xFFFFFFED),
            Self::BadReturnBasic=>(sp,0xFFFFFFF5),
            Self::BadReturnFp=>(sp,0xFFFFFFE5),
            _=>(sp,exc_return),
        }
    }
    pub const fn msp_return(self)->Option<u32> {
        match self {Self::ThreadMsp=>Some(0xFFFFFFF9),Self::HandlerMsp=>Some(0xFFFFFFF1),_=>None}
    }
}
