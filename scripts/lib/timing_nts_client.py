"""RFC 8915 NTS-KE and single-use NTPv4 queries. Network only in CLI transports."""
import argparse
from fractions import Fraction
import hashlib
import hmac
import ipaddress
import json
import os
from pathlib import Path
import re
import select
import socket
import struct
import time

from cryptography import x509
from cryptography.exceptions import InvalidTag
from cryptography.hazmat.primitives.cmac import CMAC
from cryptography.hazmat.primitives.ciphers import algorithms
from cryptography.hazmat.primitives.serialization import Encoding
from cryptography.hazmat.primitives.ciphers.aead import AESSIV
from OpenSSL import SSL
import certifi


def require(condition, message):
    if not condition:
        raise ValueError(message)


def rational(value):
    return dict(numerator=value.numerator, denominator=value.denominator)


def s2v_short_tag(key, associated, plaintext=b''):
    """RFC 5297 section 2.4 short-string S2V; empty SIV has no CTR ciphertext."""
    require(len(key) == 32 and len(plaintext) < 16, 'AES-SIV-256 short-message input')
    def cmac(value):
        mac = CMAC(algorithms.AES(key[:16]))
        mac.update(value)
        return int.from_bytes(mac.finalize(),'big')
    def dbl(value):
        return ((value << 1) & ((1 << 128)-1)) ^ (0x87 if value >> 127 else 0)
    d = cmac(bytes(16))
    for value in associated:
        d = dbl(d) ^ cmac(value)
    padded = plaintext+b'\x80'+bytes(15-len(plaintext))
    return cmac((dbl(d)^int.from_bytes(padded,'big')).to_bytes(16,'big')).to_bytes(16,'big')


def aead_encrypt(key, plaintext, associated):
    return AESSIV(key).encrypt(plaintext,associated) if plaintext else s2v_short_tag(key,associated)


def aead_decrypt(key, ciphertext, associated):
    if len(ciphertext) == 16:
        if not hmac.compare_digest(ciphertext,s2v_short_tag(key,associated)):
            raise InvalidTag('empty-message AES-SIV tag mismatch')
        return b''
    return AESSIV(key).decrypt(ciphertext,associated)


def record(kind, body=b''):
    return struct.pack('!HH', kind, len(body)) + body


def encode_ke_request():
    return record(0x8001, b'\0\0') + record(0x8004, b'\0\x0f') + record(0x8000)


def dns_name(host):
    require(type(host) is str and 0 < len(host) <= 253, 'invalid DNS name')
    name = host.encode('idna').decode('ascii').lower()
    require(all(re.fullmatch(r'[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?', s)
                for s in name.split('.')), 'invalid DNS labels')
    require(not re.fullmatch(r'[0-9.]+', name), 'DNS hostname, not IP address, required')
    return name


def verify_hostname_match(cert, host):
    host = dns_name(host)
    names = cert.extensions.get_extension_for_class(x509.SubjectAlternativeName).value
    sans = names.get_values_for_type(x509.DNSName)
    for san in sans:
        if san.startswith('*.'):
            suffix = dns_name(san[2:])
            require(len(suffix.split('.')) >= 2, 'overbroad SAN wildcard')
            if host.split('.')[1:] == suffix.split('.'):
                return True
        elif dns_name(san) == host:
            return True
    raise ValueError('SAN hostname mismatch: ' + host)


def parse_ke_response(raw, host, *, tls_version='TLSv1.3', alpn=b'ntske/1'):
    require(tls_version == 'TLSv1.3' and alpn == b'ntske/1', 'TLSv1.3 and ntske/1 required')
    require(type(raw) is bytes and len(raw) <= 1_048_576, 'invalid KE response')
    result = dict(host=dns_name(host), ntp_host=dns_name(host), ntp_port=123, cookies_hex=[])
    seen, offset, ended = set(), 0, False
    while offset < len(raw):
        require(not ended and offset + 4 <= len(raw), 'trailing/truncated KE record')
        kind, size = struct.unpack_from('!HH', raw, offset)
        offset += 4
        require(offset + size <= len(raw), 'truncated KE body')
        body = raw[offset:offset+size]
        offset += size
        tag = kind & 0x7fff
        if tag in (0, 1, 4, 6, 7):
            require(tag not in seen, 'duplicate KE singleton')
            seen.add(tag)
        if tag == 0:
            require(kind == 0x8000 and not body, 'invalid KE end')
            ended = True
        elif tag in (1, 4):
            require((tag == 4 or kind == 0x8001) and body == (b'\0\0' if tag == 1 else b'\0\x0f'),
                    'unsupported KE protocol/AEAD selection')
        elif tag in (2, 3):
            raise ValueError('NTS-KE error/warning record')
        elif tag == 5:
            require(kind == 5 and 0 < size <= 1024, 'invalid KE cookie')
            result['cookies_hex'].append(body.hex())
        elif tag == 6:
            text = body.decode('ascii')
            try:
                result['ntp_host'] = str(ipaddress.ip_address(text))
            except ValueError:
                result['ntp_host'] = dns_name(text)
        elif tag == 7:
            require(size == 2, 'invalid KE port')
            result['ntp_port'] = struct.unpack('!H', body)[0]
            require(result['ntp_port'] > 0, 'zero NTP port')
        else:
            require(not kind & 0x8000, 'unknown critical KE record')
    require(ended and {0, 1, 4} <= seen and len(result['cookies_hex']) >= 2,
            'incomplete KE negotiation or fewer than two cookies')
    result.update(tls_version=tls_version, ke_raw_hex=raw.hex())
    return result


