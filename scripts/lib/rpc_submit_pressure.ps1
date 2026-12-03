function Test-RpcSubmitPressureOutput([string]$Output,[int]$Index){
    if($Index -lt 0 -or $Index -ge 6){return $false}
    $boot=[regex]::Matches($Output,'(?m)^RPC_SUBMIT_BOOT stage=([0-3]) msp=(\d+) initial_sane=true boundary=true\s*$')
    if($boot.Count -ne 4 -or [regex]::Matches($Output,'(?m)^RPC_SUBMIT_BOOT\b').Count -ne 4){return $false}
    foreach($stage in 0..3){
        $rows=@($boot|Where-Object{[int]$_.Groups[1].Value -eq $stage})
        if($rows.Count -ne 1 -or [uint64]$rows[0].Groups[2].Value -le 0x2001E000 -or [uint64]$rows[0].Groups[2].Value -gt 0x20020000){return $false}
    }
    $immediate=$Index -ge 4;$phases=if($immediate){1}else{2};$totalPhases=$phases*1000
    $expired=[int]($Index -in @(1,2));$due=[int]($Index -eq 1);$declined=switch($Index){1{1}2{1}4{1}5{2}default{0}}
    $stride=if($Index -eq 5){5}elseif($Index -eq 4){4}else{6}
    $baseStale=if($immediate){3+$declined}else{7}
    $start="(?m)^RPC_SUBMIT_PRESSURE_START selector=$Index repeats=1000 phases=$totalPhases seed=4294967285 cycles=160000 depth=2 payload=16 clients=3\s*$"
    $clock=[regex]::Matches($Output,'(?m)^RPC_SUBMIT_CLOCK seed=4294967285 ticks=(\d+) wraps=1 last=(\d+) seeds=1\s*$')
    foreach($marker in @('RPC_SUBMIT_PRESSURE_START','RPC_SUBMIT_CLOCK','RPC_SUBMIT_PRESSURE_SUMMARY','MPU_RPC_STATS')){
        if([regex]::Matches($Output,"(?m)^$marker\b").Count -ne 1){return $false}
    }
    if([regex]::Matches($Output,$start).Count -ne 1 -or $clock.Count -ne 1 -or
        $Output -match '(?m)^RPC_SUBMIT_(START|RESULT|IMMEDIATE|SUMMARY|DEFER)\b|^MPU_FAULT\b|^FAIL\b'){return $false}
    $ticks=[uint64]$clock[0].Groups[1].Value;$last=[uint64]$clock[0].Groups[2].Value
    if($ticks -le 10 -or $ticks -ge 2147483648 -or $last -ne (4294967285+$ticks)%4294967296){return $false}
    $results=[regex]::Matches($Output,'(?m)^RPC_SUBMIT_PRESSURE_RESULT ordinal=(\d+) round=([01]) recovery=(true|false) finite=(true|false) registered=(\d+) deadline=(\d+) event=(\d+) consumed=(\d+) delivered=(\d+) selected=(\d+) status=(\d+) value=(\d+) pending_before=(\d+) queued_after=(\d+) copied=true cleared=true completions=1 accepts=(2|3) primary=([01]) collected=([01]) cross_old=([01]) valid=true\s*$')
    $pairs=[regex]::Matches($Output,'(?m)^RPC_SUBMIT_PRESSURE_PAIR pair=(\d+) started=(\d+) granted=(\d+) timed_out=(\d+) pending=0 requests=0 mailbox=0 copies_zero=true parked=26 full_poll=([01]) full_zero=([01]) ready_poll=(\d+) ready_zero=1 client_stale=([012]) stale=(\d+) cross_old=(\d+) last_id=(\d+) valid=true\s*$')
    $defer=[regex]::Matches($Output,'(?m)^RPC_SUBMIT_PRESSURE_DEFER pair=(\d+) tick=(\d+) pending=3\s*$')
    if($results.Count -ne $totalPhases -or $pairs.Count -ne 1000 -or $defer.Count -ne 1000*$due){return $false}
    foreach($entry in @(@('RPC_SUBMIT_PRESSURE_RESULT',$totalPhases),@('RPC_SUBMIT_PRESSURE_PAIR',1000),@('RPC_SUBMIT_PRESSURE_DEFER',(1000*$due)))){
        if([regex]::Matches($Output,"(?m)^$($entry[0])\b").Count -ne $entry[1]){return $false}
    }
    $previousSelected=0
    for($ordinal=0;$ordinal -lt $totalPhases;$ordinal++){
        $g=$results[$ordinal].Groups;$round=$ordinal%$phases;$pair=[int][math]::Floor($ordinal/$phases)
        $recovery=$immediate -or $round -eq 1;$finite=$Index -ne 3 -or $round -eq 1
        $offset=if(!$finite){35}elseif($recovery){19}else{19+$Index};$success=$recovery -or !$expired
        $registered=[uint64]$g[5].Value;$deadline=[uint64]$g[6].Value;$event=[uint64]$g[7].Value;$selected=[uint64]$g[10].Value
        $anchor=if($finite){$deadline}else{$event};$id=$stride*$pair+$(if($immediate){$stride}else{3+3*$round})
        if([int]$g[1].Value -ne $ordinal -or [int]$g[2].Value -ne $round -or
            $g[3].Value -ne $recovery.ToString().ToLowerInvariant() -or $g[4].Value -ne $finite.ToString().ToLowerInvariant() -or
            $registered -gt [uint32]::MaxValue -or $deadline -ne $(if($finite){($registered+20)%4294967296}else{0}) -or
            $event -ne ($registered+$offset)%4294967296 -or [uint64]$g[8].Value -ne $event -or
            [uint64]$g[9].Value -ne $(if($success){$event}else{$deadline}) -or $selected -lt $anchor+5 -or $selected -gt $last -or
            [int]$g[11].Value -ne $(if($success){0}else{15}) -or [uint64]$g[12].Value -ne $(if($success){$id}else{0}) -or
            [int]$g[13].Value -ne $(if(!$success -and $Index -eq 2){2}else{3}) -or [int]$g[14].Value -ne $(if($success){2}else{1}) -or
            [int]$g[15].Value -ne 2+[int]$success -or [int]$g[16].Value -ne [int]$success -or [int]$g[17].Value -ne [int]$success -or
            [int]$g[18].Value -ne [int]($pair -ne 0 -and $round -eq 0)){return $false}
        if($ordinal -eq 0){if($registered -lt 4294967285 -or $event -ge $(if($finite){20}else{40})){return $false}}
        elseif($registered -lt $previousSelected -or $registered -ge 4294967285){return $false}
        if($due -eq 1 -and $round -eq 0){
            if([int]$defer[$pair].Groups[1].Value -ne $pair -or [uint64]$defer[$pair].Groups[2].Value -ne $deadline){return $false}
        }
        $previousSelected=$selected
    }
    for($pair=0;$pair -lt 1000;$pair++){
        $g=$pairs[$pair].Groups;$n=$pair+1
        if([int]$g[1].Value -ne $pair -or [int]$g[2].Value -ne $phases*3*$n -or [int]$g[3].Value -ne ($phases*3-$expired)*$n -or
            [int]$g[4].Value -ne $expired*$n -or [int]$g[5].Value -ne [int]$immediate -or [int]$g[6].Value -ne [int]($Index -eq 5) -or
            [int]$g[7].Value -ne $phases*2-1 -or [int]$g[8].Value -ne $declined -or [int]$g[9].Value -ne $baseStale*$n+$pair -or
            [int]$g[10].Value -ne $pair -or [int]$g[11].Value -ne $stride*$n){return $false}
        if($pairs[$pair].Index -le $results[($pair+1)*$phases-1].Index -or
            ($pair -lt 999 -and $pairs[$pair].Index -ge $results[($pair+1)*$phases].Index)){return $false}
    }
    $started=$phases*3000;$timedOut=$expired*1000;$granted=$started-$timedOut;$fillerWaits=$totalPhases*2
    $stale=$baseStale*1000+999;$deferred=$due*1000;$lastId=$stride*1000
    $summary="(?m)^RPC_SUBMIT_PRESSURE_SUMMARY selector=$Index pairs=1000 submit_waits=$totalPhases filler_waits=$fillerWaits started=$started granted=$granted timed_out=$timedOut failed=0 cancelled=0 pending=0 requests=0 mailbox=0 copies_zero=true parked=26 stale=$stale cross_old=999 deferred=$deferred last_id=$lastId valid=true\s*$"
    return [regex]::Matches($Output,$summary).Count -eq 1 -and
        [regex]::Matches($Output,"(?m)^MPU_RPC_STATS stale_replies=$stale\s*$").Count -eq 1
}
