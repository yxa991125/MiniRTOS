function Test-ReferencePressureOutput([string]$Output,[int]$Index){
    if($Index -notin @(0,1) -or $Output -match '(?m)^FAIL\b|^MPU_FAULT\b'){return $false}
    $start="(?m)^REFERENCE_PRESSURE_START selector=$Index stimulus=v2 duration=10000 windows=10 window_ticks=1000 hold=400 period=40 outstanding=8 payload=128 bad_bytes=194 burst_lines=12 drain=2000 priorities=1,2,3,4 prototype=false normal_watchdog=true\r?$"
    if([regex]::Matches($Output,$start).Count -ne 1){return $false}
    foreach($marker in @('START','BURST','RPC','RESULT')){
        if([regex]::Matches($Output,"(?m)^REFERENCE_PRESSURE_$marker\b").Count -ne 1){return $false}
    }
    $windows=[regex]::Matches($Output,'(?m)^REFERENCE_PRESSURE_WINDOW index=(\d+) ticks=1000 replies=(\d+) rx_bytes=(\d+) tx_bytes=(\d+) feeds=(\d+) server_requests=(\d+) svc=(\d+,\d+,\d+,\d+) heartbeat=(\d+,\d+,\d+,\d+) selected=(\d+,\d+,\d+,\d+) sleeps=(\d+,\d+,\d+,\d+) progress=30 fresh=true valid=true\r?$')
    if($windows.Count -ne 10 -or [regex]::Matches($Output,'(?m)^REFERENCE_PRESSURE_WINDOW\b').Count -ne 10){return $false}
    $sums=@(0L,0L,0L,0L,0L)
    for($i=0;$i -lt 10;$i++){
        $g=$windows[$i].Groups;if([long]$g[1].Value -ne $i){return $false}
        foreach($j in 2..6){$n=[long]$g[$j].Value;if($n -le 0){return $false};$sums[$j-2]+=$n}
        foreach($j in 7..10){foreach($n in $g[$j].Value.Split(',')){if([long]$n -le 0){return $false}}}
    }
    $rpc=[regex]::Matches($Output,'(?m)^REFERENCE_PRESSURE_RPC command_submitted=(\d+) command_ok=(\d+) command_unknown=(\d+) command_not_submitted=(\d+) health_submitted=(\d+) health_ok=(\d+) health_unknown=(\d+) health_not_submitted=(\d+) server_requests=(\d+) server_ok=(\d+) server_stale=(\d+) valid=true\r?$')
    $burst=[regex]::Matches($Output,'(?m)^REFERENCE_PRESSURE_BURST lines=12 bytes=2328 first=(\d+) last=(\d+) tx_blocked=true held_refused=(\d+) full_refused=(\d+) valid=true\r?$')
    $result=[regex]::Matches($Output,"(?m)^REFERENCE_PRESSURE_RESULT selector=$Index ticks=10000 windows=10 sent=(\d+) received=(\d+) echoes=(\d+) stats=(\d+) unknown_headers=(\d+) bad=(\d+) log_attempts=(\d+) log_accepted=(\d+) log_dropped=(\d+) diagnostic=(\d+) health_lines=(\d+) reliable_records=(\d+) rx_bytes=(\d+) tx_bytes=(\d+) tx_blocks=(\d+) feeds=(\d+) high_command=([0-8]) high_reliable=8 high_log=8 max_run=8 full_bursts=(\d+) rx_events=(\d+) tx_events=(\d+) started=(\d+) granted=(\d+) timed_out=(\d+) failed=0 cancelled=0 pending=2 queues=0 copies_zero=true prototype=false normal_watchdog=true valid=true\r?$")
    if($burst.Count -ne 1 -or $rpc.Count -ne 1 -or $result.Count -ne 1 -or $burst[0].Index -le $windows[9].Index -or
        $rpc[0].Index -le $burst[0].Index -or $result[0].Index -le $rpc[0].Index){return $false}
    $b=$burst[0].Groups
    if([long]$b[1].Value -ge [long]$b[2].Value -or [long]$b[2].Value -ge 400 -or [long]$b[3].Value -lt 4 -or [long]$b[4].Value -lt [long]$b[3].Value){return $false}
    $r=@(0L)+@(1..11|ForEach-Object{[long]$rpc[0].Groups[$_].Value})
    $v=@(0L)+@(1..23|ForEach-Object{[long]$result[0].Groups[$_].Value})
    if($v[1] -lt 80 -or $v[1] -gt 250 -or $v[1] -ne $v[2] -or $v[1] -ne $v[3]+$v[4] -or
        $v[4] -ne [math]::Ceiling($v[1]/4.0) -or $v[6]-12 -lt 80 -or $v[6]-12 -gt 250 -or [long]$b[4].Value -ne $v[9] -or
        $v[7] -ne $v[8]+$v[9] -or $v[9] -le 0 -or $v[8] -ne $v[10] -or $v[11] -le 0 -or $v[11] -gt $v[10] -or
        $v[12] -ne $v[3]+6*$v[4] -or $v[13] -ne 134*$v[3]+5*$v[4]+194*$v[6] -or
        $v[14] -le 0 -or $v[15] -le 0 -or $v[16] -le 0 -or $v[18] -le 0 -or
        $v[19] -ne $v[1]+$v[6] -or $v[20] -le 0 -or $v[21] -ne $v[22]+$v[23]+2){return $false}
    if($r[1] -le 0 -or $r[5] -le 0 -or $r[1] -ne $r[2]+$r[3] -or $r[5] -ne $r[6]+$r[7] -or
        $r[9] -ne $r[1]+$r[5] -or $r[10] -ne $r[2]+$r[6] -or $r[11] -ne $r[3]+$r[7] -or
        $r[1]+$r[4] -ne $v[4] -or $r[3]+$r[4] -ne $v[5]){return $false}
    $totals=@($v[2],$v[13],$v[14],$v[16],$r[9])
    foreach($j in 0..4){if($sums[$j] -gt $totals[$j]){return $false}}
    return $true
}
