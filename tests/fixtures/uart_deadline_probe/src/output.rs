//! Fixed fixture records without formatting callbacks or nested PanicInfo output.
#![forbid(unsafe_code)]

pub trait Sink {
    fn write(&mut self, bytes: &[u8]) -> bool;
}

fn text(sink: &mut impl Sink, bytes: &[u8]) -> Option<()> {
    sink.write(bytes).then_some(())
}

fn decimal(sink: &mut impl Sink, mut value: u32) -> Option<()> {
    let mut digits = [0; 10];
    let mut start = digits.len();
    loop {
        start -= 1;
        digits[start] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    text(sink, &digits[start..])
}

fn field(sink: &mut impl Sink, label: &[u8], value: u32) -> Option<()> {
    text(sink, label)?;
    decimal(sink, value)
}

pub fn armed(sink: &mut impl Sink, variant: u32, operation: u32, input: u32) -> bool {
    fn record(sink: &mut impl Sink, variant: u32, operation: u32, input: u32) -> Option<()> {
        field(sink, b"UART_DEADLINE_ARMED variant=", variant)?;
        field(sink, b" operation=", operation)?;
        field(sink, b" rx_input=", input)?;
        text(sink, b" watchdog=false\r\n")
    }
    record(sink, variant, operation, input).is_some()
}

pub fn result(sink: &mut impl Sink, values: &[u32; 10]) -> bool {
    fn record(sink: &mut impl Sink, values: &[u32; 10]) -> Option<()> {
        let labels: [&[u8]; 10] = [
            b"UART_DEADLINE_RESULT variant=",
            b" status=",
            b" value=",
            b" registered=",
            b" deadline=",
            b" event=",
            b" delivered=",
            b" selected=",
            b" tx_bytes=",
            b" rx_bytes=",
        ];
        for (label, value) in labels.iter().zip(values) {
            field(sink, label, *value)?;
        }
        text(sink, b" valid=true\r\n")
    }
    record(sink, values).is_some()
}

pub fn failure(sink: &mut impl Sink, line: u32) -> bool {
    fn record(sink: &mut impl Sink, line: u32) -> Option<()> {
        field(sink, b"UART_DEADLINE_FAIL line=", line)?;
        text(sink, b"\r\n")
    }
    record(sink, line).is_some()
}
