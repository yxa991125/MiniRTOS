"""Fixed running-CPU TIM5/LSE acquisition and restoration commands."""
from timing_calibration import require,parse_values,uint

TIMER=8
PWR=1<<28
DBP=1<<8
REGISTERS={
    'cfgr':0x40023808,'dck':0x4002388c,'pll':0x40023804,'cr':0x40023800,
    'enable':0x40023840,'reset':0x40023820,'sleep':0x40023860,'bdcr':0x40023870,
    'freeze':0xe0042008,'dhcsr':0xe000edf0,'cfsr':0xe000ed28,'hfsr':0xe000ed2c,
    'tick':0x40000024,
}
TIM5={'cr1':0x40000c00,'cr2':0x40000c04,'smcr':0x40000c08,'dier':0x40000c0c,
      'ccmr1':0x40000c18,'ccmr2':0x40000c1c,'ccer':0x40000c20,
      'psc':0x40000c28,'arr':0x40000c2c,'remap':0x40000c50}
CONFIG=dict(cr1=1,cr2=0,smcr=0,dier=0,ccmr1=0,ccmr2=13<<8,ccer=0,psc=0,arr=0xffffffff,remap=128)
# Disabled output-compare channels still set CC1IF..CC3IF when CNT wraps to
# their reset CCR values. Disabled inputs cannot create those compare flags.
IRQ_CONFIG={**CONFIG,'ccmr1':0x0101,'ccmr2':(13<<8)|1}
KEYS=(*REGISTERS,'pwr',*('t_'+name for name in TIM5))
IRQ_REGISTERS = {
    'irq_enable0': 0xe000e100, 'irq_enable1': 0xe000e104, 'irq_enable2': 0xe000e108,
    'irq_priority6': 0xe000e404, 'irq_priority38': 0xe000e424, 'irq_priority50': 0xe000e430,
    'irq_aircr': 0xe000ed0c, 'irq_shpr2': 0xe000ed1c, 'irq_shpr3': 0xe000ed20,
    'irq_pending1': 0xe000e204, 'irq_active1': 0xe000e304,
}
IRQ_BIT = 1 << 18
IRQ_STATIC = tuple(n for n in IRQ_REGISTERS if n not in ('irq_pending1', 'irq_active1'))


def query_keys(irq_capture):
    require(type(irq_capture) is bool, 'explicit IRQ capture selection required')
    return (*KEYS, *IRQ_REGISTERS) if irq_capture else KEYS


def configuration(irq_capture):
    query_keys(irq_capture)
    return IRQ_CONFIG if irq_capture else CONFIG


def query_script(*,irq_capture=False):
    query_keys(irq_capture)
    text='set q {}\n'
    for name,address in REGISTERS.items():
        text+=f'set q_{name} [lindex [read_memory 0x{address:08x} 32 1] 0]\nlappend q $q_{name}\n'
    text+=f'if {{($q_enable & {PWR}) != 0}} {{lappend q [lindex [read_memory 0x40007000 32 1] 0]}} else {{lappend q 0}}\n'
    for address in TIM5.values():
        text+=f'if {{($q_enable & 8) != 0}} {{lappend q [lindex [read_memory 0x{address:08x} 32 1] 0]}} else {{lappend q 0}}\n'
    if irq_capture:
        for name,address in IRQ_REGISTERS.items():
            text+=f'set q_{name} [lindex [read_memory 0x{address:08x} 32 1] 0]\nlappend q $q_{name}\n'
    return text+'set q'


def parse_query(raw,*,irq_capture=False):
    values=parse_values(raw)
    keys=query_keys(irq_capture)
    require(len(values)==len(keys),'complete LSE register query required')
    return dict(zip(keys,values))


def words(query,*,irq_capture=False):
    require(type(query) is dict and set(query)==set(query_keys(irq_capture)),'fixed LSE query keys required')
    for value in query.values():uint(value)


