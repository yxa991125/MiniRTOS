//! Host exporter of the existing capacity stimulus, not a firmware simulation.
#[allow(dead_code)]
#[path = "../../tests/qemu_mpu/src/capacity_program.rs"]
mod program;
#[allow(dead_code)]
#[path = "../../tests/qemu_mpu/src/bridge_program.rs"]
mod control;
#[allow(dead_code)]
#[path = "../../src/cnc_gcode.rs"]
mod gcode;

fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert_eq!(args.len(), 2);
    if args[1] == "control" {
        for index in 0..control::LINES {
            let mut line = [0; control::LINE_BYTES];
            control::line(index, &mut line);
            emit(&line);
        }
        return;
    }
    let limit = match args[1].as_str() {
        "lines" => program::Limit::Lines,
        "bytes" => program::Limit::Bytes,
        _ => panic!("Expected lines, bytes or control"),
    };
    assert_eq!(gcode::MAX_JOB_LINES, 128);
    assert_eq!(gcode::JOB_ARENA_BYTES, 8192);
    assert_eq!(gcode::MAX_GCODE_LINE_LEN, 120);
    let mut bytes = 0;
    for index in 0..limit.lines() {
        let mut line = [0; 120];
        let len = limit.line(index, &mut line);
        emit(&line[..len]);
        bytes += len;
    }
    assert_eq!(bytes, limit.bytes());
}

fn emit(line: &[u8]) {
    let text = std::str::from_utf8(line).unwrap();
    let mut normalized = [0; 120];
    assert_eq!(gcode::preprocess_line(text, &mut normalized), Ok(line.len()));
    assert_eq!(&normalized[..line.len()], line);
    println!("{text}");
}
