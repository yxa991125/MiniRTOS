//! Binary backend for experiments/hybrid-isolation/replay.py.
//! Input: one byte length + raw bytes per case. Output: three lines per case,
//! always D0, L, W. No expected classifications are supplied to this process.
#![forbid(unsafe_code)]

mod d0;

use cortexos_command_parser::{ParseError, ParsedCommand};
use cortexos_parse_service::{LocalDirectAdapter, LocalWireAdapter, ParseService};
use std::io::{self, Read};

fn emit(result: Result<ParsedCommand<'_>, ParseError>) {
    match result {
        Ok(ParsedCommand::Echo(text)) => {
            print!("Echo ");
            for byte in text.bytes() {
                print!("{byte:02x}");
            }
            println!();
        }
        Ok(ParsedCommand::Led(value)) => println!("Led {value:?}"),
        Ok(ParsedCommand::Pwm(value)) => println!("Pwm {value}"),
        Ok(ParsedCommand::Ping) => println!("Ping"),
        Ok(ParsedCommand::Stat) => println!("Stat"),
        Err(error) => println!("{error:?}"),
    }
}

fn main() -> io::Result<()> {
    let mut direct = LocalDirectAdapter;
    let mut wire = LocalWireAdapter::default();
    let mut stdin = io::stdin().lock();
    let mut len = [0];
    let mut buf = [0; 255];
    while stdin.read(&mut len)? != 0 {
        let input = &mut buf[..usize::from(len[0])];
        stdin.read_exact(input)?;
        emit(d0::parse_command(
            std::str::from_utf8(input).expect("UTF-8 vector"),
        ));
        emit(direct.parse(input).expect("L transport"));
        emit(wire.parse(input).expect("W transport"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{hint::black_box, process::Command};

    #[test]
    fn d0_is_the_verbatim_baseline_not_the_extracted_parser() {
        let output = Command::new("git")
            .args(["show", "b38de9377c12b47edf994e20bcb2913f8c9f604d:apps/app-protected-ref/src/app_protocol.rs"])
            .output().expect("git show D0");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let baseline = String::from_utf8(output.stdout)
            .unwrap()
            .replace("\r\n", "\n");
        let snapshot = include_str!("d0.rs").replace("\r\n", "\n");
        let signature = "pub fn parse_command(";
        assert_eq!(
            &snapshot[snapshot.find(signature).unwrap()..],
            &baseline[baseline.find(signature).unwrap()..]
        );
    }

    #[test]
    fn live_inputs_drive_both_adapters_and_echo_borrows_the_original() {
        let mut direct = LocalDirectAdapter;
        let mut wire = LocalWireAdapter::default();
        for n in black_box(0..=255) {
            let line = format!("PWM {n}");
            let expected = d0::parse_command(&line);
            assert_eq!(direct.parse(line.as_bytes()), Ok(expected));
            assert_eq!(wire.parse(line.as_bytes()), Ok(expected));
        }
        let line = black_box(String::from(" EChO EChO EChO "));
        for service in [&mut direct as &mut dyn ParseService, &mut wire] {
            let Ok(Ok(ParsedCommand::Echo(arg))) = service.parse(line.as_bytes()) else {
                panic!("expected echo");
            };
            assert_eq!(arg, "EChO EChO");
            assert_eq!(arg.as_ptr(), line[6..].as_ptr());
        }
    }
}
