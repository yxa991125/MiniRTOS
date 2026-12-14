"""Bounded read-only Tcl observation. This does not authorize hardware access."""
from fractions import Fraction
import re
import time

HOST_RESOLUTION_NS = 1_000


class Refusal(ValueError):
    pass


def require(condition, message):
    if not condition:
        raise Refusal(message)


def uint(value, bits=32):
    require(type(value) is int and 0 <= value < 1 << bits, "invalid unsigned integer")
    return value


def parse_values(raw):
    require(type(raw) is bytes and len(raw) <= 16384, "oversize or non-byte Tcl reply")
    try:
        tokens = raw.decode("ascii").split()
    except UnicodeError as error:
        raise Refusal("non-ASCII Tcl reply") from error
    require(all(re.fullmatch(r"(?:0[xX][0-9a-fA-F]+|[0-9]+)", t) for t in tokens),
            "Tcl error or nonnumeric reply")
    words = [uint(int(t, 16 if t.lower().startswith("0x") else 10)) for t in tokens]
    return words


class ReadOnlyTcl:
    """Caller-owned connected loopback socket; no attach, reset, halt or writes."""
    def __init__(self, connection):
        require(connection.getpeername()[0] in ("127.0.0.1", "::1"), "Tcl endpoint must be loopback")
        self.connection = connection
        self.failed = False
        self.last_raw = b""

    def _exchange(self, command):
        require(not self.failed, "failed transport cannot be retried")
        request = command.encode("ascii") + b"\x1a"
        self.last_raw = b""
        deadline = time.monotonic() + 1.0
        try:
            self.connection.settimeout(1.0)
            self.connection.sendall(request)
            while True:
                remaining = deadline - time.monotonic()
                require(remaining > 0, "Tcl reply deadline")
                self.connection.settimeout(remaining)
                data = self.connection.recv(4096)
                require(bool(data), "Tcl connection closed")
                self.last_raw += data
                require(len(self.last_raw) <= 16385, "Tcl reply limit")
                if b"\x1a" in self.last_raw:
                    require(self.last_raw.endswith(b"\x1a") and self.last_raw.count(b"\x1a") == 1,
                            "unexpected Tcl framing")
                    return self.last_raw[:-1]
        except (OSError, ValueError):
            self.failed = True
            raise

def host_clock():
    info = time.get_clock_info("perf_counter")
    require(info.monotonic and not info.adjustable, "host interval clock must be monotonic and nonadjustable")
    resolution = Fraction(str(info.resolution)) * 1_000_000_000
    quantum = -(-resolution.numerator // resolution.denominator)
    require(0 < quantum <= HOST_RESOLUTION_NS, "host interval clock resolution exceeds 1 us")
    return {"implementation": info.implementation, "monotonic": info.monotonic,
            "adjustable": info.adjustable, "resolution_seconds": str(info.resolution),
            "resolution_ns": quantum, "accuracy_calibrated": False}
