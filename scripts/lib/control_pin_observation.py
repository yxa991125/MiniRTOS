"""Fixed D459 pad observations; optional existing paused Flash attestation."""
import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import re
import struct

import timing_hil as common
import timing_reference_capture as normal

ROOT = common.ROOT
require = common.clock.require
PROBE = '0483:374b:02290191523200213638414B'
STATES = {'baseline':(0,0),'led-on':(1,0),'led-toggle':(0,0),'pwm-half':(0,50),
    'pwm-full':(0,100),'pwm-invalid':(0,100),'led-invalid':(0,100),'safe':(0,0)}
READS = (('moder',0x40020000),('otyper',0x40020004),('ospeedr',0x40020008),
    ('pupdr',0x4002000C),('idr',0x40020010),('odr',0x40020014),('afrh',0x40020024),
    ('ahb1enr',0x40023830),('apb2enr',0x40023844),('cr1',0x40010000),
    ('ccmr1',0x40010018),('ccer',0x40010020),('cnt',0x40010024),
    ('psc',0x40010028),('arr',0x4001002C),('ccr1',0x40010034),('bdtr',0x40010044),
    ('chip',0xE0042000),('dhcsr',0xE000EDF0),('dbgcr',0xE0042004),
    ('freeze1',0xE0042008),('freeze2',0xE004200C),('cfsr',0xE000ED28),('hfsr',0xE000ED2C))
SAMPLES = 16
IMAGES = {normal.DEFERRED_NORMAL_SHA:124160,
    '3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92':123592}


def prepare(meta_path,root=ROOT):
    digest=json.loads(Path(meta_path).read_text(encoding='utf-8-sig'))['firmware_sha256']
    require(digest in IMAGES,'exact bound control-pin image required')
    plan=normal.restore_plan(meta_path,root,expected_sha=digest)
    _,loads=common.flash_geometry((Path(meta_path).parent/'CortexOS.elf').read_bytes())
    require(sum(len(raw) for _,raw in loads)==IMAGES[digest],'control-pin compared bytes differ')
    return plan


def guard_script():
    return r'''
proc cp_word {address} {
    set words [read_memory $address 32 1]
    if {[llength $words] != 1} {error {Incomplete control read}}
    set word [lindex $words 0]
    if {![regexp {^(0|[1-9][0-9]*|0x[0-9a-fA-F]{1,8})$} $word] || $word < 0 || $word > 0xFFFFFFFF} {error {Invalid control word}}
    return [expr {$word+0}]
}
proc cp_guard {} {
    if {([cp_word 0xE0042000] & 4095) != 1073} {error {Not F411}}
    if {([cp_word 0xE000EDF0] & 0xA0000) != 0} {error {CPU halted or locked}}
    foreach address {0xE0042004 0xE0042008 0xE004200C 0xE000ED28 0xE000ED2C} {
        if {[cp_word $address] != 0} {error {Debug freeze or fault present}}
    }
}
cp_guard
'''


def snapshot_script(token):
    require(re.fullmatch('[0-9a-f]{32}',token) is not None,'canonical control token required')
    rows = ['set cp_token '+token, guard_script()]
    for index in range(SAMPLES):
        for name,address in READS:
            rows.append('echo [format {CONTROL_PAD_%s_%d_%s=%%u} [cp_word 0x%08x]]' % (token,index,name,address))
        rows.append('after 1')
    rows += ['cp_guard','echo {CONTROL_PAD_'+token+'_DONE=ok}','shutdown']
    return '\n'.join(rows)+'\n'


