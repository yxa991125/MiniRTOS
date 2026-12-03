param([string[]]$QemuRun = @())
$ErrorActionPreference='Stop'
$root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
. (Join-Path $root 'scripts/lib/rpc_identity.ps1')
$run=Join-Path $root ("runs/rpc-identity-output-tests/{0}-{1}" -f (Get-Date -Format 'yyyyMMdd-HHmmss'),([guid]::NewGuid().ToString('N').Substring(0,6)))
$null=New-Item -ItemType Directory -Path $run
$rows=New-Object 'System.Collections.Generic.List[object]'
function Expect([string]$name,[string]$output,[bool]$expected) {
    $actual=Test-RpcIdentityOutput $output
    $rows.Add([pscustomobject]@{name=$name;expected=$expected;actual=[bool]$actual;passed=([bool]$actual -eq $expected)})
    if ([bool]$actual -ne $expected) { throw "Unexpected identity parser result: $name" }
}
$lines=@(
    'RPC_IDENTITY_START seed=4294967294 trusted_boot=true public_reset=false actors=2',
    'RPC_IDENTITY_COMMIT id=4294967295 client=1 service=0 opcode=40961 submitted=1',
    'RPC_IDENTITY_EXECUTION id=4294967295 server=2 accepted=1 response_counter=1 client_checked=true',
    'RPC_IDENTITY_CONSUME id=4294967295 replied=1 consumed=1 client=1',
    'RPC_IDENTITY_RESULT last=4294967295 attempts=5 busy=1 capacity=3 active=0 queue=0 mailbox=0 copies_zero=true pending=0 started=1 granted=1 timed_out=0 failed=0 tick=1 switches=4 valid=true',
    'PASS MPU case=rpc-identity result=0')
$base=$lines -join "`n"
$code=2
try {
    Expect 'synthetic-lf' $base $true
    Expect 'synthetic-crlf' ($lines -join "`r`n") $true
    foreach ($i in 0..5) {
        Expect "missing-$i" (($lines | Select-Object -Index (0..5 | Where-Object {$_ -ne $i})) -join "`n") $false
        $copy=@($lines); $copy[$i]+="`n"+$lines[$i]
        Expect "duplicate-$i" ($copy -join "`n") $false
    }
    $mutations=@(
        @('seed=4294967294','seed=0'),@('trusted_boot=true','trusted_boot=false'),@('public_reset=false','public_reset=true'),
        @('actors=2','actors=1'),@('id=4294967295','id=0'),@('client=1','client=2'),@('service=0','service=1'),
        @('opcode=40961','opcode=40962'),@('submitted=1','submitted=2'),@('server=2','server=1'),
        @('accepted=1','accepted=0'),@('response_counter=1','response_counter=2'),@('client_checked=true','client_checked=false'),
        @('replied=1','replied=0'),@('consumed=1','consumed=0'),@('last=4294967295','last=0'),
        @('attempts=5','attempts=4'),@('busy=1','busy=0'),@('capacity=3','capacity=2'),@('active=0','active=1'),
        @('queue=0','queue=1'),@('mailbox=0','mailbox=1'),@('copies_zero=true','copies_zero=false'),
        @('pending=0','pending=1'),@('started=1','started=2'),@('granted=1','granted=0'),@('timed_out=0','timed_out=1'),
        @('failed=0','failed=1'),@('tick=1','tick=0'),@('tick=1','tick=4294967296'),
        @('tick=1','tick=999999999999999999999999'),@('switches=4','switches=3'),
        @('switches=4','switches=4294967296'),@('valid=true','valid=false'),@('result=0','result=1'))
    foreach ($pair in $mutations) { Expect "field-$($pair[0])" $base.Replace($pair[0],$pair[1]) $false }
    Expect 'unknown-stage' ($base+"`nRPC_IDENTITY_EXTRA valid=true") $false
    Expect 'panic' ($base+"`npanic: test") $false
    Expect 'fault' ($base+"`nMPU_FAULT test") $false
    Expect 'failure' ($base+"`nFAIL changed-receipt") $false
    Expect 'out-of-order' (($lines[0],$lines[2],$lines[1],$lines[3],$lines[4],$lines[5]) -join "`n") $false
    foreach ($directory in $QemuRun) {
        $folder=(Resolve-Path -LiteralPath $directory).Path
        $receipt=Get-Content -LiteralPath (Join-Path $folder 'result.json') -Raw -Encoding UTF8 | ConvertFrom-Json
        $case=@($receipt.results | Where-Object case -EQ 'rpc-identity')
        if ($case.Count -ne 1 -or !$case[0].passed -or $case[0].execution.exit_code -ne 0 -or $case[0].execution.timed_out) { throw 'Successful exact identity CPU receipt required' }
        $raw=Get-Content -LiteralPath (Join-Path $folder 'rpc-identity-qemu.stdout.log') -Raw -Encoding UTF8
        Expect "CPU-$($receipt.profile)-original" $raw $true
        foreach ($marker in @('START','COMMIT','EXECUTION','CONSUME','RESULT')) {
            $match=[regex]::Match($raw,"(?m)^RPC_IDENTITY_$marker[^`r`n]*")
            if (!$match.Success) { throw 'Missing CPU progress marker' }
            Expect "CPU-$($receipt.profile)-$marker-missing" $raw.Remove($match.Index,$match.Length) $false
            Expect "CPU-$($receipt.profile)-$marker-duplicate" $raw.Insert($match.Index,$match.Value+"`n") $false
        }
        Expect "CPU-$($receipt.profile)-false-progress" $raw.Replace('valid=true','valid=false') $false
    }
    $code=0
} finally {
    [ordered]@{status=$(if($code -eq 0){'passed'}else{'failed'});checks=$rows.Count;
        qemu_directories=@($QemuRun);new_CPU_executions=0;hardware_access=$false;
        parser_sha256=(Get-FileHash -LiteralPath (Join-Path $root 'scripts/lib/rpc_identity.ps1')).Hash;results=$rows.ToArray()} |
        ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $run 'result.json') -Encoding UTF8
    Write-Output "Identity output checks=$($rows.Count) exit=$code"
    Write-Output "Artifacts: $run"
}
exit $code
