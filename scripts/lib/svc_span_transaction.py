"""Fixed four-site C28 transaction using the existing owned debug cleanup."""
import re

from timing_calibration import require, uint
import svc_span_observation as span
import svc_tail_transaction as owned

SIZES, NAMES = span.SIZES, span.NAMES


def common(plan, token, owner_path):
    span.checked_plan(plan)
    low, high = span.stack_bounds(plan)
    return owned._common(plan, token, owner_path) + "\n" + "\n".join([
        "set sg_before %d" % plan["thread_sites"][0], "set sg_after %d" % plan["thread_sites"][1],
        "set sg_stack_low %d\nset sg_stack_high %d" % (low, high),
        "set sg_first_publication %d" % int(span.first_publication(plan)),
        "set st_begin_pc %d\nset sg_frame_bytes %d\nset sg_has_cost %d" %
        (span.diagnostic_begin_pc(plan), span.diagnostic_frame_bytes(plan), int(span.cost_mode(plan))),
        "set sg_has_publication %d" % int(span.tail.has_publication(plan)),
        "set sg_slot0 {%d %d}" % (owned.comparator(plan["thread_sites"][0]), owned.comparator(plan["return_pc"])),
        "set sg_slot1 {%d %d}" % (owned.comparator(span.diagnostic_begin_pc(plan)), owned.comparator(plan["thread_sites"][1])),
    ]) + r'''
# Each owned slot has a finite two-address lifecycle, including cleanup.
if {[llength [info commands sg_original_debug_check]] != 0} {rename sg_original_debug_check {}}
rename st_debug_check sg_original_debug_check
proc st_debug_check {} {
    global st_comparators sg_slot0 sg_slot1
    set actual [st_read 0xE0002008 32 2]
    foreach word $actual allowed [list $sg_slot0 $sg_slot1] {
        if {$word != 0 && [lsearch -exact $allowed $word] < 0} {error {Foreign staged comparator}}
    }
    set saved $st_comparators
    set st_comparators $actual
    set failed [catch {sg_original_debug_check} message]
    set st_comparators $saved
    if {$failed} {error $message}
}
proc sg_registers {} {
    global sg_has_cost
    set result [st_clean_registers]
    set args [get_reg -force {r0 r1 r2 r3}]
    if {[llength $args] != 8} {error {Incomplete argument registers}}
    foreach name {r0 r1 r2 r3} {
        if {![dict exists $args $name]} {error {Missing argument register}}
        set word [dict get $args $name]
        if {![regexp {^(0|[1-9][0-9]*|0x[0-9a-fA-F]{1,8})$} $word] || $word < 0 || $word > 0xFFFFFFFF} {error {Invalid argument register}}
        lappend result [expr {$word+0}]
    }
    if {$sg_has_cost} {
        set extra [get_reg -force {r4}]
        if {[llength $extra] != 2 || ![dict exists $extra r4]} {error {Missing observer start register}}
        set word [dict get $extra r4]
        if {![regexp {^(0|[1-9][0-9]*|0x[0-9a-fA-F]{1,8})$} $word] || $word < 0 || $word > 0xFFFFFFFF} {error {Invalid observer start register}}
        lappend result [expr {$word+0}]
    }
    return $result
}
proc sg_take {site pc} {
    global st_window st_svc sg_frame_bytes st_has_observer sg_has_publication sg_after sg_stack_low sg_stack_high sg_first_publication
    st_debug_check
    set r [sg_registers]
    set msp [lindex $r 2]
    set psp [lindex $r 3]
    set handler [expr {$site eq {BEGIN} || $site eq {RETURN}}]
    if {[lindex $r 0] != $pc || ([lindex $r 5] & 0x0700FC00) != 0x01000000 ||
        ([lindex $r 5] & 511) != ($handler ? 11 : 0) || [lindex $r 6] != ($handler ? 1 : 3) ||
        [lrange $r 7 9] ne {0 0 0}} {error "Unexpected native execution state: $r"}
    set ccr [st_word 0xE000ED14]
    set icsr [st_word 0xE000ED04]
    if {($ccr & 512) == 0 || ($icsr & 511) != ($handler ? 11 : 0)} {error {CCR/ICSR differs}}
    set frame {0 0 0 0 0 0 0 0}
    set saved 0
    if {$handler} {
        if {[lindex $r 1] != $msp || $msp < 0x2001E000 || $msp > 0x20020000 || ($msp & 3) != 0 ||
            $psp < $sg_stack_low || $psp > $sg_stack_high-32 || ($psp & 7) != 0} {error {Handler frame outside registered stacks}}
        if {$site eq {BEGIN}} {
            if {$msp != 0x20020000-$sg_frame_bytes} {error {End software frame differs}}
            set saved [st_word [expr {$msp+$sg_frame_bytes-4}]]
            if {$saved != 0xFFFFFFFD} {error {Saved basic EXC_RETURN differs}}
        } elseif {$msp != 0x20020000 || [lindex $r 4] != 0xFFFFFFFD} {error {Before-BX return differs}}
        # Only the fixed proved 32-byte frame is read; optional padding is bounded, not read.
        set frame [st_read $psp 32 8]
        set bytes [expr {32+4*!!([lindex $frame 7] & 512)}]
        if {($psp+$bytes) > $sg_stack_high || ([lindex $frame 7] & 0x0700FDFF) != 0x01000000 ||
            [lindex $frame 6] != $sg_after || [lrange $frame 0 1] ne {0 0}} {error "Unexpected result hardware frame: $frame"}
    } else {
        if {[lindex $r 1] != $psp || $msp != 0x20020000 || $psp < $sg_stack_low+32 || $psp > $sg_stack_high ||
            ($psp & 3) != 0} {error {Thread stack differs}}
        if {$site eq {BEFORE} && [lrange $r 12 15] ne {1129840919 3221292292 0 0}} {error "Not exact HeartbeatOwn request: $r"}
        if {$site eq {AFTER} && [lrange $r 12 15] ne {0 0 0 0}} {error {Thread heartbeat result differs}}
    }
    set faults [list [st_word 0xE000ED28] [st_word 0xE000ED2C] [st_word 0xE000ED30]]
    if {$faults ne {0 0 2}} {error "Fault or halt cause differs: $faults"}
    set window [st_read $st_window 32 8]
    set owner [expr {$site eq {BEGIN} ? 0x97 : 0}]
    set packed [lindex $window 7]
    set reserved [expr {$sg_has_publication ? 0 : ($st_has_observer ? 0x0000FF00 : 0xFFFFFF00)}]
    if {[lindex $window 5] != 2 || [lindex $window 6] != 0 || ($packed & 255) != $owner ||
        ($packed & $reserved) != 0 || ($st_has_observer && ($packed >> 16) == 65535) ||
        ($sg_has_publication && (($packed >> 8) & 255) == 255)} {error "Wrong timing phase/owner: $window"}
    set svc [st_read $st_svc 32 606]
    if {$sg_first_publication && $site eq {BEFORE}} {
        if {$packed != 0} {error {First publication already has a preceding maximum}}
        foreach word $svc {if {$word != 0} {error {First publication bank is not cold}}}
    }
    set priorities [list [lindex [st_read 0xE000ED1F 8 1] 0] [lindex [st_read 0xE000ED23 8 1] 0] \
        [lindex [st_read 0xE000ED22 8 1] 0] [lindex [st_read 0xE000E406 8 1] 0] [lindex [st_read 0xE000E426 8 1] 0]]
    if {$priorities ne {16 240 240 32 0}} {error {IRQ priorities differ}}
    set dhcsr [st_word 0xE000EDF0]
    set dwtctrl [st_word 0xE0001000]
    set demcr [st_word 0xE000EDFC]
    set freeze [st_word 0xE0042008]
    set start [clock milliseconds]
    set first [st_word 0xE0001004]
    after 20
    set second [st_word 0xE0001004]
    set gap [expr {([clock milliseconds]-$start)*1000000}]
    if {$first != $second || $gap < 1000000 || $gap > 1000000000 || ($dwtctrl & 0x02000001) != 1 ||
        ($demcr & 0x01000000) == 0 || $freeze != 0x1800 || $r ne [sg_registers]} {error {Unstable halted counter/registers}}
    st_debug_check
    return [list registers $r cycles [list $first $second] counter_gap_ns [list $gap] faults $faults window $window svc $svc \
        saved_lr [list $saved] dhcsr [list $dhcsr] dwtctrl [list $dwtctrl] demcr [list $demcr] \
        freeze [list $freeze] priorities $priorities frame $frame ccr [list $ccr] icsr [list $icsr]]
}
proc sg_emit {site snapshot} {
    set output {}
    foreach {name words} $snapshot {append output "SVC_SPAN_${site}_[string toupper $name]=[join $words { }]\n"}
    return $output
}
proc sg_clear_cause {} {
    mww 0xE000ED30 2
    if {[st_word 0xE000ED30] != 0} {error {Breakpoint halt cause not cleared}}
}
'''


