"""Generate one owned N13 debug transaction; never starts a hardware transport."""
from pathlib import Path
import re

import reference_watchdog as w
import reference_watchdog_capture as c
from timing_calibration import require, uint

ROOT = Path(__file__).resolve().parents[2]


def _checks(plan):
    site = plan['stimulus']['site']
    lines = ['proc wd_validate {s} {']
    def check(expression, message):
        lines.append('if {!(%s)} {error {%s}}' % (expression, message))
    check('[lindex [dict get $s tasks] 0] == 0', 'TASKS borrowed')
    for name in ('borrow_waits', 'borrow_uart', 'borrow_tx', 'borrow_health'):
        check('[wd_value $s %s] == 0' % name, 'Kernel metadata borrowed')
    for name, value in dict(current_pid=site['pid'], watchdog_enabled=1, mpu_type=8 << 8,
                            mpu_ctrl=5, mpu_rnr=2, cfsr=0, hfsr=0, dfsr=2, freeze=0x1800).items():
        check('[wd_value $s %s] == %d' % (name, value), 'Fixed identity or core state differs: '+name)
    check('[wd_value $s feeds] > 0', 'Normal watchdog has not fed')
    check('([wd_value $s dhcsr] & 0x20A0001) == 0x20001', 'Core reset locked or not debug halted')
    check('([wd_value $s cpacr] & 0xF00000) == 0x500000 && ([wd_value $s fpccr] & 0xC0000001) == 0x80000000', 'FP policy differs')
    check('([wd_value $s icsr] & 511) == 0', 'Handler context')
    for pid in range(8):
        check('[wd_field $s %d 8 4] == %d' % (pid, 2 if pid >= 5 else int(pid > 0)), 'Task niche or privilege differs')
        if pid >= 5: continue
        check('[wd_field $s %d 0 4] == %d && [wd_field $s %d 42 1] <= 3' % (pid, pid, pid), 'Task identity or state differs')
        if pid == 0: continue
        arena, arena_size, stack, stack_size = c.DOMAINS[pid-1]
        for offset, value in zip(range(12, 32, 4), (arena, arena_size, stack, stack_size, 0)):
            check('[wd_field $s %d %d 4] == %d' % (pid, offset, value), 'Registered domain differs')
        check('[wd_field $s %d 100 4] == %d && [wd_field $s %d 104 4] == %d' % (pid, stack+32, pid, stack+stack_size), 'Registered stack differs')
        check('[wd_field $s %d 120 1] == 1 && [wd_field $s %d 124 4] == 1000 && (([wd_value $s ticks]-[wd_field $s %d 128 4]) & 0xFFFFFFFF) <= 1000' % (pid,pid,pid), 'Required heartbeat not fresh')
    pid = site['pid']
    check('[wd_field $s %d 42 1] == 1 && [wd_field $s %d 52 1] == 0 && [wd_field $s %d 72 1] == 0 && [wd_field $s %d 92 1] == 0' % (pid,pid,pid,pid), 'Selected task is not solely Running')
    check('([wd_field $s %d 4 4] & 3) == 0 && [wd_field $s %d 4 4] >= %d && [wd_field $s %d 4 4] <= %d' % (pid,pid,site['stack_start'],pid,site['stack_end']-72), 'Previous switch SP invalid')
    check('[wd_value $s request] == %d' % site['original_ms'], 'Original request changed')
    arena, size, stack, _ = c.DOMAINS[pid-1]
    expected = ((0x08000000, 0x06080025), (arena, 0x13080000 | ((size.bit_length()-2) << 1) | 1), (stack, 0x10000009))
    for bank in range(8):
        check('([lindex [dict get $s mpu] %d] & 31) == %d' % (2*bank, bank), 'MPU bank differs')
        if bank < 3:
            base, attributes = expected[bank]
            check('([lindex [dict get $s mpu] %d] & 0xFFFFFFE0) == %d && [lindex [dict get $s mpu] %d] == %d' % (2*bank,base,2*bank+1,attributes), 'MPU mapping differs')
        else: check('[lindex [dict get $s mpu] %d] == 0' % (2*bank+1), 'Old MPU grant remains')
    return '\n'.join(lines+['}'])


