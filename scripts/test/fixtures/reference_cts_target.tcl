# Synthetic registers for an isolated OpenOCD Jim interpreter: no init/interface.
proc read_memory {address width count} {
    global sim_mem sim_channels sim_comparators
    set address [expr {$address+0}]
    if {$width != 32} {error {Synthetic target accepts 32-bit reads only}}
    if {$address == 0xE0002008 && $count == 6} {
        if {![info exists sim_comparators]} {set sim_comparators {0 0 0 0 0 0}}
        return $sim_comparators
    }
    if {[info exists sim_channels($address)] && $count == 11} {return $sim_channels($address)}
    if {$count != 1 || ![info exists sim_mem($address)]} {error {Unapproved synthetic read}}
    return [list [format "0x%08X" $sim_mem($address)]]
}
proc mww {address value} {
    global sim_mem sim_owner sim_writes sim_failure sim_failed sim_comparators
    set address [expr {$address+0}]
    if {![file exists $sim_owner]} {error {Durable owner must precede writes}}
    cts_file_owned
    incr sim_writes
    if {$sim_failure == $sim_writes && !$sim_failed} {
        set sim_failed 1
        error {Synthetic write failure}
    }
    if {$address == 0xE0042008 && ($value == 0 || $value == 0x1800)} {
        set sim_mem($address) $value
    } elseif {$address == 0xE0002000 && ($value == 2 || $value == 3)} {
        set sim_mem($address) [expr {($sim_mem($address) & ~1) | ($value & 1)}]
    } elseif {$address == 0xE0002008 && ($value == 0 || $value == 0x880140ED)} {
        set sim_comparators [list $value 0 0 0 0 0]
    } elseif {$address == 0x40004400 && $value == 0x160} {
        set sim_mem($address) [expr {($sim_mem($address) & ~0x360) | ($sim_mem($address) & $value & 0x360)}]
    } elseif {$address == 0x40020000 || $address == 0x4002000C ||
              $address == 0x40020020 || $address == 0x40004414} {
        set sim_mem($address) $value
    } else {error {Unapproved synthetic write}}
}
proc halt {} {
    global sim_mem
    if {$sim_mem(3758366728) != 0x1800} {error {Synthetic halt without freeze}}
    set sim_mem(3758157296) [expr {$sim_mem(3758157296) | 0x20000}]
}
proc wait_halt {limit} {
    global sim_mem sim_comparators
    if {$limit != 1000} {error {Synthetic halt wait differs}}
    if {($sim_mem(3758157296) & 0x20000) == 0} {
        if {[lindex $sim_comparators 0] != 0x880140ED} {error {Synthetic breakpoint not installed}}
        set sim_mem(3758157296) [expr {$sim_mem(3758157296) | 0x20000}]
    }
}
proc resume {} {
    global sim_mem
    if {$sim_mem(3758366728) != 0} {error {Synthetic resume before unfreeze}}
    set sim_mem(3758157296) [expr {$sim_mem(3758157296) & ~0x20000}]
}
proc get_reg {force names} {
    if {$force eq "-force" && $names eq "pc"} {return {pc 0x080140EE}}
    if {$force ne "-force" || $names ne {xPSR primask basepri faultmask}} {error {Synthetic register set differs}}
    return {xPSR 0x01000000 primask 0 basepri 0 faultmask 0}
}
