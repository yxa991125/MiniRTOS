#[path = "../../src/ipc/rx_stream.rs"]
mod rx_stream;
#[path = "../../src/ipc/rx_spsc.rs"]
mod rx_spsc;
use rx_spsc::RxSpsc;
use rx_stream::Read;
use std::sync::Arc;

#[test]
fn tracked_stream_matches_original_loss_and_canary_contract_over_finite_traces() {
    fn run<const N: usize>() {
        let atomic = RxSpsc::<N>::new();
        let mut original = rx_stream::RxStream::<N>::new();
        let mut seed = 0x6a09_e667u32;
        for step in 0..50_000 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            match seed >> 28 {
                0..=8 => {
                    let byte = (seed >> 8) as u8;
                    let damaged = seed & 15 == 0;
                    assert_eq!(atomic.push_sample(byte, damaged), original.push_sample(byte, damaged), "step={step}");
                }
                9 => { atomic.mark_gap(); original.mark_gap(); }
                _ => {
                    let capacity = (seed as usize) % 17;
                    let mut left = [0xcc; 16];
                    let mut right = [0xcc; 16];
                    assert_eq!(atomic.read(&mut left[..capacity]), original.read(&mut right[..capacity]), "step={step}");
                    assert_eq!(left, right, "step={step}");
                }
            }
            assert_eq!(atomic.len(), original.len(), "step={step}");
        }
    }
    run::<2>();
    run::<8>();
    run::<256>();
}

#[test]
fn concurrent_single_producer_consumer_preserve_one_hundred_thousand_ordered_bytes() {
    let queue = Arc::new(RxSpsc::<256>::new());
    let producer = queue.clone();
    let writer = std::thread::spawn(move || {
        for index in 0..100_000 {
            while !producer.push_sample(index as u8, false) { std::thread::yield_now(); }
        }
    });
    let mut read = 0;
    let mut bytes = [0; 64];
    while read < 100_000 {
        match queue.read(&mut bytes) {
            Read::Bytes(count) => {
                for byte in &bytes[..count] { assert_eq!(*byte, read as u8); read += 1; }
                if count == 0 { std::thread::yield_now(); }
            }
            Read::Gap => {}
        }
    }
    writer.join().unwrap();
    assert_eq!(queue.len(), 0);
}
