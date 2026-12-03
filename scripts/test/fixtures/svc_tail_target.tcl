# Host-only target command stubs. Never sources an interface or target configuration.
proc sim_fail {when} {
    global sim_write_count sim_failure sim_failed sim_after
    if {!$sim_failed && $sim_write_count == $sim_failure && $when == $sim_after} {
        set sim_failed 1
        error {Injected host fixture write failure}
    }
}
proc mww {address value} {
    global sim_mem sim_write_count sim_writes
    set address [expr {$address+0}]
    if {$address ni {3758104584 3758104588 3758104576 3758366728 3758366724 3758157104}} {error {Write outside fixed debug MMIO}}
    incr sim_write_count
    sim_fail 0
    lappend sim_writes [list $address $value]
    if {$address == 0xE0002000} {
        if {($value & 2) == 0} {error {FPB key missing}}
        set sim_mem($address) [expr {608 | ($value & 1)}]
    } elseif {$address == 0xE000ED30} {
        if {$value ni {2 10}} {error {Unexpected W1C bits}}
        set sim_mem($address) [expr {$sim_mem($address) & ~$value}]
    } else {set sim_mem($address) $value}
    sim_fail 1
}
proc read_memory {address width count} {
    global sim_mem sim_phase sim_snap sim_reads sim_malformed
    set result {}
    if {$count < 1 || $count > 64 || $width ni {8 32}} {error {Unbounded native read}}
    lappend sim_reads [list $address $width $count]
    for {set index 0} {$index < $count} {incr index} {
        set at [expr {$address+$index*($width/8)}]
        set key "$sim_phase,$at"
        if {[info exists sim_snap($key)]} {set word $sim_snap($key)} elseif {[info exists sim_mem($at)]} {
            set word $sim_mem($at)
        } else {error "Undefined fixed read $at"}
        lappend result $word
    }
    if {$sim_malformed && $address == 0xE0001004} {return {0x0 wrong}}
    return $result
}
proc get_reg {force names} {
    global sim_phase sim_regs sim_reset_pc sim_reset_sp sim_bad_pc
    set result {}
    foreach name $names {
        if {$sim_phase < 2} {
            if {$name eq {pc}} {set word $sim_reset_pc} elseif {$name in {sp msp}} {
                set word $sim_reset_sp
            } else {set word 0}
        } else {set word $sim_regs($sim_phase,$name)}
        if {$sim_phase == 2 && $name eq {pc} && $sim_bad_pc} {incr word 2}
        lappend result $name $word
    }
    return $result
}
proc reset {kind} {
    global sim_mem sim_phase sim_resets
    if {$kind ne {halt}} {error {Unexpected reset}}
    incr sim_resets
    set sim_phase 1
    set sim_mem(3758157296) 0x20001
    set sim_mem(3758157104) 10
    set sim_mem(3758366724) 7
}
proc resume {} {
    global sim_mem sim_phase sim_resumes sim_resume_error
    incr sim_resumes
    set sim_mem(3758157296) 1
    if {$sim_phase < 4} {incr sim_phase}
    if {$sim_resume_error && $sim_phase == 4} {error {Resume acknowledgement lost}}
}
proc wait_halt {timeout} {
    global sim_mem sim_waits sim_timeout
    if {$timeout != 1000} {error {Changed halt bound}}
    incr sim_waits
    if {$sim_timeout == $sim_waits} {error {Synthetic breakpoint timeout}}
    set sim_mem(3758157296) 0x20001
    set sim_mem(3758157104) 2
}
proc halt {} {
    global sim_mem sim_halts
    incr sim_halts
    set sim_mem(3758157296) 0x20001
}
