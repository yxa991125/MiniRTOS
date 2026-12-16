//! M6 uses the same two unprivileged images and timer as M5.
use super::*;
use core::hint::black_box;
use cortexos_command_parser::ParsedCommand as Cmd;
use cortexos_parse_service::{
    LocalDirectAdapter, LocalWireAdapter, ParseResult, ParseService, ParseServiceError as Error,
};
#[cfg(feature = "hybrid-m6")]
use cortexos_parse_service::{
    OP_PARSE_COMMAND, REQUEST_MAX_LEN, decode_and_recover, handle_request,
};
#[cfg(feature = "hybrid-m6")]
use kernel::ServiceErrorCode as Code;

#[path = "../../../host_tests/src/bin/parser_replay/d0.rs"]
mod d0;
include!(concat!(env!("OUT_DIR"), "/m6_vectors.rs"));

#[cfg(feature = "hybrid-m6")]
pub(super) const PARSE_REQ: Handle = Handle::from_raw(0xC001_0208);
#[cfg(feature = "hybrid-m6")]
pub(super) const PARSE_REP: Handle = Handle::from_raw(0xC001_0209);
#[cfg(feature = "hybrid-m6")]
const INVALID: u32 = 2;
#[cfg(feature = "hybrid-m6")]
const DELAY: u32 = 3;
#[cfg(feature = "hybrid-m6")]
const STOP: u32 = 4;
#[cfg(feature = "hybrid-m6")]
const BOUNDED: Wait = Wait::For(20);
#[cfg(feature = "hybrid-m6")]
const NAMES: [&str; 4] = ["D0", "L", "W", "H"];
#[cfg(not(feature = "hybrid-m6"))]
const NAMES: [&str; 3] = ["D0", "L", "W"];
const DEPLOYS: usize = NAMES.len();

#[cfg(feature = "hybrid-m6")]
pub(super) fn serve(packet: &mut [u8; 204]) {
    loop {
        let req = kernel::rpc_accept(PARSE_REQ, packet, Wait::Forever).expect("M6 accept");
        let input = req.payload(packet).expect("M6 request");
        if req.opcode == STOP {
            kernel::rpc_reply(PARSE_REP, req.id, &[]).expect("M6 stop");
            return;
        }
        if req.opcode == DELAY {
            kernel::clock_sleep(CLOCK, 25).expect("M6 delay");
            let late = handle_request(OP_PARSE_COMMAND, input).expect("delayed parse");
            let result = kernel::rpc_reply(PARSE_REP, req.id, &late);
            // Reply timeout retires the ID, not a drainable mailbox entry.
            let stale = matches!(result, Err(e) if e.code == Code::StaleRequest);
            kernel::queue_send(Q_META, DELAY, &[u8::from(stale)], Wait::Forever)
                .expect("late reply status");
            continue;
        }
        let reply = match handle_request(req.opcode, input) {
            Ok(reply) => reply,
            Err(Error::BadOpcode) if req.opcode == INVALID => [0; 16],
            Err(e) => panic!("M6 handler: {e:?}"),
        };
        if let Err(e) = kernel::rpc_reply(PARSE_REP, req.id, &reply) {
            assert_eq!(e.code, Code::StaleRequest);
        }
    }
}

#[cfg(feature = "hybrid-m6")]
fn transport(e: kernel::ServiceError) -> Error {
    match e.code {
        Code::TimeoutNotSubmitted | Code::OutcomeUnknown | Code::TimedOut => Error::Timeout,
        Code::StaleRequest => Error::StaleReply,
        _ => Error::Unavailable,
    }
}

#[cfg(feature = "hybrid-m6")]
fn remote<'a>(packet: &mut [u8; 24], opcode: u32, input: &'a [u8], wait: Wait) -> ParseResult<'a> {
    if input.len() > REQUEST_MAX_LEN {
        return Err(Error::PayloadTooLong);
    }
    let id = kernel::rpc_submit(PARSE_REQ, opcode, input, wait).map_err(transport)?;
    let reply = kernel::rpc_wait_reply(PARSE_REP, id, packet, wait).map_err(transport)?;
    let bytes = reply.payload(packet).ok_or(Error::BadReplyLen)?;
    decode_and_recover(input, id.raw(), reply.tag, bytes)
}

struct Adapters {
    wire: LocalWireAdapter,
    #[cfg(feature = "hybrid-m6")]
    packet: [u8; 24],
}

