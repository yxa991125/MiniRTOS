function Test-ReferenceAuthorizationOutput([string]$Output) {
    if ($Output -match '(?m)^FAIL\b|^MPU_FAULT\b|^REFERENCE_(ISOLATION|PRESSURE|PREFLIGHT)(?:_|\s)') { return $false }
    $start='REFERENCE_AUTH_START roles=4 cases=5 baseline=true injection=trusted-request-registers prototype=false'
    if ([regex]::Matches($Output,"(?m)^$([regex]::Escape($start))\r?$").Count -ne 1) { return $false }
    $cases=@([regex]::Matches($Output,'(?m)^REFERENCE_AUTH_CASE\b'))
    $returns=@([regex]::Matches($Output,'(?m)^REFERENCE_AUTH_RETURN\b'))
    $progress=@([regex]::Matches($Output,'(?m)^REFERENCE_AUTH_PROGRESS\b'))
    $result=@([regex]::Matches($Output,'(?m)^REFERENCE_AUTH_RESULT roles=4 rejected=20 returned=4 progressed=4 elapsed=(\d+) valid=true\r?$'))
    if ($cases.Count -ne 20 -or $returns.Count -ne 4 -or $progress.Count -ne 4 -or $result.Count -ne 1 -or
        [regex]::Matches($Output,'(?m)^REFERENCE_AUTH_START\b').Count -ne 1 -or
        [regex]::Matches($Output,'(?m)^REFERENCE_AUTH_RESULT\b').Count -ne 1) { return $false }
    if ([regex]::Matches($Output,'(?m)^REFERENCE_AUTH_').Count -ne 34 -or $result[0].Groups[1].Value.Length -gt 4) { return $false }
    if ([uint64]$result[0].Groups[1].Value -lt 500 -or [uint64]$result[0].Groups[1].Value -gt 2000) { return $false }
    $first=$Output.IndexOf($start)
    foreach ($role in 0..3) {
        $taskId=$role+1
        $previous=$first
        $line="REFERENCE_AUTH_LOOKUP role=$role cases=18 legacy_equal=true borrowed_refused=true released=true masks_preserved=true state_preserved=true source=trusted-test-io target_timing=false"
        $rows=@([regex]::Matches($Output,"(?m)^$([regex]::Escape($line))\r?$"))
        if($rows.Count -ne 1 -or $rows[0].Index -le $previous -or $rows[0].Index -ge $result[0].Index){return $false}
        $previous=$rows[0].Index
        foreach ($index in 0..4) {
            $op=if($index -eq 0){if($role -eq 1){14}else{13}}elseif($index -eq 4){240}else{2}
            $handle=@(3221291777,0,3221292802,3221291777,0)[$index]
            $status=@(3,4,4,5,2)[$index]
            $line="REFERENCE_AUTH_CASE role=$role pid=$taskId index=$index operation=$op handle=$handle status=$status detail=0 unchanged=true frame_preserved=true valid=true"
            $rows=@([regex]::Matches($Output,"(?m)^$([regex]::Escape($line))\r?$"))
            if($rows.Count -ne 1 -or $rows[0].Index -le $previous -or $rows[0].Index -ge $result[0].Index){return $false}
            $previous=$rows[0].Index
        }
        $line="REFERENCE_AUTH_RETURN role=$role pid=$taskId operation=23 status=0 restored=true valid=true"
        $row=@([regex]::Matches($Output,"(?m)^$([regex]::Escape($line))\r?$"))
        if($row.Count -ne 1 -or $row[0].Index -le $previous -or $row[0].Index -ge $result[0].Index){return $false}
        $previous=$row[0].Index
        $line="REFERENCE_AUTH_PROGRESS role=$role heartbeat=true yielded=true valid=true"
        $row=@([regex]::Matches($Output,"(?m)^$([regex]::Escape($line))\r?$"))
        if($row.Count -ne 1 -or $row[0].Index -le $previous -or $row[0].Index -ge $result[0].Index){return $false}
    }
    return $true
}
