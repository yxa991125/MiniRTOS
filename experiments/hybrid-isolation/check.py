"""Offline checks for the CortexOS study. Python 3.9+, no network or serial I/O."""
import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent


def read(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))


def require(ok, why):
    if not ok:
        raise ValueError(why)


def validate_vectors():
    path = ROOT / 'parser_vectors.json'
    expected = {}
    for v in read(path):
        key = v['case_id']
        data = bytes.fromhex(v['input_hex'])
        data.decode('utf-8')
        require(key not in expected and len(data) == v['bytes'] <= 192, 'invalid vector ' + key)
        expected[key] = v['expected']
    require(len(expected) == 45, 'unexpected vector count')
    return expected, hashlib.sha256(path.read_bytes()).hexdigest()


def check_replay(path):
    expected, digest = validate_vectors()
    obj = read(path)
    require(obj['vector_sha256'] == digest, 'different vectors')
    require(obj['deployment'] in ('D0', 'L', 'W', 'H'), 'unknown deployment')
    require(bool(re.fullmatch('[0-9a-f]{64}', obj['binary_sha256'])), 'binary_sha256 required')
    got = {}
    for x in obj['results']:
        key = x['case_id']
        require(key not in got, 'duplicate ' + key)
        got[key] = x['actual']
    mismatches = [
        k for k in sorted(expected.keys() | got.keys())
        if k not in got or k not in expected
        or json.dumps(got[k], sort_keys=True) != json.dumps(expected[k], sort_keys=True)
    ]
    require(not mismatches, 'missing, extra or wrong: ' + ', '.join(mismatches))
    print('MATCH', obj['deployment'], len(got), 'normalized parser results only')


def source(root):
    watched = read(ROOT / 'source_watch.json')
    changed = []
    content = {}
    for name, want in watched['files'].items():
        path = root / name
        if not path.is_file():
            changed.append('missing ' + name)
            continue
        # Text mode normalizes CRLF/CR to LF; only watched sources strip the BOM for hashing.
        content[name] = path.read_text(encoding='utf-8-sig')
        if hashlib.sha256(content[name].encode()).hexdigest() != want:
            changed.append('changed ' + name)
    if changed:
        print(*changed, sep='\n')
        raise ValueError('source differs from reference; review manually, no budget inherited')
    print('REFERENCE FILES MATCH', len(content), '(selected files only)')
    return content


def budget(content):
    def const(key, leaf='config.rs'):
        text = content['crates/cortexos-types/src/' + leaf]
        match = re.search(r'^pub const ' + key + r': usize = ([0-9_]+);', text, re.MULTILINE)
        require(match, f'missing {leaf} constant {key}')
        return int(match[1])

    def specs(text):
        pattern = (r'ChannelSpec\s*\{\s*slot:\s*(\d+),\s*depth:\s*(\d+),'
                   r'\s*max_payload:\s*(\d+),?\s*\}')
        return [tuple(map(int, fields)) for fields in re.findall(pattern, text)]

    bench = specs(content['apps/app-protected-bench/src/protected_bench.rs'])
    ref = specs(content['apps/app-protected-ref/src/reference_app_config.rs'])
    require(len(ref) == 5 and len(bench) == 4, 'manual manifest review required')
    slots, size = const('MESSAGE_POOL_SLOTS'), const('MESSAGE_POOL_BYTES')
    fixture_slots = const('FIXTURE_MESSAGE_POOL_SLOTS')
    fixture_size = const('FIXTURE_MESSAGE_POOL_BYTES')
    objects = const('MAX_SERVICE_OBJECTS')
    depth, payload = const('MESSAGE_MAX_DEPTH'), const('MESSAGE_MAX_PAYLOAD')
    require(const('MAX_RPC_SERVICES') >= 2 and const('RPC_MAX_PAYLOAD') >= 192, 'RPC limits')

    # Keep M5 intact; proposed parser request and reply channels are additional.
    groups = {
        'bench': bench,
        'bench_with_parser': bench + [(8, 2, 192), (9, 1, 16)],
        'reference': ref,
        'reference_with_parser': ref + [(12, 2, 192), (13, 1, 16)],
    }
    print('slot count / payload bytes; logical capacity only')
    print(f'production pool: {slots} / {size}; fixture/exp pool: {fixture_slots} / {fixture_size}')
    for name, channels in groups.items():
        require(len({s for s, _, _ in channels}) == len(channels), name + ': duplicate slot')
        require(all(s < objects and 0 < d <= depth and n <= payload for s, d, n in channels),
                name + ': channel bounds')
        used = sum(d for _, d, _ in channels)
        total = sum(d * n for _, d, n in channels)
        label = f'{name}: {used} / {total}'
        if used <= slots and total <= size:
            print(label, 'fits production')
        else:
            print(label, f'exceeds production by {used - slots:+d} slots / {total - size:+d} B')
            require(name == 'reference_with_parser', name + ': production overflow')
            require(used <= fixture_slots and total <= fixture_size, name + ': fixture/exp overflow')
            print(f'  fits only under fixture/exp limits ({fixture_slots} / {fixture_size})')
    print('accept_buffer', const('REQUEST_HEADER', 'rpc.rs') + 192,
          'reply_buffer', const('HEADER_BYTES', 'message.rs') + 16)