def _common(plan, token, owner_path):
    plan = c.checked_plan(plan)
    require(type(token) is str and re.fullmatch('[0-9a-f]{32}', token), 'canonical ownership token required')
    path = Path(owner_path).resolve()
    require(path.is_relative_to(ROOT/'runs') and path.name == 'watchdog.owned'
            and not any(ch in path.as_posix() for ch in '{}\\\r\n\0'), 'fixed private run receipt path required')
    site = plan['stimulus']['site']
    comparator = (site['pc'] & 0x1ffffffc) | (0x80000001 if site['pc'] & 2 else 0x40000001)
    lines = ['set wd_owner {%s}' % path.as_posix(),
        'set wd_prefix {watchdog-owned-v1|%s|%s|%s}' % (token, plan['stimulus']['case'], plan['stimulus']['elf_sha256']),
        'set wd_case {%s}\nset wd_token {%s}' % (plan['stimulus']['case'],token),
        'set wd_pc %d\nset wd_comparator %d\nset wd_low %d\nset wd_high %d\nset wd_offset %d\nset wd_original %d' %
        (site['pc'],comparator,site['stack_start'],site['stack_end'],site['request_offset'],site['original_ms']),
        'set wd_original_fpb 0\nset wd_rnr_active 0',
        'set wd_native_names {pc msp psp sp control xPSR basepri primask faultmask r0 r1 r2 r3}',
        'set wd_reads {'+' '.join('{%s %d %d %d}' % (name,*row) for name,row in plan['reads'].items())+'}']
    return '\n'.join(lines)+r'''
proc wd_read {address width count} {
    set result {}
    set step [expr {$address == 0xE0002008 && $width == 32 && $count == 6 ? 1 : 64}]
    for {set offset 0} {$offset < $count} {incr offset $step} {
        set size [expr {$count-$offset}]
        if {$size > $step} {set size $step}
        set words [read_memory [expr {$address+$offset*($width/8)}] $width $size]
        if {[llength $words] != $size} {error {Incomplete fixed read}}
        foreach word $words {
            if {![regexp {^(0|[1-9][0-9]*|0x[0-9a-fA-F]{1,8})$} $word] || $word < 0 || $word >= (1 << $width)} {error {Invalid native word}}
            lappend result [expr {$word+0}]
        }
    }
    return $result
}
proc wd_word {address} {return [lindex [wd_read $address 32 1] 0]}
proc wd_exclusive_file {path content} {
    set file [open $path {WRONLY CREAT EXCL}]
    puts $file $content
    close $file
}
proc wd_exact_file {path content} {
    set file [open $path r]
    set text [read $file]
    close $file
    if {$text ne "$content\n"} {error {Foreign ownership or journal}}
}
proc wd_file_owned {} {
    global wd_owner wd_prefix wd_original_fpb
    set file [open $wd_owner r]
    set text [read $file]
    close $file
    if {$text eq "$wd_prefix|608\n"} {set wd_original_fpb 608} elseif {$text eq "$wd_prefix|609\n"} {
        set wd_original_fpb 609
    } else {error {Foreign owner receipt}}
}
proc wd_debug_owned {} {
    global wd_original_fpb wd_comparator
    wd_file_owned
    wd_journals_owned
    set fpb [wd_word 0xE0002000]
    if {$fpb != $wd_original_fpb && $fpb != ($wd_original_fpb | 1)} {error {Foreign FPB control}}
    set count 0
    set index 0
    foreach word [wd_read 0xE0002008 32 6] {
        if {$index == 0 && $word == $wd_comparator} {incr count} elseif {$word != 0} {error {Foreign FPB comparator}}
        incr index
    }
    set freeze [wd_word 0xE0042008]
    if {$freeze != 0 && $freeze != 0x1800} {error {Foreign freeze configuration}}
    return $count
}
proc wd_journals_owned {} {
    global wd_owner wd_prefix wd_original wd_low wd_high wd_offset
    foreach suffix {rnr-started rnr-restored committed} {
        if {[file exists "$wd_owner.$suffix"]} {wd_exact_file "$wd_owner.$suffix" $wd_prefix}
    }
    if {[file exists "$wd_owner.rnr-restored"] && ![file exists "$wd_owner.rnr-started"]} {error {Unowned selector journal}}
    if {[file exists "$wd_owner.committed"] && (![file exists "$wd_owner.edit"] || ![file exists "$wd_owner.rnr-restored"])} {error {Incomplete committed journal}}
    if {[file exists "$wd_owner.edit"]} {
        set file [open "$wd_owner.edit" r]
        set text [read $file]
        close $file
        set parts [split $text |]
        if {[llength $parts] != 7} {error {Invalid edit journal shape}}
        set address [lindex $parts 4]
        if {![regexp {^(0|[1-9][0-9]*)$} $address] || $address < $wd_low+72+$wd_offset ||
            $address > $wd_high-4 || (($address-$wd_offset) & 7) != 0 ||
            $text ne "$wd_prefix|$address|$wd_original|10000\n"} {error {Foreign edit journal}}
    }
}
proc wd_registers {} {
    global wd_native_names wd_pc wd_low wd_high wd_offset
    if {([wd_word 0xE000EDF0] & 0x20A0001) != 0x20001} {error {Core not exclusively halted}}
    set raw [get_reg -force $wd_native_names]
    if {[llength $raw] != 26} {error {Incomplete registers}}
    set result {}
    foreach name $wd_native_names {
        if {![dict exists $raw $name]} {error {Missing register}}
        set value [dict get $raw $name]
        if {![regexp {^(0|[1-9][0-9]*|0x[0-9a-fA-F]{1,8})$} $value] || $value < 0 || $value > 0xFFFFFFFF} {error {Invalid register}}
        lappend result [expr {$value+0}]
    }
    set pc [lindex $result 0];set msp [lindex $result 1];set psp [lindex $result 2]
    if {$pc != $wd_pc || $msp <= 0x2001E000 || $msp > 0x20020000 || ($msp & 7) != 0 ||
        [lindex $result 3] != $psp || ($psp & 7) != 0 || $psp < $wd_low+72 || $psp > $wd_high-$wd_offset-4 ||
        [lindex $result 4] != 3 || ([lindex $result 5] & 0x0700FFFF) != 0x01000000 ||
        [lindex $result 6] != 0 || [lindex $result 7] != 0 || [lindex $result 8] != 0 ||
        [lindex $result 9] != 0x43580102 || [lindex $result 10] != 0xC0010700 ||
        [lindex $result 11] != $psp+$wd_offset || [lindex $result 12] != 4} {error {Native pre-SVC Thread or request differs}}
    return $result
}
proc wd_rnr_restore {} {
    global wd_owner wd_prefix wd_rnr_active
    if {[file exists "$wd_owner.rnr-started"]} {wd_exact_file "$wd_owner.rnr-started" $wd_prefix}
    if {[file exists "$wd_owner.rnr-restored"]} {
        wd_exact_file "$wd_owner.rnr-restored" $wd_prefix
        if {![file exists "$wd_owner.rnr-started"]} {error {Unowned selector completion}}
    }
    if {[file exists "$wd_owner.rnr-started"] && ![file exists "$wd_owner.rnr-restored"]} {
        wd_registers
        set rnr [wd_word 0xE000ED98]
        if {$rnr < 0 || $rnr > 7} {error {Foreign MPU selector}}
        mww 0xE000ED98 2
        if {[wd_word 0xE000ED98] != 2} {error {MPU selector restore failed}}
        set wd_rnr_active 0
        wd_exclusive_file "$wd_owner.rnr-restored" $wd_prefix
    }
}
proc wd_take {} {
    global wd_reads wd_rnr_active
    wd_debug_owned
    set registers [wd_registers]
    set snapshot [list registers $registers]
    foreach row $wd_reads {
        lappend snapshot [lindex $row 0] [wd_read [lindex $row 1] [lindex $row 2] [lindex $row 3]]
    }
    if {[wd_word 0xE000ED98] != 2} {error {Unexpected initial MPU selector}}
    set wd_rnr_active 1
    set banks {}
    for {set index 0} {$index < 8} {incr index} {
        mww 0xE000ED98 $index
        if {[wd_word 0xE000ED98] != $index} {error {MPU selector write failed}}
        lappend banks {*}[wd_read 0xE000ED9C 32 2]
    }
    mww 0xE000ED98 2
    if {[wd_word 0xE000ED98] != 2} {error {MPU selector restore failed}}
    set wd_rnr_active 0
    lappend snapshot mpu $banks request [wd_read [lindex $registers 11] 32 1]
    if {$registers ne [wd_registers]} {error {Registers changed during snapshot}}
    wd_debug_owned
    return $snapshot
}
proc wd_value {s name} {return [lindex [dict get $s $name] 0]}
proc wd_field {s pid offset width} {
    set at [expr {4+$pid*132+$offset}]
    return [expr {([lindex [dict get $s tasks] [expr {$at/4}]] >> (8*($at%4))) & ((1 << (8*$width))-1)}]
}
proc wd_restore_debug {} {
    global wd_original_fpb
    wd_debug_owned
    mww 0xE0002008 0
    if {[wd_debug_owned] != 0} {error {Breakpoint not removed}}
    mww 0xE0002000 [expr {($wd_original_fpb & 1) | 2}]
    if {[wd_word 0xE0002000] != $wd_original_fpb} {error {FPB enable not restored}}
    mww 0xE0042008 0
    if {[wd_word 0xE0042008] != 0} {error {Watchdog freeze not restored}}
}
proc wd_cleanup {} {
    global wd_owner wd_prefix wd_original
    wd_debug_owned
    set halted [expr {([wd_word 0xE000EDF0] & 0x20000) != 0}]
    if {[file exists "$wd_owner.committed"]} {
        wd_exact_file "$wd_owner.committed" $wd_prefix
        if {$halted || [wd_debug_owned] != 0 || [wd_word 0xE0042008] != 0} {error {Committed run no longer clean}}
        return committed-running
    }
    if {[file exists "$wd_owner.edit"]} {
        if {!$halted} {error {Running edit outcome unknown; no RAM rollback}}
        set address [lindex [wd_registers] 11]
        wd_exact_file "$wd_owner.edit" "$wd_prefix|$address|$wd_original|10000"
        set value [wd_word $address]
        if {$value != $wd_original && $value != 10000} {error {Foreign request contents}}
        mww $address $wd_original
        if {[wd_word $address] != $wd_original} {error {Private request rollback failed}}
    }
    wd_rnr_restore
    wd_restore_debug
    if {$halted} {resume}
    if {([wd_word 0xE000EDF0] & 0x20000) != 0} {error {CPU remains halted}}
    return restored-resumed
}
''' + _checks(plan)+'\n'


