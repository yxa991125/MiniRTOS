#![forbid(unsafe_code)]

use crate::{
    app_state::{CommandPrivate, HealthPrivate, RxPrivate, TxPrivate},
    command_worker, health_worker, kernel,
    output::services::ServiceTx,
    reference_app_config::*,
    rx_worker, tx_worker,
};

impl kernel::StaticTask for CommandPrivate {
    const ENTRY: fn(&'static mut Self) -> ! = command;
}
impl kernel::StaticTask for RxPrivate {
    const ENTRY: fn(&'static mut Self) -> ! = rx;
}
impl kernel::StaticTask for TxPrivate {
    const ENTRY: fn(&'static mut Self) -> ! = tx;
}
impl kernel::StaticTask for HealthPrivate {
    const ENTRY: fn(&'static mut Self) -> ! = health;
}

#[cfg(feature = "p4-parse-remote")]
impl kernel::StaticTask for crate::app_state::ParserPrivate {
    const ENTRY: fn(&'static mut Self) -> ! = parser;
}

#[cfg(feature = "p4-parse-remote")]
fn parser(state: &'static mut crate::app_state::ParserPrivate) -> ! {
    use cortexos_parse_service::handle_request;
    use kernel::{ServiceErrorCode as E, Wait};

    assert!(kernel::is_unprivileged_thread());
    loop {
        kernel::heartbeat_own(HEALTH).expect("Parser heartbeat");
        let req = match kernel::rpc_accept(PARSE_REQ, &mut state.packet, Wait::For(200)) {
            Ok(req) => req,
            Err(e) if e.code == E::TimedOut => continue,
            Err(e) => panic!("Parser accept: {e:?}"),
        };
        let payload = req.payload(&state.packet).expect("Parser envelope");
        // A malformed request gets an invalid version, never a valid command.
        let reply = handle_request(req.opcode, payload).unwrap_or([0; 16]);
        match kernel::rpc_reply(PARSE_REP, req.id, &reply) {
            Ok(()) => {}
            Err(e) if e.code == E::StaleRequest => continue,
            Err(e) => panic!("Parser reply: {e:?}"),
        }
    }
}

pub(crate) fn command(state: &'static mut CommandPrivate) -> ! {
    assert!(kernel::is_unprivileged_thread());
    command_worker::reference_run(
        state,
        &mut command_worker::services::ServiceIo {
            commands: COMMANDS,
            output: OUT,
            rx_request: RREQ,
            rx_reply: RREP,
            controls: CONTROLS,
            health: HEALTH,
            uart: APP,
            clock: CLOCK,
        },
    )
}
pub(crate) fn rx(state: &'static mut RxPrivate) -> ! {
    assert!(kernel::is_unprivileged_thread());
    rx_worker::run(
        state,
        &mut rx_worker::services::ServiceIo {
            uart: APP,
            commands: COMMANDS,
            clock: CLOCK,
            health: HEALTH,
            request: RREQ,
            reply: RREP,
            log: LOG,
        },
    )
}
pub(crate) fn tx(state: &'static mut TxPrivate) -> ! {
    assert!(kernel::is_unprivileged_thread());
    tx_worker::run(
        &mut state.record,
        &mut tx_worker::services::ServiceIo {
            tx: ServiceTx {
                reliable: OUT,
                diagnostic: LOG,
                uart: APP,
            },
            clock: CLOCK,
            health: HEALTH,
        },
    )
}
pub(crate) fn health(state: &'static mut HealthPrivate) -> ! {
    assert!(kernel::is_unprivileged_thread());
    health_worker::run(
        state,
        &mut health_worker::services::ServiceIo {
            clock: CLOCK,
            health: HEALTH,
            uart: APP,
            commands: COMMANDS,
            rx_request: RREQ,
            rx_reply: RREP,
            log: LOG,
        },
    )
}