def irq_policy(query):
    require([query[n] for n in ('irq_enable0','irq_enable1','irq_enable2')]==[64,64|IRQ_BIT,0],
            'LSE IRQ enable policy changed')
    require(query['irq_priority6']&0xff0000==0x200000
            and query['irq_priority38']&0xff0000==query['irq_priority50']&0xff0000==0,
            'LSE IRQ priority policy changed')
    require(query['irq_aircr']&0x700==0 and query['irq_shpr2']&0xff000000==0x10000000
            and query['irq_shpr3']&0xffff0000==0xf0f00000, 'LSE core priority policy changed')


def running(query,*,irq_capture=False):
    words(query,irq_capture=irq_capture)
    if irq_capture:irq_policy(query)
    require(query['dhcsr']&((1<<17)|(1<<19))==0 and query['cfsr']==query['hfsr']==0,
            'LSE requires running fault-free CPU')
    require(query['freeze']&0x1809==0,'TIM2/TIM5/watchdog debug freeze present')


def validate_before(query,clock_words,*,irq_capture=False):
    running(query,irq_capture=irq_capture)
    if irq_capture:
        require((query['irq_pending1']|query['irq_active1'])&IRQ_BIT==0,'TIM5 already pending or active')
    require([query[n] for n in ('cfgr','dck','pll','cr')]==clock_words['boot'][3:7],
            'LSE source differs from current native clock')
    require(query['enable']&TIMER==0 and query['reset']==0 and query['sleep']&TIMER,
            'TIM5 not free or sleep clock disabled')
    require(query['bdcr']==0,'backup clock already in use')


def guard(before,stage,last_tick,*,pwr_before=None,irq_capture=False):
    words(before,irq_capture=irq_capture);uint(last_tick)
    if irq_capture:irq_policy(before)
    require(stage in ('power','lse','timer','cleanup'),'unknown LSE ownership stage')
    if pwr_before is not None:uint(pwr_before)
    text=query_script(irq_capture=irq_capture)+'\n'
    for name in ('cfgr','dck','pll','cr','sleep','freeze'):
        text+=f'if {{$q_{name} != {before[name]}}} {{error LSE_FOREIGN_CLOCK}}\n'
    text+='if {($q_dhcsr & 0x020A0000) != 0 || $q_cfsr != 0 || $q_hfsr != 0} {error LSE_CPU_CHANGED}\n'
    text+=f'if {{(($q_tick - {last_tick}) & 0xffffffff) > 200000000}} {{error LSE_EPOCH_CHANGED}}\n'
    text+=f'if {{($q_enable & ~{PWR|TIMER}) != {before["enable"]&~(PWR|TIMER)} || $q_reset != {before["reset"]}}} {{error LSE_FOREIGN_GATE}}\n'
    if irq_capture:
        for name in IRQ_STATIC:
            text+=f'if {{$q_{name} != {before[name]}}} {{error LSE_IRQ_CHANGED}}\n'
    return text


def power_script(before,*,irq_capture=False):
    text=guard(before,'power',before['tick'],irq_capture=irq_capture)
    text+=f'if {{$q_enable != {before["enable"]} || $q_bdcr != 0}} {{error LSE_ALREADY_ACQUIRED}}\n'
    return text+f'mww 0x40023840 {before["enable"]|PWR}\n'+query_script(irq_capture=irq_capture)


def enable_script(before,pwr_before,last_tick,*,irq_capture=False):
    text=guard(before,'lse',last_tick,pwr_before=pwr_before,irq_capture=irq_capture)
    text+=f'if {{$q_enable != {before["enable"]|PWR} || $q_bdcr != 0 || [lindex $q 13] != {pwr_before}}} {{error LSE_POWER_CHANGED}}\n'
    text+=f'mww 0x40007000 {pwr_before|DBP}\nmww 0x40023870 1\n'
    return text+query_script(irq_capture=irq_capture)


