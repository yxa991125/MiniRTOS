"""Exact-image, owned SVC tail transaction generation. No transport or RAM writes."""
from pathlib import Path
import re

import svc_tail_observation as tail
from timing_calibration import require, uint

ROOT = Path(__file__).resolve().parents[2]
RESET_PC, RESET_SP = 0x08000198, 0x20020000
NAMES = ("pc", "sp", "msp", "psp", "lr", "xpsr", "control", "primask", "basepri", "faultmask", "r6", "r12")
SIZES = dict(registers=12, cycles=2, counter_gap_ns=1, faults=3, window=8, svc=606,
             saved_lr=1, dhcsr=1, dwtctrl=1, demcr=1, freeze=1, priorities=5)


def checked_plan(plan):
    tail.checked_sites(plan)
    require(plan.get("saved_frame_bytes") == tail.frame_bytes(plan), "exact image-specific software frame required")
    fields = plan["metrics"]["window"]["layout"]["fields"]
    require(("svc_observed_cycles" in fields) == tail.has_observer(plan), "image-specific observer layout required")
    require(plan["msp_bounds"] == [tail.MSP_LOW, tail.MSP_HIGH]
            and plan["psp_envelope"] == [tail.USER_LOW, tail.USER_HIGH], "linked stack ranges required")
    require(type(plan["handler_control"]) is int and plan["handler_control"] == 1,
            "Handler CONTROL.SPSEL must read zero, nPRIV one and FPCA zero")
    for name, address, size in (("svc", 536900740, 2424), ("window", 536903168, 32)):
        row = plan["metrics"][name]
        require(type(row["address"]) is int and row["address"] == address
                and type(row["bytes"]) is int and row["bytes"] == size, "fixed native read range required")
    return plan


def comparator(pc):
    return (pc & 0x1FFFFFFC) | (0x80000001 if pc & 2 else 0x40000001)


