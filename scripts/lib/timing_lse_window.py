"""Fixed host-side TIM5 burst for an owned LSE reference transaction.

No CLI or device access is provided here. The future formal caller must own
TIM5/LSE, audit the clock tree and bind the workload epoch before invoking this
body. Reading CCR4 acknowledges CC4IF; this is not a passive register snapshot.
"""
from fractions import Fraction

from timing_calibration import require, uint

COUNT=129
EDGES=8
POLLS=8192
LIMIT_MS=500
LIMIT_TICKS=8_400_000
PROTOCOL='lse-running-window-v2'


def capture_script():
    # No clock-tree, reset, halt, RAM, interrupt, DMA or GPIO writes. These two
    # CCER writes start/stop only the outer transaction's reserved input channel.
    return r'''proc cortexos_lse_window {} {
    set rows [list {LSE_WINDOW_BEGIN|2|129|8}]
    set acquired 0
    set samples 0
    set polls 0
    set cleaned 1
    set caught [catch {
        foreach {address expected} {
            0x40000c00 1 0x40000c04 0 0x40000c08 0 0x40000c0c 0
            0x40000c18 0 0x40000c1c 3328 0x40000c20 0
            0x40000c28 0 0x40000c2c 4294967295 0x40000c50 128
        } {
            if {[lindex [read_memory $address 32 1] 0] != $expected} {error CONFIG}
        }
        if {([lindex [read_memory 0x40000c10 32 1] 0] & ~1) != 0} {error CONFIG}
        set started [clock milliseconds]
        set acquired 1
        mww 0x40000c20 4096
        lappend rows {LSE_WINDOW_ARMED}
        for {set polls 1} {$polls <= 8192} {incr polls} {
            if {[clock milliseconds]-$started > 500} {error DEADLINE}
            set sr [lindex [read_memory 0x40000c10 32 1] 0]
            if {($sr & ~17) != 0} {
                lappend rows [format {LSE_WINDOW_FAULT|before|%u} $sr]
                if {($sr & 4096) != 0} {error OVERCAPTURE}
                error STATUS
            }
            if {($sr & 16) == 0} {continue}
            set ccr [lindex [read_memory 0x40000c40 32 1] 0]
            set after [lindex [read_memory 0x40000c10 32 1] 0]
            if {($after & ~17) != 0} {
                lappend rows [format {LSE_WINDOW_FAULT|after|%u} $after]
                if {($after & 4096) != 0} {error OVERCAPTURE}
                error STATUS
            }
            lappend rows [format {LSE_WINDOW_SAMPLE|%d|%u|%u|%u} $samples $sr $ccr $after]
            incr samples
            if {$samples == 129} {break}
        }
        if {$samples != 129} {error POLL_LIMIT}
    } reason]
    if {$acquired} {
        set cleanup [catch {
            if {[lindex [read_memory 0x40000c20 32 1] 0] != 4096} {error OWNERSHIP}
            mww 0x40000c20 0
            if {[lindex [read_memory 0x40000c20 32 1] 0] != 0} {error CLEANUP}
        } cleanup_reason]
        if {$cleanup} {set cleaned 0}
    }
    if {$caught} {
        if {$reason ni {CONFIG OVERCAPTURE STATUS DEADLINE POLL_LIMIT}} {set reason TARGET}
        lappend rows [format {LSE_WINDOW_END|FAIL|%s|%d|%d|%d} $reason $samples $polls $cleaned]
    } elseif {!$cleaned} {
        lappend rows [format {LSE_WINDOW_END|FAIL|CLEANUP|%d|%d|0} $samples $polls]
    } else {
        lappend rows [format {LSE_WINDOW_END|OK|NONE|129|%d|1} $polls]
    }
    return [join $rows "\n"]
}
cortexos_lse_window'''