def configure_script(before,pwr_before,last_tick,*,irq_capture=False):
    text=guard(before,'timer',last_tick,pwr_before=pwr_before,irq_capture=irq_capture)
    text+=f'if {{$q_enable != {before["enable"]|PWR} || $q_bdcr != 3 || [lindex $q 13] != {pwr_before|DBP}}} {{error LSE_NOT_READY}}\n'
    text+=f'mww 0x40023840 {before["enable"]|PWR|TIMER}\nmww 0x40023820 {before["reset"]|TIMER}\nmww 0x40023820 {before["reset"]}\n'
    config=configuration(irq_capture)
    text+=('mww 0x40000c00 0\nmww 0x40000c0c 0\nmww 0x40000c20 0\nmww 0x40000c04 0\nmww 0x40000c08 0\n'
        f'mww 0x40000c18 {config["ccmr1"]}\nmww 0x40000c1c {config["ccmr2"]}\n'
        'mww 0x40000c28 0\nmww 0x40000c2c 4294967295\nmww 0x40000c50 128\nmww 0x40000c14 1\nmww 0x40000c10 0\nmww 0x40000c24 0\nmww 0x40000c00 1\n')
    return text+query_script(irq_capture=irq_capture)


def arm_script(before,pwr_before,last_tick,plan):
    from timing_metrics_image import LSE_ABI,regions
    regions(plan)
    require(plan.get('metric_abi')==LSE_ABI,'IRQ arm requires explicit reference ABI')
    window=plan['metrics']['window']
    fields=window['layout']['fields']
    require(fields['phase']['offset']==20 and fields['invalid']['offset']==21,'IRQ window field offsets')
    publication=plan['lse_irq_reference']['address']
    text=guard(before,'timer',last_tick,pwr_before=pwr_before,irq_capture=True)
    text+=f'if {{$q_enable != {before["enable"]|PWR|TIMER} || $q_bdcr != 3 || [lindex $q 13] != {pwr_before|DBP}}} {{error LSE_NOT_READY}}\n'
    for name,value in IRQ_CONFIG.items():
        index=14+list(TIM5).index(name)
        text+=f'if {{[lindex $q {index}] != {value}}} {{error LSE_ARM_CONFIG}}\n'
    text+=f'if {{($q_irq_pending1 | $q_irq_active1) & {IRQ_BIT}}} {{error LSE_ARM_PENDING}}\n'
    text+='if {([lindex [read_memory 0x40000c10 32 1] 0] & ~1) != 0} {error LSE_ARM_STATUS}\n'
    window_check=(f'set state [read_memory 0x{window["address"]+20:08x} 8 2]\n'
        'if {[llength $state] != 2 || [lindex $state 0] != 2 || [lindex $state 1] != 0} {error LSE_ARM_WINDOW}\n'
        f'if {{[lindex [read_memory 0x{publication:08x} 32 1] 0] != 0}} {{error LSE_ARM_PUBLICATION}}\n')
    text+=window_check
    # No captures can occur until CCER is enabled. Enable the interrupt first
    # so the host RPC gap cannot accumulate acknowledged-but-unserviced events.
    text+='mww 0x40000c0c 16\nif {[lindex [read_memory 0x40000c0c 32 1] 0] != 16} {error LSE_ARM_DIER}\n'
    text+=window_check
    text+='mww 0x40000c20 4096\n'
    return text+query_script(irq_capture=True)


def validate_owned(query,before,pwr_before,*,timer,irq_capture=False,capture_state='configured'):
    running(query,irq_capture=irq_capture)
    require(type(timer) is bool and (timer or capture_state=='configured'),'explicit timer ownership state required')
    require(capture_state in (('configured','armed','stopped') if irq_capture else ('configured',)),
            'explicit LSE capture state required')
    if irq_capture:
        words(before,irq_capture=True)
        require(all(query[n]==before[n] for n in IRQ_STATIC),'LSE IRQ configuration changed')
    require(all(query[n]==before[n] for n in ('cfgr','dck','pll','cr','sleep','freeze','reset')),
            'LSE configuration changed')
    require(query['enable']==before['enable']|PWR|(TIMER if timer else 0)
            and query['pwr']==pwr_before|DBP and query['bdcr'] in (1,3),'LSE ownership changed')
    if timer:
        expected={**configuration(irq_capture),**(dict(dier=16,ccer=4096) if capture_state=='armed' else {})}
        require(query['bdcr']==3 and all(query['t_'+n]==value for n,value in expected.items()),
                'LSE timer configuration changed')


