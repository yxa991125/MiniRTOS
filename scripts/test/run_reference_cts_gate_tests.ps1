param([switch]$RunningTiming)
# Synthetic serial/clock gate tests; no device enumeration or serial port.
Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
$root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
. (Join-Path $root 'scripts/lib/app_serial.ps1')
. (Join-Path $root 'scripts/lib/app_pressure.ps1')
$run=Join-Path $root ('runs/reference-cts-gate-tests/'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'-'+[guid]::NewGuid().ToString('N').Substring(0,6))
New-Item -ItemType Directory -Path $run | Out-Null
New-Item -ItemType Directory -Path (Join-Path $run 'inputs') | Out-Null
foreach($source in @($MyInvocation.MyCommand.Path,(Join-Path $root 'scripts/lib/app_pressure.ps1'),
    (Join-Path $root 'scripts/lib/app_serial.ps1'),(Join-Path $root 'scripts/lib/app_health.ps1'))){
    Copy-Item -LiteralPath $source -Destination (Join-Path $run ('inputs/'+[IO.Path]::GetFileName($source)))
}
Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Text;
public class CtsFakeClock { public long ElapsedMilliseconds { get { return CtsFakeSerial.Now; } } }
public class CtsFakeSerial {
    public static long Now;
    public string Case, Gate, Token;
    public int ReadTimeout=50, WriteTimeout=3000;
    public Encoding Encoding=Encoding.GetEncoding(28591);
    public string ReadLine() {
        if (Case=="unsolicited") { Now=1; return "PONG"; }
        if (Case=="non-ascii") { Now=1; return "\0"; }
        Now=Case=="early-release" ? 49999 : Case=="deadline" ? 55000 : 50001;
        if (Case!="deadline") {
            string who=Case=="wrong-token" ? new string('0',32) : Token;
            File.WriteAllText(Gate,"reference-cts-released-v1|"+who+"\n",Encoding.ASCII);
        }
        throw new TimeoutException("Synthetic read timeout");
    }
    public void Write(byte[] bytes, int start, int count) { throw new Exception("Unexpected UART write"); }
}
'@
$results=[Collections.Generic.List[object]]::new()
$token='1'*32
foreach($case in @('release','wrong-token','early-release','deadline','outstanding','preexisting-ready','preexisting-pending','unsolicited','non-ascii')) {
    $folder=Join-Path $run $case
    New-Item -ItemType Directory -Path $folder | Out-Null
    $gate=Join-Path $folder 'cts.released'
    $wire=Join-Path $folder 'serial.jsonl'
    [CtsFakeSerial]::Now=0
    $state=New-AppPressureState (New-AppHealthSession -Mode protected-reference)
    $state.Bursts=1
    if($case -eq 'outstanding'){$state.Remaining=1}
    if($case -eq 'preexisting-ready'){[IO.File]::WriteAllText($gate+'.ready','foreign',[Text.Encoding]::ASCII)}
    if($case -eq 'preexisting-pending'){[IO.File]::WriteAllText($gate+'.ready.pending','foreign',[Text.Encoding]::ASCII)}
    $clock=[CtsFakeClock]::new()
    $serial=[CtsFakeSerial]::new()
    $serial.Case=$case;$serial.Gate=$gate;$serial.Token=$token
    $errorText=$null;$receipt=$null
    try {$receipt=Wait-AppCtsRelease -State $state -Clock $clock -Serial $serial -WireLog $wire -GatePath $gate -GateToken $token -RunningTiming:$RunningTiming}
    catch {$errorText=$_.Exception.Message}
    $expected=@{'wrong-token'='CTS release gate identity differs';'early-release'='before fixed hold interval';
        deadline='CTS release gate deadline';outstanding='no outstanding request';'preexisting-ready'='gate/serial ownership invalid';
        'preexisting-pending'='gate/serial ownership invalid';unsolicited='Unsolicited reply during CTS';'non-ascii'='APP_SERIAL_PROTOCOL:'}
    $passed=if($case -eq 'release'){$null -eq $errorText -and $receipt.released_ms -eq 50001 -and
        $receipt.protocol -ceq $(if($RunningTiming){'metrics-cts-phase-v1'}else{'reference-cts-phase-v2'}) -and
        $receipt.performance_sample -eq [bool]$RunningTiming -and $receipt.hold_requested_ms -eq 50000 -and
        $receipt.release_deadline_ms -eq 55000 -and $receipt.reply_deadline_ms -eq 3000}else{
        $null -ne $errorText -and $errorText.Contains($expected[$case])}
    if(Test-Path -LiteralPath $wire){
        $records=@(Get-Content -LiteralPath $wire -Encoding UTF8 | ForEach-Object {$_ | ConvertFrom-Json})
        if(@($records | Where-Object {$_.phase -like '*tx-*'}).Count -ne 0){$passed=$false}
    }
    $results.Add([ordered]@{case=$case;passed=[bool]$passed;error=$errorText;receipt=$receipt})
}
$artifact=[ordered]@{passed=(@($results | Where-Object {!$_.passed}).Count -eq 0);tests=$results.Count;cases=@($results.ToArray());running_timing=[bool]$RunningTiming;
    hardware_access=$false;CPU_runs=0;synthetic_only=$true;complete_goal=$false}
$artifact | ConvertTo-Json -Depth 6 | Out-File -LiteralPath (Join-Path $run 'result.json') -Encoding utf8 -NoClobber
Write-Host ('CTS gate tests: '+$artifact.tests+' passed='+$artifact.passed)
Write-Host ('Artifacts: '+$run)
if(!$artifact.passed){exit 1}