def transaction_script(plan, token, owner_path):
    script = _common(plan, token, owner_path)
    return script+r'''
set wd_owned 0
set wd_output "WD_TRANSACTION=1\nWD_CASE=$wd_case\nWD_TOKEN=$wd_token\n"
set wd_failed [catch {
    set wd_before [wd_word 0xE000EDF0]
    set wd_fpb [wd_word 0xE0002000]
    if {($wd_before & 0x20A0000) != 0 || ($wd_fpb != 608 && $wd_fpb != 609) ||
        [wd_word 0xE0042008] != 0 || [wd_word 0xE000ED28] != 0 || [wd_word 0xE000ED2C] != 0} {error {Preexisting halt reset freeze or fault}}
    foreach word [wd_read 0xE0002008 32 6] {if {$word != 0} {error {Preexisting comparator}}}
    foreach suffix {rnr-started rnr-restored edit committed} {
        if {[file exists "$wd_owner.$suffix"]} {error {Preexisting transaction journal}}
    }
    wd_exclusive_file $wd_owner "$wd_prefix|$wd_fpb"
    set wd_owned 1
    wd_file_owned
    append wd_output "WD_ORIGINAL_FPB=$wd_fpb\nWD_BEFORE=$wd_before\n"
    mww 0xE0042008 0x1800
    if {[wd_word 0xE0042008] != 0x1800} {error {Freeze install failed}}
    mww 0xE0002008 $wd_comparator
    mww 0xE0002000 3
    if {[wd_debug_owned] != 1} {error {Breakpoint not installed}}
    wait_halt 1000
    wd_registers
    if {[wd_word 0xE000ED98] != 2} {error {Unexpected initial selector}}
    wd_exclusive_file "$wd_owner.rnr-started" $wd_prefix
    set wd_first [wd_take]
    foreach {name words} $wd_first {append wd_output "WD_COPY1_$name=$words\n"}
    set wd_second [wd_take]
    foreach {name words} $wd_second {append wd_output "WD_COPY2_$name=$words\n"}
    if {$wd_first ne $wd_second} {error {Halted copies differ}}
    wd_rnr_restore
    wd_validate $wd_first
    wd_validate $wd_second
    wd_debug_owned
    set wd_address [lindex [dict get $wd_second registers] 11]
    if {[wd_word $wd_address] != $wd_original} {error {Request changed before edit}}
    wd_exclusive_file "$wd_owner.edit" "$wd_prefix|$wd_address|$wd_original|10000"
    mww $wd_address 10000
    if {[wd_word $wd_address] != 10000} {error {Private argument readback differs}}
    append wd_output "WD_EDIT=$wd_address $wd_original 10000\n"
    wd_restore_debug
    resume
    if {([wd_word 0xE000EDF0] & 0x20000) != 0} {error {Resume did not run}}
    wd_exclusive_file "$wd_owner.committed" $wd_prefix
    append wd_output "WD_STATUS=ok\nWD_CLEANUP=committed-running\n"
} wd_error]
if {$wd_failed} {
    append wd_output "WD_STATUS=failed\nWD_ERROR=[string map [list "\n" " " "\r" " "] $wd_error]\n"
    if {$wd_owned && ![catch {wd_cleanup} wd_cleanup_result]} {
        append wd_output "WD_CLEANUP=$wd_cleanup_result\n"
    } else {append wd_output "WD_CLEANUP=unverified-or-not-owned\n"}
}
set wd_output
'''


