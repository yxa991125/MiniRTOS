"""Single owned Idle-boundary MSP capture for the exact ordinary Debug image."""
import io
from pathlib import Path
import re

from capstone import Cs, CS_ARCH_ARM, CS_MODE_THUMB, CS_MODE_MCLASS
from capstone.arm import ARM_OP_IMM
from elftools.elf.elffile import ELFFile

import reference_resources as resource
from timing_calibration import require
from timing_calibration_image import sha

ROOT = Path(__file__).resolve().parents[2]
IMAGE = "033EAEDDF78CF0F3C78C6DF137E6C45EB022CC506D11FE338B8A02A3F46AF880"
PC = 0x0803B1B2
FIXED = dict(kind="debug-idle-resource-v1", elf_sha256=IMAGE, pc=PC,
             comparator=(PC & 0x1FFFFFFC) | 0x80000001,
             idle_low=0x20005B58, idle_high=0x20005D58,
             msp_low=0x2001E000, msp_high=0x20020000, borrow=0x200037FC)


def geometry(data):
    require(sha(data) == IMAGE, "exact bound ordinary Debug required")
    layout = resource.geometry(data)
    require(layout["psp_ranges"][0] == [FIXED["idle_low"], 512]
            and layout["fields"]["borrow"] == (0, 4) and layout["state"] == FIXED["borrow"],
            "native Idle stack or MSP borrow layout differs")
    elf = ELFFile(io.BytesIO(data))
    symbols = list(elf.get_section_by_name(".symtab").iter_symbols())
    decoder = Cs(CS_ARCH_ARM, CS_MODE_THUMB | CS_MODE_MCLASS)
    decoder.detail = True

    def function(test, address, expected):
        rows = [s for s in symbols if s["st_info"]["type"] == "STT_FUNC" and test(s.name)]
        require(len(rows) == 1 and rows[0]["st_value"] & ~1 == address
                and rows[0]["st_size"] == len(expected), "fixed native Idle/WFI symbol differs")
        section = elf.get_section(rows[0]["st_shndx"])
        require(section["sh_flags"] & 7 == 6, "executable native function required")
        offset = address - section["sh_addr"]
        body = section.data()[offset:offset + len(expected)]
        require(body == expected, "actual Idle/WFI instructions differ")
        instructions = list(decoder.disasm(body, address))
        require(sum(i.size for i in instructions) == len(body), "incomplete native decode")
        return instructions

    idle = function(lambda n: "9scheduler9idle_task" in n, 0x0803B1A4,
                    bytes.fromhex("80b56f4682b00190ffe700f029fa02f00ffbfae7"))
    wrapper = function(lambda n: "8cortex_m3asm3wfi" in n, 0x0803D7D4,
                       bytes.fromhex("80b56f4608f04efb80bd"))
    function(lambda n: n == "__wfi", 0x08045E78, bytes.fromhex("30bf7047"))
    calls = lambda code, target: [i.address for i in code if i.mnemonic == "bl" and len(i.operands) == 1
                                  and i.operands[0].type == ARM_OP_IMM and i.operands[0].imm == target]
    require(calls(idle, 0x0803D7D4) == [PC] and calls(wrapper, 0x08045E78) == [0x0803D7D8],
            "unique Idle-to-WFI call chain differs")
    return dict(FIXED)


def checked(plan):
    require(type(plan) is dict and plan == FIXED, "fixed native resource boundary required")
    return plan


