function Test-RpcReplyPressureOutput([string]$Output,[int]$Index){
    if($Index -lt 0 -or $Index -gt 2){return $false}
    $first=$Index*2
    $markers=@('RPC_REPLY_PRESSURE_START','RPC_WRAP_CLOCK','RPC_REPLY_PRESSURE_SUMMARY')
    foreach($marker in $markers){if([regex]::Matches($Output,"(?m)^$marker\b").Count -ne 1){return $false}}
    $start="(?m)^RPC_REPLY_PRESSURE_START selector=$Index first=$first repeats=2000 phases=4000 seed=4294967285 cycles=160000 request_depth=8 reply_depth=1 payload=192\s*$"
    $clock=[regex]::Matches($Output,'(?m)^RPC_WRAP_CLOCK seed=4294967285 ticks=(\d+) wraps=1 last=(\d+) seeds=1 valid=true\s*$')
    if([regex]::Matches($Output,$start).Count -ne 1 -or $clock.Count -ne 1 -or
        $Output -match '(?m)^RPC_WRAP_START\b|^RPC_REPLY_DEADLINE_|^RPC_WRAP_COMPLETIONS\b|^MPU_FAULT\b|^FAIL\b'){return $false}
    $ticks=[uint64]$clock[0].Groups[1].Value;$last=[uint64]$clock[0].Groups[2].Value
    if($ticks -le 10 -or $ticks -ge 2147483648 -or $last -ne (4294967285+$ticks)%4294967296){return $false}
    $phases=[regex]::Matches($Output,'(?m)^RPC_REPLY_PRESSURE_RESULT ordinal=(\d+) index=(\d+) recovery=(true|false) edge=(-1|0|1) id=(\d+) registered=(\d+) deadline=(\d+) reply=(\d+) delivered=(\d+) selected=(\d+) status=(\d+) value=(\d+) server_status=(\d+) pending_before=(\d+) duplicate=1 old=([01]) cross_old=([01]) valid=true\s*$')
    $pairs=[regex]::Matches($Output,'(?m)^RPC_REPLY_PRESSURE_PAIR pair=(\d+) started=(\d+) granted=(\d+) timed_out=(\d+) pending=([01]) server_pending=(true|false) client_pending=false queue=0 mailbox=0 copies_zero=true stale=(\d+) cross_old=(\d+) last_id=(\d+) valid=true\s*$')
    $defer=[regex]::Matches($Output,'(?m)^RPC_REPLY_PRESSURE_DEFER pair=(\d+) index=2 tick=(\d+) pending=1\s*$')
    $due=[int]($Index -eq 1);$expired=[int]($Index -ne 0)
    if($phases.Count -ne 4000 -or $pairs.Count -ne 2000 -or $defer.Count -ne 2000*$due){return $false}
    foreach($entry in @(@('RPC_REPLY_PRESSURE_RESULT',4000),@('RPC_REPLY_PRESSURE_PAIR',2000),@('RPC_REPLY_PRESSURE_DEFER',(2000*$due)))){
        if([regex]::Matches($Output,"(?m)^$($entry[0])\b").Count -ne $entry[1]){return $false}
    }
    $previousSelected=0
    for($ordinal=0;$ordinal -lt 4000;$ordinal++){
        $g=$phases[$ordinal].Groups;$phase=$ordinal%2;$pair=[int][math]::Floor($ordinal/2)
        $edge=if($phase -eq 1){-1}else{$Index-1};$success=$edge -eq -1
        $id=[uint64]$g[5].Value;$registered=[uint64]$g[6].Value;$deadline=[uint64]$g[7].Value;$selected=[uint64]$g[10].Value
        $value=if(!$success){$id}elseif($phase -eq 1){4}else{8}
        if([int]$g[1].Value -ne $ordinal -or [int]$g[2].Value -ne $first+$phase -or
            $g[3].Value -ne ($phase -eq 1).ToString().ToLowerInvariant() -or [int]$g[4].Value -ne $edge -or $id -ne $ordinal+1 -or
            $registered -gt [uint32]::MaxValue -or $deadline -ne ($registered+20)%4294967296 -or
            [uint64]$g[8].Value -ne $deadline+$edge -or [uint64]$g[9].Value -ne $deadline-$(if($success){1}else{0}) -or
            $selected -lt $deadline+5 -or $selected -gt $last -or [int]$g[11].Value -ne $(if($success){0}else{17}) -or
            [uint64]$g[12].Value -ne $value -or [int]$g[13].Value -ne $(if($success){0}else{18}) -or
            [int]$g[14].Value -ne [int]($edge -ne 1) -or [int]$g[15].Value -ne $phase -or
            [int]$g[16].Value -ne [int]($pair -ne 0 -and $phase -eq 0)){return $false}
        if($ordinal -eq 0){if($registered -lt 4294967285 -or $deadline -ge 20){return $false}}
        elseif($registered -lt $previousSelected -or $registered -ge 4294967285){return $false}
        if($phase -eq 0 -and $due -eq 1){
            if([int]$defer[$pair].Groups[1].Value -ne $pair -or [uint64]$defer[$pair].Groups[2].Value -ne $deadline){return $false}
        }
        $previousSelected=$selected
    }
    for($pair=0;$pair -lt 2000;$pair++){
        $g=$pairs[$pair].Groups;$n=$pair+1;$pending=[int]($pair -ne 1999)
        if([int]$g[1].Value -ne $pair -or [int]$g[2].Value -ne 4*$n+$pending -or
            [int]$g[3].Value -ne (4-$expired)*$n -or [int]$g[4].Value -ne $expired*$n -or
            [int]$g[5].Value -ne $pending -or $g[6].Value -ne ($pending -eq 1).ToString().ToLowerInvariant() -or
            [int]$g[7].Value -ne (3+$expired)*$n+$pair -or [int]$g[8].Value -ne $pair -or [int]$g[9].Value -ne 2*$n){return $false}
        if($pairs[$pair].Index -le $phases[2*$pair+1].Index -or
            ($pair -lt 1999 -and $pairs[$pair].Index -ge $phases[2*$pair+2].Index)){return $false}
    }
    $granted=8000-2000*$expired;$timedOut=2000*$expired;$stale=(3+$expired)*2000+1999;$deferred=2000*$due
    $summary="(?m)^RPC_REPLY_PRESSURE_SUMMARY selector=$Index pairs=2000 reply_waits=4000 accept_grants=4000 started=8000 granted=$granted timed_out=$timedOut failed=0 cancelled=0 pending=0 queue=0 mailbox=0 copies_zero=true stale=$stale cross_old=1999 deferred=$deferred last_id=4000 valid=true\s*$"
    return [regex]::Matches($Output,$summary).Count -eq 1
}
