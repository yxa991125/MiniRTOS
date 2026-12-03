#[path = "../../tests/qemu_mpu/src/reference_rpc_late_case.rs"]
mod plan;
use plan::Client;

fn expired() -> Client {
    let mut c = Client::new();
    assert!(c.submit(7));
    assert_eq!(c.accept(7, 10), Some(true));
    assert!(c.wait_done(7, true, 110));
    assert!(c.reply_done(7, true, 141));
    c
}

#[test]
fn real_receipt_sequence_requires_timeout_stale_and_fresh_recovery() {
    let mut c = expired();
    assert!(c.submit(9));
    assert_eq!(c.accept(9, 150), Some(false));
    assert!(c.wait_done(9, false, 151));
    assert!(c.reply_done(9, false, 151));
    assert!(c.complete());
}

#[test]
fn mailbox_reply_can_precede_the_clients_immediate_wait() {
    let mut c = expired();
    assert!(c.submit(9));
    assert_eq!(c.accept(9, 150), Some(false));
    assert!(c.reply_done(9, false, 151));
    assert!(c.wait_done(9, false, 152));
    assert!(c.complete());
}

#[test]
fn duplicate_zero_or_wrapped_request_id_cannot_make_progress() {
    let mut c = Client::new();
    assert!(!c.submit(0));
    assert!(c.submit(u32::MAX));
    let before = c;
    for id in [0, 1, u32::MAX] { assert!(!c.submit(id)); assert_eq!(c, before); }
}

#[test]
fn wrong_or_duplicate_accept_does_not_change_receipt_state() {
    let mut c = Client::new();
    assert!(c.submit(7));
    let before = c;
    assert_eq!(c.accept(8, 10), None);
    assert_eq!(c, before);
    assert_eq!(c.accept(7, 10), Some(true));
    let before = c;
    assert_eq!(c.accept(7, 11), None);
    assert_eq!(c, before);
}

#[test]
fn wait_cannot_be_successful_for_the_delayed_request_or_another_id() {
    let mut c = Client::new();
    assert!(c.submit(7));
    assert_eq!(c.accept(7, 10), Some(true));
    let before = c;
    assert!(!c.wait_done(7, false, 20));
    assert!(!c.wait_done(8, true, 110));
    assert_eq!(c, before);
}

#[test]
fn stale_server_reply_needs_the_real_timeout_and_declared_delay() {
    let mut c = Client::new();
    assert!(c.submit(7));
    assert_eq!(c.accept(7, 10), Some(true));
    assert!(!c.reply_done(7, true, 141));
    assert!(c.wait_done(7, true, 110));
    let before = c;
    assert!(!c.reply_done(7, true, 139));
    assert!(!c.reply_done(8, true, 141));
    assert_eq!(c, before);
    assert!(c.reply_done(7, true, 141));
    let before = c;
    assert!(!c.reply_done(7, true, 142));
    assert_eq!(c, before);
}

#[test]
fn retrying_before_stale_or_replaying_the_old_id_is_not_recovery() {
    let mut c = Client::new();
    assert!(c.submit(7));
    assert_eq!(c.accept(7, 10), Some(true));
    assert!(c.wait_done(7, true, 110));
    assert!(!c.submit(8));
    assert!(c.reply_done(7, true, 141));
    assert!(!c.submit(7));
    assert!(c.submit(8));
}

#[test]
fn logical_tick_wrap_preserves_the_fixed_receipt_order() {
    let mut c = Client::new();
    assert!(c.submit(7));
    assert_eq!(c.accept(7, u32::MAX-99), Some(true));
    assert!(c.wait_done(7, true, 0));
    assert!(c.reply_done(7, true, 31));
    assert!(c.submit(9));
    assert_eq!(c.accept(9, 40), Some(false));
    assert!(c.reply_done(9, false, 41));
    assert!(c.wait_done(9, false, 42));
    assert!(c.complete());
}