def cleanup_script(before,pwr_before,last_tick,*,power_attempted,lse_attempted,timer_attempted,irq_capture=False):
    require(type(power_attempted) is bool and type(lse_attempted) is bool and type(timer_attempted) is bool,
            'explicit cleanup stages required')
    require(power_attempted and (not timer_attempted or lse_attempted),'invalid cleanup ownership')
    text=guard(before,'cleanup',last_tick,pwr_before=pwr_before,irq_capture=irq_capture)
    text+=f'if {{($q_enable & {PWR}) == 0}} {{error LSE_POWER_LOST}}\n'
    if not timer_attempted:
        text+='if {($q_enable & 8) != 0} {error LSE_FOREIGN_TIMER}\n'
    text+='if {($q_bdcr & ~3) != 0} {error LSE_BACKUP_CHANGED}\n'
    if not lse_attempted:text+='if {$q_bdcr != 0} {error LSE_FOREIGN_BACKUP}\n'
    if pwr_before is not None:
        text+=f'if {{([lindex $q 13] & ~256) != {pwr_before&~DBP}}} {{error LSE_FOREIGN_POWER}}\n'
    if timer_attempted:
        for index,(name,value) in enumerate(configuration(irq_capture).items()):
            actual=14+list(TIM5).index(name)
            allowed=(0,4096) if name=='ccer' else ((0,16) if irq_capture and name=='dier' else (0,value))
            invalid=' && '.join(f'[lindex $q {actual}] != {v}' for v in dict.fromkeys(allowed))
            text+=f'if {{($q_enable & 8) != 0 && ({invalid})}} {{error LSE_FOREIGN_TIMER}}\n'
        disable=(' mww 0x40000c0c 0\n if {[lindex [read_memory 0x40000c0c 32 1] 0] != 0} {error LSE_IRQ_STOP_FAILED}\n'
                 ' mww 0x40000c20 0\n if {[lindex [read_memory 0x40000c20 32 1] 0] != 0} {error LSE_CHANNEL_STOP_FAILED}\n'
                 if irq_capture else ' mww 0x40000c20 0\n')
        text+=f'if {{($q_enable & 8) != 0}} {{\n'+disable+f' mww 0x40000c00 0\n mww 0x40023820 {before["reset"]|TIMER}\n mww 0x40023820 {before["reset"]}\n mww 0x40023840 {before["enable"]|PWR}\n}}\n'
    if lse_attempted:
        text+='mww 0x40023870 0\nset stopped 0\nfor {set i 0} {$i < 100} {incr i} {\n if {[lindex [read_memory 0x40023870 32 1] 0] == 0} {set stopped 1; break}\n sleep 1\n}\nif {!$stopped} {error LSE_STOP_FAILED}\n'
    if pwr_before is not None:text+=f'mww 0x40007000 {pwr_before}\n'
    text+=f'mww 0x40023840 {before["enable"]}\n'+query_script(irq_capture=irq_capture)+'\n'
    for name in ('enable','reset','sleep','bdcr','cfgr','dck','pll','cr'):
        text+=f'if {{$q_{name} != {before[name]}}} {{error LSE_RESTORE_MISMATCH}}\n'
    if before['enable']&PWR:
        require(pwr_before is not None,'original enabled power requires a readback value')
        text+=f'if {{[lindex $q 13] != {pwr_before}}} {{error LSE_POWER_RESTORE_MISMATCH}}\n'
    if irq_capture:
        for name in IRQ_STATIC:
            text+=f'if {{$q_{name} != {before[name]}}} {{error LSE_IRQ_RESTORE_MISMATCH}}\n'
        text+=f'if {{($q_irq_pending1 | $q_irq_active1) & {IRQ_BIT}}} {{error LSE_IRQ_NOT_QUIET}}\n'
    return text+'echo LSE_FIELDS_RESTORED\n'
