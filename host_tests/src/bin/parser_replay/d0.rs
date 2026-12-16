// Frozen verbatim from b38de93:apps/app-protected-ref/src/app_protocol.rs.
use cortexos_command_parser::{LedCommand, ParseError, ParsedCommand};

pub fn parse_command(text: &str) -> Result<ParsedCommand<'_>, ParseError> {
    let text = text.trim();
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
