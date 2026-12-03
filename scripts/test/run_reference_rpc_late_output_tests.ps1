$ErrorActionPreference='Stop'
$root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
. (Join-Path $root 'scripts/lib/reference_rpc_late.ps1')
$run=Join-Path $root ('runs/reference-rpc-late-output-tests/'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'-'+[guid]::NewGuid().ToString('N').Substring(0,6))
$null=New-Item -ItemType Directory -Path $run
$lines=@('REFERENCE_RESULT selector=0','REFERENCE_PENDING selector=0',
    'REFERENCE_LATE_START selector=0 delay_ms=130 wait_ms=100 clients=2 production_workers=4 extra_tasks=0 frame_rewrite=false timing=logical valid=true',
    'REFERENCE_LATE_DELAY client=0 id=7 tick=6010 delay_ms=130 real_accept=true frame_same=true valid=true',
    'REFERENCE_LATE_LINE STAT wd=true live=5 hb=4 stale=0 line_drop=unknown cmd_drop=unknown')
foreach($pidValue in 0..4){$lines+="REFERENCE_LATE_LINE TASK pid=$pidValue state=Ready"}
$lines+='REFERENCE_LATE_LINE STAT wd=true live=5 hb=4 stale=0 line_drop=1 cmd_drop=0'
foreach($pidValue in 0..4){$lines+="REFERENCE_LATE_LINE TASK pid=$pidValue state=Ready"}
$lines+=@('REFERENCE_LATE_LINE after-late',
    'REFERENCE_LATE_DELAY client=1 id=9 tick=10010 delay_ms=130 real_accept=true frame_same=true valid=true',
    'REFERENCE_LATE_LINE health: wd=true live=5 hb=4 stale=0 line_drop=unknown cmd_drop=unknown',
    'REFERENCE_LATE_LINE health_sample: known=5',
    'REFERENCE_LATE_LINE health: wd=true live=5 hb=4 stale=0 line_drop=1 cmd_drop=0',
    'REFERENCE_LATE_LINE health_sample: known=5',
    'REFERENCE_LATE_CLIENT client=0 submitted=2 accepted=2 unknown=1 stale=1 ok=1 replied=1 delayed_id=7 fresh_id=8 accepted_tick=6010 unknown_tick=6110 stale_tick=6140 reply_tick=6150 ok_tick=6150 valid=true',
    'REFERENCE_LATE_CLIENT client=1 submitted=2 accepted=2 unknown=1 stale=1 ok=1 replied=1 delayed_id=9 fresh_id=10 accepted_tick=10010 unknown_tick=10110 stale_tick=10140 reply_tick=15150 ok_tick=15151 valid=true')
foreach($role in 0..3){$lines+="REFERENCE_LATE_ROLE role=$role svc=9 heartbeat=3 sleeps=2 selected=5 valid=true"}
$lines+=@('REFERENCE_LATE_RESULT selector=0 elapsed=10000 clients=2 delays=2 stat_unknown=1 stat_fresh=1 echo=1 health_unknown=1 health_fresh=true queues=0 copies_zero=true pending=2 frame_rewrite=false prototype=false normal_watchdog=true valid=true',
    'PASS MPU case=reference-app result=0')
