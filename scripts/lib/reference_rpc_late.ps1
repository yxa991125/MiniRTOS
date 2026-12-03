function Test-ReferenceRpcLateOutput([string]$Output, [int]$Index) {
    try { return Test-ReferenceRpcLateRecords $Output $Index } catch { return $false }
}

function Test-ReferenceRpcLateRecords([string]$Output, [int]$Index) {
    if ($Index -notin @(0,1) -or $Output -match '(?m)^FAIL\b|panic:|^REFERENCE_(AUTH|PRESSURE|ISOLATION|PREFLIGHT)_') { return $false }
    $patterns=[ordered]@{
        START="^REFERENCE_LATE_START selector=$Index delay_ms=130 wait_ms=100 clients=2 production_workers=4 extra_tasks=0 frame_rewrite=false timing=logical valid=true$"
        DELAY='^REFERENCE_LATE_DELAY client=([01]) id=(\d+) tick=(\d+) delay_ms=130 real_accept=true frame_same=true valid=true$'
        CLIENT='^REFERENCE_LATE_CLIENT client=([01]) submitted=2 accepted=2 unknown=1 stale=1 ok=1 replied=1 delayed_id=(\d+) fresh_id=(\d+) accepted_tick=(\d+) unknown_tick=(\d+) stale_tick=(\d+) reply_tick=(\d+) ok_tick=(\d+) valid=true$'
        ROLE='^REFERENCE_LATE_ROLE role=([0-3]) svc=(\d+) heartbeat=(\d+) sleeps=(\d+) selected=(\d+) valid=true$'
        RESULT="^REFERENCE_LATE_RESULT selector=$Index elapsed=(\d+) clients=2 delays=2 stat_unknown=1 stat_fresh=1 echo=1 health_unknown=1 health_fresh=true queues=0 copies_zero=true pending=2 frame_rewrite=false prototype=false normal_watchdog=true valid=true$"
    }
    $records=@{}; foreach($key in $patterns.Keys){$records[$key]=@()}
    $lines=@($Output -split '\r?\n'); $wire=@(); $pass=@(); $baseline=@(); $pending=@()
    for($i=0;$i -lt $lines.Count;$i++) {
        $line=$lines[$i]
        if($line -match '^REFERENCE_LATE_LINE (.+)$') { $wire+=@{at=$i;text=$Matches[1]}; continue }
        if($line -match '^REFERENCE_LATE_') {
            $matched=$false
            foreach($key in $patterns.Keys) {
                $m=[regex]::Match($line,$patterns[$key])
                if($m.Success){$records[$key]+=@{at=$i;match=$m};$matched=$true;break}
            }
            if(!$matched){return $false}
        }
        if($line -match '^PASS MPU\b'){if($line -cne 'PASS MPU case=reference-app result=0'){return $false};$pass+=$i}
        if($line -match '^REFERENCE_RESULT\b'){$baseline+=$i}
        if($line -match '^REFERENCE_PENDING\b'){$pending+=$i}
    }
    foreach($key in $patterns.Keys) {
        $expected=switch($key){DELAY{2} CLIENT{2} ROLE{4} default{1}}
        if($records[$key].Count -ne $expected){return $false}
    }
    if($baseline.Count -ne 1 -or $pending.Count -ne 1 -or $pass.Count -ne 1){return $false}
    $start=$records.START[0].at; $end=$records.RESULT[0].at
    if(!($baseline[0] -lt $pending[0] -and $pending[0] -lt $start -and $start -lt $end -and $end -lt $pass[0])){return $false}
    $elapsed=[uint32]$records.RESULT[0].match.Groups[1].Value
    if($elapsed -lt 10000 -or $elapsed -gt 12000 -or $wire.Count -eq 0){return $false}
    $ids=@(); $delayClients=@()
    foreach($d in $records.DELAY) {
        $g=$d.match.Groups; $client=[int]$g[1].Value
        if($client -in $delayClients -or $d.at -le $start -or $d.at -ge $records.CLIENT[0].at){return $false}
        $delayClients+=$client
    }
    foreach($client in 0..1) {
        $row=$records.CLIENT[$client]; $g=$row.match.Groups
        if([int]$g[1].Value -ne $client -or $row.at -le $start -or $row.at -ge $records.ROLE[0].at){return $false}
        $delayed=[uint32]$g[2].Value; $fresh=[uint32]$g[3].Value
        $accept=[uint32]$g[4].Value; $unknown=[uint32]$g[5].Value; $stale=[uint32]$g[6].Value
        $reply=[uint32]$g[7].Value; $ok=[uint32]$g[8].Value
        if($delayed -eq 0 -or $fresh -le $delayed -or $delayed -in $ids -or $fresh -in $ids){return $false}
        $ids+=@($delayed,$fresh)
        $timeout=([int64]$unknown-[int64]$accept+4294967296)%4294967296
        $sleep=([int64]$stale-[int64]$accept+4294967296)%4294967296
        $recover=([int64]$reply-[int64]$stale+4294967296)%4294967296
        $delivery=([int64]$ok-[int64]$reply+4294967296)%4294967296
        if($timeout -le 0 -or $timeout -ge 130 -or $sleep -lt 130 -or $sleep -ge 2147483648 -or
            $recover -le 0 -or $recover -ge 2147483648 -or $delivery -ge 2147483648){return $false}
        $d=@($records.DELAY|Where-Object{[int]$_.match.Groups[1].Value -eq $client})[0].match.Groups
        if([uint32]$d[2].Value -ne $delayed -or [uint32]$d[3].Value -ne $accept){return $false}
    }
    foreach($role in 0..3) {
        $row=$records.ROLE[$role]; $g=$row.match.Groups
        if([int]$g[1].Value -ne $role -or $row.at -ge $end){return $false}
        foreach($field in 2..5){if([uint32]$g[$field].Value -eq 0){return $false}}
    }
    $stats=0; $taskMask=0; $open=$false; $echo=0; $healthUnknown=0; $healthFresh=0; $samples=0
    foreach($record in $wire) {
        if($record.at -le $start -or $record.at -ge $records.CLIENT[0].at){return $false}
        $line=$record.text
        if($line.StartsWith('STAT ') -or $line.StartsWith('health:')) {
            $fields=@{}
            foreach($token in $line.Split(' ')) {
                if($token -match '^([^=]+)=(.+)$') {
                    if($fields.ContainsKey($Matches[1])){return $false};$fields[$Matches[1]]=$Matches[2]
                }
            }
            if($fields.wd -cne 'true' -or $fields.live -cne '5' -or $fields.hb -cne '4' -or $fields.stale -cne '0' -or
                $fields.line_drop -notin @('unknown','1')){return $false}
            $unknown=$fields.line_drop -eq 'unknown'
            if($fields.cmd_drop -cne $(if($unknown){'unknown'}else{'0'})){return $false}
            if($line.StartsWith('STAT ')) {
                if($open -or $stats -ge 2 -or $unknown -ne ($stats -eq 0)){return $false};$open=$true;$taskMask=0
            } else {
                if($unknown){$healthUnknown++;if($healthUnknown -ne 1){return $false}}
                elseif($healthUnknown -eq 1){$healthFresh++}
            }
        } elseif($line -match '^TASK pid=([0-4]) state=') {
            $bit=1 -shl [int]$Matches[1]
            if(!$open -or ($taskMask -band $bit) -ne 0){return $false}
            $taskMask=$taskMask -bor $bit
            if($taskMask -eq 31){$open=$false;$stats++}
        } elseif($line -ceq 'after-late') { if($stats -ne 2){return $false};$echo++ }
        elseif($line.StartsWith('health_sample:')){$samples++}
        elseif(!$line.StartsWith('diag: ')){return $false}
    }
    return !$open -and $stats -eq 2 -and $echo -eq 1 -and $healthUnknown -eq 1 -and $healthFresh -ge 1 -and $samples -ge 2
}