def number(text):
    require(type(text) is str and text.isascii() and text.isdigit()
            and (text=='0' or not text.startswith('0')), 'canonical unsigned capture value')
    value=int(text);uint(value)
    return value


def parse(text):
    require(type(text) is str and text.isascii() and len(text)<32_768, 'bounded ASCII LSE transcript required')
    lines=text.splitlines()
    require(len(lines)>=2 and lines[0] in ('LSE_WINDOW_BEGIN|1|129|8','LSE_WINDOW_BEGIN|2|129|8'), 'LSE window header')
    version=number(lines[0].split('|')[1])
    terminal=lines[-1].split('|')
    require(len(terminal)==6 and terminal[0]=='LSE_WINDOW_END', 'LSE terminal receipt')
    state,reason=terminal[1:3]
    count,polls,cleaned=map(number,terminal[3:])
    require(count<=COUNT and polls<=POLLS+1 and cleaned in (0,1), 'capture terminal bounds')
    armed=len(lines)>2 and lines[1]=='LSE_WINDOW_ARMED'
    require(polls>=count and (armed or polls==0), 'capture progress exceeds executed polls')
    body=lines[2:-1] if armed else lines[1:-1]
    fault=None
    if body and body[-1].startswith('LSE_WINDOW_FAULT|'):
        detail=body[-1].split('|');body=body[:-1]
        require(version==2 and len(detail)==3 and detail[1] in ('before','after'),'LSE fault site')
        status=number(detail[2]);require(status&~17!=0,'LSE fault status has no unexpected bits')
        fault=dict(site=detail[1],status=status)
    if version==2 and reason in ('OVERCAPTURE','STATUS'):
        require(armed and fault is not None and state=='FAIL','missing rejected status')
        require(bool(fault['status']&4096)==(reason=='OVERCAPTURE'),'fault status/reason mismatch')
    else:require(fault is None,'unexpected LSE fault receipt')
    require(len(body)==count and (armed or count==0), 'capture count or missing arm')
    captures=[];intervals=[];elapsed=0
    for index,line in enumerate(body):
        fields=line.split('|')
        require(len(fields)==5 and fields[0]=='LSE_WINDOW_SAMPLE', 'capture row shape')
        serial,sr,ccr,after=map(number,fields[1:])
        require(serial==index and sr&16 and (sr|after)&~17==0, 'capture order/overcapture')
        if captures:
            delta=(ccr-captures[-1])&0xffffffff
            require(0<delta<LIMIT_TICKS, 'duplicate/reversed/overlong capture interval')
            elapsed+=delta
            require(elapsed<LIMIT_TICKS, 'capture total span exceeds bound')
            intervals.append(delta)
        captures.append(ccr)
    valid=state=='OK'
    if valid:
        require(reason=='NONE' and armed and count==COUNT and COUNT<=polls<=POLLS and cleaned==1,
                'invalid successful LSE window')
    else:
        failures=('CONFIG','OVERCAPTURE','DEADLINE','POLL_LIMIT','TARGET','CLEANUP')
        if version==2:failures+=('STATUS',)
        require(state=='FAIL' and reason in failures,'unknown capture failure')
        require(reason!='CONFIG' or not armed, 'configuration failure after arm')
        require(reason!='CLEANUP' or cleaned==0, 'inconsistent cleanup failure')
    result=dict(protocol='lse-running-window-v'+str(version),complete=valid,failure=None if valid else reason,armed=armed,
        failure_status=fault,
        capture_count=count,polls=polls,channel_disabled_verified=bool(cleaned),
        source_clock_verified=False,same_workload_window_verified=False,
        physical_calibration_verified=False,timing_performance_accepted=False)
    if valid:
        periods=(COUNT-1)*EDGES
        result.update(reference_periods=periods,counter_ticks=elapsed,
            minimum_interval_ticks=min(intervals),maximum_interval_ticks=max(intervals),
            nominal_reference_timer_hz=str(Fraction(elapsed*32768,periods)))
    return result