def _common(plan, token, owner_path):
    checked_plan(plan)
    require(type(token) is str and re.fullmatch("[0-9a-f]{32}", token), "canonical ownership token required")
    path = Path(owner_path).resolve()
    require(path.is_relative_to(ROOT / "runs") and path.name == "svc-tail.owned"
            and not any(ch in path.as_posix() for ch in "{}\\\r\n\0"), "private run journal path required")
    return "\n".join([
        "set st_owner {%s}" % path.as_posix(), "set st_token {%s}" % token,
        "set st_prefix {svc-tail-owned-v1|%s|%s}" % (token, plan["firmware_sha256"]),
        "set st_comparators {%d %d}" % (comparator(plan["begin_pc"]), comparator(plan["return_pc"])),
        "set st_begin_pc %d\nset st_return_pc %d" % (plan["begin_pc"], plan["return_pc"]),
        "set st_reset_pc %d\nset st_reset_sp %d" % (RESET_PC, RESET_SP),
        "set st_msp_low %d\nset st_msp_high %d\nset st_user_low %d\nset st_user_high %d" %
        (tail.MSP_LOW, tail.MSP_HIGH, tail.USER_LOW, tail.USER_HIGH),
        "set st_window %d\nset st_svc %d" % (plan["metrics"]["window"]["address"], plan["metrics"]["svc"]["address"]),
        "set st_names {pc sp msp psp lr xPSR control primask basepri faultmask r6 r12}",
        "set st_handler_control %d" % plan["handler_control"],
        "set st_frame_bytes %d\nset st_saved_lr_offset %d\nset st_has_observer %d" %
        (tail.frame_bytes(plan), tail.frame_bytes(plan)-4, int(tail.has_observer(plan))),
    ]) + r'''
proc st_read {address width count} {
    set result {}
    for {set offset 0} {$offset < $count} {incr offset 64} {
        set n [expr {$count-$offset}]
        if {$n > 64} {set n 64}
        set words [read_memory [expr {$address+$offset*($width/8)}] $width $n]
        if {[llength $words] != $n} {error {Incomplete fixed read}}
        foreach word $words {
            if {![regexp {^(0|[1-9][0-9]*|0x[0-9a-fA-F]{1,8})$} $word] || $word < 0 || $word >= (1 << $width)} {error {Invalid native word}}
            lappend result [expr {$word+0}]
        }
    }
    return $result
}
proc st_word {address} {return [lindex [st_read $address 32 1] 0]}
proc st_exclusive {path value} {
    set file [open $path {WRONLY CREAT EXCL}]
    puts $file $value
    close $file
}
proc st_exact {path value} {
    set file [open $path r]
    set actual [read $file]
    close $file
    if {$actual ne "$value\n"} {error {Foreign journal}}
}
proc st_owner_check {} {
    global st_owner st_prefix st_original
    set file [open $st_owner r]
    set value [read $file]
    close $file
    if {$value eq "$st_prefix|608\n"} {set st_original 608} elseif {$value eq "$st_prefix|609\n"} {
        set st_original 609
    } else {error {Foreign owner}}
    foreach suffix {epoch resume-started cleaned} {
        if {[file exists "$st_owner.$suffix"]} {st_exact "$st_owner.$suffix" $st_prefix}
    }
    if {[file exists "$st_owner.cleaned"] && ![file exists "$st_owner.resume-started"]} {error {Unowned completion}}
    if {[file exists "$st_owner.resume-started"] && ![file exists "$st_owner.epoch"]} {error {Unowned resume}}
}
proc st_debug_check {} {
    global st_original st_comparators
    st_owner_check
    set control [st_word 0xE0002000]
    if {$control != $st_original && $control != ($st_original | 1)} {error {Foreign FPB control}}
    set index 0
    foreach word [st_read 0xE0002008 32 8] {
        if {$word != 0 && ($index >= 2 || $word != [lindex $st_comparators $index])} {error {Foreign FPB comparator}}
        incr index
    }
    if {([st_word 0xE0001000] >> 28) != 4} {error {Unexpected DWT geometry}}
    for {set index 0} {$index < 4} {incr index} {
        if {([st_word [expr {0xE0001028+16*$index}]] & 15) != 0} {error {Foreign DWT function}}
    }
    set freeze [st_word 0xE0042008]
    if {$freeze != 0 && $freeze != 0x1800} {error {Foreign freeze}}
    set debug [st_word 0xE0042004]
    if {$debug != 0 && $debug != 7} {error {Foreign debug configuration}}
    if {[st_word 0xE004200C] != 0} {error {Foreign APB2 freeze}}
}
proc st_clean_registers {} {
    global st_names
    if {([st_word 0xE000EDF0] & 0x20A0001) != 0x20001} {error {Core not exclusively halted}}
    set raw [get_reg -force $st_names]
    if {[llength $raw] != 24} {error {Incomplete registers}}
    set result {}
    foreach name $st_names {
        if {![dict exists $raw $name]} {error {Missing register}}
        set word [dict get $raw $name]
        if {![regexp {^(0|[1-9][0-9]*|0x[0-9a-fA-F]{1,8})$} $word] || $word < 0 || $word > 0xFFFFFFFF} {error {Invalid register}}
        lappend result [expr {$word+0}]
    }
    return $result
}
proc st_take {site pc} {
    global st_owner st_prefix st_window st_svc st_msp_low st_msp_high st_user_low st_user_high st_handler_control st_frame_bytes st_saved_lr_offset st_has_observer
    st_debug_check
    set r [st_clean_registers]
    set msp [lindex $r 2]
    set psp [lindex $r 3]
    set xpsr [lindex $r 5]
    if {[lindex $r 0] != $pc || [lindex $r 1] != $msp || $msp < $st_msp_low || $msp > $st_msp_high ||
        ($msp & 3) != 0 || $psp < $st_user_low || $psp >= $st_user_high || ($psp & 3) != 0 ||
        ($xpsr & 511) != 11 || ($xpsr & 0x0700FC00) != 0x01000000 || [lindex $r 6] != $st_handler_control ||
        [lindex $r 7] != 0 || [lindex $r 8] != 0 || [lindex $r 9] != 0} {error "Not the protected basic SVC boundary: $r"}
    set faults [list [st_word 0xE000ED28] [st_word 0xE000ED2C] [st_word 0xE000ED30]]
    if {$faults ne {0 0 2}} {error "Fault or halt reason differs: $faults"}
    set window [st_read $st_window 32 8]
    set svc [st_read $st_svc 32 606]
    set packed [lindex $window 7]
    set reserved [expr {$st_has_observer ? 0x0000FF00 : 0xFFFFFF00}]
    set cost [expr {$packed >> 16}]
    if {[lindex $window 5] != 2 || [lindex $window 6] != 0 || ($packed & $reserved) != 0 ||
        ($st_has_observer && ($cost == 65535 || ($site eq {BEGIN} && $cost != 0) || ($site eq {RETURN} && $cost == 0)))} {error "Other timing owner or invalid phase: $window"}
    set owner [expr {$packed & 255}]
    set saved 0
    if {$site eq {BEGIN}} {
        if {$msp+$st_frame_bytes > $st_msp_high} {error {Saved EXC_RETURN outside MSP}}
        if {$st_has_observer && $msp+$st_frame_bytes != $st_msp_high} {error {Observer End frame differs}}
        set saved [st_word [expr {$msp+$st_saved_lr_offset}]]
        if {$saved != 0xFFFFFFFD || ($owner & 128) == 0 || $owner == 224 || ($owner & 31) < 1 ||
            ($owner & 31) > 29 || (($owner >> 5) & 3) > 2} {error "No completed ordinary SVC: owner=$owner saved_lr=$saved"}
        set index 0
        foreach word $svc {
            if {$word != 0} {error "Not the cold SVC bank: index=$index value=$word"}
            incr index
        }
    } elseif {$site ne {RETURN} || $owner != 0 || [lindex $r 4] != 0xFFFFFFFD ||
              ($st_has_observer && $msp != $st_msp_high)} {error "Return not released: owner=$owner registers=$r"}
    set priorities [list [lindex [st_read 0xE000ED1F 8 1] 0] [lindex [st_read 0xE000ED23 8 1] 0] \
        [lindex [st_read 0xE000ED22 8 1] 0] [lindex [st_read 0xE000E406 8 1] 0] [lindex [st_read 0xE000E426 8 1] 0]]
    if {$priorities ne {16 240 240 32 0}} {error "Reference IRQ priorities differ: $priorities"}
    set dhcsr [st_word 0xE000EDF0]
    set dwtctrl [st_word 0xE0001000]
    set demcr [st_word 0xE000EDFC]
    set freeze [st_word 0xE0042008]
    set start [clock milliseconds]
    set first [st_word 0xE0001004]
    after 20
    set second [st_word 0xE0001004]
    set gap [expr {([clock milliseconds]-$start)*1000000}]
    if {$first != $second || $gap < 1000000 || $gap > 1000000000 ||
        ($dwtctrl & 0x02000001) != 1 || ($demcr & 0x01000000) == 0 || $freeze != 0x1800 ||
        $r ne [st_clean_registers]} {error "Halted-counter or snapshot state unstable: cycles=$first/$second gap_ns=$gap dwt=$dwtctrl demcr=$demcr freeze=$freeze"}
    st_debug_check
    return [list registers $r cycles [list $first $second] counter_gap_ns $gap faults $faults window $window svc $svc \
        saved_lr [list $saved] dhcsr [list $dhcsr] dwtctrl [list $dwtctrl] demcr [list $demcr] \
        freeze [list $freeze] priorities $priorities]
}
proc st_emit {site snapshot} {
    set output {}
    foreach {name words} $snapshot {append output "SVC_TAIL_${site}_[string toupper $name]=[join $words { }]\n"}
    return $output
}
proc st_cleanup {} {
    global st_owner st_prefix st_original
    st_debug_check
    st_exact "$st_owner.epoch" $st_prefix
    if {[file exists "$st_owner.resume-started"]} {
        st_exact "$st_owner.cleaned" $st_prefix
        if {([st_word 0xE000EDF0] & 0x20A0000) != 0 || [st_word 0xE0042008] != 0 ||
            [st_word 0xE0042004] != 0 || [st_word 0xE0002000] != $st_original} {error {Completed CPU no longer running clean}}
        foreach word [st_read 0xE0002008 32 8] {if {$word != 0} {error {Completed comparator not clear}}}
        return already-restored-running
    }
    if {([st_word 0xE000EDF0] & 0x20000) == 0} {halt}
    if {([st_word 0xE000EDF0] & 0x20A0001) != 0x20001} {error {Cleanup halt unverified}}
    st_debug_check
    mww 0xE0002008 0
    mww 0xE000200C 0
    mww 0xE0002000 [expr {$st_original | 2}]
    mww 0xE0042008 0
    mww 0xE0042004 0
    st_debug_check
    if {[st_word 0xE0002008] != 0 || [st_word 0xE000200C] != 0 || [st_word 0xE0002000] != $st_original ||
        [st_word 0xE0042008] != 0 || [st_word 0xE0042004] != 0} {error {Debug restore readback failed}}
    st_exclusive "$st_owner.resume-started" $st_prefix
    resume
    if {([st_word 0xE000EDF0] & 0x20A0000) != 0} {error {CPU resume unverified}}
    st_exclusive "$st_owner.cleaned" $st_prefix
    return restored-resumed
}
'''