impl Adapters {
    #[inline(never)]
    fn parse<'a>(&mut self, deploy: usize, input: &'a [u8]) -> ParseResult<'a> {
        match deploy {
            0 => Ok(d0::parse_command(
                core::str::from_utf8(input).map_err(|_| Error::InvalidUtf8)?,
            )),
            1 => LocalDirectAdapter.parse(input),
            2 => self.wire.parse(input),
            #[cfg(feature = "hybrid-m6")]
            3 => remote(&mut self.packet, OP_PARSE_COMMAND, input, BOUNDED),
            _ => unreachable!(),
        }
    }
}

// Reuse M3's 512-byte scratch for long Echo and raw lines. At 115200 8N1,
// allow a full record's wire time plus tick rounding before measuring again.
fn send(rec: &Record<'_>) {
    let bytes = rec.bytes().expect("M6 line overflow");
    let n = kernel::uart_write(APP, bytes, Wait::Forever).expect("M6 UART");
    assert_eq!(n, bytes.len());
    kernel::clock_sleep(CLOCK, 12.max(2 + n as u32 / 11)).expect("M6 TX pacing");
}

fn replay(state: &mut DriverPrivate, adapters: &mut Adapters) {
    write_line(
        &mut state.line,
        format_args!("m6:replay_start vectors={}", M6_VECTORS.len()),
    );
    let mut ok = 0;
    for &(case, vector) in M6_VECTORS {
        state.rx_pkt[..vector.len()].copy_from_slice(vector);
        let input = &state.rx_pkt[..vector.len()];
        let baseline = adapters.parse(0, black_box(input));
        let mut same = baseline.is_ok();
        for (i, name) in NAMES.iter().enumerate() {
            let result = if i == 0 {
                baseline
            } else {
                adapters.parse(i, black_box(input))
            };
            same &= result == baseline;
            let mut rec = Record::new(&mut state.tx_buf);
            write!(rec, "m6_replay:{name} {case} ").unwrap();
            match result {
                Ok(Ok(Cmd::Echo(text))) => {
                    rec.write_str("Echo ").unwrap();
                    for b in text.bytes() {
                        write!(rec, "{b:02x}").unwrap();
                    }
                }
                Ok(Ok(Cmd::Led(value))) => write!(rec, "Led {value:?}").unwrap(),
                Ok(Ok(Cmd::Pwm(value))) => write!(rec, "Pwm {value}").unwrap(),
                Ok(Ok(Cmd::Ping)) => rec.write_str("Ping").unwrap(),
                Ok(Ok(Cmd::Stat)) => rec.write_str("Stat").unwrap(),
                Ok(Err(e)) => write!(rec, "{e:?}").unwrap(),
                Err(e) => write!(rec, "Transport {e:?}").unwrap(),
            }
            rec.write_str("\r\n").unwrap();
            send(&rec);
        }
        ok += usize::from(same);
    }
    write_line(
        &mut state.line,
        format_args!("m6:replay_summary ok={ok} fail={}", M6_VECTORS.len() - ok),
    );
}

#[cfg(feature = "hybrid-m6")]
fn edges(state: &mut DriverPrivate, packet: &mut [u8; 24]) {
    let normal =
        remote(packet, OP_PARSE_COMMAND, b"ECHO hello", BOUNDED) == Ok(Ok(Cmd::Echo("hello")));
    let bad = remote(packet, INVALID, b"PING", BOUNDED) == Err(Error::BadVersion);
    let timeout = kernel::rpc_submit(PARSE_REQ, DELAY, b"STAT", BOUNDED).is_ok_and(|id| {
        matches!(kernel::rpc_wait_reply(PARSE_REP, id, packet, Wait::For(5)),
            Err(e) if e.code == Code::OutcomeUnknown && e.detail == id.raw())
    });
    let stale = kernel::queue_receive(Q_META, &mut state.rx_pkt, Wait::For(50))
        .is_ok_and(|r| r.tag == DELAY && r.payload(&state.rx_pkt) == Some(&[1][..]));
    let recovered = remote(packet, OP_PARSE_COMMAND, b"PING", BOUNDED) == Ok(Ok(Cmd::Ping));
    let oversized = remote(packet, OP_PARSE_COMMAND, &state.tx_buf[..193], BOUNDED)
        == Err(Error::PayloadTooLong);
    let checks = [normal, bad, timeout && stale && recovered, oversized];
    let pass = checks.iter().filter(|&&ok| ok).count();
    write_line(
        &mut state.line,
        format_args!("m6:edge_checks pass={pass} fail={}", checks.len() - pass),
    );
}