def parse(text,token,stage):
    require(stage in STATES and re.fullmatch('[0-9a-f]{32}',token) is not None,'fixed control stage/token required')
    require(not re.search(r'(?im)^Error:',text),'OpenOCD reported an error')
    rows = [line for line in text.replace('\r\n','\n').splitlines() if line.startswith('CONTROL_PAD_')]
    expected = ['CONTROL_PAD_%s_%d_%s=' % (token,index,name) for index in range(SAMPLES) for name,_ in READS]
    require(len(rows)==len(expected)+1 and rows[-1]=='CONTROL_PAD_'+token+'_DONE=ok','incomplete/extra control receipt')
    values = []
    for index in range(SAMPLES):
        value = {}
        for offset,(name,_) in enumerate(READS):
            at = index*len(READS)+offset
            require(rows[at].startswith(expected[at]),'wrong/duplicate/out-of-order control field')
            word = rows[at][len(expected[at]):]
            require(re.fullmatch(r'0|[1-9][0-9]*',word) is not None,'noncanonical control word')
            value[name] = common.clock.uint(int(word))
        values.append(value)
    led,pwm = STATES[stage]
    for v in values:
        require(v['chip']&4095==1073 and v['dhcsr']&0xA0000==0,'not a live F411 sample')
        require(all(v[key]==0 for key in ('dbgcr','freeze1','freeze2','cfsr','hfsr')),'debug freeze or fault in sample')
        require(v['ahb1enr']&1 and v['apb2enr']&1,'GPIOA/TIM1 clock missing')
        require((v['moder']>>10)&3==1 and (v['moder']>>16)&3==2 and v['afrh']&15==1,'PA5 output/PA8 AF1 route differs')
        require(v['otyper']&((1<<5)|(1<<8))==0 and v['pupdr']&((3<<10)|(3<<16))==0,'control pin output type/pull differs')
        require(v['cr1']&0x79==1 and v['ccer']&15==1 and v['ccmr1']&0x7B==0x68 and v['bdtr']&(1<<15),'TIM1 PWM1 output not enabled')
        require((v['psc'],v['arr'],v['ccr1'])==(83,99,pwm) and v['cnt']<=99,'actual timer period/duty differs')
        require((v['odr']>>5)&1==led and (v['idr']>>5)&1==led,'LED pad differs from requested output')
        if pwm in (0,100): require((v['idr']>>8)&1==int(pwm==100),'PWM endpoint pad differs')
    levels = sorted({(v['idr']>>8)&1 for v in values})
    if pwm==50: require(levels==[0,1],'PWM50 pad transitions not observed; no retry or implicit pass')
    return dict(stage=stage,samples=values,led_pad_level=led,pwm_percent=pwm,pwm_pad_levels=levels,
        digital_pad_observed=True,optical_led_observed=False,external_waveform_measured=False,
        absolute_frequency_verified=False,timing_performance_accepted=False)


def flash_script(token,span):
    require(re.fullmatch('[0-9a-f]{32}',token) is not None and type(span) is int
            and 0<span<=512*1024 and span%4==0,'invalid fixed Flash span/token')
    return guard_script()+'''
for {set address 0x08000000} {$address < %d} {incr address 256} {
    set count [expr {(%d-$address)/4}]
    if {$count > 64} {set count 64}
    set words [read_memory $address 32 $count]
    if {[llength $words] != $count} {error {Incomplete Flash chunk}}
    echo [format {CONTROL_FLASH_%s_%%08X=%%s} $address $words]
}
cp_guard
echo {CONTROL_FLASH_%s_DONE}
shutdown
''' % (0x08000000+span,0x08000000+span,token,token)


