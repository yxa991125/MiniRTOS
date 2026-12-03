function Test-OutputPressureOutput([string]$Output){
    $start='(?m)^OUTPUT_PRESSURE_START epochs=512 record_bytes=512 reliable=16 attempts=12 accepted=8 dropped=4 depth=8 uart_capacity=1024 drain_budget=64 hold=25 cycles=160000 observer_ms=8 tx_stack=2048 production_worker=true watchdog=false\s*$'
    foreach($marker in @('OUTPUT_PRESSURE_START','OUTPUT_PRESSURE_SUMMARY')){
        if([regex]::Matches($Output,"(?m)^$marker\b").Count -ne 1){return $false}
    }
    if([regex]::Matches($Output,$start).Count -ne 1 -or $Output -match '(?m)^TX_WORKER_RESULT\b|^FAIL\b|^MPU_FAULT\b'){return $false}
    $rows=[regex]::Matches($Output,'(?m)^OUTPUT_PRESSURE_EPOCH index=(\d+) reliable=16 accepted=8 dropped=4 commits=24 wire_records=24 wire_bytes=12288 max_run=8 full_bursts=2 high_reliable=8 high_log=8 first_space=(\d+) drain=(\d+) retries=(\d+) failed_writes=(\d+) health_reads=(\d+) monitor_cycles=(\d+) started=(\d+) granted=(\d+) timed_out=(\d+) pending=1 copies_zero=true valid=true\s*$')
    if($rows.Count -ne 512 -or [regex]::Matches($Output,'(?m)^OUTPUT_PRESSURE_EPOCH\b').Count -ne 512){return $false}
    $sums=@(0L,0L,0L,0L);$previous=@(0L,0L,0L);$lastDrain=0L
    for($i=0;$i -lt 512;$i++){
        $g=$rows[$i].Groups;$space=[long]$g[2].Value;$drain=[long]$g[3].Value
        $waits=@([long]$g[8].Value,[long]$g[9].Value,[long]$g[10].Value)
        if([int]$g[1].Value -ne $i -or $space -lt $lastDrain -or $drain-$space -ne 25 -or $drain -ge 2147483648 -or
            $waits[0] -ne $waits[1]+$waits[2]+1){return $false}
        for($j=0;$j -lt 3;$j++){if($waits[$j] -le $previous[$j]){return $false};$previous[$j]=$waits[$j]}
        for($j=0;$j -lt 4;$j++){$n=[long]$g[4+$j].Value;if($n -le 0){return $false};$sums[$j]+=$n}
        $lastDrain=$drain
    }
    $summary=[regex]::Matches($Output,'(?m)^OUTPUT_PRESSURE_SUMMARY epochs=512 reliable=8192 attempts=6144 accepted=4096 dropped=2048 records=12288 wire_bytes=6291456 max_run=8 full_bursts=1024 retries=(\d+) failed_writes=(\d+) stage_checks=(\d+) health_reads=(\d+) monitor_cycles=(\d+) started=(\d+) granted=(\d+) timed_out=(\d+) failed=0 cancelled=0 pending=1 copies_zero=true tx_stack=2048 normal_reference=false valid=true\s*$')
    if($summary.Count -ne 1){return $false}
    $g=$summary[0].Groups
    if([long]$g[1].Value -ne $sums[0] -or [long]$g[2].Value -ne $sums[1] -or [long]$g[3].Value -ne 12288+$sums[1] -or
        [long]$g[4].Value -ne $sums[2]+1 -or [long]$g[5].Value -ne $sums[3] -or $g[4].Value -ne $g[5].Value -or
        [long]$g[6].Value -ne [long]$g[7].Value+[long]$g[8].Value+1){return $false}
    for($j=0;$j -lt 3;$j++){if([long]$g[6+$j].Value -lt $previous[$j]){return $false}}
    return $summary[0].Index -gt $rows[511].Index
}
