#![allow(dead_code)]
#[path = "../../src/cnc_engine.rs"]
mod cnc_engine;
#[path = "../../src/cnc_gcode.rs"]
mod cnc_gcode;
#[path = "../../src/cnc_sender.rs"]
mod cnc_sender;
#[path = "../../src/cnc_state.rs"]
mod cnc_state;

mod sync {
    pub mod mutex {
        pub struct IrqMutex<T>(std::sync::Mutex<T>);
        impl<T> IrqMutex<T> {
            pub const fn new(value: T) -> Self {
                Self(std::sync::Mutex::new(value))
            }
            pub fn lock<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
                f(&mut self.0.lock().unwrap())
            }
        }
    }
}
mod ipc {
    pub mod mqueue {
        pub struct SyncMsgQueue<const N: usize>(
            std::sync::Mutex<std::collections::VecDeque<usize>>,
        );
        impl<const N: usize> SyncMsgQueue<N> {
            pub const fn new() -> Self {
                Self(std::sync::Mutex::new(std::collections::VecDeque::new()))
            }
            pub fn send(&self, v: usize) -> Result<(), ()> {
                let mut q = self.0.lock().unwrap();
                if q.len() == N {
                    return Err(());
                }
                q.push_back(v);
                Ok(())
            }
            pub fn recv(&self) -> Option<usize> {
                self.0.lock().unwrap().pop_front()
            }
        }
    }
}
mod device {
    pub mod uart {
        pub fn is_ready() -> bool {
            true
        }
    }
    pub mod cnc_uart {
        pub fn is_ready() -> bool {
            true
        }
        pub fn read_byte() -> Option<u8> {
            None
        }
        pub fn enqueue_tx_bytes(bytes: &[u8]) -> usize {
            bytes.len()
        }
        pub fn drain_tx() -> usize {
            0
        }
        pub fn wait_for_rx(_: Option<u32>) -> bool {
            false
        }
        pub fn clear_rx_event() {}
    }
}
mod log {
    pub static OUTPUT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    pub fn with_logger<R>(f: impl FnOnce(&mut String) -> R) -> Option<R> {
        Some(f(&mut OUTPUT.lock().unwrap()))
    }
}
mod kernel {
    use std::sync::atomic::{AtomicU32, Ordering};
    pub static NOW: AtomicU32 = AtomicU32::new(0);
    pub struct TickEnd;
    pub fn now_ms() -> u32 {
        NOW.load(Ordering::Relaxed)
    }
    pub fn register_current_heartbeat(_: u32) -> Result<(), ()> {
        Ok(())
    }
    pub fn sleep_ms(_: u32) {}
    // Stop after one *real* Sender loop without duplicating its business logic.
    pub fn task_heartbeat() -> Result<(), ()> {
        std::panic::panic_any(TickEnd)
    }
}
fn tick(now: u32) {
    kernel::NOW.store(now, std::sync::atomic::Ordering::Relaxed);
    let stop = std::panic::catch_unwind(|| cnc_sender::sender_task(0)).unwrap_err();
    assert!(stop.is::<kernel::TickEnd>());
}

#[test]
fn production_legacy_wrappers_queue_loop_and_bridge_text_share_the_business_engine() {
    use cnc_sender::{SenderState as State, SenderTransport};
    cnc_sender::set_transport(SenderTransport::Bridge);
    cnc_sender::begin_load().unwrap();
    cnc_sender::load_line("g1 x1").unwrap();
    cnc_sender::load_line("g1 x2").unwrap();
    cnc_sender::end_load().unwrap();
    assert_eq!(
        cnc_sender::start(),
        Err(cnc_sender::SenderCommandError::SenderOffline)
    );
    tick(0);
    // Both are accepted before dispatch, but the second must not reset the first.
    cnc_sender::start().unwrap();
    cnc_sender::start().unwrap();
    tick(1);
    assert_eq!(cnc_sender::current_state(), State::AwaitBanner);
    assert_eq!(&*log::OUTPUT.lock().unwrap(), "CNCOUT RT 1 18\n");
    cnc_sender::inject_response_line("Grbl 1.1h").unwrap();
    tick(2);
    assert!(
        log::OUTPUT
            .lock()
            .unwrap()
            .contains("CNCOUT LINE 2 G1 X1\nCNCOUT LINE 3 G1 X2\n")
    );
    cnc_sender::inject_response_line("ok").unwrap();
    cnc_sender::inject_response_line("ok").unwrap();
    assert_eq!(cnc_sender::current_state(), State::Completed);
    assert_eq!(cnc_sender::snapshot().acked_lines, 2);
    cnc_sender::begin_load().unwrap();
    for _ in 0..40 {
        cnc_sender::load_line("X").unwrap();
    }
    cnc_sender::end_load().unwrap();
    cnc_sender::start_without_reset().unwrap();
    tick(3);
    assert_eq!(cnc_sender::inflight_line_count(), 32);
    cnc_sender::pause().unwrap();
    tick(4);
    assert_eq!(cnc_sender::current_state(), State::Hold);
    cnc_sender::resume().unwrap();
    tick(5);
    assert_eq!(cnc_sender::current_state(), State::Streaming);
    cnc_sender::abort().unwrap();
    tick(6);
    cnc_sender::inject_response_line("<Hold:0>").unwrap();
    cnc_sender::inject_response_line("<Hold:0>").unwrap();
    tick(7);
    cnc_sender::inject_response_line("Grbl 1.1h").unwrap();
    let before = log::OUTPUT.lock().unwrap().len();
    tick(8);
    assert_eq!(cnc_sender::current_state(), State::Idle);
    assert_eq!(cnc_sender::inflight_line_count(), 0);
    assert_eq!(log::OUTPUT.lock().unwrap().len(), before);
    assert_eq!(cnc_sender::job_line_count(), 40);
    cnc_sender::clear_job().unwrap();
    assert_eq!(cnc_sender::status().job_lines, 0);
}