def parse_flash(text,token,data):
    span,loads=common.flash_geometry(data)
    require(not re.search(r'(?im)^Error:',text),'OpenOCD Flash error')
    lines=[line for line in text.replace('\r\n','\n').splitlines() if line.startswith('CONTROL_FLASH_')]
    require(len(lines)==(span+255)//256+1 and lines[-1]=='CONTROL_FLASH_'+token+'_DONE','incomplete/extra Flash receipt')
    raw=bytearray()
    for address,line in zip(range(0x08000000,0x08000000+span,256),lines[:-1]):
        prefix='CONTROL_FLASH_%s_%08X='%(token,address)
        require(line.startswith(prefix),'wrong/duplicate/out-of-order Flash chunk')
        words=line[len(prefix):].split()
        require(len(words)==min(64,(0x08000000+span-address)//4),'wrong Flash chunk size')
        for word in words:
            require(re.fullmatch(r'0|[1-9][0-9]*|0x[0-9a-fA-F]{1,8}',word) is not None,'invalid Flash word')
            raw.extend(struct.pack('<I',common.clock.uint(int(word,16 if word.startswith('0x') else 10))))
    require(len(raw)==span and all(raw[at-0x08000000:at-0x08000000+len(blob)]==blob for at,blob in loads),'live Flash bytes differ')
    return bytes(raw),sum(len(blob) for _,blob in loads)


class Backend(common.Backend):
    def prepare_plan(self):
        require(self.args.probe==PROBE and self.args.port=='COM6','fixed F411 endpoints required')
        plan = prepare(self.args.build_meta)
        plan.update(fixture_protocol='reference-control-pads-paused-flash-v1'
                    if getattr(self.args,'paused_flash',False) else 'reference-control-pads-v1')
        for name in ('scripts/lib/control_pin_observation.py','scripts/lib/app_control_pins.ps1','scripts/test/run_app_smoke.ps1'):
            plan['inputs'][name]=common.image.sha((ROOT/name).read_bytes())
        return plan

    def flash(self): raise ValueError('Control pad mode cannot flash')
    def reset(self): raise ValueError('Control pad mode cannot reset')

    def capture_stage(self,stage):
        from uuid import uuid4
        if stage.startswith('flash-') and getattr(self.args,'paused_flash',False):
            self.readback_image(self.data,'')
            comparison=json.loads((self.run/'flash-comparison.json').read_text(encoding='utf-8'))
            return dict(stage=stage,flash_readback_verified=True,compared_bytes=comparison['compared_bytes'],
                firmware_sha256=self.plan['firmware_sha256'],halt_requested=True,flash_written=False,
                debug_state_restored=True,flash_readback_mode='existing-paused-readback-v1')
        token = uuid4().hex
        if stage.startswith('flash-'):
            span,_ = common.flash_geometry(self.data)
            output = self.run/'flash.bin'
            body = flash_script(token,span)
        else:
            body = snapshot_script(token)
        script = self.run/'read-only.tcl'
        script.write_text(common.observer_config(self.args.probe)+body,encoding='ascii')
        self.pins[str(script)]=common.image.sha(script.read_bytes())
        out,err = self.invoke('read-only',[self.args.openocd,'-s',self.args.openocd_scripts,'-f',script],90)
        text = out+'\n'+err
        if stage.startswith('flash-'):
            raw,compared = parse_flash(text,token,self.data)
            output.write_bytes(raw)
            return dict(stage=stage,flash_readback_verified=True,compared_bytes=compared,
                firmware_sha256=self.plan['firmware_sha256'],halt_requested=False,flash_written=False)
        return parse(text,token,stage)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta','output','openocd','openocd-scripts','probe-rs','powershell'):
        parser.add_argument('--'+name,type=Path,required=True)
    parser.add_argument('--stage',choices=('flash-before',*STATES,'flash-after'),required=True)
    parser.add_argument('--probe',required=True); parser.add_argument('--port',required=True)
    parser.add_argument('--paused-flash',action='store_true')
    args=parser.parse_args(); args.build_meta=args.build_meta.resolve(); args.output=args.output.resolve()
    require(args.output.is_relative_to(ROOT/'runs/smoke') and args.output.name==args.stage,'new fixed smoke stage directory required')
    require(not args.output.exists(),'control stage already exists; no replay')
    args.output.mkdir(parents=True)
    args.clock_fixture=args.clock_reference=args.metrics=args.read_latency_diagnostic=False
    args.normal_build_meta=args.budget_evidence=None; args.metrics_load=args.boundary='none'; args.timing_protocol='full-v1'
    b=Backend(args,args.output)
    result=dict(status='incomplete',stage=args.stage,started_utc=datetime.now(timezone.utc).isoformat(),complete_goal=False)
    code=1
    try:
        b.preflight()
        if args.stage=='flash-before': b.identify()
        else:
            before=args.output.parent/'flash-before/result.json'
            require(before.is_file() and json.loads(before.read_text(encoding='utf-8'))['status']=='observed','initial endpoint/Flash observation required')
        b.hardware_access=True
        result.update(observation=b.capture_stage(args.stage),status='observed'); code=0
    except Exception as error: result.update(status='failed',error=str(error))
    result.update(finished_utc=datetime.now(timezone.utc).isoformat(),process_tree_unknown=b.process_tree_unknown,
        hardware_access=b.hardware_access,halt_requested=(args.paused_flash and args.stage.startswith('flash-')),
        reset_requested=False,flash_written=False,board_state=b.board_state)
    common.write_json(args.output/'result.json',result)
    print('Control read:',args.output)
    return code


if __name__=='__main__': raise SystemExit(main())