def transaction_script(plan, token, owner_path):
    return _common(plan, token, owner_path) + r'''
set st_owned 0
set st_output "SVC_TAIL_TOKEN=$st_token\n"
set st_failed [catch {
    set initial [st_word 0xE000EDF0]
    set st_original [st_word 0xE0002000]
    if {($initial & 0x20A0000) != 0 || ($st_original != 608 && $st_original != 609) ||
        [st_word 0xE0042004] != 0 || [st_word 0xE0042008] != 0 ||
        [st_word 0xE000ED28] != 0 || [st_word 0xE000ED2C] != 0} {error {Preexisting debug or fault}}
    foreach word [st_read 0xE0002008 32 8] {if {$word != 0} {error {Preexisting FPB comparator}}}
    foreach suffix {epoch resume-started cleaned} {if {[file exists "$st_owner.$suffix"]} {error {Preexisting journal}}}
    st_exclusive $st_owner "$st_prefix|$st_original"
    set st_owned 1
    st_debug_check
    reset halt
    set reset_regs [st_clean_registers]
    if {[lindex $reset_regs 0] != $st_reset_pc || [lindex $reset_regs 1] != $st_reset_sp ||
        [lindex $reset_regs 2] != $st_reset_sp || [st_word 0xE000ED28] != 0 || [st_word 0xE000ED2C] != 0} {error {Actual Reset vector differs}}
    st_debug_check
    set dfsr [st_word 0xE000ED30]
    if {($dfsr & ~11) != 0} {error {Unknown reset halt reason}}
    st_exclusive "$st_owner.epoch" $st_prefix
    mww 0xE0042004 0
    if {$dfsr != 0} {mww 0xE000ED30 $dfsr}
    if {[st_word 0xE000ED30] != 0} {error {Reset debug cause not cleared}}
    mww 0xE0042008 0x1800
    mww 0xE0002008 [lindex $st_comparators 0]
    mww 0xE000200C [lindex $st_comparators 1]
    mww 0xE0002000 [expr {$st_original | 3}]
    st_debug_check
    if {[st_word 0xE0042008] != 0x1800 || [st_word 0xE0042004] != 0 ||
        [st_word 0xE0002000] != ($st_original | 1) ||
        [st_word 0xE0002008] != [lindex $st_comparators 0] ||
        [st_word 0xE000200C] != [lindex $st_comparators 1]} {error {Owned setup readback failed}}
    resume
    wait_halt 1000
    append st_output [st_emit BEGIN [st_take BEGIN $st_begin_pc]]
    mww 0xE0002008 0
    if {[st_word 0xE0002008] != 0} {error {First breakpoint not removed}}
    mww 0xE000ED30 2
    if {[st_word 0xE000ED30] != 0} {error {First halt cause not cleared}}
    resume
    wait_halt 1000
    append st_output [st_emit RETURN [st_take RETURN $st_return_pc]]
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
    """Parent may invoke only after proving the original process has terminated."""
    return _common(plan, token, owner_path) + r'''