BOARD_HZ = {'f411': 84000000, 'f303': 72000000}
METRICS = {
    'c0_dwt_pair', 'c0_tim2_priv_pair', 'm1a_mpu_activate_3region', 'm1b_mpu_activate_4region',
    'm4_tim2_irq_entry', 'm4_tim2_isr_unblock', 'm4_tim2_isr_exit_to_task',
    'm4_tim2_irq_to_task_e2e', 'c0_tim2_unpriv_pair', 'm2_svc_clock_now',
    'm1c_signal_give_to_peer_wake', 'm1d_signal_roundtrip_incl_meta_send',
    'm3_queue_send_0b', 'm3_queue_recv_0b', 'm3_queue_send_64b', 'm3_queue_recv_64b',
    'm3_queue_send_192b', 'm3_queue_recv_192b', 'm3_queue_send_512b', 'm3_queue_recv_512b',
    'm5_rpc_rtt_64b',
}
STATS = re.compile(
    r'count=(?P<count>\d+) min=(?P<min>\d+)cy avg=(?P<avg>\d+)cy'
    r'(?: p50=(?P<p50>\d+)cy p95=(?P<p95>\d+)cy)? max=(?P<max>\d+)cy'
    r'(?: bad_seq=(?P<bad_seq>\d+))?', re.ASCII
)


def check_metric(name, fields, where):
    require(name in METRICS, f'{where}: unexpected bench: metric (expected app-protected-bench)')
    match = STATS.fullmatch(fields)
    require(match, f'{where}: malformed bench: metric')
    values = {k: int(v) for k, v in match.groupdict().items() if v is not None}
    require(values['count'] > 0, f'{where}: count must be positive')
    low, high = values['min'], values['max']
    require(low <= values['avg'] <= high, f'{where}: expected min <= avg <= max')
    if 'p50' in values:
        require(low <= values['p50'] <= values['p95'] <= high,
                f'{where}: expected min <= p50 <= p95 <= max')
    if name == 'm4_tim2_irq_entry':
        require(values.get('bad_seq') == 0, f'{where}: expected bad_seq=0')
    else:
        require('bad_seq' not in values, f'{where}: unexpected bad_seq')


def check_banner(lines, board):
    banner = f'boot ok ({board.upper()})'
    cpu = f'cpu={BOARD_HZ[board]}Hz'
    model = 'board=f303-discovery' if board == 'f303' else 'board=f411-nucleo'
    seen = set()
    for line in lines:
        if 'bench:' in line:
            break
        if 'boot ok (' in line:
            require(line == banner and not seen, f'wrong or duplicate board banner: expected {banner}')
            seen.add('boot')
        elif line.startswith('cpu='):
            require(line == cpu and 'cpu' not in seen, f'expected one {cpu} in boot banner')
            seen.add('cpu')
        elif line.startswith('board='):
            require(line.split()[0] == model and 'board' not in seen, f'expected one {model}')
            seen.add('board')
    require('boot' in seen, f'missing {banner}')
    require('cpu' in seen, f'missing {cpu} in boot banner')
    require(board != 'f303' or 'board' in seen, f'missing {model} in boot banner')


