// One coherent copied Snapshot produces one complete reliable output record.
#![forbid(unsafe_code)]
use crate::{
    cnc_rpc::Snapshot,
    output::{Record, RecordError},
};
use core::fmt::Write;

pub(crate) fn stat<'a>(buffer: &'a mut [u8], snapshot: &Snapshot) -> Result<&'a [u8], RecordError> {
    record(buffer, snapshot, false)
}
pub(crate) fn stat_report<'a>(
    buffer: &'a mut [u8],
    snapshot: &Snapshot,
) -> Result<&'a [u8], RecordError> {
    record(buffer, snapshot, true)
}
fn record<'a>(
    buffer: &'a mut [u8],
    snapshot: &Snapshot,
    boolean: bool,
) -> Result<&'a [u8], RecordError> {
    let len = {
        let mut record = Record::new(buffer);
        header(&mut record, snapshot, boolean)?;
        counts(&mut record, snapshot)?;
        record.bytes()?.len()
    };
    Ok(&buffer[..len])
}
#[inline(never)]
fn header(record: &mut Record<'_>, snapshot: &Snapshot, boolean: bool) -> Result<(), RecordError> {
    let s = &snapshot.sender;
    write!(
        record,
        "CNC state={} machine={} loading={} runtime={} link={}\r\n",
        s.state.as_str(),
        s.machine_state.as_str(),
        if boolean {
            if s.loading { "true" } else { "false" }
        } else if s.loading {
            "1"
        } else {
            "0"
        },
        if snapshot.runtime_online {
            "online"
        } else {
            "offline"
        },
        snapshot.transport.as_str()
    )
    .map_err(|_| RecordError::Format)
}
#[inline(never)]
fn counts(record: &mut Record<'_>, snapshot: &Snapshot) -> Result<(), RecordError> {
    let s = &snapshot.sender;
    if snapshot.runtime_online {
        write!(
            record,
            "CNC lines={} sent={} acked={} inflight={} inflight_lines={}\r\n",
            s.job_lines, s.sent_lines, s.acked_lines, s.inflight_bytes, s.inflight_lines
        )
        .map_err(|_| RecordError::Format)?;
        errors(record, snapshot)
    } else {
        write!(record, "CNC lines={} sender=offline\r\n", s.job_lines)
            .map_err(|_| RecordError::Format)
    }
}
#[inline(never)]
fn errors(record: &mut Record<'_>, snapshot: &Snapshot) -> Result<(), RecordError> {
    let s = &snapshot.sender;
    write!(
        record,
        "CNC errors={} last_error={} last_resp_len={}\r\n",
        s.error_count, s.last_error_code, s.last_response_len
    )
    .map_err(|_| RecordError::Format)
}
