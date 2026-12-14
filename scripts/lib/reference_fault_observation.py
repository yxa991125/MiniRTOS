"""Separate disabled-stop and enabled-reset contracts for the role14 fixture."""
import io
import re
import struct
import time

from elftools.elf.elffile import ELFFile
import app_isolation_image as image
import app_isolation_observation as base
from hil_observation import require, uint


def prepare(meta_path, root):
    plan = base.prepare(meta_path, root, reference=True)
    plan['boot_record_boundary'] = ('crates/cortexos-bsp/src/f411_boot_banner.rs' in plan['inputs']
        and b'boot_banner::RECORD_BOUNDARY' in (root / 'crates/cortexos-bsp/src/f411_nucleo.rs').read_bytes())
    data = (meta_path.resolve().parent / 'CortexOS.elf').read_bytes()
    vectors = struct.unpack('<16I', image.bytes_at(ELFFile(io.BytesIO(data)), 0x08000000, 64))
    plan['boot_vectors'] = {'pendsv': vectors[14], 'systick': vectors[15]}
    diagnostic = plan['inspection']['fault_case'] in ('stale-addresses','guard-stack')
    boundary='boundary_state' in plan['inspection']
    if diagnostic:
        plan['fixture_protocol'] = 'reference-diagnostic-boundary-v2'
    if boundary:
        plan['fixture_protocol'] = 'reference-trusted-fault-boundary-v1'
    if plan['inspection']['watchdog_policy'] == 'enabled':
        plan['fixture_protocol'] = 'reference-diagnostic-watchdog-reset-v2' if diagnostic else 'reference-watchdog-reset-v1'
        if boundary:plan['fixture_protocol']='reference-trusted-fault-reset-v1'
        plan['sampling'] = {'samples':3, 'settle_ns':18_000_000_000, 'period_ns':base.PERIOD_NS,
            'max_read_ns':base.READ_NS, 'total_ns':34_000_000_000, 'min_span_ns':base.MIN_SPAN_NS,
            'post_reset_health_warmup_ms':15000}
    return plan


def validate_reset(snapshot, plan):
    require(plan.get('reference') is True and plan['inspection']['watchdog_policy']=='enabled', 'enabled reference policy required')
    runtime = plan['runtime']
    base.validate_shape(snapshot, runtime)
    if 'boundary' in runtime:
        require(snapshot['boundary']==[0]*8 and snapshot['uart_clock'][0] & (1<<17), 'boundary fixture did not skip injection after reset')
    require(snapshot['record']==[0]*19 and snapshot['cfsr']==[0,0], 'post-reset fault state not clear')
    require(snapshot['enabled']==[1] and snapshot['feeds'][0]>0
        and snapshot['reset_reason']==[runtime['reset_reason']['iwdg_value']], 'IWDG reset and resumed feeding not observed')
    require(snapshot['mpu_type']==[8<<8,5] and snapshot['debug_cr']==[0,0]
        and snapshot['optcr'][0] & (1<<5), 'MPU/debug/freeze/IWDG option mismatch')
    require(snapshot['dhcsr'][0] & ((1<<19)|(1<<17)|2)==0, 'halted/locked post-reset core')
    require(snapshot['icsr'][0] & 0x1ff not in (2,3,4,5,6), 'fault/NMI after watchdog reset')
    require(snapshot['rcc_csr'][0] & ((1<<29)|(1<<30))==0, 'uncleared watchdog reset flags after startup')
    indices = runtime['trace']['indices']
    require(snapshot['trace'][indices['task_creates']]==4 and snapshot['trace'][indices['task_deletes']]==0,
        'four reference tasks not established')
    return {'reset_reason':'iwdg', 'feeds':snapshot['feeds'][0], 'tick':snapshot['tick'][0]}


def collect_reset(reader, plan, emit, clock_ns=time.perf_counter_ns, sleep=time.sleep, resolution_ns=1):
    require(type(resolution_ns) is int and 0<resolution_ns<=1_000_000, 'coarse monotonic clock')
    request, start, previous, records = base.command(plan['runtime']), clock_ns(), None, []
    first_after = None
    for index in range(3):
        try:
            due = start + 18_000_000_000 + index*base.PERIOD_NS
            now = clock_ns()
            require(now >= (records[-1]['after_ns'] if records else start), 'host clock moved backwards')
            if now < due:
                sleep((due-now)/1_000_000_000)
            before = clock_ns()
            require(due<=before and before-start<=34_000_000_000, 'reset observation start deadline')
            raw = reader._exchange(request)
            after = clock_ns()
            emit({'index':index, 'before_ns':before, 'after_ns':after, 'request':request, 'raw_hex':raw.hex()})
            require(0<=after-before and after-before+2*resolution_ns<=base.READ_NS
                and after-start+2*resolution_ns<=34_000_000_000, 'reset observation read deadline')
            snapshot = base.decode(raw, plan['runtime'])
            observation = validate_reset(snapshot, plan)
            if previous:
                require(snapshot['dhcsr'][0] & (1<<25)==0, 'additional reset after accepted post-reset sample')
                require(all(0<((observation[k]-previous[k]) & 0xffffffff)<0x80000000 for k in ('feeds','tick')),
                    'post-reset tick/feed did not advance')
            else:
                first_after = after
            previous = observation
            records.append({'before_ns':before,'after_ns':after,'observation':observation})
        except Exception as error:
            reader.failed = True
            emit({'index':index,'error':str(error),'partial_raw_hex':getattr(reader,'last_raw',b'').hex()})
            raise
    span = records[-1]['before_ns']-first_after-2*resolution_ns
    require(span>=base.MIN_SPAN_NS, 'insufficient resumed observation span')
    return {'status':'post-iwdg-ram-observation-only','samples':records,'conservative_pc_span_ns':span,
        'serial_verified':False,'watchdog_reset_verified':False,'complete_goal':False}