set st_output "SVC_TAIL_TOKEN=$st_token\n"
if {[catch {set cleaned [st_cleanup]} error]} {
    append st_output "SVC_TAIL_STATUS=failed\nSVC_TAIL_CLEANUP=unverified-or-not-owned\n"
    append st_output "SVC_TAIL_ERROR=[string map [list \n { } \r { }] $error]"
} else {append st_output "SVC_TAIL_STATUS=cleanup-only\nSVC_TAIL_CLEANUP=$cleaned"}
set st_output
'''


def parse(text, plan, token):
    checked_plan(plan)
    require(type(token) is str and re.fullmatch("[0-9a-f]{32}", token), "canonical token required")
    rows = [line for line in text.replace("\r\n", "\n").splitlines() if line.startswith("SVC_TAIL_")]
    keys = ["SVC_TAIL_TOKEN"] + ["SVC_TAIL_%s_%s" % (site, name.upper()) for site in ("BEGIN", "RETURN") for name in SIZES]
    keys += ["SVC_TAIL_STATUS", "SVC_TAIL_CLEANUP"]
    require(len(rows) == len(keys) and all(line.startswith(key + "=") for key, line in zip(keys, rows)),
            "missing duplicate unordered or unknown tail receipt")
    values = {key: line[len(key) + 1:] for key, line in zip(keys, rows)}
    require(values["SVC_TAIL_TOKEN"] == token and values["SVC_TAIL_STATUS"] == "ok"
            and values["SVC_TAIL_CLEANUP"] == "restored-resumed", "tail transaction or cleanup incomplete")
    snapshots = []
    for site in ("BEGIN", "RETURN"):
        snapshot = {}
        for name, count in SIZES.items():
            raw = values["SVC_TAIL_%s_%s" % (site, name.upper())]
            require(re.fullmatch(r"(?:0|[1-9][0-9]*)(?: (?:0|[1-9][0-9]*))*", raw), "noncanonical native words")
            words = [int(word) for word in raw.split(" ")]
            require(len(words) == count, "wrong tail receipt word count")
            for word in words:
                uint(word)
            snapshot[name] = (dict(zip(NAMES, words)) if name == "registers"
                              else words[0] if count == 1 else words)
        snapshots.append(snapshot)
    result = tail.validate(plan, *snapshots)
    return dict(result, debugger_transaction_complete=True, snapshots=snapshots,
                reset_vector_sp=RESET_SP, runtime_msp_high=tail.MSP_HIGH,
                halted_wall_clock_metrics_tainted=True)


def cleanup_receipt(text, token, *, external=False):
    """Only a completed owned process can make this receipt usable for restoration."""
    require(type(token) is str and re.fullmatch("[0-9a-f]{32}", token), "canonical token required")
    rows = [line for line in text.replace("\r\n", "\n").splitlines() if line.startswith("SVC_TAIL_")]
    parsed = {}
    allowed = {"SVC_TAIL_TOKEN", "SVC_TAIL_STATUS", "SVC_TAIL_CLEANUP", "SVC_TAIL_ERROR"}
    if not external:
        allowed.update("SVC_TAIL_%s_%s" % (site, name.upper())
                       for site in ("BEGIN", "RETURN") for name in SIZES)
    for line in rows:
        key, sep, value = line.partition("=")
        require(sep and key in allowed and key not in parsed, "unknown duplicate or malformed cleanup receipt")
        parsed[key] = value
    require(parsed.get("SVC_TAIL_TOKEN") == token, "foreign cleanup token")
    allowed_status = ("cleanup-only",) if external else ("ok", "failed")
    require(parsed.get("SVC_TAIL_STATUS") in allowed_status, "missing transaction outcome")
    allowed_cleanup = ("restored-resumed", "already-restored-running") if external else ("restored-resumed",)
    require(parsed.get("SVC_TAIL_CLEANUP") in allowed_cleanup, "owned debug cleanup not verified")
    return dict(token=token, measurement_status=parsed["SVC_TAIL_STATUS"],
                cleanup=parsed["SVC_TAIL_CLEANUP"], measurement_failure_preserved=parsed["SVC_TAIL_STATUS"] != "ok")