def extension(kind, body):
    padded = body + bytes((-len(body)) % 4)
    return struct.pack('!HH', kind, 4 + len(padded)) + padded


def extensions(data, start=0):
    rows = []
    while start < len(data):
        require(start + 4 <= len(data), 'truncated EF header')
        kind, size = struct.unpack_from('!HH', data, start)
        require(size >= 4 and size % 4 == 0 and start + size <= len(data), 'malformed EF length')
        rows.append((kind, start, data[start+4:start+size]))
        start += size
    return rows


def build_nts_request(session, cookie_index, *, uid=None, nonce=None, tx_stamp=None):
    require(type(cookie_index) is int and 0 <= cookie_index < len(session['cookies_hex']), 'cookie index')
    cookie = bytes.fromhex(session['cookies_hex'][cookie_index])
    key = bytes.fromhex(session['c2s_hex'])
    uid, nonce = os.urandom(32) if uid is None else uid, os.urandom(16) if nonce is None else nonce
    stamp = os.urandom(8) if tx_stamp is None else tx_stamp
    require(len(key) == 32 and len(uid) == 32 and len(nonce) == 16 and len(stamp) == 8
            and any(stamp) and 0 < len(cookie) <= 1024, 'invalid request material')
    prefix = b'\x23' + bytes(39) + stamp + extension(0x0104, uid) + extension(0x0204, cookie)
    ciphertext = aead_encrypt(key, b'', [prefix, nonce])
    return prefix + extension(0x0404, struct.pack('!HH', 16, len(ciphertext)) + nonce + ciphertext)