// Only Ping and Echo are latency inputs. Hash all returned Echo bytes outside
// the timed interval, including warmups, with the same consumer for all paths.
fn consume(chk: u32, result: ParseResult<'_>) -> u32 {
    let mix = |v: u32, b: u8| (v ^ u32::from(b)).wrapping_mul(16777619);
    match result {
        Ok(Ok(Cmd::Ping)) => mix(chk, 1),
        Ok(Ok(Cmd::Echo(text))) => text.bytes().fold(mix(chk, 2), mix),
        _ => mix(chk, 0),
    }
}

#[derive(Clone, Copy)]
struct Stats {
    chk: u32,
    fail: usize,
    timeout: usize,
    irqs: u32,
    sum: u64,
    wide: usize,
}

// Four u32 sample streams would exhaust the entire arena without a stack.
// Store common values inline and retain full-width outliers in arrival order.
pub(super) struct Storage {
    wide: [[u32; 24]; DEPLOYS],
}

fn report(
    buf: &mut [u8; 512],
    name: &str,
    payload: &str,
    irq: bool,
    values: &mut [u16],
    wide: &mut [u32],
    stats: Stats,
) {
    if !irq && payload == "echo_64b" {
        let mut extra = wide.iter();
        for (batch, chunk) in values.chunks_exact(25).enumerate() {
            let mut rec = Record::new(buf);
            write!(
                rec,
                "m6_raw:payload=echo_64b deploy={name} start={} vals=",
                batch * 25
            )
            .unwrap();
            for (i, &v) in chunk.iter().enumerate() {
                let cycles = if v == u16::MAX {
                    *extra.next().unwrap()
                } else {
                    u32::from(v)
                };
                if i != 0 {
                    rec.write_char(',').unwrap();
                }
                write!(rec, "{cycles}").unwrap();
            }
            rec.write_str("\r\n").unwrap();
            send(&rec);
        }
    }

    sort_samples(values);
    sort_samples(wide);
    let rank = |i: usize| {
        if i < SAMPLES - wide.len() {
            u32::from(values[i])
        } else {
            wide[i - (SAMPLES - wide.len())]
        }
    };
    let mut rec = Record::new(buf);
    let mode = if irq { "tim2_1khz" } else { "none" };
    write!(rec, "m6:latency irq={mode} payload={payload} deploy={name} count={SAMPLES} ok={} fail={} timeout={} ",
        SAMPLES - stats.fail, stats.fail, stats.timeout).unwrap();
    write!(
        rec,
        "min={}cy avg={}cy p50={}cy p95={}cy max={}cy chk=0x{:08x}",
        rank(0),
        stats.sum / SAMPLES as u64,
        rank(SAMPLES / 2),
        rank(SAMPLES * 95 / 100),
        rank(SAMPLES - 1),
        stats.chk
    )
    .unwrap();
    if irq {
        write!(rec, " irqs={}", stats.irqs).unwrap();
    }
    rec.write_str("\r\n").unwrap();
    send(&rec);
}

