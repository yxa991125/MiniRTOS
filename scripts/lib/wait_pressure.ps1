function Test-WaitPressureOutput([string]$Output,[int]$Index){
    if($Index -lt 0 -or $Index -gt 3){return $false}
    $sleep=$Index -eq 3;$kind=if($sleep){'sleep'}else{'signal'};$operation=if($sleep){2}else{4}
    $expired=[int]($Index -in @(1,2));$due=[int]($Index -eq 1)
    $start="(?m)^WAIT_PRESSURE_START selector=$Index kind=$kind operation=$operation repeats=5000 phases=10000 seed=4294967280 cycles=160000\s*$"
    $clock=[regex]::Matches($Output,'(?m)^WAIT_WRAP_CLOCK seed=4294967280 ticks=(\d+) wraps=1 last=(\d+) seeds=1\s*$')
    foreach($marker in @('WAIT_PRESSURE_START','WAIT_WRAP_CLOCK','WAIT_PRESSURE_SUMMARY')){
        if([regex]::Matches($Output,"(?m)^$marker\b").Count -ne 1){return $false}
    }
    if([regex]::Matches($Output,$start).Count -ne 1 -or $clock.Count -ne 1 -or
        $Output -match '(?m)^WAIT_WRAP_(START|RESULT|SUMMARY|DEFER)\b|^MPU_FAULT\b|^FAIL\b'){return $false}
    $ticks=[uint64]$clock[0].Groups[1].Value;$last=[uint64]$clock[0].Groups[2].Value
    if($ticks -le 15 -or $ticks -ge 2147483648 -or $last -ne (4294967280+$ticks)%4294967296){return $false}
    $rows=[regex]::Matches($Output,'(?m)^WAIT_PRESSURE_RESULT ordinal=(\d+) operation=(2|4) edge=(-1|0|1) registered=(\d+) deadline=(\d+) event=(\d+) completed=(\d+) selected=(\d+) peer=(\d+) last_peer=(\d+) status=(\d+) value=0 pending_before=([01]) token_first=(true|false) gives=(0|3) duplicate=([01]) old=([01]) pre=([01]) ready=([01]) wakes=1 valid=true\s*$')
    $pairs=[regex]::Matches($Output,'(?m)^WAIT_PRESSURE_PAIR pair=(\d+) started=(\d+) granted=(\d+) timed_out=(\d+) pending=0 token=false copies_zero=true current_running=true timeout_nodes=0 ready_nodes=0 gives=(\d+) coalesced=(\d+) cross_old=(\d+) valid=true\s*$')
    $defer=[regex]::Matches($Output,'(?m)^WAIT_PRESSURE_DEFER pair=(\d+) tick=(\d+) pending=1\s*$')
    if($rows.Count -ne 10000 -or $pairs.Count -ne 5000 -or $defer.Count -ne 5000*$due){return $false}
    foreach($entry in @(@('WAIT_PRESSURE_RESULT',10000),@('WAIT_PRESSURE_PAIR',5000),@('WAIT_PRESSURE_DEFER',(5000*$due)))){
        if([regex]::Matches($Output,"(?m)^$($entry[0])\b").Count -ne $entry[1]){return $false}
    }
    $previousSelected=0
    for($ordinal=0;$ordinal -lt 10000;$ordinal++){
        $g=$rows[$ordinal].Groups;$round=$ordinal%2;$pair=[int][math]::Floor($ordinal/2)
        $edge=if($sleep){0}elseif($round -eq 0){$Index-1}else{-1};$success=$sleep -or $edge -eq -1
        $registered=[uint64]$g[4].Value;$deadline=[uint64]$g[5].Value;$event=[uint64]$g[6].Value;$selected=[uint64]$g[8].Value
        if([int]$g[1].Value -ne $ordinal -or [int]$g[2].Value -ne $operation -or [int]$g[3].Value -ne $edge -or
            $registered -gt [uint32]::MaxValue -or $deadline -ne ($registered+20)%4294967296 -or $event -ne $deadline+$edge -or
            [uint64]$g[7].Value -ne $(if($sleep -or !$success){$deadline}else{$event}) -or
            $selected -lt $deadline+5 -or $selected -gt $last -or [int]$g[11].Value -ne $(if($success){0}else{8})){return $false}
        if($ordinal -eq 0){if($registered -lt 4294967280 -or $deadline -ge 20){return $false}}
        elseif($registered -lt $previousSelected -or $registered -ge 4294967280){return $false}
        if($sleep){
            foreach($field in @(9,10,12,14,15,16)){if([uint64]$g[$field].Value -ne 0){return $false}}
            if($g[13].Value -ne 'false' -or [int]$g[17].Value -ne 1 -or [int]$g[18].Value -ne 1){return $false}
        }elseif([uint64]$g[9].Value -ne $event -or [uint64]$g[10].Value -lt $event -or [uint64]$g[10].Value -gt $selected -or
            [int]$g[12].Value -ne [int]($edge -ne 1) -or $g[13].Value -ne (!$success).ToString().ToLowerInvariant() -or
            [int]$g[14].Value -ne 3 -or [int]$g[15].Value -ne 1 -or [int]$g[16].Value -ne $round -or
            [int]$g[17].Value -ne 0 -or [int]$g[18].Value -ne 0){return $false}
        if($due -eq 1 -and $round -eq 0){
            if([int]$defer[$pair].Groups[1].Value -ne $pair -or [uint64]$defer[$pair].Groups[2].Value -ne $deadline){return $false}
        }
        $previousSelected=$selected
    }
    for($pair=0;$pair -lt 5000;$pair++){
        $g=$pairs[$pair].Groups;$n=$pair+1;$started=if($sleep){0}else{2*$n};$timed=$expired*$n
        if([int]$g[1].Value -ne $pair -or [int]$g[2].Value -ne $started -or [int]$g[3].Value -ne $started-$timed -or
            [int]$g[4].Value -ne $timed -or [int]$g[5].Value -ne $(if($sleep){0}else{6*$n}) -or
            [int]$g[6].Value -ne $(if($sleep){0}else{(2+$expired)*$n}) -or [int]$g[7].Value -ne $(if($sleep){0}else{$pair})){return $false}
        if($pairs[$pair].Index -le $rows[$pair*2+1].Index -or ($pair -lt 4999 -and $pairs[$pair].Index -ge $rows[$pair*2+2].Index)){return $false}
    }
    $started=if($sleep){0}else{10000};$timed=$expired*5000;$granted=$started-$timed;$immediate=if($sleep){0}else{20000}
    $wakes=if($sleep){10000}else{0};$deferred=$due*5000;$gives=if($sleep){0}else{30000};$coalesced=if($sleep){0}else{(2+$expired)*5000};$cross=if($sleep){0}else{4999}
    $summary="(?m)^WAIT_PRESSURE_SUMMARY selector=$Index pairs=5000 phases=10000 started=$started granted=$granted timed_out=$timed failed=0 cancelled=0 pending=0 token=false copies_zero=true immediate=$immediate sleep_wakes=$wakes pre=$wakes ready=$wakes deferred=$deferred gives=$gives coalesced=$coalesced cross_old=$cross valid=true\s*$"
    return [regex]::Matches($Output,$summary).Count -eq 1
}