def parse_and_verify_nts_reply(reply, request, s2c):
    require(type(reply) is bytes and len(reply) >= 48 and len(request) >= 48, 'short NTP packet')
    req_uid = [body for tag, _, body in extensions(request, 48) if tag == 0x0104]
    rows = extensions(reply, 48)
    require(len(req_uid) == 1 and len(req_uid[0]) == 32, 'invalid request UID')
    require([tag for tag, _, _ in rows] == [0x0104, 0x0404], 'unexpected/duplicate/unprotected response EF')
    require(rows[0][2] == req_uid[0], 'UID mismatch')
    _, offset, body = rows[-1]
    require(len(body) >= 4, 'short authenticator')
    nl, cl = struct.unpack_from('!HH', body)
    end = 4 + ((nl + 3) // 4) * 4
    require(16 <= nl <= 64 and not any(body[4+nl:end]) and cl >= 16 and end + cl <= len(body)
            and len(body) == end + ((cl+3)//4)*4 and not any(body[end+cl:]), 'malformed authenticator')
    require(len(s2c) == 32, 'invalid S2C key')
    plaintext = aead_decrypt(s2c, body[end:end+cl], [reply[:offset], body[4:4+nl]])
    for tag, _, cookie in extensions(plaintext):
        require(tag == 0x0204 and 0 < len(cookie) <= 1024, 'invalid encrypted EF')
    require(reply[0] >> 6 == 0 and (reply[0] >> 3) & 7 == 4 and reply[0] & 7 == 4
            and 1 <= reply[1] <= 3, 'unsynchronized/unsupported NTP header')
    ref, origin, receive, transmit = struct.unpack_from('!QQQQ', reply, 16)
    require(origin == int.from_bytes(request[40:48], 'big'), 'NTP origin mismatch')
    require(0 < ref <= receive <= transmit and transmit-ref <= 3600 << 32, 'stale/reversed NTP timestamps')
    delay = Fraction(struct.unpack_from('!i', reply, 4)[0], 65536)
    dispersion = Fraction(struct.unpack_from('!I', reply, 8)[0], 65536)
    precision = struct.unpack_from('!b', reply, 3)[0]
    require(0 <= delay <= 1 and dispersion <= 1 and -64 <= precision <= 0, 'NTP error budget unsupported')
    precision_sec = Fraction(2) ** precision
    values = dict(receive=Fraction(receive, 1 << 32), transmit=Fraction(transmit, 1 << 32),
                  root_delay=delay, root_dispersion=dispersion, precision_sec=precision_sec,
                  distance=delay/2 + dispersion + precision_sec)
    return dict(stratum=reply[1], refid_hex=reply[12:16].hex(),
                refid_ascii=''.join(chr(c) if 32 <= c <= 126 else '.' for c in reply[12:16]),
                aead_verified=True, uid_verified=True, request_hex=request.hex(), reply_hex=reply.hex(),
                **{k: rational(v) for k, v in values.items()})


def ke(host, port, timeout, cafile):
    host = dns_name(host)
    context = SSL.Context(SSL.TLS_CLIENT_METHOD)
    context.set_min_proto_version(SSL.TLS1_3_VERSION)
    context.set_max_proto_version(SSL.TLS1_3_VERSION)
    context.load_verify_locations(cafile or certifi.where())
    context.set_verify(SSL.VERIFY_PEER | SSL.VERIFY_FAIL_IF_NO_PEER_CERT, None)
    context.set_alpn_protos([b'ntske/1'])
    deadline = time.monotonic_ns() + timeout * 1_000_000_000
    with socket.create_connection((host, port), timeout=timeout) as sock:
        sock.setblocking(False)
        conn = SSL.Connection(context, sock)
        conn.set_connect_state()
        conn.set_tlsext_host_name(host.encode('ascii'))

        def operation(fn, *args):
            while True:
                require(time.monotonic_ns() < deadline, 'NTS-KE timeout')
                try:
                    return fn(*args)
                except (SSL.WantReadError, SSL.WantWriteError) as error:
                    remaining = max(0, (deadline-time.monotonic_ns()+999_999_999)//1_000_000_000)
                    select.select([sock] if isinstance(error, SSL.WantReadError) else [],
                                  [sock] if isinstance(error, SSL.WantWriteError) else [], [], remaining)

        operation(conn.do_handshake)
        version, alpn = conn.get_protocol_version_name(), conn.get_alpn_proto_negotiated()
        require(version == 'TLSv1.3' and alpn == b'ntske/1', 'TLSv1.3 and ntske/1 required')
        cert = conn.get_peer_certificate().to_cryptography()
        verify_hostname_match(cert, host)
        pending = encode_ke_request()
        while pending:
            sent = operation(conn.send, pending)
            require(sent > 0, 'zero KE write')
            pending = pending[sent:]
        raw = b''
        while True:
            try:
                chunk = operation(conn.recv, 65536)
            except SSL.ZeroReturnError:
                break
            require(chunk, 'KE transport closed without TLS close_notify')
            raw += chunk
            require(len(raw) <= 1_048_576, 'KE response too large')
        result = parse_ke_response(raw, host, tls_version=version, alpn=alpn)
        result.update(cipher=conn.get_cipher_name(), cert=dict(subject=cert.subject.rfc4514_string(),
            issuer=cert.issuer.rfc4514_string(), sans=cert.extensions.get_extension_for_class(
                x509.SubjectAlternativeName).value.get_values_for_type(x509.DNSName),
            sha256=hashlib.sha256(cert.public_bytes(Encoding.DER)).hexdigest(),
            not_before=cert.not_valid_before_utc.isoformat(), not_after=cert.not_valid_after_utc.isoformat()))
        for name, direction in (('c2s_hex', 0), ('s2c_hex', 1)):
            result[name] = conn.export_keying_material(b'EXPORTER-network-time-security', 32,
                b'\0\0\0\x0f' + bytes([direction])).hex()
        return result


def query(session, index, timeout):
    request = build_nts_request(session, index)
    addresses = socket.getaddrinfo(session['ntp_host'], session['ntp_port'], type=socket.SOCK_DGRAM)
    require(bool(addresses), 'no NTP endpoint')
    family, kind, proto, _, address = addresses[0]
    with socket.socket(family, kind, proto) as sock:
        sock.settimeout(timeout)
        sock.connect(address)
        before = time.perf_counter_ns()
        require(sock.send(request) == len(request), 'short UDP write')
        reply = sock.recv(65536)
        after = time.perf_counter_ns()
        result = parse_and_verify_nts_reply(reply, request, bytes.fromhex(session['s2c_hex']))
        return dict(result, send_ns=before, receive_ns=after, peer=list(sock.getpeername()))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--mode', choices=('ke', 'query'), required=True)
    parser.add_argument('--host')
    parser.add_argument('--port', type=int, default=4460)
    parser.add_argument('--timeout', type=int)
    parser.add_argument('--cafile')
    parser.add_argument('--session', type=Path)
    parser.add_argument('--cookie-index', type=int)
    parser.add_argument('--output', type=Path)
    args = parser.parse_args()
    timeout = args.timeout if args.timeout is not None else (5 if args.mode == 'ke' else 3)
    require(0 < timeout <= 30, 'timeout outside supported range')
    if args.mode == 'ke':
        require(args.host is not None and 1 <= args.port <= 65535, 'host/port required')
        result = ke(args.host, args.port, timeout, args.cafile)
    else:
        require(args.session is not None and args.cookie_index is not None, 'session/index required')
        result = query(json.loads(args.session.read_text(encoding='utf-8')), args.cookie_index, timeout)
    text = json.dumps(result, indent=2)
    if args.output:
        args.output.write_text(text + '\n', encoding='utf-8')
    else:
        print(text)


if __name__ == '__main__':
    main()
