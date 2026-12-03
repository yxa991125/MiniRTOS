function Get-MpuQemuClock {
    [CmdletBinding()]
    param([ValidateSet('host','instruction')][string]$Mode='host')
    $instruction=$Mode -eq 'instruction'
    $arguments=[string[]]@()
    if($instruction){$arguments=@('-icount','shift=0,align=off,sleep=off')}
    [pscustomobject][ordered]@{
        version=1
        mode=$Mode.ToLowerInvariant()
        arguments=$arguments
        instruction_ns=$(if($instruction){1}else{$null})
        timing_scope=$(if($instruction){'instruction-counted-functional-model'}else{'host-paced-virtual-clock'})
        target_cycle_accurate=$false
        replaces_host_results=$false
        hardware_performance_accepted=$false
    }
}
