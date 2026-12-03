"""Real ELF/frozen evidence and real AESSIV offline tests. No device/network access."""
import argparse
from copy import deepcopy
from datetime import datetime, timedelta, timezone
from fractions import Fraction
import json
from pathlib import Path
import struct
import subprocess
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))


def offline_guard(event,args):
    if event.startswith('socket.'):
        raise RuntimeError('offline suite forbids network: '+event)
    if event == 'open' and isinstance(args[0],str) and args[0].upper().startswith(('COM','\\\\.\\COM')):
        raise RuntimeError('offline suite forbids serial access')


class CryptoTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        import timing_nts_client as n
        from cryptography.hazmat.primitives import hashes
        from cryptography.hazmat.primitives.asymmetric import ec
        cls.n = n
        cls.key = bytes(range(32))
        cls.session = dict(c2s_hex=cls.key.hex(),s2c_hex=cls.key.hex(),cookies_hex=['aa'*32,'bb'*32])
        key = ec.generate_private_key(ec.SECP256R1())
        name = n.x509.Name([n.x509.NameAttribute(n.x509.NameOID.COMMON_NAME,'ignored.invalid')])
        cls.cert = (n.x509.CertificateBuilder().subject_name(name).issuer_name(name).public_key(key.public_key())
            .serial_number(1).not_valid_before(datetime.now(timezone.utc)-timedelta(days=1))
            .not_valid_after(datetime.now(timezone.utc)+timedelta(days=1))
            .add_extension(n.x509.SubjectAlternativeName([n.x509.DNSName('time.example.org'),n.x509.DNSName('*.example.net')]),False)
            .sign(key,hashes.SHA256()))

    def ke(self):
        n = self.n
        return n.record(0x8001,b'\0\0')+n.record(0x8004,b'\0\x0f')+n.record(5,b'a'*32)+n.record(5,b'b'*32)+n.record(0x8000)

    def packet(self, mutation=None, uid=b'u'*32, plaintext=None, nonce=b's'*16):
        n = self.n
        request = n.build_nts_request(self.session,0,uid=b'u'*32,nonce=b'n'*16,tx_stamp=b't'*8)
        header = bytearray(48)
        header[:4] = bytes([0x24,2,6,236])
        struct.pack_into('!iI',header,4,16,32)
        header[12:16] = b'GPS\0'
        struct.pack_into('!QQQQ',header,16,3900000000 << 32,int.from_bytes(request[40:48],'big'),
                         3900000001 << 32,(3900000001 << 32)+1024)
        if mutation:
            offset,value = mutation
            header[offset:offset+len(value)] = value
        prefix = bytes(header)+n.extension(0x0104,uid)
        ct = n.aead_encrypt(self.key,n.extension(0x0204,b'cookie'*8) if plaintext is None else plaintext,[prefix,nonce])
        return request,prefix+n.extension(0x0404,struct.pack('!HH',len(nonce),len(ct))+nonce+bytes(-len(nonce)%4)+ct)

    def test_ke_wire_and_negotiation(self):
        n = self.n
        self.assertEqual(n.encode_ke_request().hex(),'80010002000080040002000f80000000')
        self.assertEqual(n.parse_ke_response(self.ke(),'time.example.org')['ntp_port'],123)
        raw = self.ke()[:-4]+n.record(6,b'ntp.example.org')+n.record(7,struct.pack('!H',1234))+n.record(0x8000)
        self.assertEqual(n.parse_ke_response(raw,'time.example.org')['ntp_port'],1234)

    def test_ke_refusals(self):
        n = self.n
        for raw in (self.ke()[:-1],self.ke()+b'\0',self.ke().replace(b'\0\x0f',b'\0\x10'),
                    self.ke()[:-4]+n.record(0x8123)+n.record(0x8000),self.ke()[:-4]+n.record(0x8002,b'\0\0'),
                    n.record(0x8001,b'\0\0')+n.record(0x8004,b'\0\x0f')+n.record(5,b'a')+n.record(0x8000),
                    self.ke()[:-4]+n.record(7,b'\0\0')+n.record(0x8000),self.ke()+n.record(0x8000)):
            with self.subTest(raw=raw.hex()),self.assertRaises(ValueError):
                n.parse_ke_response(raw,'time.example.org')
        for kwargs in (dict(tls_version='TLSv1.2'),dict(alpn=b'h2')):
            with self.subTest(kwargs=kwargs),self.assertRaises(ValueError):
                n.parse_ke_response(self.ke(),'time.example.org',**kwargs)

    def test_ke_critical_bits_ip_literals_and_normalization(self):
        n = self.n
        raw = self.ke().replace(n.record(0x8004,b'\0\x0f'),n.record(4,b'\0\x0f'))
        self.assertEqual(n.parse_ke_response(raw,'TIME.EXAMPLE.ORG')['ntp_host'],'time.example.org')
        with self.assertRaisesRegex(ValueError,'protocol/AEAD'):
            n.parse_ke_response(self.ke().replace(n.record(0x8001,b'\0\0'),n.record(1,b'\0\0')),'time.example.org')
        for address,expected in (('192.0.2.1','192.0.2.1'),('2001:0DB8::1','2001:db8::1'),('NTP.EXAMPLE.ORG','ntp.example.org')):
            with self.subTest(address=address):
                self.assertEqual(n.parse_ke_response(raw[:-4]+n.record(6,address.encode())+n.record(0x8000),
                                                    'time.example.org')['ntp_host'],expected)

    def test_authenticator_nonce_lengths_and_padding(self):
        for size in (16,17,31,64):
            request,reply = self.packet(nonce=b'n'*size)
            self.assertTrue(self.n.parse_and_verify_nts_reply(reply,request,self.key)['aead_verified'])
        for size in (15,65):
            request,reply = self.packet(nonce=b'n'*size)
            with self.assertRaisesRegex(ValueError,'malformed authenticator'):
                self.n.parse_and_verify_nts_reply(reply,request,self.key)
        request,reply = self.packet(nonce=b'n'*17)
        bad = bytearray(reply)
        bad[4+self.n.extensions(reply,48)[-1][1]+4+17] = 1
        with self.assertRaisesRegex(ValueError,'malformed authenticator'):
            self.n.parse_and_verify_nts_reply(bytes(bad),request,self.key)

    def test_san_hostname_and_wildcard(self):
        self.assertTrue(self.n.verify_hostname_match(self.cert,'time.example.org'))
        self.assertTrue(self.n.verify_hostname_match(self.cert,'time.example.net'))
        for host in ('wrong.example.org','ignored.invalid','example.net','a.b.example.net','127.0.0.1'):
            with self.subTest(host=host),self.assertRaises(ValueError):
                self.n.verify_hostname_match(self.cert,host)

    def test_real_aessiv_request_and_reply(self):
        request,reply = self.packet()
        _,offset,body = self.n.extensions(request,48)[-1]
        self.assertEqual(self.n.aead_decrypt(self.key,body[20:],[request[:offset],body[4:20]]),b'')
        value = self.n.parse_and_verify_nts_reply(reply,request,self.key)
        self.assertIs(value['aead_verified'],True)
        self.assertEqual(value['distance'],self.n.rational(Fraction(16,131072)+Fraction(32,65536)+Fraction(1,1<<20)))

    def test_rfc5297_appendix_a1_and_empty_s2v(self):
        from cryptography.exceptions import InvalidTag
        n = self.n
        key = bytes.fromhex('fffefdfcfbfaf9f8f7f6f5f4f3f2f1f0f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff')
        ad = [bytes.fromhex('101112131415161718191a1b1c1d1e1f2021222324252627')]
        plain = bytes.fromhex('112233445566778899aabbccddee')
        expected = bytes.fromhex('85632d07c6e8f37f950acd320a2ecc9340c02b9690c4dc04daef7f6afe5c')
        self.assertEqual(n.s2v_short_tag(key,ad,plain),expected[:16])
        self.assertEqual(n.aead_encrypt(key,plain,ad),expected)
        self.assertEqual(n.aead_decrypt(key,expected,ad),plain)
        tag = n.aead_encrypt(key,b'',ad)
        self.assertEqual(len(tag),16)
        self.assertEqual(n.aead_decrypt(key,tag,ad),b'')
        with self.assertRaises(InvalidTag):
            n.aead_decrypt(key,bytes([tag[0]^1])+tag[1:],ad)
        request,reply = self.packet(plaintext=b'')
        self.assertTrue(n.parse_and_verify_nts_reply(reply,request,self.key)['aead_verified'])

    def test_aead_tag_ad_key_and_nonce_tampering(self):
        from cryptography.exceptions import InvalidTag
        request,reply = self.packet()
        for offset in (-1,12,92):
            bad = bytearray(reply)
            bad[offset] ^= 1
            with self.subTest(offset=offset),self.assertRaises(InvalidTag):
                self.n.parse_and_verify_nts_reply(bytes(bad),request,self.key)
        with self.assertRaises(InvalidTag):
            self.n.parse_and_verify_nts_reply(reply,request,b'x'*32)

    def test_wrong_uid_and_malformed_extensions(self):
        request,reply = self.packet(uid=b'x'*32)
        with self.assertRaisesRegex(ValueError,'UID'):
            self.n.parse_and_verify_nts_reply(reply,request,self.key)
        request,reply = self.packet()
        for packet in (reply[:-1],reply+bytes(4),reply[:50]+b'\0\3'+reply[52:],reply[:88]+b'\0\x0f'+reply[90:]):
            with self.subTest(packet=packet.hex()),self.assertRaises(ValueError):
                self.n.parse_and_verify_nts_reply(packet,request,self.key)
        for plaintext in (b'\0',self.n.extension(0x9999,b'bad!')):
            request,reply = self.packet(plaintext=plaintext)
            with self.assertRaises(ValueError):
                self.n.parse_and_verify_nts_reply(reply,request,self.key)

    def test_authenticated_invalid_ntp_headers(self):
        mutations = [(0,b'\x64'),(0,b'\xa4'),(0,b'\xe4'),(0,b'\x1c'),(0,b'\x23'),(1,b'\0'),(1,b'\4'),(3,b'\xbf'),(3,b'\1'),
                     (4,struct.pack('!i',-1)),(4,struct.pack('!i',65537)),(8,struct.pack('!I',65537)),
                     (16,bytes(8)),(16,b'\xff'*8),(24,bytes(8)),(32,b'\xff'*8),(40,bytes(8))]
        for mutation in mutations:
            request,reply = self.packet(mutation=mutation)
            with self.subTest(mutation=mutation),self.assertRaises(ValueError):
                self.n.parse_and_verify_nts_reply(reply,request,self.key)

    def test_cookie_index_and_material_refusals(self):
        for index in (-1,2,True):
            with self.subTest(index=index),self.assertRaises(ValueError):
                self.n.build_nts_request(self.session,index)
        with self.assertRaises(ValueError):
            self.n.build_nts_request(self.session,0,uid=b'short')