def cleanup_script(plan, token, owner_path):
    return _common(plan, token, owner_path)+'\nset wd_cleanup_result [wd_cleanup]\nset wd_cleanup_result\n'


def parse(text, plan, token):
    c.checked_plan(plan)
    require(type(token) is str and re.fullmatch('[0-9a-f]{32}',token), 'expected transaction token required')
    require(type(text) is str and len(text) < 65536, 'bounded complete transaction receipt required')
    keys = ['WD_TRANSACTION', 'WD_CASE', 'WD_TOKEN', 'WD_ORIGINAL_FPB', 'WD_BEFORE']
    names = ['registers', *c.READS, 'mpu', 'request']
    keys += ['WD_COPY%d_%s' % (i, name) for i in (1,2) for name in names]
    keys += ['WD_EDIT', 'WD_STATUS', 'WD_CLEANUP']
    lines = text.splitlines()
    require(len(lines) == len(keys), 'incomplete or duplicate transaction receipt')
    fields = {}
    for key,line in zip(keys,lines):
        require(line.startswith(key+'='), 'missing or reordered transaction field')
        fields[key] = line[len(key)+1:]
    require(fields['WD_TRANSACTION'] == '1' and fields['WD_CASE'] == plan['stimulus']['case'] and fields['WD_TOKEN'] == token
            and fields['WD_STATUS'] == 'ok' and fields['WD_CLEANUP'] == 'committed-running', 'transaction failed or incomplete')
    def words(text):
        require(bool(text) and all(re.fullmatch('0|[1-9][0-9]*', n) for n in text.split(' ')), 'canonical complete words required')
        return [uint(int(n)) for n in text.split(' ')]
    before = words(fields['WD_BEFORE'])
    require(fields['WD_ORIGINAL_FPB'] in ('608','609') and len(before) == 1
            and before[0] & 0x20a0000 == 0, 'original debug state differs')
    snapshots = [{name:words(fields['WD_COPY%d_%s' % (i,name)]) for name in names} for i in (1,2)]
    result = c.validate(plan,*snapshots)
    edit = result['edit']
    require(words(fields['WD_EDIT']) == [edit['address'], plan['stimulus']['site']['original_ms'],10000], 'edit receipt differs')
    return dict(snapshot=result, debugger_transaction_complete=True,
                hardware_verified=False, watchdog_reset_verified=False, hardware_entry_ready=False)
