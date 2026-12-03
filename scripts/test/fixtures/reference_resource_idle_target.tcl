# Memory-only target for OpenOCD noinit. No adapter or real target is configured.
set fixture_waits 0
set fixture_resumes 0
set fixture_writes 0
set fixture_read_failed 0
foreach {address value} {
    0xE0042008 0 0xE0042004 0 0xE000ED28 0 0xE000ED2C 0
    0xE000EDF0 0x10001 0xE0002000 608 0xE0001000 0x40000000
    0xE0002008 0 0xE000200C 0 0xE0002010 0 0xE0002014 0 0xE0002018 0 0xE000201C 0
    0xE0001028 0 0xE0001038 0 0xE0001048 0 0xE0001058 0
} {set fixture_mem([expr {$address+0}]) $value}
if {$fixture_case eq "enabled" || $fixture_case eq "hex-enabled"} {set fixture_mem(3758104576) 609}
if {$fixture_case eq "foreign-fpb"} {set fixture_mem(3758104576) 0x10000261}
if {$fixture_case eq "foreign-slot"} {set fixture_mem(3758104596) 0x48001001}
if {$fixture_case eq "foreign-dwt"} {set fixture_mem(3758100520) 5}
if {$fixture_case eq "prehalted"} {set fixture_mem(3758157296) 0x30001}
if {[string match "cleanup-*" $fixture_case]} {
    set fixture_mem(3758104576) 609
    set fixture_mem(3758104584) $fixture_comparator
    set fixture_mem(3758366728) 0x1800
    if {$fixture_case ne "cleanup-running"} {set fixture_mem(3758157296) 0x30001}
}
if {$fixture_case eq "after-resume" || $fixture_case eq "already-cleaned"} {
    set fixture_mem(3758157296) [expr {$fixture_case eq "after-resume" ? 0x30001 : 0x10001}]
}
proc read_memory {address width count} {
    global fixture_mem fixture_case fixture_msp fixture_read_failed
    if {$width != 32 || $count < 1 || $count > 64} {error {Fixture read contract}}
    set address [expr {$address+0}]
    set result {}
    for {set i 0} {$i < $count} {incr i} {
        set at [expr {$address+4*$i}]
        if {$at >= $fixture_msp && $at < $fixture_msp+8192} {
            if {$fixture_case eq "read-failure" && !$fixture_read_failed} {
                set fixture_read_failed 1
                error {Synthetic resource transport failure}
            }
            lappend result [expr {$at < $fixture_msp+1600 ? 0xA55AB007 : 0}]
        } elseif {[info exists fixture_mem($at)]} {
            lappend result $fixture_mem($at)
        } else {error "Unexpected fixture read $at"}
    }
    if {[string match "hex*" $fixture_case]} {
        set encoded {}
        foreach word $result {lappend encoded [format {0x%X} $word]}
        return $encoded
    }
    return $result
}
proc mww {address value} {
    global fixture_mem fixture_case fixture_writes
    set address [expr {$address+0}]
    set value [expr {$value+0}]
    if {$address ni {3758104576 3758104584 3758366728}} {error {Unexpected fixture write}}
    incr fixture_writes
    echo "FIXTURE_WRITE=$address,$value"
    if {$address == 3758104576} {
        if {($value & 2) == 0} {error {Missing FPB key}}
        if {$fixture_case eq "restore-failure" && $value == 2} {error {Synthetic restore failure}}
        set fixture_mem($address) [expr {608 | ($value & 1)}]
    } else {set fixture_mem($address) $value}
}
proc wait_halt {milliseconds} {
    global fixture_waits fixture_case fixture_mem
    if {$milliseconds != 1000} {error {Changed resource capture deadline}}
    incr fixture_waits
    if {$fixture_waits != 1} {error {Repeated resource capture}}
    if {$fixture_case eq "timeout"} {error {Synthetic Idle timeout}}
    set fixture_mem(3758157296) 0x30001
}
proc get_reg {force names} {
    global fixture_case fixture_pc fixture_idle_high
    array set regs [list pc $fixture_pc msp 0x20020000 psp [expr {$fixture_idle_high-16}] control 2 xPSR 0x01000000 primask 0 basepri 0 faultmask 0]
    if {$fixture_case eq "wrong-pc"} {incr regs(pc) 2}
    if {$fixture_case eq "handler"} {set regs(xPSR) 0x0100000F;set regs(control) 0}
    if {$fixture_case eq "unprivileged"} {set regs(control) 3}
    if {$fixture_case eq "masked"} {set regs(primask) 1}
    if {$fixture_case eq "wrong-stack"} {set regs(psp) 0x20019F00}
    set result {}
    foreach name $names {lappend result $name $regs($name)}
    return $result
}
proc resume {} {
    global fixture_mem fixture_resumes
    if {$fixture_mem(3758104584) != 0 || $fixture_mem(3758104576) ni {608 609} || $fixture_mem(3758366728) != 0} {
        error {Fixture resume before resource cleanup}
    }
    incr fixture_resumes
    set fixture_mem(3758157296) 0x10001
}
