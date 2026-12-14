"""Shared watchdog and reset checks for F411 fixtures."""
from hil_observation import require, uint


def watchdog(optcr):
    require(uint(optcr) & (1 << 5), "hardware IWDG option enabled; no option-byte changes permitted")


def reset_config(probe, prefix, sp, pc):
    require(type(probe) is str and prefix.endswith("init\n"), "reviewed observer prefix required")
    require(uint(sp) % 8 == 0 and 0x20000000 < sp <= 0x20020000
            and uint(pc) & 1 and 0x08000000 < pc < 0x08080000, "invalid fixture reset vectors")
    return prefix + f"""
reset halt
wait_halt 1000
set registers [stm32f4x.cpu get_reg -force {{pc sp}}]
set pc [dict get $registers pc]
set sp [dict get $registers sp]
if {{($pc & 0xfffffffe) != {pc & ~1} || $sp != {sp}}} {{ error {{Not halted at the reset vector}} }}
set debug [lindex [read_memory 0xE0042004 32 1] 0]
set freeze [lindex [read_memory 0xE0042008 32 1] 0]
if {{($debug & 0xfffffff8) != 0 || $freeze != 0}} {{ error {{Unexpected reset debug configuration}} }}
echo [format {{FIXTURE_RESET_DEBUG_BEFORE=%08X}} $debug]
mww 0xE0042004 0
set restored [lindex [read_memory 0xE0042004 32 1] 0]
if {{$restored != 0}} {{ error {{Reset debug restore failed}} }}
echo [format {{FIXTURE_RESET_PC_SP=%08X,%08X}} $pc $sp]
echo {{FIXTURE_RESET_DEBUG_RESTORED=00000000}}
resume
echo {{FIXTURE_RESET_VECTOR_DEBUG_CHECKED_AND_RESUMED}}
shutdown
"""