def _common(plan, token, owner):
    checked(plan)
    require(type(token) is str and re.fullmatch("[0-9a-f]{32}", token), "canonical ownership token required")
    owner = Path(owner).resolve()
    require(owner.is_relative_to(ROOT / "runs") and owner.name == "resource-idle.owned"
            and not any(c in owner.as_posix() for c in "{}\\\r\n\0"), "private resource journal required")
    lines = ["set ri_owner {%s}" % owner.as_posix(), "set ri_prefix {resource-idle-v1|%s|%s}" % (token, IMAGE)]
    lines.extend("set ri_%s %d" % (key, plan[key]) for key in
                 ("pc", "comparator", "idle_low", "idle_high", "msp_low", "msp_high", "borrow"))
    return "\n".join(lines) + r'''
proc ri_read {address count} {
    set words [read_memory $address 32 $count]
    if {[llength $words] != $count} {error {Incomplete boundary read}}
    foreach word $words {
        if {![regexp {^(0|[1-9][0-9]*|0x[0-9a-fA-F]{1,8})$} $word] || $word < 0 || $word > 0xFFFFFFFF} {
            error {Invalid boundary word}
        }
    }
    return $words
}
proc ri_word {address} {return [lindex [ri_read $address 1] 0]}
proc ri_exclusive {path value} {
    set file [open $path {WRONLY CREAT EXCL}]
    puts $file $value
    close $file
}
proc ri_exact {path value} {
    set file [open $path r]
    set actual [read $file]
    close $file
    if {$actual ne "$value\n"} {error {Foreign resource journal}}
}
proc ri_owner_check {} {
    global ri_owner ri_prefix ri_original
    set file [open $ri_owner r]
    set value [read $file]
    close $file
    if {$value eq "$ri_prefix|608\n"} {set ri_original 608} elseif {$value eq "$ri_prefix|609\n"} {
        set ri_original 609
    } else {error {Foreign resource owner}}
    foreach suffix {armed resume-started cleaned} {
        if {[file exists "$ri_owner.$suffix"]} {ri_exact "$ri_owner.$suffix" $ri_prefix}
    }
    if {[file exists "$ri_owner.cleaned"] && ![file exists "$ri_owner.resume-started"]} {
        error {Unowned resource completion}
    }
}
proc ri_debug_check {} {
    global ri_owner ri_original ri_comparator
    ri_owner_check
    set fpb [ri_word 0xE0002000]
    if {$fpb != $ri_original && $fpb != ($ri_original | 1)} {error {Foreign resource FPB}}
    set i 0
    foreach value [ri_read 0xE0002008 6] {
        if {$value != 0 && ($i != 0 || $value != $ri_comparator || ![file exists "$ri_owner.armed"])} {
            error {Foreign resource comparator}
        }
        incr i
    }
    if {[ri_word 0xE0042008] != 0 && [ri_word 0xE0042008] != 0x1800} {error {Foreign resource freeze}}
    if {[ri_word 0xE0042004] != 0 || [ri_word 0xE000ED28] != 0 || [ri_word 0xE000ED2C] != 0} {
        error {Foreign resource debug or fault state}
    }
    if {([ri_word 0xE000EDF0] & 0x2080000) != 0} {error {Resource core reset or lockup}}
    if {([ri_word 0xE0001000] >> 28) != 4} {error {Unexpected resource DWT}}
    for {set i 0} {$i < 4} {incr i} {
        if {([ri_word [expr {0xE0001028+16*$i}]] & 15) != 0} {error {Foreign resource DWT comparator}}
    }
}
proc ri_remove {} {
    global ri_original
    ri_debug_check
    mww 0xE0002008 0
    mww 0xE0002000 [expr {($ri_original & 1) | 2}]
    if {[ri_word 0xE0002008] != 0 || [ri_word 0xE0002000] != $ri_original} {error {Resource FPB restore failed}}
}
proc ri_cleanup {} {
    global ri_owner ri_prefix ri_original
    ri_debug_check
    if {[file exists "$ri_owner.resume-started"]} {
        if {[ri_word 0xE0002008] != 0 || [ri_word 0xE0002000] != $ri_original ||
            [ri_word 0xE0042008] != 0 || ([ri_word 0xE000EDF0] & 0x20000) != 0} {
            error {Foreign state after resource resume intent}
        }
    } else {
        ri_remove
        mww 0xE0042008 0
        if {[ri_word 0xE0042008] != 0} {error {Resource freeze restore failed}}
        ri_exclusive "$ri_owner.resume-started" $ri_prefix
        if {([ri_word 0xE000EDF0] & 0x20000) != 0} {resume}
        if {([ri_word 0xE000EDF0] & 0x20000) != 0} {error {Resource core still halted}}
    }
    if {[file exists "$ri_owner.cleaned"]} {ri_exact "$ri_owner.cleaned" $ri_prefix} else {
        ri_exclusive "$ri_owner.cleaned" $ri_prefix
    }
    echo RESOURCE_IDLE_CLEANED
}
'''


