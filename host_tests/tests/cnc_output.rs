#![allow(dead_code)]
#[path = "../../src/app_protocol.rs"]
mod app_protocol;
#[path = "../../src/cnc_engine.rs"]
mod cnc_engine;
#[path = "../../src/cnc_gcode.rs"]
mod cnc_gcode;
#[path = "../../src/cnc_output.rs"]
mod cnc_output;
#[path = "../../src/cnc_rpc.rs"]
mod cnc_rpc;
#[path = "../../src/cnc_state.rs"]
mod cnc_state;
#[path = "../../src/output.rs"]
mod output;
use cnc_state::*;
fn snapshot() -> cnc_rpc::Snapshot {
    cnc_rpc::Snapshot {
        sender: SenderSnapshot {
            state: SenderState::Streaming,
            machine_state: MachineState::Run,
            loading: false,
            job_lines: 128,
            sent_lines: 10,
            acked_lines: 9,
            inflight_bytes: 25,
            inflight_lines: 1,
            error_count: 0,
            last_error_code: 0,
            last_response_len: 2,
            last_response: [0; 96],
        },
        runtime_online: true,
        transport: SenderTransport::Bridge,
        link_ready: true,
    }
}
#[test]
fn online_cnc_stat_has_exact_original_three_line_wire_text() {
    let mut bytes = [0; 512];
    assert_eq!(cnc_output::stat(&mut bytes,&snapshot()).unwrap(),
        b"CNC state=streaming machine=run loading=0 runtime=online link=bridge\r\nCNC lines=128 sent=10 acked=9 inflight=25 inflight_lines=1\r\nCNC errors=0 last_error=0 last_resp_len=2\r\n");
}
#[test]
fn offline_cnc_stat_preserves_two_line_form_and_numeric_loading() {
    let mut s = snapshot();
    s.runtime_online = false;
    s.sender.loading = true;
    s.transport = SenderTransport::CncUart;
    let mut bytes = [0; 512];
    assert_eq!(cnc_output::stat(&mut bytes,&s).unwrap(),
        b"CNC state=streaming machine=run loading=1 runtime=offline link=uart\r\nCNC lines=128 sender=offline\r\n");
}
#[test]
fn every_short_buffer_is_rejected_not_returned_as_partial_success() {
    let mut full = [0; 512];
    let size = cnc_output::stat(&mut full, &snapshot()).unwrap().len();
    for n in 0..size {
        assert_eq!(
            cnc_output::stat(&mut vec![0; n], &snapshot()),
            Err(output::RecordError::Format)
        );
    }
    assert_eq!(
        cnc_output::stat(&mut vec![0; size], &snapshot()).unwrap(),
        &full[..size]
    );
}
#[test]
fn largest_numeric_fields_fit_without_truncation_and_leave_output_tail_unchanged() {
    let mut s = snapshot();
    s.sender.job_lines = usize::MAX;
    s.sender.sent_lines = usize::MAX;
    s.sender.acked_lines = usize::MAX;
    s.sender.inflight_bytes = usize::MAX;
    s.sender.inflight_lines = usize::MAX;
    s.sender.error_count = u32::MAX;
    s.sender.last_error_code = u16::MAX;
    s.sender.last_response_len = usize::MAX;
    let mut bytes = [0xCC; 600];
    let record = cnc_output::stat(&mut bytes, &s).unwrap();
    let n = record.len();
    assert!(n <= 512);
    assert!(
        core::str::from_utf8(record)
            .unwrap()
            .contains(&format!("last_resp_len={}\r\n", usize::MAX))
    );
    assert!(bytes[n..].iter().all(|b| *b == 0xCC));
}
#[test]
fn each_state_and_machine_tag_uses_the_existing_text_without_raw_response_injection() {
    let mut s = snapshot();
    s.sender.last_response = [b'\n'; 96];
    s.sender.last_response_len = 96;
    for a in 0..8 {
        for b in 0..10 {
            s.sender.state = SenderState::from_code(a);
            s.sender.machine_state = MachineState::from_code(b);
            let mut bytes = [0; 512];
            let text = core::str::from_utf8(cnc_output::stat(&mut bytes, &s).unwrap()).unwrap();
            assert_eq!(text.matches('\n').count(), 3);
            assert!(text.contains(s.sender.state.as_str()));
            assert!(text.contains(s.sender.machine_state.as_str()));
        }
    }
}