def check_run(text, board):
    require(text.strip(), 'empty log')
    require(not re.search(r'\b(?:app-protected-ref|app-bench)\b', text),
            'wrong firmware role: expected app-protected-bench')
    lines = [line.strip() for line in text.splitlines()]
    check_banner(lines, board)
    hz = BOARD_HZ[board]
    clocks = {
        'clock_ratio': rf'cpu_hz={hz} dwt_delta=[1-9][0-9]* tim2_delta=[1-9][0-9]*',
        'clocks': f'cpu_hz={hz} tim2_hz={hz}',
    }
    seen = set()
    complete = False
    for number, line in enumerate(lines, 1):
        if seen and ('boot ok (' in line or line.startswith(('cpu=', 'board='))):
            raise ValueError(f'line {number}: boot record after bench start')
        if line == 'bench complete':
            require(not complete, f'line {number}: duplicate bench complete')
            complete = True
            continue
        if 'bench:' not in line:
            continue
        require(not complete, f'line {number}: bench: record after bench complete')
        require(line.startswith('bench:'), f'line {number}: malformed bench: line')
        name, _, fields = line[6:].partition(' ')
        where = f'line {number} bench:{name}'
        require(name not in seen, f'{where}: duplicate record')
        if name in clocks:
            require(re.fullmatch(clocks[name], fields), f'{where}: invalid clocks for {board}')
        else:
            check_metric(name, fields, where)
        seen.add(name)

    require(seen, 'no app-protected-bench records; check firmware role')
    missing = sorted((METRICS | clocks.keys()) - seen)
    require(not missing, 'missing app-protected-bench records: ' + ', '.join(missing))
    require(complete, 'missing bench complete')


def legacy_regex(path):
    # Read just the frozen collector's literal; never execute PowerShell.
    pattern = r'^[ \t]*\$metricRegex\s*=\s*\[regex\]"([^"\n]+)"[ \t]*$'
    matches = re.findall(pattern, path.read_text(encoding='utf-8-sig'), re.MULTILINE)
    require(len(matches) == 1, f'{path}: expected one literal $metricRegex')
    translated = re.sub(r'\(\?<(\w+)>', r'(?P<\1>', matches[0])
    try:
        return re.compile(translated)
    except re.error as exc:
        raise ValueError(f'{path}: invalid $metricRegex: {exc}') from exc


def check_logs(path, board, collector):
    if path.is_dir():
        files = sorted(p for p in path.glob('run_*.log') if p.is_file())
    else:
        files = [path] if path.is_file() and path.match('run_*.log') else []
    require(files, f'{path}: no run_*.log files found')
    legacy = legacy_regex(collector) if collector else None
    matches = 0
    for file in files:
        try:
            text = file.read_text(encoding='utf-8-sig')
            check_run(text, board)
        except ValueError as exc:
            raise ValueError(f'{file}: {exc}') from exc
        if legacy:
            matches += sum(1 for _ in legacy.finditer(text))
    if legacy:
        print(f'legacy matches: {matches} ($metricRegex)')
        require(matches == 0, 'expected 0 legacy matches on cycle-only metrics')
    print(f'BENCH LOGS OK {board}: runs={len(files)}, metrics per run={len(METRICS)}')


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    g = ap.add_mutually_exclusive_group()
    g.add_argument('--source', type=Path, help='unmodified reference root (selected files)')
    g.add_argument('--replay', type=Path, help='normalized results JSON, one deployment')
    g.add_argument('--check-bench-logs', type=Path, help='protected-bench run_*.log or directory')
    ap.add_argument('--board', choices=BOARD_HZ, help='required for --check-bench-logs')
    ap.add_argument('--legacy-collector', type=Path, help='inspect collector $metricRegex offline')
    args = ap.parse_args()
    if args.check_bench_logs:
        if not args.board:
            ap.error('--check-bench-logs requires --board')
        check_logs(args.check_bench_logs, args.board, args.legacy_collector)
    elif args.board or args.legacy_collector:
        ap.error('--board and --legacy-collector require --check-bench-logs')
    elif args.source:
        budget(source(args.source))
    elif args.replay:
        check_replay(args.replay)
    else:
        expected, digest = validate_vectors()
        print('VECTOR FORMAT OK', len(expected))
        print('vector_sha256', digest)


if __name__ == '__main__':
    try:
        main()
    except (ValueError, TypeError, KeyError, OSError) as e:
        print('REVIEW:', e, file=sys.stderr)
        sys.exit(1)
