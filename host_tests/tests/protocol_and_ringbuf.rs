#![allow(dead_code)]

#[path = "../../src/app_protocol.rs"]
mod app_protocol;

#[path = "../../src/cnc_gcode.rs"]
mod cnc_gcode;

#[path = "../../src/ipc/ringbuf_core.rs"]
mod ringbuf_core;

use app_protocol::{
    CncCommand, CncLinkCommand, LedCommand, LineAssembler, LineAssemblerEvent, ParsedCommand,
    parse_command,
};
use cnc_gcode::{MAX_GCODE_LINE_LEN, PreprocessError, preprocess_line};
use ringbuf_core::{RingBuf, RingBufError};

#[test]
fn parse_basic_commands() {
    assert_eq!(parse_command("PING"), Ok(ParsedCommand::Ping));
    assert_eq!(parse_command("ECHO soak"), Ok(ParsedCommand::Echo("soak")));
    assert_eq!(
        parse_command("LED toggle"),
        Ok(ParsedCommand::Led(LedCommand::Toggle))
    );
    assert_eq!(parse_command("PWM 100"), Ok(ParsedCommand::Pwm(100)));
    assert_eq!(parse_command("STAT"), Ok(ParsedCommand::Stat));
    assert_eq!(
        parse_command("CNC CLEAR"),
        Ok(ParsedCommand::Cnc(CncCommand::Clear))
    );
    assert_eq!(
        parse_command("CNC LOAD LINE g1 x1.2 y3.4"),
        Ok(ParsedCommand::Cnc(CncCommand::LoadLine("g1 x1.2 y3.4")))
    );
    assert_eq!(
        parse_command("CNC LINK BRIDGE"),
        Ok(ParsedCommand::Cnc(CncCommand::Link(CncLinkCommand::Bridge)))
    );
    assert_eq!(
        parse_command("CNC RX <Idle|MPos:0.000,0.000,0.000>"),
        Ok(ParsedCommand::Cnc(CncCommand::Rx(
            "<Idle|MPos:0.000,0.000,0.000>"
        )))
    );
}

#[test]
fn reject_invalid_commands() {
    assert!(parse_command("").is_err());
    assert!(parse_command("LED blink").is_err());
    assert!(parse_command("PWM 101").is_err());
    assert!(parse_command("PWM nope").is_err());
    assert!(parse_command("UNKNOWN").is_err());
    assert!(parse_command("CNC LOAD").is_err());
    assert!(parse_command("CNC LINK USB").is_err());
    assert!(parse_command("CNC RX").is_err());
}

#[test]
fn line_assembler_handles_complete_partial_and_sticky_lines() {
    let mut assembler = LineAssembler::<8>::new();

    for byte in b"PING\r" {
        assert!(matches!(
            assembler.push_byte(*byte),
            LineAssemblerEvent::None
        ));
    }
    assert!(matches!(
        assembler.push_byte(b'\n'),
        LineAssemblerEvent::Line(_)
    ));

    let mut outputs = [0u8; 2];
    let mut count = 0usize;
    for byte in b"ECHO\r\nSTAT\r\n" {
        if let LineAssemblerEvent::Line(line) = assembler.push_byte(*byte) {
            outputs[count] = line.as_bytes().len() as u8;
            count += 1;
        }
    }

    assert_eq!(count, 2);
    assert_eq!(outputs, [4, 4]);
}

#[test]
fn line_assembler_recovers_after_overflow() {
    let mut assembler = LineAssembler::<4>::new();

    for byte in b"HELLO" {
        if *byte == b'O' {
            assert_eq!(assembler.push_byte(*byte), LineAssemblerEvent::Dropped);
        } else {
            assert_eq!(assembler.push_byte(*byte), LineAssemblerEvent::None);
        }
    }

    assert_eq!(assembler.push_byte(b'\n'), LineAssemblerEvent::None);

    for byte in b"OK\r\n" {
        if let LineAssemblerEvent::Line(line) = assembler.push_byte(*byte) {
            assert_eq!(line.as_bytes(), b"OK");
            return;
        }
    }

    panic!("expected recovered line");
}

