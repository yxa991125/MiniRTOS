// These calls run in the owning task, never as privileged business callbacks.
#![forbid(unsafe_code)]

use super::{OPCODE, REQUEST_LIMIT, RESPONSE_LIMIT, Request, Response, Snapshot};
use crate::{
    app_state::RxPrivate,
    kernel::{self, Handle, RequestId, ServiceError, ServiceErrorCode, Wait},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClientError {
    Service(ServiceError),
    InvalidResponse,
    Rejected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Completion {
    Replied,
    Abandoned,
}

pub(crate) fn submit(handle: Handle, wait: Wait) -> Result<RequestId, ServiceError> {
    kernel::rpc_submit(handle, OPCODE, &Request.encode(), wait)
}

// Keep the same ID after NotReady. A finite reply timeout releases matching,
// but it does not remove the queued read; the server must tolerate stale replies.
pub(crate) fn receive(handle: Handle, id: RequestId, wait: Wait) -> Result<Snapshot, ClientError> {
    let mut packet = [0; 8 + RESPONSE_LIMIT];
    let received =
        kernel::rpc_wait_reply(handle, id, &mut packet, wait).map_err(ClientError::Service)?;
    let bytes = received
        .payload(&packet)
        .ok_or(ClientError::InvalidResponse)?;
    match Response::decode(bytes).map_err(|_| ClientError::InvalidResponse)? {
        Response::Snapshot(snapshot) => Ok(snapshot),
        Response::Rejected => Err(ClientError::Rejected),
    }
}

// The normal RX loop can call this with Poll between bounded input batches.
pub(crate) fn serve_one(
    state: &RxPrivate,
    request: Handle,
    reply: Handle,
    wait: Wait,
) -> Result<Completion, ServiceError> {
    let mut packet = [0; 12 + REQUEST_LIMIT];
    // Keep successful reply temporaries out of the receive-error path on the
    // 2 KiB RX stack; debug Try/ok_or temporaries otherwise accumulate here.
    let message = match kernel::rpc_accept(request, &mut packet, wait) {
        Ok(message) => message,
        Err(error) => return Err(error),
    };
    let Some(payload) = message.payload(&packet) else {
        return Err(ServiceError::new(ServiceErrorCode::Protocol));
    };
    let bytes = super::respond(state, message.opcode, payload).encode();
    match kernel::rpc_reply(reply, message.id, &bytes) {
        Ok(()) => Ok(Completion::Replied),
        Err(error) if error.code == ServiceErrorCode::StaleRequest => Ok(Completion::Abandoned),
        Err(error) => Err(error),
    }
}
