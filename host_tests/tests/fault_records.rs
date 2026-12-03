#[path = "../../src/task/fault.rs"]
mod fault;
#[path = "../../src/bsp/f411_fault_uart.rs"]
mod uart;
use fault::{Record, Registers, Store};

fn sample() -> Record {
    Record::new(Registers { exception:4, cfsr:0x8082, hfsr:0,
        mmfar:0x20000000, bfar:0x40000000, msp:0x2001FFF0,
        psp:0x20017FE0, control:1 }, 0xFFFFFFFD, 0x20017FE0,
        Some(1), Some([0x20010000,32768,0]), Some(0x08000100))
}
#[test]
fn record_keeps_valid_registers_and_has_a_fixed_debugger_storage_budget() {
    let store=Store::new();
    assert_eq!(std::mem::size_of::<Store>(),76);
    assert_eq!(store.snapshot(),None);
    let claim=store.claim().unwrap();
    assert_eq!(store.snapshot(),None);
    assert!(store.claim().is_none());
    claim.publish(sample());
    assert_eq!(store.snapshot(),Some(sample()));
    assert!(store.claim().is_none());
    assert_eq!(store.snapshot().unwrap().valid,31);
}
#[test]
fn invalid_address_flags_and_unavailable_task_metadata_never_become_stale_values() {
    for flags in [0,0x80,1<<15,0x8080] {
        let registers=Registers { cfsr:flags, mmfar:u32::MAX, bfar:u32::MAX, ..Default::default() };
        let record=Record::new(registers,0xFFFFFFF1,0, None,None,None);
        assert_eq!(record.valid,(if flags&0x80!=0 {fault::ADDRESS}else{0})|
            (if flags&(1<<15)!=0 {fault::BUS_ADDRESS}else{0}));
        assert_eq!(record.registers.mmfar,if flags&0x80!=0 {u32::MAX}else{0});
        assert_eq!(record.registers.bfar,if flags&(1<<15)!=0 {u32::MAX}else{0});
        assert_eq!((record.pid,record.arena,record.pc),(u32::MAX,[0;3],0));
    }
}
#[test]
fn interrupted_writer_does_not_publish_partial_data_or_allow_nested_overwrite() {
    let store=Store::new();
    drop(store.claim().unwrap());
    assert!(store.claim().is_none());
    assert_eq!(store.snapshot(),None);
}
#[test]
fn only_one_concurrent_claim_can_publish_and_completed_data_is_immutable() {
    let store=std::sync::Arc::new(Store::new());
    let barrier=std::sync::Arc::new(std::sync::Barrier::new(8));
    let threads:Vec<_>=(0..8).map(|pid| {
        let store=store.clone(); let barrier=barrier.clone();
        std::thread::spawn(move|| {
            barrier.wait();
            if let Some(claim)=store.claim() {
                let mut r=sample(); r.pid=pid; claim.publish(r); true
            } else {false}
        })
    }).collect();
    assert_eq!(threads.into_iter().map(|t|u32::from(t.join().unwrap())).sum::<u32>(),1);
    let record=store.snapshot().unwrap();
    assert!(record.pid<8);
    for _ in 0..16 { assert!(store.claim().is_none());assert_eq!(store.snapshot(),Some(record)); }
}
#[test]
fn frame_read_requires_canonical_psp_return_and_no_hardware_stack_error() {
    for exc in [0,0xFFFFFFF1,0xFFFFFFE1,0xFFFFFFF9,0xFFFFFFE9,u32::MAX] {
        assert_eq!(fault::thread_frame_bytes(exc,0),None);
    }
    for (exc,bytes) in [(0xFFFFFFFD,32),(0xFFFFFFED,104)] {
        assert_eq!(fault::thread_frame_bytes(exc,0x10082),Some(bytes));
        for bit in [3,4,5,11,12,13] {assert_eq!(fault::thread_frame_bytes(exc,1<<bit),None);}
    }
}

struct Port { enabled:bool, status:u32, reads:u32, writes:Vec<u8>, until_ready:u32 }
impl uart::Registers for Port {
    fn enabled(&mut self)->bool {self.enabled}
    fn status(&mut self)->u32 {
        self.reads+=1;
        if self.reads<=self.until_ready {0}else{self.status}
    }
    fn write(&mut self,byte:u8){self.writes.push(byte);}
}
fn port(status:u32)->Port {Port{enabled:true,status,reads:0,writes:Vec::new(),until_ready:0}}
#[test]
fn fault_uart_disabled_or_zero_budget_does_not_poll_or_write() {
    for enabled in [false,true] {
        let mut p=port(0xC0);p.enabled=enabled;
        let mut budget=if enabled {0}else{32};
        assert!(!uart::write_with(&mut p,b"fault",&mut budget));
        assert_eq!(p.reads,0);assert!(p.writes.is_empty());
    }
}
#[test]
fn permanent_txe_failure_consumes_exactly_the_shared_budget_and_terminates() {
    let mut p=port(0);let mut budget=37;
    assert!(!uart::write_with(&mut p,b"fault",&mut budget));
    assert_eq!((p.reads,budget),(37,0));assert!(p.writes.is_empty());
    assert!(!uart::write_with(&mut p,b"retry",&mut budget));
    assert_eq!(p.reads,37);
}
#[test]
fn tc_failure_after_data_is_bounded_and_next_chunk_cannot_reset_the_limit() {
    let mut p=port(0x80);let mut budget=9;
    assert!(!uart::write_with(&mut p,b"ab",&mut budget));
    assert_eq!(p.writes,b"ab");assert_eq!((p.reads,budget),(9,0));
    assert!(!uart::write_with(&mut p,b"c",&mut budget));
    assert_eq!(p.writes,b"ab");
}
#[test]
fn successful_chunks_share_budget_including_final_tc_poll() {
    let mut p=port(0xC0);p.until_ready=2;let mut budget=8;
    assert!(uart::write_with(&mut p,b"ab",&mut budget));
    assert_eq!((p.reads,budget),(5,3));
    assert!(uart::write_with(&mut p,b"cd",&mut budget));
    assert_eq!((p.reads,budget),(8,0));assert_eq!(p.writes,b"abcd");
    assert!(!uart::write_with(&mut p,b"e",&mut budget));
}