#[test]
fn line_assembler_reports_partial_line_state() {
    let mut assembler = LineAssembler::<8>::new();

    assert!(!assembler.has_partial_line());
    assert_eq!(assembler.push_byte(b'P'), LineAssemblerEvent::None);
    assert!(assembler.has_partial_line());
    assert!(matches!(
        assembler.push_byte(b'\n'),
        LineAssemblerEvent::Line(_)
    ));
    assert!(!assembler.has_partial_line());

    assembler.drop_current_line();
    assert!(assembler.has_partial_line());
    assert_eq!(assembler.push_byte(b'\n'), LineAssemblerEvent::None);
    assert!(!assembler.has_partial_line());
}

#[test]
fn ringbuf_push_pop_wrap_and_full() {
    let mut buf = RingBuf::<4>::new();
    assert_eq!(buf.capacity(), 4);
    assert!(buf.is_empty());

    assert_eq!(buf.push_slice(b"abc"), 3);
    assert_eq!(buf.len(), 3);
    assert_eq!(buf.pop(), Some(b'a'));
    assert_eq!(buf.push_slice(b"de"), 2);
    assert!(buf.is_full());
    assert_eq!(buf.push(b'f'), Err(RingBufError::Full));

    let mut out = [0u8; 4];
    let popped = buf.pop_slice(&mut out);
    assert_eq!(popped, 4);
    assert_eq!(&out[..popped], b"bcde");
    assert!(buf.is_empty());
}

#[test]
fn preprocess_gcode_strips_comments_and_uppercases() {
    let mut out = [0u8; MAX_GCODE_LINE_LEN];
    let len = preprocess_line(" g1 x1 y2 (move) ; comment ", &mut out).unwrap();
    assert_eq!(&out[..len], b"G1 X1 Y2");
}

#[test]
fn preprocess_gcode_rejects_empty_and_overlong_lines() {
    let mut out = [0u8; MAX_GCODE_LINE_LEN];
    assert_eq!(
        preprocess_line(" ; only comment", &mut out),
        Err(PreprocessError::Empty)
    );

    let long = "G1 ".to_string() + &"X".repeat(MAX_GCODE_LINE_LEN + 4);
    assert_eq!(
        preprocess_line(&long, &mut out),
        Err(PreprocessError::TooLong)
    );
}

#[test]
fn protected_service_contract_preserves_complete_192_byte_commands() {
    assert_eq!(app_protocol::MAX_LINE_LEN, 192);
    let mut assembler = LineAssembler::<{ app_protocol::MAX_LINE_LEN }>::new();
    let mut command = [b'A'; app_protocol::MAX_LINE_LEN];
    command[..5].copy_from_slice(b"ECHO ");
    for byte in command {
        assert_eq!(assembler.push_byte(byte), LineAssemblerEvent::None);
    }
    let LineAssemblerEvent::Line(line) = assembler.push_byte(b'\n') else {
        panic!("maximum-size command was dropped");
    };
    assert_eq!(line.as_bytes(), command);
    assert_eq!(
        parse_command(core::str::from_utf8(line.as_bytes()).unwrap()),
        Ok(ParsedCommand::Echo(&"A".repeat(187)))
    );
    for byte in command {
        let _ = assembler.push_byte(byte);
    }
    assert_eq!(assembler.push_byte(b'A'), LineAssemblerEvent::Dropped);
    assert_eq!(assembler.push_byte(b'\n'), LineAssemblerEvent::None);
    for byte in b"PING" {
        let _ = assembler.push_byte(*byte);
    }
    let LineAssemblerEvent::Line(line) = assembler.push_byte(b'\n') else {
        panic!("parser did not recover after an overlong command");
    };
    assert_eq!(line.as_bytes(), b"PING");
}

#[cfg(not(board_f103))]
#[test]
fn protected_service_contract_keeps_f411_job_budget_and_raw_load_semantics() {
    assert_eq!(MAX_GCODE_LINE_LEN, 120);
    assert_eq!(cnc_gcode::MAX_JOB_LINES, 128);
    assert_eq!(cnc_gcode::JOB_ARENA_BYTES, 8192);
    let command = "CNC LOAD LINE g1 x1 ; ".to_string() + &"comment".repeat(20);
    assert!(command.len() <= app_protocol::MAX_LINE_LEN);
    let Ok(ParsedCommand::Cnc(CncCommand::LoadLine(raw))) = parse_command(&command) else {
        panic!("load input was not preserved by the protocol parser");
    };
    assert!(raw.len() > MAX_GCODE_LINE_LEN);
    let mut normalized = [0u8; MAX_GCODE_LINE_LEN];
    let len = preprocess_line(raw, &mut normalized).unwrap();
    assert_eq!(&normalized[..len], b"G1 X1");
}