def transaction_script(plan, token, owner_path):
    return common(plan, token, owner_path) + r'''
set st_owned 0
set st_output "SVC_TAIL_TOKEN=$st_token\n"
set st_failed [catch {
    set initial [st_word 0xE000EDF0]
    set st_original [st_word 0xE0002000]
    if {($initial & 0x20A0000) != 0 || ($st_original != 608 && $st_original != 609) ||
        [st_word 0xE0042004] != 0 || [st_word 0xE0042008] != 0 ||
        [st_word 0xE000ED28] != 0 || [st_word 0xE000ED2C] != 0} {error {Preexisting debug or fault}}
    foreach word [st_read 0xE0002008 32 8] {if {$word != 0} {error {Preexisting comparator}}}
    foreach suffix {epoch resume-started cleaned} {if {[file exists "$st_owner.$suffix"]} {error {Preexisting journal}}}
    st_exclusive $st_owner "$st_prefix|$st_original"
    set st_owned 1
    st_debug_check
    reset halt
    set r [st_clean_registers]
    if {[lindex $r 0] != $st_reset_pc || [lindex $r 1] != $st_reset_sp || [lindex $r 2] != $st_reset_sp ||
        [st_word 0xE000ED28] != 0 || [st_word 0xE000ED2C] != 0} {error {Actual Reset vector differs}}
    st_debug_check
    set dfsr [st_word 0xE000ED30]
    if {($dfsr & ~11) != 0} {error {Unknown reset halt cause}}
    st_exclusive "$st_owner.epoch" $st_prefix
    mww 0xE0042004 0
    if {$dfsr != 0} {mww 0xE000ED30 $dfsr}
    if {[st_word 0xE000ED30] != 0} {error {Reset halt cause not cleared}}
    mww 0xE0042008 0x1800
    mww 0xE0002008 [lindex $sg_slot0 0]
    mww 0xE000200C 0
    mww 0xE0002000 [expr {$st_original | 3}]
    st_debug_check
    if {[st_word 0xE0002008] != [lindex $sg_slot0 0] || [st_word 0xE000200C] != 0 ||
        [st_word 0xE0002000] != ($st_original | 1) || [st_word 0xE0042008] != 0x1800} {error {Initial staged setup differs}}
    resume
    wait_halt 1000
    append st_output [sg_emit BEFORE [sg_take BEFORE $sg_before]]
    mww 0xE0002008 [lindex $sg_slot0 1]
    mww 0xE000200C [lindex $sg_slot1 0]
    st_debug_check
    if {[st_word 0xE0002008] != [lindex $sg_slot0 1] || [st_word 0xE000200C] != [lindex $sg_slot1 0]} {error {Handler arm readback differs}}
    sg_clear_cause
    resume
    wait_halt 1000
    append st_output [sg_emit BEGIN [sg_take BEGIN $st_begin_pc]]
    mww 0xE000200C [lindex $sg_slot1 1]
    st_debug_check
    if {[st_word 0xE000200C] != [lindex $sg_slot1 1]} {error {Thread continuation arm differs}}
    sg_clear_cause
    resume
    wait_halt 1000
    append st_output [sg_emit RETURN [sg_take RETURN $st_return_pc]]
    mww 0xE0002008 0
    if {[st_word 0xE0002008] != 0} {error {Before-BX comparator not removed}}
    sg_clear_cause
    resume
    wait_halt 1000
    append st_output [sg_emit AFTER [sg_take AFTER $sg_after]]
} st_error]
set st_cleanup_result unverified-or-not-owned
set st_cleanup_error {}
if {$st_owned} {
    if {[catch {set st_cleanup_result [st_cleanup]} st_cleanup_error]} {set st_failed 1}
}
if {$st_failed} {
    append st_output "SVC_TAIL_ERROR=[string map [list \n { } \r { }] "$st_error $st_cleanup_error"]\nSVC_TAIL_STATUS=failed\n"
} else {append st_output "SVC_TAIL_STATUS=ok\n"}
append st_output "SVC_TAIL_CLEANUP=$st_cleanup_result"
set st_output
'''


