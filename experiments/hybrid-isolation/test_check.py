"""Offline CLI regressions. Log and replay fixtures are synthetic, not measurements."""
import hashlib
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
CHECK = HERE / 'check.py'
VECTORS = HERE / 'parser_vectors.json'
COLLECTOR = 'scripts/bench/collect_release_bench.ps1'
CONFIG = 'crates/cortexos-types/src/config.rs'
APP_PROTOCOL = 'apps/app-protected-ref/src/app_protocol.rs'
BENCH = 'apps/app-protected-bench/src/protected_bench.rs'
BASELINE = 'b38de9377c12b47edf994e20bcb2913f8c9f604d'

# Independent of the checker's allowlist. Match the firmware's two stats formats.
ROWS = """bench:c0_dwt_pair count=500 min=2cy avg=3cy max=4cy
bench:c0_tim2_priv_pair count=500 min=7cy avg=8cy max=11cy
bench:m1a_mpu_activate_3region count=500 min=52cy avg=55cy max=68cy
bench:m1b_mpu_activate_4region count=500 min=60cy avg=64cy max=80cy
bench:m4_tim2_irq_entry count=500 min=18cy avg=20cy max=55cy bad_seq=0
bench:m4_tim2_isr_unblock count=500 min=90cy avg=92cy max=120cy
bench:m4_tim2_isr_exit_to_task count=500 min=200cy avg=220cy max=286cy
bench:m4_tim2_irq_to_task_e2e count=500 min=310cy avg=332cy p50=330cy p95=360cy max=440cy
bench:c0_tim2_unpriv_pair count=500 min=8cy avg=9cy p50=9cy p95=10cy max=13cy
bench:m2_svc_clock_now count=500 min=94cy avg=98cy p50=96cy p95=105cy max=127cy
bench:m1c_signal_give_to_peer_wake count=500 min=260cy avg=284cy p50=280cy p95=300cy max=380cy
bench:m1d_signal_roundtrip_incl_meta_send count=500 min=700cy avg=780cy max=920cy
bench:m3_queue_send_0b count=500 min=100cy avg=112cy p50=110cy p95=120cy max=148cy
bench:m3_queue_recv_0b count=500 min=104cy avg=113cy max=150cy
bench:m3_queue_send_64b count=500 min=150cy avg=161cy p50=160cy p95=180cy max=205cy
bench:m3_queue_recv_64b count=500 min=154cy avg=167cy max=220cy
bench:m3_queue_send_192b count=500 min=200cy avg=215cy p50=211cy p95=230cy max=262cy
bench:m3_queue_recv_192b count=500 min=205cy avg=218cy max=279cy
bench:m3_queue_send_512b count=500 min=381cy avg=402cy p50=400cy p95=427cy max=510cy
bench:m3_queue_recv_512b count=500 min=390cy avg=410cy max=504cy
bench:m5_rpc_rtt_64b count=500 min=1200cy avg=1290cy p50=1280cy p95=1340cy max=1510cy
bench complete
"""


def run_log(board='f411'):
    hz = {'f411': 84000000, 'f303': 72000000}[board]
    uart = 'board=f303-discovery uart=USART1 PC4/PC5\n' if board == 'f303' else ''
    return (
        f'\nboot ok ({board.upper()})\n{uart}reset=Pin\n'
        'MSP=0x20008000 PSP=0x00000000 VTOR=0x08000000\n'
        'VEC PendSV=0x08001001 SysTick=0x08001201\n'
        f'cpu={hz}Hz\n'
        f'bench:clock_ratio cpu_hz={hz} dwt_delta=30010 tim2_delta=30013\n'
        f'bench:clocks cpu_hz={hz} tim2_hz={hz}\n'
        + ROWS
    )


class CheckTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(dir=HERE)
        self.addCleanup(folder.cleanup)
        self.tmp = Path(folder.name)

    def cli(self, *args, code=0):
        result = subprocess.run([sys.executable, str(CHECK), *args], cwd=REPO,
                                capture_output=True, text=True)
        output = result.stdout + result.stderr
        self.assertEqual(result.returncode, code, output)
        if code == 1:
            self.assertIn('REVIEW:', result.stderr)
        return output

    def test_vectors(self):
        raw = VECTORS.read_bytes()
        # Replay hashes raw bytes, unlike the normalized Rust/PowerShell watch.
        digest = ('36a9664ff16cb82c6a254d929fe5712ccdb4fbdb280e09579875a5a9f5c80b2c'
                  if b'\r\n' in raw else
                  'f861a48722c7ff81e1cede783060edd720eb2e01b8ccd7c499bfb79552382777')
        self.assertEqual(hashlib.sha256(raw).hexdigest(), digest)
        self.assertEqual(self.cli(), f'VECTOR FORMAT OK 45\nvector_sha256 {digest}\n')

    # Exact G1 differences from the frozen G0 source watch, in watch order.
    changed_files = (
        BENCH, APP_PROTOCOL,
        'apps/app-protected-ref/src/command_worker.rs',
        'apps/app-protected-ref/src/reference_app_config.rs',
        'apps/app-protected-ref/src/reference_boot.rs',
        'crates/cortexos-isolation/src/gate.rs',
        'crates/cortexos-services/src/channel.rs',
        'crates/cortexos-services/src/rpc_runtime.rs',
        CONFIG,
        'crates/cortexos-types/src/service_policy.rs',
    )

    def baseline_tree(self, watch):
        # Restore only intentional changes in the temporary positive control.
        # All other live files must still match their frozen G0 hashes.
        for name in watch['files']:
            copy = self.tmp / name
            copy.parent.mkdir(parents=True, exist_ok=True)
            if name in self.changed_files:
                data = subprocess.check_output(['git', 'show', f'{BASELINE}:{name}'], cwd=REPO)
            else:
                data = (REPO / name).read_bytes()
            copy.write_bytes(data)

    def test_g1_cannot_inherit_g0_budget(self):
        output = self.cli('--source', '.', code=1)
        self.assertEqual(output.split('REVIEW:')[0].splitlines(),
                         ['changed ' + name for name in self.changed_files])
        self.assertNotIn('production pool:', output)

    def test_source(self):
        watch = json.loads((HERE / 'source_watch.json').read_text(encoding='utf-8'))
        self.assertEqual(watch['ref'], BASELINE)
        self.assertEqual(len(watch['files']), 19)
        self.assertIn(CONFIG, watch['files'])
        self.baseline_tree(watch)
        output = self.cli('--source', self.tmp)
        for line in (
            'REFERENCE FILES MATCH 19',
            'production pool: 28 / 9824; fixture/exp pool: 37 / 11552',
            'bench: 11 / 2592 fits production',
            'bench_with_parser: 14 / 2992 fits production',
            'reference: 28 / 9824 fits production',
            'reference_with_parser: 31 / 10224 exceeds production by +3 slots / +400 B',
            'fits only under fixture/exp limits (37 / 11552)',
            'accept_buffer 204 reply_buffer 24',
        ):
            self.assertIn(line, output)

    def test_source_normalized_then_tampered(self):
        watch = json.loads((HERE / 'source_watch.json').read_text(encoding='utf-8'))
        self.baseline_tree(watch)
        for name in watch['files']:
            copy = self.tmp / name
            text = copy.read_text(encoding='utf-8-sig')
            copy.write_bytes(text.replace('\n', '\r\n').encode('utf-8-sig'))
        self.cli('--source', self.tmp)
        config = self.tmp / CONFIG
        config.write_bytes(config.read_bytes().replace(b'9_824', b'9_825'))
        output = self.cli('--source', self.tmp, code=1)
        self.assertIn('changed ' + CONFIG, output)
        self.assertNotIn('production pool:', output)

    def test_replay(self):
        raw = VECTORS.read_bytes()
        rows = [{'case_id': v['case_id'], 'actual': v['expected']} for v in json.loads(raw)]
        obj = {'deployment': 'H', 'vector_sha256': hashlib.sha256(raw).hexdigest(),
               'binary_sha256': 'ab' * 32, 'results': rows}
        path = self.tmp / 'results.json'
        for deployment in ('D0', 'L', 'W', 'H'):
            path.write_text(json.dumps(dict(obj, deployment=deployment)), encoding='utf-8')
            self.assertEqual(self.cli('--replay', path),
                             f'MATCH {deployment} 45 normalized parser results only\n')
        for override, message in (
            ({'vector_sha256': '0' * 64}, 'different vectors'),
            ({'binary_sha256': 'G' * 64}, 'binary_sha256 required'),
            ({'results': rows + [rows[0]]}, 'duplicate P001'),
            ({'results': rows[1:]}, 'missing, extra or wrong: P001'),
            ({'results': rows + [dict(rows[0], case_id='extra')]}, 'missing, extra or wrong: extra'),
            ({'results': [dict(rows[0], actual={'tag': 'Ping'})] + rows[1:]},
             'missing, extra or wrong: P001'),
        ):
            with self.subTest(message=message, field=next(iter(override))):
                path.write_text(json.dumps({**obj, **override}), encoding='utf-8')
                self.assertIn(message, self.cli('--replay', path, code=1))

    def test_logs_single_and_directory(self):
        for board in ('f411', 'f303'):
            with self.subTest(board=board):
                folder = self.tmp / board
                folder.mkdir()
                log = run_log(board)
                first = folder / 'run_01.log'
                first.write_bytes(log.encode())
                second = folder / 'run_02.log'
                second.write_bytes(log.replace('\n', '\r\n').encode('utf-8-sig'))
                (folder / 'summary.csv').touch()
                args = ['--board', board, '--check-bench-logs']
                self.assertIn('runs=1, metrics per run=21', self.cli(*args, first))
                output = self.cli(*args, folder, '--legacy-collector', COLLECTOR)
                self.assertIn(f'{board}: runs=2, metrics per run=21', output)
                self.assertIn('legacy matches: 0', output)
                second.write_text(log.replace('bench complete', ''), encoding='utf-8')
                self.assertIn('run_02.log: missing bench complete', self.cli(*args, folder, code=1))

    def test_log_selection(self):
        args = ['--board', 'f411', '--check-bench-logs']
        other = self.tmp / 'summary.log'
        other.write_text(run_log(), encoding='utf-8')
        for path in (self.tmp, other, self.tmp / 'run_missing.log'):
            self.assertIn('no run_*.log', self.cli(*args, path, code=1))
        self.assertIn('requires --board', self.cli('--check-bench-logs', self.tmp, code=2))
        self.assertIn('require --check-bench-logs', self.cli('--board', 'f411', code=2))

    def test_reject_logs(self):
        log = run_log()
        first = ROWS.splitlines(keepends=True)[0]
        banner = log.split('bench:')[0]
        path = self.tmp / 'run_01.log'
        for text, message in (
            ('', 'empty log'),
            (' \n', 'empty log'),
            (log.replace('bench complete', ''), 'missing bench complete'),
            (run_log('f303'), 'expected boot ok (F411)'),
            (log + 'boot ok (F303)\n', 'boot record after bench start'),
            (log.replace('cpu=84000000Hz', 'cpu=72000000Hz'), 'cpu=84000000Hz'),
            (banner + 'command ready\n', 'firmware role'),
            (banner + 'bench: context-switch start\nbench complete\n', 'unexpected bench:'),
            ('app-bench\n' + log, 'firmware role'),
            ('app-protected-ref\n' + log, 'firmware role'),
            (log.replace(first, ''), 'missing app-protected-bench records: c0_dwt_pair'),
            (log.replace(first, first * 2), 'duplicate record'),
            (log.replace('bad_seq=0', 'bad_seq=1'), 'expected bad_seq=0'),
            (log.replace(' bad_seq=0', ''), 'expected bad_seq=0'),
            (log.replace('count=500', 'count=0', 1), 'count must be positive'),
            (log.replace('avg=3cy', 'avg=5cy'), 'min <= avg <= max'),
            (log.replace('p50=330cy', 'p50=365cy'), 'min <= p50 <= p95 <= max'),
            (log.replace(' p95=360cy', ''), 'malformed bench:'),
            (log.replace('min=2cy', 'min=2cy/0us'), 'malformed bench:'),
            (log.replace('max=4cy', 'max=4cy junk'), 'malformed bench:'),
            (log.replace(first, first + 'bench:unexpected count=1\n'), 'unexpected bench:'),
            (log + first, 'after bench complete'),
            (log.replace('tim2_hz=84000000', 'tim2_hz=72000000'), 'invalid clocks'),
            (log.replace('dwt_delta=30010', 'dwt_delta=0'), 'invalid clocks'),
        ):
            with self.subTest(message=message):
                path.write_text(text, encoding='utf-8')
                output = self.cli('--check-bench-logs', path, '--board', 'f411', code=1)
                self.assertIn(message, output)
                self.assertIn(path.name, output)

    def test_required_header_records(self):
        log = run_log('f303')
        path = self.tmp / 'run_01.log'
        for marker in ('boot ok', 'board=f303-discovery', 'cpu=', 'bench:clock_ratio', 'bench:clocks'):
            with self.subTest(marker=marker):
                lines = [line for line in log.splitlines() if not line.startswith(marker)]
                path.write_text('\n'.join(lines), encoding='utf-8')
                output = self.cli('--check-bench-logs', path, '--board', 'f303', code=1)
                self.assertIn(marker.removeprefix('bench:'), output)

    def test_legacy_regex_is_actually_used(self):
        path = self.tmp / 'run_01.log'
        path.write_text(run_log(), encoding='utf-8')
        collector = self.tmp / 'collector.ps1'
        args = ['--check-bench-logs', path, '--board', 'f411', '--legacy-collector', collector]
        collector.write_text('throw "not a collector"', encoding='utf-8')
        self.assertIn('$metricRegex', self.cli(*args, code=1))
        collector.write_text(r'$metricRegex = [regex]"bench:(?<name>\w+)\s+count="', encoding='utf-8')
        self.assertIn('legacy matches: 21', self.cli(*args, code=1))


if __name__ == '__main__':
    unittest.main()