#[inline(never)]
fn matrix(
    state: &mut DriverPrivate,
    adapters: &mut Adapters,
    payload: &str,
    input: &[u8],
    irq: bool,
) {
    // Use the same private SRAM source for all adapters. Only the H packet
    // crosses the protection boundary, never a pointer into this buffer.
    state.rx_pkt[..input.len()].copy_from_slice(input);
    let input = &state.rx_pkt[..input.len()];
    let expected = Ok(d0::parse_command(core::str::from_utf8(input).unwrap()));
    let mut stats = [Stats {
        chk: 0x811c9dc5,
        fail: 0,
        timeout: 0,
        irqs: 0,
        sum: 0,
        wide: 0,
    }; DEPLOYS];
    // SAFETY: exclusive scratch, u32 is at least u16-aligned, and both
    // integer types accept all bit patterns. M5 no longer needs these bytes.
    let (_, scratch, _) = unsafe { state.samples.align_to_mut::<u16>() };
    let (d0, local) = scratch.split_at_mut(SAMPLES);
    let mut wire = [0u16; SAMPLES];
    #[cfg(feature = "hybrid-m6")]
    let mut hybrid = [0u16; SAMPLES];
    let mut streams = [
        d0,
        local,
        &mut wire[..],
        #[cfg(feature = "hybrid-m6")]
        &mut hybrid[..],
    ];
    for round in 0..DEPLOYS {
        // Split at cumulative boundaries: 500 samples and 16 warmups do not
        // divide evenly by three. Hybrid retains four batches of 125 + 4.
        let first = round * SAMPLES / DEPLOYS;
        let batch = (round + 1) * SAMPLES / DEPLOYS - first;
        let pre = (round + 1) * WARMUP / DEPLOYS - round * WARMUP / DEPLOYS;
        for position in 0..DEPLOYS {
            let i = (round + position) % DEPLOYS;
            let s = &mut stats[i];
            let before = tim2_read(TIM2_CCR3_ADDR);
            for n in 0..pre + batch {
                let bytes = black_box(input);
                let start = tim2_cnt();
                let result = black_box(adapters.parse(i, bytes));
                let cycles = elapsed_cycles(tim2_cnt(), start);
                s.chk = black_box(consume(s.chk, result));
                if n < pre {
                    assert_eq!(result, expected, "M6 warmup");
                    continue;
                }
                s.fail += usize::from(result != expected);
                s.timeout += usize::from(result == Err(Error::Timeout));
                s.sum += u64::from(cycles);
                if cycles >= u32::from(u16::MAX) {
                    *state.m6.wide[i]
                        .get_mut(s.wide)
                        .expect("M6 outlier capacity") = cycles;
                    s.wide += 1;
                }
                streams[i][first + n - pre] = cycles.min(u16::MAX.into()) as u16;
            }
            stats[i].irqs += tim2_read(TIM2_CCR3_ADDR).wrapping_sub(before);
            // A priority-3 server is preempted inside its final reply SVC.
            // Let it reach the blocking accept before the next local batch.
            #[cfg(feature = "m6-peer-low-prio")]
            if i == 3 {
                kernel::clock_sleep(CLOCK, 2).expect("Peer re-arm");
            }
        }
    }
    for (i, stream) in streams.iter_mut().enumerate() {
        report(
            &mut state.tx_buf,
            NAMES[i],
            payload,
            irq,
            stream,
            &mut state.m6.wide[i][..stats[i].wide],
            stats[i],
        );
    }
}

#[inline(never)]
pub(super) fn run(state: &mut DriverPrivate) {
    #[cfg(feature = "hybrid-m6")]
    write_line(
        &mut state.line,
        format_args!("m6:meta driver_prio=2 peer_prio={PEER_PRIO} irq_hz=1000"),
    );
    #[cfg(not(feature = "hybrid-m6"))]
    write_line(
        &mut state.line,
        format_args!("m6:meta driver_prio=2 peer_prio={PEER_PRIO} irq_hz=1000 mode=local_only"),
    );
    let mut adapters = Adapters {
        wire: LocalWireAdapter::default(),
        #[cfg(feature = "hybrid-m6")]
        packet: [0; 24],
    };
    replay(state, &mut adapters);
    #[cfg(feature = "hybrid-m6")]
    edges(state, &mut adapters.packet);
    let payloads: [(&str, &[u8]); 7] = [
        ("short_4b", b"PING"),
        ("echo_16b", M6_VECTORS[35].1),
        ("echo_64b", M6_VECTORS[36].1),
        ("echo_84b", M6_VECTORS[37].1),
        ("echo_85b", M6_VECTORS[38].1),
        ("echo_96b", M6_VECTORS[40].1),
        ("echo_192b", M6_VECTORS[44].1),
    ];
    for (name, input) in payloads {
        matrix(state, &mut adapters, name, input, false);
    }
    // Reject a boot if the timed window ever overlaps a clean measurement
    // or ends before the last interference measurement.
    assert_eq!(tim2_read(TIM2_DIER_ADDR), 1 << 2);
    while tim2_read(TIM2_DIER_ADDR) == 1 << 2 {
        kernel::clock_sleep(CLOCK, 5).expect("M6 start");
    }
    for (name, input) in [payloads[2], payloads[6]] {
        matrix(state, &mut adapters, name, input, true);
    }
    assert_eq!(tim2_read(TIM2_DIER_ADDR), 1 << 1);
    while tim2_read(TIM2_DIER_ADDR) != 0 {
        kernel::clock_sleep(CLOCK, 5).expect("M6 stop");
    }
    #[cfg(feature = "hybrid-m6")]
    {
        let id = kernel::rpc_submit(PARSE_REQ, STOP, &[], BOUNDED).expect("stop Peer");
        kernel::rpc_wait_reply(PARSE_REP, id, &mut adapters.packet, BOUNDED).expect("Peer stopped");
    }
    write_line(&mut state.line, format_args!("m6 complete"));
}
