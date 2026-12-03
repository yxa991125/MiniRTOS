#![forbid(unsafe_code)]

pub const FORMS: usize = 6;
pub const ROWS: usize = FORMS * 4;
pub const BYTES: [usize; FORMS] = [40, 52, 36, 64, 32, 32];
pub const OPERATIONS: [u8; FORMS] = [17, 25, 25, 26, 26, 29];
pub const ARGUMENTS: [u32; FORMS] = [40, 0, 1, 0, u32::MAX, 0];
pub const GPR: [u32; 8] = [0x41000000,0x41010101,0x41020202,0x41030303,
    0x41040404,0x41050505,0x41060606,0x41070707];
pub fn fp(index: usize) -> u32 { 0x3F100000 + index as u32 * 0x10101 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Case(pub u8);
impl Case {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let index = bytes.strip_prefix(b"snapshot-context ")?;
        (index.len() == 1 && index[0] >= b'0' && index[0] <= b'3')
            .then(|| Self(index[0] - b'0'))
    }
    pub const fn floating(self) -> bool { self.0 & 2 != 0 }
    pub const fn padding(self) -> usize { (self.0 as usize & 1) * 4 }
    pub const fn hardware(self) -> usize { if self.floating() { 104 } else { 32 } }
    pub const fn control(self) -> u32 { if self.floating() { 7 } else { 3 } }
    pub const fn exc_return(self) -> u32 { if self.floating() { 0xFFFFFFED } else { 0xFFFFFFFD } }
}

#[repr(C)]
pub struct Packet {
    pub context: u32, pub index: u32, pub floating: u32, pub padding: u32,
    pub selector: u32, pub handle: u32, pub bytes: u32, pub field: u32, pub argument: u32,
    pub request: [u32; 2], pub output: u32, pub status: u32, pub value: u32,
    pub control: u32, pub sp: u32, pub gpr: [u32; 8], pub fp: [u32; 33],
}
pub fn target(case: Case, frame: usize, index: usize) -> Option<usize> {
    if index >= ROWS { return None; }
    let bytes = BYTES[index / 4];
    match index % 4 {
        0 => frame.checked_sub(104 + bytes),
        1 => frame.checked_sub(103 + bytes),
        2 => frame.checked_add(case.hardware() + case.padding()),
        _ => frame.checked_add(case.hardware() + case.padding() - 1),
    }
}
