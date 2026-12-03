function Test-RpcIdentityOutput([string]$Output) {
    if ($Output -match '(?m)^\s*FAIL(?:\s|$)|panic:|^MPU_FAULT') { return $false }
    $patterns = @(
        '(?m)^RPC_IDENTITY_START seed=4294967294 trusted_boot=true public_reset=false actors=2\s*$',
        '(?m)^RPC_IDENTITY_COMMIT id=4294967295 client=1 service=0 opcode=40961 submitted=1\s*$',
        '(?m)^RPC_IDENTITY_EXECUTION id=4294967295 server=2 accepted=1 response_counter=1 client_checked=true\s*$',
        '(?m)^RPC_IDENTITY_CONSUME id=4294967295 replied=1 consumed=1 client=1\s*$',
        '(?m)^RPC_IDENTITY_RESULT last=4294967295 attempts=5 busy=1 capacity=3 active=0 queue=0 mailbox=0 copies_zero=true pending=0 started=1 granted=1 timed_out=0 failed=0 tick=(\d+) switches=(\d+) valid=true\s*$'
    )
    $markers = @('START','COMMIT','EXECUTION','CONSUME','RESULT')
    $previous = -1
    for ($i=0; $i -lt $patterns.Count; $i++) {
        $rows=@([regex]::Matches($Output,$patterns[$i]))
        if ($rows.Count -ne 1 -or @([regex]::Matches($Output,"(?m)^RPC_IDENTITY_$($markers[$i])\b")).Count -ne 1) { return $false }
        if ($rows[0].Index -le $previous) { return $false }
        $previous=$rows[0].Index
        if ($i -eq 4) {
            [uint32]$tick=0; [uint32]$switches=0
            if (![uint32]::TryParse($rows[0].Groups[1].Value,[ref]$tick) -or
                ![uint32]::TryParse($rows[0].Groups[2].Value,[ref]$switches) -or $tick -lt 1 -or $switches -lt 4) { return $false }
        }
    }
    return @([regex]::Matches($Output,'(?m)^RPC_IDENTITY_[A-Z_]+\b')).Count -eq 5 -and
        @([regex]::Matches($Output,'(?m)^PASS MPU case=rpc-identity result=0\s*$')).Count -eq 1
}
