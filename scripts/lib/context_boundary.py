"""Independent native boundary evidence decoder; no device operations."""
import re
import app_isolation_observation as base
from context_boundary_image import STATE, FRAME, PREFIX, SENTINEL
from timing_calibration import require

PROTOCOL = 'f411-pendsv-boundary-v2'


def spans(plan):
    spec = plan['inspection']
    require(plan['fixture_protocol'] == PROTOCOL and spec['variant'] in (9,10)
            and spec['count'] == 1 and spec['save_gate']['production_pre_save_gate'] is True
            and spec['island'] == dict(state=STATE,frame=FRAME,prefix=PREFIX,sentinel=SENTINEL,words=10),
            'actual native boundary plan required')
    result = []
    require(set(spec['runtime']) == {'proof','record','tick','trace'}, 'fixed boundary runtime objects')
    for name,v in spec['runtime'].items():
        at,size = v['address'],v['bytes']
        require(type(at) is int and type(size) is int and at%4 == size%4 == 0
                and 0x20000000 <= at <= 0x20010000-size, 'bound boundary kernel read span')
        result.append((name,at,size//4))
    result += [('state0',STATE,16),('marker',PREFIX,10),('hardware_frame',FRAME,8)]
    if spec['variant'] == 9: result.append(('stack',0x20018000-72,18))
    return result+list(base.LIVE)+[('cpacr',0xE000ED88,1),('fpccr',0xE000EF34,1),('fpdscr',0xE000EF3C,1)]


def marker_hash():
    result = 2166136261
    for i in range(10): result = ((result^(SENTINEL+i))*16777619)&0xffffffff
    return result


def validate(value,plan):
    require(set(value) == {n for n,_,_ in spans(plan)}, 'boundary snapshot field set')
    for name,_,count in spans(plan):
        require(type(value[name]) is list and len(value[name]) == count
                and all(type(w) is int and 0 <= w < 2**32 for w in value[name]), 'boundary word/shape: '+name)
    spec = plan['inspection']
    positive = spec['variant'] == 9
    proof = value['proof']
    require(proof[0] == 2 and len(proof) == 257, 'unpublished boundary proof')
    w = proof[1:]
    require(w[:7] == [0x43585042,1,spec['variant'],0,1 if positive else 2,14,1]
            and 1 <= w[7] <= 64 and w[8] & ~1 == 0 and w[11:13] == [0xFFFFFFFD,3]
            and w[14:23] == [0,marker_hash(),int(positive),0x800,5,0x20010000,0x1308001D,0x20016000,0x10000009]
            and w[24] == w[9] and w[25:32] == [0,0,0,40,32,2 if positive else 1,0]
            and w[32:] == [0]*224, 'boundary identity/outcome/private mapping/header')
    require(value['tick'] == [w[7]] and value['trace'][0] == 1 and value['trace'][5] == 0,
            'production task/tick source mismatch')
    require(value['mpu_type'] == [0x800,5] and value['cfsr'] == [0,0]
            and value['fpdscr'] == [0] and value['fpccr'][0] & 0xC0000001 == 0x80000000
            and value['cpacr'][0] & 0xF00000 == 0x500000, 'actual MPU/basic-only/eager FP/fault state')
    require(value['debug_cr'] == [0,0] and value['optcr'][0] & (1<<5)
            and value['dhcsr'][0] & ((1<<19)|(1<<17)|2) == 0 and value['icsr'][0]&0x1ff == 14
            and value['rcc_csr'][0] & ((1<<29)|(1<<30)) == 0, 'halt/lock/debug-freeze/watchdog/reset/exception state')
    require(value['marker'] == [SENTINEL+i for i in range(10)], 'outgoing software prefix changed')
    require(w[9]%8 == 0 and w[10] == w[9]-40 and spec['resume_range'][0] <= w[23] <= spec['resume_range'][1]
            and w[23]%2 == 0, 'actual PSP/prefix/progress PC')
    state = value['state0']
    if positive:
        require(w[13] >= 2 and w[10] == 0x20018000-72 and w[9] == 0x20018000-32
                and state == [2,1]+[0x44440004+i for i in range(8)]+[3,w[9]+32,3,0,0,0]
                and value['record'] == [0]*19, 'legal save/resume complete task-side bank/control/SP')
        saved = value['stack']
        require(len(saved) == 18 and saved[:10] == [0x44440004+i for i in range(8)]+[3,0xFFFFFFFD],
                'actual saved complete GPR/CONTROL/EXC_RETURN')
        frame = saved[10:]
        require(value['hardware_frame'] == [0]*8, 'legal task must not use the outside-stack frame')
    else:
        require(w[9:11] == [FRAME,PREFIX] and w[13] == 0 and state == [1]+[0]*11+[3,0,0,0],
                'invalid stack must reach gate without switch or actor resumption')
        r = value['record']
        require(r[:8] == [2,0x4358464C,1,3,14,0,0,0xFFFFFFFD]
                and r[8] == FRAME and r[9] & ~1 == 0
                and r[10:17] == [1,0x20010000,32768,0,0,0,0]
                and 0x2001E000 < r[17] <= 0x20020000 and r[17]%8 == 0 and r[18] == FRAME,
                'authentic production first-fault record, unknown PC, exact supplied PSP')
        frame = value['hardware_frame']
    require(frame[0] == STATE and frame[6] == w[23] and frame[7] & (1<<24)
            and frame[7] & (0x1ff|(1<<9)) == 0, 'actual basic hardware frame/task progress/zero padding')
    return dict(variant=spec['variant'],actual_roles=1,tick=w[7],expected_exception=14,
                outcome='legal-save-resume' if positive else 'rejected-before-software-save',
                supplied_psp=w[9],save_prefix=w[10],switch_entries=w[13],marker_changes=0,
                authentic_fault_record=not positive,full_gpr_bank=positive,hardware_timing_accepted=False)


def validate_serial(raw,plan):
    require(type(raw) is bytes and 0 < len(raw) <= 65536 and all(b in (10,13) or 32 <= b < 127 for b in raw),
            'corrupt/empty native boundary serial')
    data = raw.replace(b'\r\n',b'\n')
    marker = b'boot ok (F411)\nreset=software\n'
    require(b'\r' not in data and data.count(marker) == 1, 'unique boundary software-reset admission')
    at = data.index(marker)
    lines = data[at:].decode('ascii').split('\n')
    spec = plan['inspection']
    require(len(lines) == (8 if spec['variant'] == 9 else 9) and lines[-1] == '', 'exact terminal boundary serial records')
    m = re.fullmatch(r'MSP=0x([0-9a-f]{8}) PSP=0x00000000 VTOR=0x00000000',lines[2])
    require(m is not None and 0x2001E000 < int(m[1],16) <= 0x20020000 and int(m[1],16)%8 == 0,
            'native boundary boot context')
    v = spec['vectors']
    require(lines[3] == f"VEC PendSV=0x{v['pendsv']:08x} SysTick=0x{v['systick']:08x}"
            and lines[4] == 'cpu=84000000Hz'
            and lines[5] == f"PENDSV_NATIVE_ARMED variant={spec['variant']} actors=1 watchdog=false trusted_injection=false"
            and lines[6] == f"PENDSV_NATIVE_RESULT variant={spec['variant']} result=0", 'bound native boundary admission/result')
    if spec['variant'] == 10:
        require(lines[7] == 'MPU_FAULT pid=Some(1) domain=Some(Protected(Domain { arena: Region { start: 536936448, size: 32768 }, '
                'stack: Region { start: 536961024, size: 8192 }, permissions: 0 })) exception=14 cfsr=0x0 hfsr=0x0 '
                'exc_return=0xfffffffd address=None bus_address=None pc=None', 'actual software rejection fault diagnostic')
    return dict(serial_verified=True,pre_admission_bytes=at,watchdog_disabled=True,context_case=spec['case'])
