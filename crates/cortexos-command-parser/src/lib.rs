#![no_std]
#![forbid(unsafe_code)]

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LedCommand {
    On,
    Off,
    Toggle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParsedCommand<'a> {
    Ping,
    Echo(&'a str),
    Led(LedCommand),
    Pwm(u8),
    Stat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    Unknown,
    InvalidLed,
    InvalidPwm,
}

pub const MAX_LINE_LEN: usize = 192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParsedSpan {
    Ping,
    Echo { start: u16, len: u16 },
    Led(LedCommand),
    Pwm(u8),
    Stat,
}

/// Offsets count bytes in the original input, including leading whitespace.
/// Overlong lines are outside the command grammar (Unknown). Transports
/// enforce the same bound before parsing to report PayloadTooLong instead.
pub fn parse_command_spans(text: &str) -> Result<ParsedSpan, ParseError> {
    if text.len() > MAX_LINE_LEN {
        return Err(ParseError::Unknown);
    }
    // The trimmed argument is a suffix of this prefix, even when it repeats
    // the verb. Keep the end cursor in the original coordinate system.
    let prefix = text.trim_end();
    Ok(match parse_trimmed(prefix.trim_start())? {
        ParsedCommand::Ping => ParsedSpan::Ping,
        ParsedCommand::Echo("") => ParsedSpan::Echo { start: 0, len: 0 },
        ParsedCommand::Echo(arg) => {
            const { assert!(MAX_LINE_LEN <= u16::MAX as usize) };
            ParsedSpan::Echo {
                start: (prefix.len() - arg.len()) as u16,
                len: arg.len() as u16,
            }
        }
        ParsedCommand::Led(led) => ParsedSpan::Led(led),
        ParsedCommand::Pwm(percent) => ParsedSpan::Pwm(percent),
        ParsedCommand::Stat => ParsedSpan::Stat,
    })
}

pub fn parse_command(text: &str) -> Result<ParsedCommand<'_>, ParseError> {
    if text.len() > MAX_LINE_LEN {
        return Err(ParseError::Unknown);
    }
    parse_trimmed(text.trim())
}

fn parse_trimmed(text: &str) -> Result<ParsedCommand<'_>, ParseError> {
    if text.is_empty() {
        return Err(ParseError::Empty);
    }

    let mut parts = text.splitn(2, char::is_whitespace);
    let cmd = parts.next().unwrap_or("");
    let arg = parts.next().unwrap_or("").trim();

    if cmd.eq_ignore_ascii_case("PING") {
        return Ok(ParsedCommand::Ping);
    }

    if cmd.eq_ignore_ascii_case("ECHO") {
        return Ok(ParsedCommand::Echo(arg));
    }

    if cmd.eq_ignore_ascii_case("LED") {
        if arg.eq_ignore_ascii_case("ON") {
            return Ok(ParsedCommand::Led(LedCommand::On));
        }
        if arg.eq_ignore_ascii_case("OFF") {
            return Ok(ParsedCommand::Led(LedCommand::Off));
        }
        if arg.eq_ignore_ascii_case("TOGGLE") {
            return Ok(ParsedCommand::Led(LedCommand::Toggle));
        }
        return Err(ParseError::InvalidLed);
    }

    if cmd.eq_ignore_ascii_case("PWM") {
        let Ok(percent) = arg.parse::<u8>() else {
            return Err(ParseError::InvalidPwm);
        };
        if percent > 100 {
            return Err(ParseError::InvalidPwm);
        }
        return Ok(ParsedCommand::Pwm(percent));
    }

    if cmd.eq_ignore_ascii_case("STAT") {
        return Ok(ParsedCommand::Stat);
    }

    Err(ParseError::Unknown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_are_bytes_from_the_untrimmed_line() {
        for (line, start, len, arg) in [
            (" EChO EChO EChO ", 6, 9, "EChO EChO"),
            ("ECHO", 0, 0, ""),
            (" ECHO \t\u{3000}", 0, 0, ""),
            ("\u{3000}echo\u{3000}\t\u{e9}! ", 11, 3, "\u{e9}!"),
            ("echo a  b", 5, 4, "a  b"),
        ] {
            assert_eq!(
                parse_command_spans(line),
                Ok(ParsedSpan::Echo { start, len })
            );
            assert_eq!(parse_command(line), Ok(ParsedCommand::Echo(arg)));
            assert_eq!(&line[start as usize..(start + len) as usize], arg);
        }
    }

    #[test]
    fn bounds_apply_before_trimming_or_narrowing() {
        let mut bytes = [b' '; u16::MAX as usize + 1];
        bytes[..4].copy_from_slice(b"PING");
        let text = core::str::from_utf8(&bytes).unwrap();
        assert_eq!(
            parse_command_spans(&text[..MAX_LINE_LEN]),
            Ok(ParsedSpan::Ping)
        );
        for n in [MAX_LINE_LEN + 1, text.len()] {
            assert_eq!(parse_command_spans(&text[..n]), Err(ParseError::Unknown));
            assert_eq!(parse_command(&text[..n]), Err(ParseError::Unknown));
        }
    }

    #[test]
    fn classifications_and_business_errors() {
        for (line, result) in [
            ("ping extra", Ok(ParsedSpan::Ping)),
            ("Stat extra", Ok(ParsedSpan::Stat)),
            ("LeD toggle", Ok(ParsedSpan::Led(LedCommand::Toggle))),
            ("PWM 045", Ok(ParsedSpan::Pwm(45))),
            ("\t", Err(ParseError::Empty)),
            ("CNC", Err(ParseError::Unknown)),
            ("LED on off", Err(ParseError::InvalidLed)),
            ("PWM 101", Err(ParseError::InvalidPwm)),
            ("PWM 256", Err(ParseError::InvalidPwm)),
        ] {
            assert_eq!(parse_command_spans(line), result);
        }
    }
}