def fields(line, prefix, keys):
    parts = line.split(' ')
    require(parts[0]==prefix and len(parts)==len(keys)+1, 'health field count/prefix')
    result = {}
    for word,key in zip(parts[1:],keys):
        require(word.startswith(key+'='), 'health field order/name')
        result[key] = word[len(key)+1:]
    return result


def number(value, unit=''):
    if unit:
        require(value.endswith(unit), 'missing health numeric unit')
        value = value[:-len(unit)]
    require(re.fullmatch(r'0|[1-9][0-9]*',value) is not None, 'invalid health integer')
    return uint(int(value))


def validate_serial(raw, plan):
    require(type(raw) is bytes and 0<len(raw)<=65536 and all(b in (10,13) or 32<=b<127 for b in raw), 'corrupt/empty serial capture')
    normalized = raw.replace(b'\r\n',b'\n')
    require(b'\r' not in normalized, 'bare CR in serial capture')
    marker = b'boot ok (F411)\nreset=software\n'
    require(normalized.count(marker)==1, 'missing/duplicate software-reset admission')
    offset = normalized.index(marker)
    lines = normalized[offset:].decode('ascii').split('\n')
    require(lines[-1]=='', 'truncated terminal serial line')
    lines.pop()

    def boot(at, reason):
        require(at+5<=len(lines), 'incomplete boot record')
        require(lines[at:at+2]==['boot ok (F411)','reset='+reason], 'unexpected boot/reset sequence')
        match = re.fullmatch(r'MSP=0x([0-9a-f]{8}) PSP=0x00000000 VTOR=0x00000000',lines[at+2])
        require(match is not None, 'invalid boot stack/vector record')
        msp = int(match[1],16)
        require(0x2001e000<msp<=0x20020000 and msp%8==0, 'boot MSP outside exception stack')
        vectors = plan['boot_vectors']
        require(lines[at+3]==f"VEC PendSV=0x{vectors['pendsv']:08x} SysTick=0x{vectors['systick']:08x}"
            and lines[at+4]=='cpu=84000000Hz', 'boot vectors/nominal clock mismatch')
        return at+5

    at = boot(0,'software')
    if plan['inspection'].get('console_disabled'):
        require(plan['inspection']['watchdog_policy']=='disabled' and at==len(lines), 'unavailable-console fixture emitted output or unsupported reset policy')
        return {'status':'software-boot-console-unavailable-ram-required','serial_verified':True,'pre_admission_bytes':offset,
            'fault_uart_record_available':False,'fault_requires_ram_evidence':True}
    require(at<len(lines) and lines[at]==base.expected_fault_line(plan).decode('ascii').rstrip('\r\n'), 'wrong initial fault')
    at += 1
    if plan['inspection']['watchdog_policy']=='disabled':
        require(at==len(lines), 'output continued after disabled-watchdog fault')
        return {'status':'one-exact-reference-fault-and-software-boot','serial_verified':True,'pre_admission_bytes':offset}
    if plan.get('boot_record_boundary') is True:
        require(at<len(lines) and lines[at]=='', 'missing startup record boundary')
        require(b'\n\nboot ok (F411)\nreset=iwdg\n' in raw, 'missing exact LF startup record boundary')
        at += 1
    at = boot(at,'iwdg')
    health, samples = [], []
    for line in lines[at:]:
        if line.startswith('health:'):
            keys = ('uptime','reset','wd','feeds','live','hb','stale','stack_warn','rx','tx','rxov','txov','rxerr','txerr','txrec','line_drop','cmd_drop','queue')
            value = fields(line,'health:',keys)
            require(value['reset']=='iwdg' and value['wd']=='true', 'wrong resumed health reset/watchdog')
            value['uptime'] = number(value['uptime'],'ms')
            for key in keys[3:]:
                value[key] = number(value[key])
            require(value['feeds']>0 and value['live']==5 and value['hb']==4 and value['queue']<=8, 'resumed health/liveness mismatch')
            require(all(value[k]==0 for k in ('stale','stack_warn','rxov','txov','rxerr','txerr','txrec','line_drop','cmd_drop')), 'unhealthy resumed counter')
            health.append(value)
        elif line.startswith('health_sample:'):
            value = fields(line,'health_sample:',('known','unknown','stale','oldest_age','steps','log_drop'))
            counts = [number(value[k]) for k in ('known','unknown','stale','steps','log_drop')]
            require(health and counts[0]+counts[1]==5 and counts[2:]==[0,8,0]
                and number(value['oldest_age'],'ms')<=10000, 'resumed stack sampling unhealthy')
            if health[-1]['uptime']>=15000:
                require(counts[:2]==[5,0], 'incomplete post-warmup stack samples')
                samples.append(value)
        else:
            require(line.startswith(('diag:','health_task ')), 'unexpected output after watchdog restart')
    require(len(health)>=2 and len(samples)>=2, 'incomplete post-IWDG health evidence')
    require(all(0<((b[k]-a[k]) & 0xffffffff)<0x80000000 for a,b in zip(health,health[1:]) for k in ('uptime','feeds')), 'resumed health stopped/reset')
    return {'status':'software-fault-iwdg-boot-and-resumed-health','serial_verified':True,'pre_admission_bytes':offset,
        'periodic_records':len(health),'sample_records':len(samples),'watchdog_reset_verified':False,'complete_goal':False}