$golden=$lines -join "`n"
$checks=New-Object System.Collections.Generic.List[object]
function Check([string]$Name,[string]$Text,[bool]$Expected,[int]$Index=0){
    $actual=Test-ReferenceRpcLateOutput $Text $Index
    $checks.Add([pscustomobject]@{name=$Name;expected=$Expected;actual=$actual})
    if($actual -ne $Expected){throw "Output check failed: $Name"}
}
try {
    Check 'LF' $golden $true
    Check 'CRLF' ($lines -join "`r`n") $true
    Check 'pending-selector' ($golden.Replace('selector=0','selector=1')) $true 1
    Check 'wrong-selector' $golden $false 1
    foreach($i in 0..($lines.Count-1)) {
        $without=for($j=0;$j -lt $lines.Count;$j++){if($j -ne $i){$lines[$j]}}
        Check "missing-$i" ($without -join "`n") $false
        Check "duplicate-$i" ($golden+"`n"+$lines[$i]) $false
    }
    foreach($field in @('delay_ms=130','wait_ms=100','real_accept=true','frame_same=true','frame_rewrite=false','prototype=false',
        'normal_watchdog=true','valid=true','submitted=2','accepted=2','unknown=1','stale=1','ok=1','replied=1',
        'production_workers=4','extra_tasks=0','queues=0','copies_zero=true','pending=2','line_drop=unknown')) {
        Check "forged-$field" ($golden.Replace($field,$field+'9')) $false
    }
    foreach($value in @('0','9999','12001','999999999999999999999999')){
        Check "elapsed-$value" ($golden.Replace('elapsed=10000',"elapsed=$value")) $false
    }
    Check 'fresh-replayed' ($golden.Replace('fresh_id=8','fresh_id=7')) $false
    Check 'cross-client-ID' ($golden.Replace('fresh_id=10','fresh_id=8')) $false
    Check 'early-server' ($golden.Replace('stale_tick=6140','stale_tick=6139')) $false
    Check 'missing-timeout-order' ($golden.Replace('unknown_tick=6110','unknown_tick=6010')) $false
    Check 'reply-before-stale' ($golden.Replace('reply_tick=6150','reply_tick=6130')) $false
    Check 'delivery-before-reply' ($golden.Replace('ok_tick=6150','ok_tick=6149')) $false
    Check 'delay-not-accept' ($golden.Replace('id=7 tick=6010','id=7 tick=6011')) $false
    Check 'role-zero-progress' ($golden.Replace('svc=9','svc=0')) $false
    Check 'unknown-disguised-as-zero' ($golden.Replace('cmd_drop=unknown','cmd_drop=0')) $false
    Check 'fresh-count-disguised-as-unknown' ($golden.Replace('cmd_drop=0','cmd_drop=unknown')) $false
    Check 'reordered-start' (($lines[2..($lines.Count-1)]+$lines[0..1]) -join "`n") $false
    Check 'unknown-marker' ($golden+"`nREFERENCE_LATE_EXTRA valid=true") $false
    Check 'failure' ($golden+"`nFAIL reference panic") $false
    Check 'normal-only' 'REFERENCE_RESULT selector=0' $false
    $runner=Join-Path $root 'scripts/test/run_qemu_mpu.ps1'
    $shell=Join-Path $PSHOME 'powershell.exe'
    $oldPath=$env:PATH
    try {
        $env:PATH=''
        foreach($option in @('-ReferencePressure','-ReferenceAuthorization','-ReferencePreflight','-ReferenceIsolation','-TimingHooks','-OutputPressure','-StartupIndex 0','-FaultIndex 0')) {
            $optionArgs=$option.Split(' ')
            $oldPreference=$ErrorActionPreference
            $ErrorActionPreference='Continue'
            $text=(& $shell -NoProfile -ExecutionPolicy Bypass -File $runner -Case reference-app -ClockMode instruction -ReferenceRpcLate @optionArgs 2>&1|Out-String)
            $ErrorActionPreference=$oldPreference
            $good=$LASTEXITCODE -ne 0 -and $text.Contains('ReferenceRpcLate requires only reference-app')
            $checks.Add([pscustomobject]@{name="exclusive-$option";expected=$true;actual=$good})
            if(!$good){throw "Exclusive entry not rejected before tools: $option`n$text"}
        }
    } finally { $env:PATH=$oldPath }
    $passed=$true
} finally {
    $inputs=[ordered]@{}
    foreach($name in @('scripts/lib/reference_rpc_late.ps1','scripts/test/run_reference_rpc_late_output_tests.ps1','scripts/test/run_qemu_mpu.ps1')){
        $inputs[$name]=(Get-FileHash -LiteralPath (Join-Path $root $name) -Algorithm SHA256).Hash
    }
    [ordered]@{passed=[bool]$passed;checks=$checks.Count;results=@($checks.ToArray());inputs=$inputs;CPU_executions=0;hardware_access=$false}|ConvertTo-Json -Depth 6|Set-Content -LiteralPath (Join-Path $run 'result.json') -Encoding UTF8
}
"PASS $($checks.Count) output/entry checks; artifacts: $run"
