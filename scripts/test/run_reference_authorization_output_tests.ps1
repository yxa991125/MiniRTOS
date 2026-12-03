$ErrorActionPreference='Stop'
$root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
. (Join-Path $root 'scripts/lib/reference_authorization.ps1')
$run=Join-Path $root ('runs/reference-authorization-output-tests/'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'-'+[guid]::NewGuid().ToString('N').Substring(0,6))
$null=New-Item -ItemType Directory -Path $run
$lines=@('REFERENCE_AUTH_START roles=4 cases=5 baseline=true injection=trusted-request-registers prototype=false')
foreach($role in 0..3){
    $lines+="REFERENCE_AUTH_LOOKUP role=$role cases=18 legacy_equal=true borrowed_refused=true released=true masks_preserved=true state_preserved=true source=trusted-test-io target_timing=false"
    foreach($index in 0..4){
        $op=if($index -eq 0){if($role -eq 1){14}else{13}}elseif($index -eq 4){240}else{2}
        $handle=@(3221291777,0,3221292802,3221291777,0)[$index]
        $status=@(3,4,4,5,2)[$index]
        $lines+="REFERENCE_AUTH_CASE role=$role pid=$($role+1) index=$index operation=$op handle=$handle status=$status detail=0 unchanged=true frame_preserved=true valid=true"
    }
    $lines+="REFERENCE_AUTH_RETURN role=$role pid=$($role+1) operation=23 status=0 restored=true valid=true"
}
foreach($role in 0..3){$lines+="REFERENCE_AUTH_PROGRESS role=$role heartbeat=true yielded=true valid=true"}
$lines+='REFERENCE_AUTH_RESULT roles=4 rejected=20 returned=4 progressed=4 elapsed=500 valid=true'
$golden=$lines -join "`n"
$checks=New-Object System.Collections.Generic.List[object]
function Check([string]$Name,[string]$Text,[bool]$Expected){
    $actual=Test-ReferenceAuthorizationOutput $Text
    $checks.Add([pscustomobject]@{name=$Name;expected=$Expected;actual=$actual})
    if($actual -ne $Expected){throw "Output check failed: $Name"}
}
Check 'complete-LF' $golden $true
Check 'complete-CRLF' ($lines -join "`r`n") $true
foreach($i in 0..($lines.Count-1)){
    Check "missing-$i" ((@($lines|Where-Object{$_ -ne $lines[$i]})) -join "`n") $false
    Check "duplicate-$i" ($golden+"`n"+$lines[$i]) $false
}
foreach($field in @('status=3','status=4','status=5','status=2','detail=0','operation=240','pid=2','unchanged=true','frame_preserved=true','prototype=false','restored=true','heartbeat=true','yielded=true','valid=true','injection=trusted-request-registers','cases=18','legacy_equal=true','borrowed_refused=true','released=true','masks_preserved=true','state_preserved=true','source=trusted-test-io','target_timing=false')){
    Check "forged-$field" ($golden.Replace($field,$field+'9')) $false
}
foreach($elapsed in @('0','499','2001','999999999999999999999')){
    Check "bad-elapsed-$elapsed" ($golden.Replace('elapsed=500',"elapsed=$elapsed")) $false
}
$swap=@($lines);$swap[1],$swap[2]=$swap[2],$swap[1]
Check 'reordered-cases' ($swap -join "`n") $false
$swap=@($lines);$swap[7],$swap[29]=$swap[29],$swap[7]
Check 'progress-before-return' ($swap -join "`n") $false
Check 'unknown-progress' ($golden+"`nREFERENCE_AUTH_EXTRA valid=true") $false
Check 'wrong-fixture' ($golden+"`nREFERENCE_ISOLATION_ARMED valid=true") $false
Check 'failure' ($golden+"`nFAIL reference panic") $false
$inputs=[ordered]@{}
foreach($name in @('scripts/lib/reference_authorization.ps1','scripts/test/run_reference_authorization_output_tests.ps1')){
    $inputs[$name]=(Get-FileHash -LiteralPath (Join-Path $root $name) -Algorithm SHA256).Hash
}
[ordered]@{passed=$true;checks=$checks.Count;results=@($checks.ToArray());inputs=$inputs;CPU_executions=0;hardware_access=$false} | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $run 'result.json') -Encoding UTF8
"PASS $($checks.Count) output checks; artifacts: $run"