def cleanup_script(plan, token, owner_path):
    return common(plan, token, owner_path) + r'''
set st_output "SVC_TAIL_TOKEN=$st_token\n"
if {[catch {set cleaned [st_cleanup]} error]} {
    append st_output "SVC_TAIL_STATUS=failed\nSVC_TAIL_CLEANUP=unverified-or-not-owned\n"
    append st_output "SVC_TAIL_ERROR=[string map [list \n { } \r { }] $error]"
} else {append st_output "SVC_TAIL_STATUS=cleanup-only\nSVC_TAIL_CLEANUP=$cleaned"}
set st_output
'''


def parse(text, plan, token):
    span.checked_plan(plan)
    sizes, names = span.diagnostic_sizes(plan), span.diagnostic_names(plan)
    owned.cleanup_receipt(text, token)
    rows = [line for line in text.replace("\r\n", "\n").splitlines()
            if line.startswith(("SVC_TAIL_", "SVC_SPAN_"))]
    keys = ["SVC_TAIL_TOKEN"] + ["SVC_SPAN_%s_%s" % (site, name.upper()) for site in span.SITES for name in sizes]
    keys += ["SVC_TAIL_STATUS", "SVC_TAIL_CLEANUP"]
    require(len(rows) == len(keys) and all(line.startswith(key+"=") for key,line in zip(keys,rows)),
            "missing duplicate unordered or unknown span receipt")
    values = {key: line[len(key)+1:] for key,line in zip(keys,rows)}
    require(values["SVC_TAIL_TOKEN"] == token and values["SVC_TAIL_STATUS"] == "ok"
            and values["SVC_TAIL_CLEANUP"] == "restored-resumed", "incomplete span transaction")
    snapshots = []
    for site in span.SITES:
        value = {}
        for name,count in sizes.items():
            raw = values["SVC_SPAN_%s_%s" % (site,name.upper())]
            require(re.fullmatch(r"(?:0|[1-9][0-9]*)(?: (?:0|[1-9][0-9]*))*", raw), "noncanonical native words")
            words = [int(word) for word in raw.split(" ")]
            require(len(words) == count, "wrong span word count")
            for word in words: uint(word)
            value[name] = dict(zip(names,words)) if name == "registers" else words[0] if count == 1 else words
        snapshots.append(value)
    return span.validate(plan, snapshots)
