$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
. (Join-Path $root 'scripts/lib/reference_preflight.ps1')
$run = Join-Path $root ('runs/reference-preflight-output-tests/' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '-' + [guid]::NewGuid().ToString('N').Substring(0,6))
$null = New-Item -ItemType Directory -Path $run
$names = @('last-image-overlap','last-image-priority','changed-identities','last-channel','last-rpc','missing-uart','health-members','missing-watchdog')
$rows = @(foreach ($i in 0..7) { "REFERENCE_PREFLIGHT case=$i name=$($names[$i]) rejected=true arena_words=14336 live=1 ready=0 services=0 waits=0 copies_zero=true claimed=0 starts=0 traces=0 tick=0 masks_restored=true valid=true" })
$commit = 'REFERENCE_PREFLIGHT_COMMIT rejected=8 images=4 services=true ids=1,2,3,4 claimed=1 starts=1 valid=true'
$golden = ($rows + $commit) -join "`n"
$checks = New-Object System.Collections.Generic.List[object]
function Check([string]$Name, [string]$Text, [bool]$Expected) {
    $actual = Test-ReferencePreflightOutput $Text
    $checks.Add([pscustomobject]@{name=$Name;expected=$Expected;actual=$actual})
    if ($actual -ne $Expected) { throw "Output check failed: $Name" }
}
Check 'ordered-complete' $golden $true
foreach ($i in 0..7) {
    Check "missing-$i" ((@($rows | Where-Object { $_ -ne $rows[$i] }) + $commit) -join "`n") $false
    Check "duplicate-$i" ($golden + "`n" + $rows[$i]) $false
    Check "wrong-name-$i" ($golden.Replace("name=$($names[$i])",'name=wrong')) $false
    Check "leading-zero-$i" ($golden.Replace("case=$i ","case=0$i ")) $false
}
foreach ($field in @('rejected=true','arena_words=14336','live=1','ready=0','services=0','waits=0','copies_zero=true','claimed=0','starts=0','traces=0','tick=0','masks_restored=true','valid=true')) {
    Check "forged-$field" ($golden.Replace($field, $field+'9')) $false
}
Check 'missing-commit' ($rows -join "`n") $false
Check 'duplicate-commit' ($golden + "`n" + $commit) $false
Check 'early-commit' ((@($commit) + $rows) -join "`n") $false
$swapped = @($rows); $swapped[0],$swapped[1] = $swapped[1],$swapped[0]
Check 'reordered-refusals' (($swapped + $commit) -join "`n") $false
Check 'unknown-progress' ($golden + "`nREFERENCE_PREFLIGHT extra=true") $false
Check 'forged-commit-identities' ($golden.Replace('ids=1,2,3,4','ids=1,2,3,7')) $false
$inputs = [ordered]@{}
foreach ($name in @('scripts/lib/reference_preflight.ps1','scripts/test/run_reference_preflight_output_tests.ps1')) {
    $inputs[$name] = (Get-FileHash -LiteralPath (Join-Path $root $name) -Algorithm SHA256).Hash
}
[ordered]@{passed=$true;checks=$checks.Count;results=@($checks.ToArray());inputs=$inputs;hardware_access=$false;CPU_executions=0;full_resource_accepted=$false;complete_goal=$false} | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $run 'result.json') -Encoding UTF8
"PASS $($checks.Count) output checks; artifacts: $run"
