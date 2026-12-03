// Real Sender business code with test I/O, not an APP/UART acceptance loop.
use super::*;
use crate::{
    cnc_engine::{SendError, SenderIo},
    cnc_rpc::{self, Request, Response, Snapshot},
    cnc_state::{SenderState, SenderTransport},
};
const REQUEST: Handle = Handle::from_raw(0xC001_0200);
const REPLY: Handle = Handle::from_raw(0xC001_0201);
const CLOCK: Handle = Handle::from_raw(0xC001_0702);

struct TestIo {
    sequence: u32,
    lines: u32,
}
impl SenderIo for TestIo {
    fn ready(&self, _: SenderTransport) -> bool {
        true
    }
    fn line(
        &mut self,
        transport: SenderTransport,
        sequence: u32,
        bytes: &[u8],
    ) -> Result<(), SendError> {
        check(
            transport == SenderTransport::Bridge && sequence == self.sequence + 1,
            400,
        );
        check(
            [&b"G1 X1"[..], &b"G1 X2"[..], &b"X"[..]].contains(&bytes),
            401,
        );
        self.sequence = sequence;
        self.lines += 1;
        Ok(())
    }
    fn realtime(
        &mut self,
        transport: SenderTransport,
        sequence: u32,
        byte: u8,
    ) -> Result<(), SendError> {
        check(
            transport == SenderTransport::Bridge && sequence == self.sequence + 1,
            402,
        );
        check([0x18, b'!', b'~', b'?'].contains(&byte), 403);
        self.sequence = sequence;
        Ok(())
    }
}

pub(super) fn server(state: &'static mut SenderPrivate) -> ! {
    check(state_in_domain(state, 0) && !state.runtime_online, 404);
    state.runtime_online = true;
    let mut packet = [0; 204];
    let mut response = [0; 192];
    let mut io = TestIo {
        sequence: 0,
        lines: 0,
    };
    loop {
        let request = gate::rpc_accept(REQUEST, &mut packet, Wait::Forever).unwrap();
        // One request expires before business dispatch; another after commit.
        if request.opcode == 10 {
            gate::clock_sleep(CLOCK, 3).unwrap();
        }
        let now = gate::clock_now(CLOCK).unwrap();
        let len = cnc_rpc::dispatch(
            state,
            request.opcode,
            request.payload(&packet).unwrap(),
            now,
            &mut io,
            &mut response,
        );
        state.engine().stream_lines(now, &mut io);
        state.engine().finalize_abort(now, &mut io);
        check(state.bridge_sequence == io.sequence, 405);
        if request.opcode == 1 {
            gate::clock_sleep(CLOCK, 3).unwrap();
        }
        let reply = gate::rpc_reply(REPLY, request.id, &response[..len]);
        check(
            reply.is_ok() || reply == Err(Error::new(ErrorCode::StaleRequest)),
            406,
        );
    }
}

#[inline(never)]
fn request(
    state: &mut CommandPrivate,
    request: Request<'_>,
    wait: Wait,
) -> Result<Response, Error> {
    let (opcode, len) = request.encode(&mut state.line).unwrap();
    let id = gate::rpc_submit(REQUEST, opcode, &state.line[..len], Wait::For(100)).unwrap();
    let received = gate::rpc_wait_reply(REPLY, id, &mut state.incoming, wait)?;
    Ok(Response::decode(received.payload(&state.incoming).unwrap()).unwrap())
}
#[inline(never)]
fn unit(state: &mut CommandPrivate, command: Request<'_>) {
    check(
        matches!(request(state, command, Wait::For(100)), Ok(Response::Unit)),
        407,
    );
}
#[inline(never)]
fn snapshot(state: &mut CommandPrivate) -> Snapshot {
    let Ok(Response::Snapshot(value)) = request(state, Request::Snapshot, Wait::For(100)) else {
        report(408)
    };
    value
}
#[inline(never)]
fn unknown_effects(state: &mut CommandPrivate) {
    let error = request(
        state,
        Request::SetTransport(SenderTransport::Bridge),
        Wait::For(1),
    )
    .unwrap_err();
    check(error.code == ErrorCode::OutcomeUnknown, 409);
    check(snapshot(state).transport == SenderTransport::Bridge, 410);
    let error = request(state, Request::BeginLoad, Wait::For(1)).unwrap_err();
    check(error.code == ErrorCode::OutcomeUnknown, 411);
    let snapshot = snapshot(state);
    check(
        snapshot.sender.loading && snapshot.runtime_online && snapshot.link_ready,
        412,
    );
}
#[inline(never)]
fn load(state: &mut CommandPrivate) {
    for raw in ["g1 x1 ; raw comment", "g1 x2"] {
        check(
            matches!(
                request(state, Request::LoadLine(raw), Wait::For(100)),
                Ok(Response::Load(crate::cnc_state::LoadLineOutcome::Stored))
            ),
            413,
        );
    }
    unit(state, Request::EndLoad);
}
#[inline(never)]
fn workflow(state: &mut CommandPrivate) {
    unit(state, Request::Start);
    check(
        snapshot(state).sender.state == SenderState::AwaitBanner,
        414,
    );
    unit(state, Request::InjectResponse("Grbl 1.1h"));
    unit(state, Request::Pause);
    check(snapshot(state).sender.state == SenderState::Hold, 415);
    unit(state, Request::Resume);
    unit(state, Request::InjectResponse("ok"));
    unit(state, Request::InjectResponse("ok"));
    let value = snapshot(state);
    check(
        value.sender.state == SenderState::Completed
            && value.sender.acked_lines == 2
            && value.sender.inflight_lines == 0,
        416,
    );
}
#[inline(never)]
fn fault_and_abort(state: &mut CommandPrivate) {
    unit(state, Request::BeginLoad);
    check(
        matches!(
            request(state, Request::LoadLine("X"), Wait::For(100)),
            Ok(Response::Load(_))
        ),
        417,
    );
    unit(state, Request::EndLoad);
    unit(state, Request::StartNoReset);
    unit(state, Request::InjectResponse("error:20"));
    let value = snapshot(state);
    check(
        value.sender.state == SenderState::Faulted
            && value.sender.last_error_code == 20
            && value.sender.error_count == 1,
        418,
    );
    unit(state, Request::Abort);
    unit(state, Request::InjectResponse("<Hold:0>"));
    unit(state, Request::InjectResponse("<Hold:0>"));
    unit(state, Request::InjectResponse("Grbl 1.1h"));
    let value = snapshot(state);
    check(
        value.sender.state == SenderState::Idle
            && value.sender.inflight_lines == 0
            && value.sender.job_lines == 1,
        419,
    );
    unit(state, Request::Clear);
    check(snapshot(state).sender.job_lines == 0, 420);
}

pub(super) fn client(state: &'static mut CommandPrivate) -> ! {
    check(state_in_domain(state, 1), 421);
    check(gate::call(gate::PROBE_START, 0, 0, 0) == 0, 422);
    unknown_effects(state);
    load(state);
    workflow(state);
    fault_and_abort(state);
    check(gate::call(gate::PROBE_WAIT_STATS, 7, 0, 0) >= 2, 423);
    report(0)
}