def script(plan, layout, base, token, owner):
    checked(plan)
    require(layout["psp_ranges"][0] == [plan["idle_low"], 512] and layout["state"] == plan["borrow"],
            "capture and resource layouts differ")
    spans = " ".join("{%s 0x%08X %d}" % row for row in resource.ranges(layout))
    return base + "\n" + _common(plan, token, owner) + "\nset ri_ranges {" + spans + "}\n" + r'''
set ri_owned 0
set prior [ri_word 0xE0042008]
echo [format {RESOURCE_FREEZE_ORIGINAL=%08X} $prior]
set ri_result [catch {
    if {$prior != 0 || ([ri_word 0xE000EDF0] & 0x20A0000) != 0} {error {Resource target not unowned and running}}
    set ri_original [expr {[ri_word 0xE0002000] + 0}]
    if {$ri_original != 608 && $ri_original != 609} {error {Unsupported resource FPB geometry}}
    foreach word [ri_read 0xE0002008 6] {if {$word != 0} {error {Occupied resource comparator}}}
    ri_exclusive $ri_owner "$ri_prefix|$ri_original"
    set ri_owned 1
    ri_debug_check
    mww 0xE0042008 0x1800
    ri_exclusive "$ri_owner.armed" $ri_prefix
    mww 0xE0002008 $ri_comparator
    mww 0xE0002000 3
    ri_debug_check
    if {[ri_word 0xE0002008] != $ri_comparator || ([ri_word 0xE0002000] & 1) != 1} {
        error {Resource breakpoint install failed}
    }
    wait_halt 1000
    set regs [get_reg -force {pc msp psp control xPSR primask basepri faultmask}]
    if {[llength $regs] != 16} {error {Incomplete resource boundary registers}}
    foreach name {pc msp psp control xPSR primask basepri faultmask} {
        if {![dict exists $regs $name] || ![regexp {^(0|[1-9][0-9]*|0x[0-9a-fA-F]{1,8})$} [dict get $regs $name]]} {
            error {Invalid resource boundary register}
        }
    }
    if {[dict get $regs pc] != $ri_pc || ([dict get $regs xPSR] & 0x10001FF) != 0x1000000 ||
        [dict get $regs control] != 2 || [dict get $regs primask] != 0 ||
        [dict get $regs basepri] != 0 || [dict get $regs faultmask] != 0 ||
        [dict get $regs msp] < $ri_msp_low || [dict get $regs msp] > $ri_msp_high ||
        ([dict get $regs msp] & 3) != 0 || [dict get $regs psp] < $ri_idle_low ||
        [dict get $regs psp] > $ri_idle_high || ([dict get $regs psp] & 3) != 0} {
        error {Resource trusted Idle boundary differs}
    }
    if {[ri_word $ri_borrow] != 0} {error {Resource Idle cache still borrowed; no retry}}
    echo "RESOURCE_IDLE_REGISTERS=$regs"
    echo [format {RESOURCE_IDLE_SITE=%08X} $ri_pc]
    ri_remove
    echo "RESOURCE_REGISTERS=[get_reg -force {pc msp psp control xPSR}]"
    for {set pass 1} {$pass <= 2} {incr pass} {
        foreach span $ri_ranges {
            set label [lindex $span 0]
            set start [lindex $span 1]
            set end [expr {$start + [lindex $span 2]}]
            for {set address $start} {$address < $end} {incr address 256} {
                set count [expr {($end-$address)/4}]
                if {$count > 64} {set count 64}
                set words [ri_read $address $count]
                echo [format {RESOURCE_%s_%d_%08X=%s} $label $pass $address $words]
            }
        }
    }
    echo RESOURCE_WORD_READ_COMPLETE
} ri_failure]
if {$ri_owned} {
    ri_cleanup
    echo RESOURCE_FREEZE_RESTORED=00000000
    echo RESOURCE_RESTORED_AND_RESUMED
}
if {$ri_result} {error $ri_failure}
shutdown
'''


def cleanup(plan, base, token, owner):
    return base + "\n" + _common(plan, token, owner) + "\nri_cleanup\necho RESOURCE_IDLE_FAILURE_CLEANED\nshutdown\n"


def validate_text(text, plan, observed):
    checked(plan)
    require(text.count("RESOURCE_IDLE_CLEANED") == 1
            and text.splitlines().count("RESOURCE_IDLE_SITE=%08X" % plan["pc"]) == 1,
            "unique resource Idle completion required")
    rows = re.findall(r"(?m)^RESOURCE_IDLE_REGISTERS=([^\r\n]+)", text)
    require(len(rows) == 1, "one resource boundary snapshot required")
    tokens = rows[0].split()
    names = {"pc", "msp", "psp", "control", "xPSR", "primask", "basepri", "faultmask"}
    require(len(tokens) == 16 and set(tokens[::2]) == names, "complete resource boundary registers required")
    values = {key: resource.number(value) for key, value in zip(tokens[::2], tokens[1::2])}
    require(values["pc"] == plan["pc"] and values["control"] == 2 and values["xPSR"] & 0x10001FF == 0x1000000
            and values["primask"] == values["basepri"] == values["faultmask"] == 0,
            "trusted unmasked resource Idle context required")
    require(plan["idle_low"] <= values["psp"] <= plan["idle_high"] and values["psp"] % 4 == 0
            and plan["msp_low"] <= values["msp"] <= plan["msp_high"] and values["msp"] % 4 == 0,
            "registered Idle and MSP ranges required")
    require(all(values[key] == value for key, value in observed["registers"].items()), "resource register snapshots differ")
    return dict(kind=plan["kind"], pc=values["pc"], one_shot=True, wait_ms=1000,
                fpb_restored=True, debug_freeze_restored=True, capture_retried=False)
