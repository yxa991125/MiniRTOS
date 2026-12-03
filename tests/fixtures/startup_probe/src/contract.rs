#![forbid(unsafe_code)]
pub const WORDS:usize=320;
pub const CASES:[&str;10]=["normal","late-primask","late-faultmask","late-basepri","late-svc",
    "late-counter","late-interrupt","late-reload","late-source","late-irq"];
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Case(pub u32);
impl Case {
    pub const fn decode(variant:u32)->Option<Self> {if variant>=1 && variant<=10 {Some(Self(variant))}else{None}}
    pub fn named(name:&str)->Option<Self> {CASES.iter().position(|&n|n==name).map(|i|Self(i as u32+1))}
    pub const fn error(self)->u32 {match self.0 {1=>0,2..=4=>1,5=>2,6..=7=>3,8..=9=>4,_=>5}}
    pub const fn message(self)->&'static str {match self.error() {
        1=>"startup state changed after preparation: InterruptsMasked",
        2=>"startup state changed after preparation: InvalidPriorities",
        3=>"startup state changed after preparation: ClockAlreadyRunning",
        4=>"startup state changed after preparation: ClockChanged",
        _=>"startup state changed after preparation: InvalidInterruptState"}}
}
