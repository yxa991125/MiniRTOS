# Synthetic API only. Used with Tcl and isolated OpenOCD Jim/noinit, no interface.
proc read_memory {address width count} {
    global sim_mem sim_comparators sim_mpu sim_reads sim_torn
    set address [expr {$address+0}]
    if {$address == 0xE0002008 && $width == 32 && $count == 6} {return $sim_comparators}
    if {$address >= 0xE0002008 && $address <= 0xE000201C && ($address - 0xE0002008) % 4 == 0 && $width == 32 && $count == 1} {return [list [lindex $sim_comparators [expr {($address - 0xE0002008) / 4}]]]}
    if {$address == 0xE000ED9C && $width == 32 && $count == 2} {
        set at [expr {2*$sim_mem(3758157208)}]
        return [lrange $sim_mpu $at [expr {$at+1}]]
    }
    set result {}
    for {set index 0} {$index < $count} {incr index} {
        set at [expr {$address+$index*($width/8)}]
        if {![info exists sim_mem($at)] || ($width != 32 && !($width == 8 && $at == 0x20006E31))} {error {Unapproved synthetic read}}
        lappend result [format "0x%08X" $sim_mem($at)]
    }
    if {![info exists sim_reads($address)]} {set sim_reads($address) 0}
    incr sim_reads($address)
    if {$sim_torn && $address == 0x20003818 && $sim_reads($address) == 2} {
        lset result 1 [expr {[lindex $result 1]+1}]
    }
    return $result
}
proc mww {address value} {
    global sim_mem sim_owner sim_writes sim_failure sim_failed sim_after sim_comparators
    global sim_request sim_edits sim_block_cleanup
    set address [expr {$address+0}]
    set value [expr {$value+0}]
    wd_file_owned
    incr sim_writes
    set fail [expr {$sim_failure == $sim_writes && !$sim_failed}]
    if {$sim_failed && $sim_block_cleanup} {error {Synthetic cleanup link unavailable}}
    if {$fail && !$sim_after} {set sim_failed 1;error {Synthetic write failure before side effect}}
    if {$address == 0xE0042008 && ($value == 0 || $value == 0x1800)} {
        set sim_mem($address) $value
    } elseif {$address == 0xE0002000 && ($value == 2 || $value == 3)} {
        set sim_mem($address) [expr {($sim_mem($address) & ~1) | ($value & 1)}]
    } elseif {$address == 0xE0002008 && ($value == 0 || $value == $::wd_comparator)} {
        set sim_comparators [list $value 0 0 0 0 0]
    } elseif {$address == 0xE000ED98 && $value >= 0 && $value < 8} {
        if {($sim_mem(3758157296) & 0x20000) == 0} {error {Selector write while running}}
        wd_registers
        set sim_mem($address) $value
    } elseif {$address == $sim_request && ($value == $::wd_original || $value == 10000)} {
        if {($sim_mem(3758157296) & 0x20000) == 0} {error {Request write while running}}
        wd_registers
        if {![file exists "$sim_owner.edit"]} {error {Durable edit journal must precede RAM write}}
        set sim_mem($address) $value
        lappend sim_edits [list $address $value]
    } else {error {Unapproved synthetic write}}
    if {$fail && $sim_after} {set sim_failed 1;error {Synthetic write failure after side effect}}
}
proc wait_halt {limit} {
    global sim_mem sim_timeout sim_comparators
    if {$limit != 1000 || $sim_timeout || [lindex $sim_comparators 0] != $::wd_comparator} {error {Synthetic breakpoint timeout}}
    set sim_mem(3758157296) [expr {$sim_mem(3758157296) | 0x20000}]
    set sim_mem(3758157104) 2
}
proc get_reg {force names} {
    global sim_regs
    if {$force ne "-force" || $names ne $::wd_native_names} {error {Unexpected register request}}
    set result {}
    foreach name $names {lappend result $name $sim_regs($name)}
    return $result
}
proc resume {} {
    global sim_mem sim_comparators sim_initial_fpb sim_resume_error
    if {$sim_mem(3758366728) != 0 || $sim_mem(3758104576) != $sim_initial_fpb ||
        $sim_comparators ne {0 0 0 0 0 0}} {error {Debug state must be restored before resume}}
    set sim_mem(3758157296) [expr {$sim_mem(3758157296) & ~0x20000}]
    if {$sim_resume_error} {error {Synthetic link loss after actual resume}}
}
