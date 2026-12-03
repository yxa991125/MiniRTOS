#[path="../../tests/qemu_mpu/src/trusted_stack.rs"]
mod storage;
use storage::OnceStack;
#[test]
fn initialized_aligned_storage_can_be_claimed_only_once(){
    static STACK:OnceStack<512>=OnceStack::new();
    let words=STACK.claim().unwrap();assert_eq!(words.as_ptr() as usize%8,0);assert!(words.iter().all(|w|*w==0));
    words[0]=0xA5;words[511]=0x5A;assert!(STACK.claim().is_none());assert_eq!((words[0],words[511]),(0xA5,0x5A));
}
#[test]
fn concurrent_claimants_never_receive_aliasing_mutable_arrays(){
    static STACK:OnceStack<32>=OnceStack::new();
    let barrier=std::sync::Arc::new(std::sync::Barrier::new(8));
    let mut threads=Vec::new();
    for i in 1..=8 {let barrier=barrier.clone();threads.push(std::thread::spawn(move||{
        barrier.wait();match STACK.claim(){Some(words)=>{assert!(words.iter().all(|w|*w==0));words.fill(i);true},None=>false}
    }));}
    let winners=threads.into_iter().map(|t|t.join().unwrap()).filter(|won|*won).count();
    assert_eq!(winners,1);assert!(STACK.claim().is_none());
}