def fixture():
    import timing_nts_lse_hil as l
    import timing_n22_evidence as e
    from run_timing_calibration_tests import sample
    frozen = json.loads(e.HIL_PATHS['normal'].read_text('utf-8'))
    def audit(count):
        row = sample(raw_start=count)
        ns = 100_000_000_000+count*1000
        row.update(raw_before_ns=ns,raw_after_ns=ns+1000,before_ns=ns-100,after_ns=ns+1100,host_resolution_ns=100)
        window = dict(phase=2,invalid=0,end_lo=frozen['window']['end_lo'],end_hi=0)
        row.update(window_before=window,window_after=deepcopy(window))
        return row
    hosts = []
    for h,host in enumerate(l.DEFAULT_HOSTS):
        events = []
        for r in range(2):
            a,b = audit(10_000_000+95_000_000*r+h*20_000),audit(10_010_000+95_000_000*r+h*20_000)
            stamp = Fraction(3900000010+95*r)+Fraction(h,50)
            n = dict(send_ns=a['after_ns']+1000,receive_ns=b['before_ns']-1000,aead_verified=True,uid_verified=True,
                receive=l.rational(stamp),transmit=l.rational(stamp+Fraction(1,10000)),distance=l.rational(Fraction(1,1000)),
                request_hex=bytes([r+1,h+1]).hex(),synthetic_fixture=True)
            events.extend((a,n,b))
        hosts.append(dict(host=host,events=events))
    words = sample(raw_start=120_004_000)['words']
    words['dhcsr'] = [1<<17]
    return dict(hosts=hosts,frozen=frozen,frozen_clocks=[words,deepcopy(words)])


class ClosingTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        import timing_svc_unwrapped_bound as s
        import timing_nts_lse_hil as l
        import timing_n22_evidence as e
        cls.s,cls.l,cls.e = s,l,e
        cls.static = s.analyze()
        cls.loads = {k:json.loads(p.read_text('utf-8')) for k,p in e.HIL_PATHS.items()}

    def test_real_elf_vectors_dispatch_and_svc_dags(self):
        r = self.static
        self.assertEqual([r['vector_bindings'][n]['value'] for n in ('SVCall','USART2','TIM5')],
                         [0x0801D949,0x08000C2F,0x08000837])
        self.assertEqual(r['cyccnt_reads'],[0x080001FA,0x0800021E,0x08000230,0x08000240])
        self.assertEqual(r['svc']['prologue']['longest_path'][:3],[0x0801D948,0x0801D94C,0x0801D998])
        self.assertTrue(all(p['acyclic'] for p in r['svc'].values()))
        self.assertTrue(all(r['no_fp_or_control_writes'].values()))

    def test_real_irq_bounds_and_transparent_64_iterations(self):
        r = self.static
        expected = dict(unwrapped_self_cycles=200,tim5_single_irq_cycles=1331,usart2_single_iter_cycles=1283,
                        usart2_two_iter_cycles=2193,usart2_both_edges_cycles=3476,
                        usart2_cfg_64iter_cycles=58584,unwrapped_with_physical_prio0_cycles=5007)
        self.assertEqual({k:r[k] for k in expected},expected)
        self.assertTrue(r['atomic_witnesses']['TIM5'])
        self.assertTrue(r['atomic_witnesses']['record_rx_error'])
        self.assertEqual(r['isrs']['handle_uart_irq']['induction']['maximum_iterations'],64)

    def test_unknown_mnemonic_unproven_cycle_and_tampered_elf_refused(self):
        class Unknown:
            mnemonic,op_str = 'unreviewed',''
        with self.assertRaisesRegex(ValueError,'unknown mnemonic'):
            self.s.instruction_cycles(Unknown())
        with self.assertRaisesRegex(ValueError,'unbounded_loop_found'):
            self.s.longest_path({1:[2],2:[1]},{1:1,2:1},1)
        self.assertEqual(self.s.longest_path({2:[1],1:[]},{1:1,2:1},2)[0],2)
        data = bytearray(self.s.ELF_PATH.read_bytes())
        data[-1] ^= 1
        with self.assertRaisesRegex(ValueError,'SHA'):
            self.s.analyze(bytes(data))

    def test_three_host_exact_calibration(self):
        r = self.l.evaluate_nts_lse_bracket(**fixture())
        low = Fraction(84*94_989_999,1)/(95+Fraction(1,10000)+Fraction(2,1000))
        expected = 8*low/((20822+4)*(1+Fraction(500,1_000_000)))
        self.assertEqual(self.l.exact(r['f_lse_low_cal_hz']),expected)
        self.assertEqual(len(r['hosts']),3)
        self.assertIs(r['local_calibrated_instrument_used'],False)

    def test_bracket_refusals(self):
        def nonoverlap(v):
            for k in ('receive','transmit'):
                n = v['hosts'][2]['events'][4]
                n[k] = self.l.rational(self.l.exact(n[k])+10)
        for label,mutate in (
            ('nonoverlap',nonoverlap),('unverified',lambda v:v['hosts'][0]['events'][1].update(aead_verified=False)),
            ('clock',lambda v:v['hosts'][0]['events'][0]['words']['boot'].__setitem__(13,11)),
            ('window',lambda v:v['hosts'][0]['events'][0]['window_before'].update(phase=4)),
            ('outside',lambda v:v['frozen']['lse_counter_bracket'].update(first_tim2_tick=11_000_000)),
            ('cold',lambda v:v['frozen']['lse_counter_bracket'].update(cold_prefix_covered=False)),
            ('duplicate',lambda v:v['hosts'][1].update(host=v['hosts'][0]['host'])),
            ('float',lambda v:v['hosts'][0]['events'][1].update(distance=0.1))):
            v = fixture()
            mutate(v)
            with self.subTest(label=label),self.assertRaises(ValueError):
                self.l.evaluate_nts_lse_bracket(**v)

    def test_real_four_load_exact_evidence_and_honesty(self):
        calibration = self.l.evaluate_nts_lse_bracket(**fixture())
        report = self.e.evaluate(calibration,self.static,self.loads)
        lse = self.l.exact(calibration['f_lse_low_cal_hz'])*Fraction(999500,1_000_000)
        for name,load in self.loads.items():
            floor = Fraction(load['lse_irq_reference']['raw']['minimum_interval_ticks']-4,8)*lse
            row = report['loads'][name]
            self.assertEqual(Fraction(row['frequency_floor_hz']['numerator'],row['frequency_floor_hz']['denominator']),floor)
            mask = max(v['largest']['cycles'] for v in load['mask'])
            self.assertEqual(Fraction(row['mask_upper_us']['numerator'],row['mask_upper_us']['denominator']),(mask+1)*1_000_000/floor)
            self.assertEqual(Fraction(row['svc_with_physical_prio0_upper_us']['numerator'],row['svc_with_physical_prio0_upper_us']['denominator']),
                             (row['svc_deferred_max']+5007)*1_000_000/floor)
            self.assertLessEqual(Fraction(row['frequency_floor_hz']['decimal_down']),floor)
        self.assertIs(report['local_calibrated_instrument_used'],False)
        self.assertIs(report['timing_performance_accepted'],False)
        self.assertIs(report['nts_multi_operator_verified'],True)
        print('SYNTHETIC calibration + REAL four-load evidence:',json.dumps(report['worst_case'],sort_keys=True))

    def test_evidence_sha_coverage_and_float_refusals(self):
        calibration = self.l.evaluate_nts_lse_bracket(**fixture())
        for location in ('calibration','static','normal','errors','pressure','cts'):
            cal,sta,loads = deepcopy(calibration),deepcopy(self.static),deepcopy(self.loads)
            target = cal if location == 'calibration' else sta if location == 'static' else loads[location]
            target['firmware_sha256'] = '0'*64
            with self.subTest(location=location),self.assertRaises(ValueError):
                self.e.evaluate(cal,sta,loads)
        for flag in ('cold_prefix_covered','full_metric_window_covered'):
            loads = deepcopy(self.loads)
            loads['normal']['lse_counter_bracket'][flag] = False
            with self.assertRaises(ValueError):
                self.e.evaluate(calibration,self.static,loads)
        with self.assertRaises(ValueError):
            self.e.evaluate(calibration,self.static,self.loads,transfer_lse_ppm=500.0)

    def test_rounding_and_full_span_preemption_refusals(self):
        self.assertEqual(self.e.preview(Fraction(1,3),round_down=True)['decimal_down'],'0.333333')
        self.assertEqual(self.e.preview(Fraction(1,3))['decimal_up'],'0.333334')
        calibration = self.l.evaluate_nts_lse_bracket(**fixture())
        for field in ('usart2_both_edges_cycles','unwrapped_with_physical_prio0_cycles'):
            static = deepcopy(self.static)
            static[field] -= 1
            with self.assertRaisesRegex(ValueError,'composition'):
                self.e.evaluate(calibration,static,self.loads)
        for deferred,minimum,ppm,message in ((6536,20820,800000,'two-byte UART'),
                (6536,20820,600000,'single unwrapped edge'),(10000,20820,500,'two UART frames'),
                (6536,10000,0,'multiple TIM5')):
            loads = deepcopy(self.loads)
            loads['normal']['svc_deferred_observation']['maximum_cycles'] = deferred
            loads['normal']['lse_irq_reference']['raw']['minimum_interval_ticks'] = minimum
            cal = calibration
            if message == 'multiple TIM5':
                source = fixture()
                source['frozen']['lse_irq_reference']['raw'].update(minimum_interval_ticks=9999,maximum_interval_ticks=10000)
                cal = self.l.evaluate_nts_lse_bracket(**source)
            with self.subTest(message=message),self.assertRaisesRegex(ValueError,message):
                self.e.evaluate(cal,self.static,loads,transfer_lse_ppm=ppm)

    def capture_fixture(self, publications=(1,1,2)):
        l = self.l
        backend = l.NTSLSEBackend(SimpleNamespace(hosts=list(l.DEFAULT_HOSTS[:2]),separation_sec=85),Path('offline'))
        backend.plan = dict(addresses={},lse_irq_reference={})
        backend.sessions = [{},{}]
        backend.verify_pins = backend.verify_archives = Mock()
        backend.client = Mock(return_value={})
        reader = Mock()
        reader.connection.getpeername.return_value = ('127.0.0.1',1234)
        reader.read_metric.return_value = b'window-or-lse'
        reader.read.return_value = {}
        windows = [dict(phase=p,end_lo=120_000_000,end_hi=0) for p in [1,2]+[2]*18+[4]*len(publications)]
        now = [0]
        def sleep(seconds):
            now[0] += int(seconds*1_000_000_000)
        def snapshot(*args):
            self.assertEqual(pub.call_count,len(publications))
            return dict(prepared_release_verified=True)
        with patch.object(l.metrics,'window',side_effect=windows), patch.object(l.network,'audit',return_value=10_000_000), \
             patch.object(l.time,'perf_counter_ns',side_effect=lambda:now[0]), patch.object(l.time,'sleep',side_effect=sleep), \
             patch.object(l.metrics.lse_irq,'publication',side_effect=publications) as pub, \
             patch.object(l.readout,'snapshot',side_effect=snapshot) as snap, \
             patch.object(l,'evaluate_nts_lse_bracket',return_value={'captured':True}):
            result = backend.capture(reader,Mock(),False)
        self.assertEqual(backend.client.call_args_list,[unittest.mock.call('query',i,r) for r in range(2) for i in range(2)])
        self.assertEqual(sum(call.args == ('lse',) for call in reader.read_metric.call_args_list),len(publications))
        snap.assert_called_once()
        return result

    def test_capture_waits_for_stopped_lse_publication(self):
        self.assertEqual(self.capture_fixture(),('nts-lse-capture.json',{'captured':True}))
        with self.assertRaisesRegex(ValueError,'never started'):
            self.capture_fixture((0,))

    def test_live_order_restoration_and_distinct_exclusive_artifacts(self):
        l = self.l
        capture = self.capture_fixture()
        for failure in (None,'prefetch_sessions','identify','flash','readback','reset','observe'):
            events,files = [],{}
            backend = Mock(hardware_access=False)
            def stage(name):
                events.append(name)
                if name == 'identify':
                    backend.hardware_access = True
                if name == failure:
                    raise ValueError('injected '+name)
                if name == 'observe':
                    l.retained.h.write_json(Path('offline')/capture[0],capture[1])
                    return dict(capture[1])
                if name == 'restore_normal':
                    return dict(normal_app_restored=True)
            for name in ('preflight','prefetch_sessions','identify','flash','readback','reset','observe','restore_normal'):
                getattr(backend,name).side_effect = lambda name=name:stage(name)
            def exclusive(path,value):
                if str(path) in files:
                    raise FileExistsError(path)
                files[str(path)] = deepcopy(value)
            argv = ['nts-lse','--run-dir','offline','--confirmed-f411','--motion-disconnected']
            argv += [item for flag in ('openocd','openocd-scripts','probe-rs','powershell') for item in ('--'+flag,'offline-tool')]
            factory = Mock(return_value=backend,**{k:getattr(l.NTSLSEBackend,k) for k in ('meta_path','restore_path','budget_path')})
            with self.subTest(failure=failure), patch.object(l,'NTSLSEBackend',factory), \
                 patch.object(sys,'argv',argv), patch.object(Path,'mkdir'), patch.object(l.retained.h,'write_json',side_effect=exclusive), \
                 patch('builtins.print'):
                if failure:
                    with self.assertRaisesRegex(ValueError,'injected '+failure):
                        l.main()
                else:
                    l.main()
            self.assertEqual(events[:2],['preflight','prefetch_sessions'])
            if failure == 'prefetch_sessions':
                self.assertEqual(events,['preflight','prefetch_sessions'])
            else:
                self.assertEqual(events[-1],'restore_normal')
            if failure is None:
                self.assertEqual(events,['preflight','prefetch_sessions','identify','flash','readback','reset','observe','restore_normal'])
                self.assertEqual(set(Path(p).name for p in files),{'nts-lse-capture.json','nts-lse-calibration.json'})
                self.assertIs(files[str(Path('offline')/'nts-lse-calibration.json')]['normal_app_restored'],True)
                self.assertNotIn('normal_app_restored',files[str(Path('offline')/'nts-lse-capture.json')])

    def test_nts_subprocess_failure_diagnostics_and_host_case(self):
        l = self.l
        backend = l.NTSLSEBackend(SimpleNamespace(hosts=['TIME.EXAMPLE.ORG'],nts_python=Path('offline-python')),Path('offline'))
        backend.verify_pins = Mock()
        with patch.object(l.subprocess,'run',return_value=SimpleNamespace(returncode=1,stderr=' TLS rejected\n')):
            with self.assertRaisesRegex(ValueError,'nts ke failed: TLS rejected'):
                backend.prefetch_sessions()
        backend.client = Mock(return_value=dict(host='time.example.org',tls_version='TLSv1.3'))
        backend.prefetch_sessions()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--nts-python',type=Path)
    parser.add_argument('--crypto-child',action='store_true')
    args = parser.parse_args()
    sys.addaudithook(offline_guard)
    if args.crypto_child:
        return 0 if unittest.TextTestRunner(verbosity=2,stream=sys.stdout).run(unittest.defaultTestLoader.loadTestsFromTestCase(CryptoTests)).wasSuccessful() else 1
    parser.error('--nts-python is required') if args.nts_python is None else None
    child = subprocess.run([str(args.nts_python),'-B',str(Path(__file__).resolve()),'--crypto-child'],capture_output=True,text=True,timeout=60)
    print(child.stdout,end='')
    if child.stderr:
        print(child.stderr,end='')
    if child.returncode:
        raise RuntimeError('real NTS crypto subprocess failed: '+str(child.returncode))
    result = unittest.TextTestRunner(verbosity=2,stream=sys.stdout).run(unittest.defaultTestLoader.loadTestsFromTestCase(ClosingTests))
    if result.wasSuccessful():
        print('REAL ELF CYCLE BOUNDS:',json.dumps({k:v for k,v in ClosingTests.static.items() if k.endswith('_cycles')},sort_keys=True))
        print('OFFLINE: no network, no hardware, no firmware rebuild; synthetic calibration is not a live measurement.')
    return 0 if result.wasSuccessful() else 1


if __name__ == '__main__':
    raise SystemExit(main())
