Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
. (Join-Path $root 'scripts/lib/app_pressure.ps1')
$run=Join-Path $root ('runs/app-pressure-tests/'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'-'+[guid]::NewGuid().ToString('N').Substring(0,6))
[void][IO.Directory]::CreateDirectory($run)
$checks=[Collections.Generic.List[object]]::new();$completed=$false
function Require($Value,[string]$Message){if(!$Value){throw $Message}}
function Check([string]$Name,[scriptblock]$Body){
    try{& $Body;$checks.Add([ordered]@{name=$Name;passed=$true});Write-Host "PASS $Name"}
    catch{$checks.Add([ordered]@{name=$Name;passed=$false;error=$_.Exception.Message});throw}
}
function Reject([scriptblock]$Body){
    $caught=$false;try{& $Body}catch{Require ($_.Exception.Message -match 'APP_HEALTH:|APP_SERIAL_PROTOCOL:|synthetic write') "Wrong rejection: $_";$caught=$true}
    Require $caught 'Invalid pressure observation accepted'
}
function State {New-AppPressureState (New-AppHealthSession -Mode protected-reference)}
$header='STAT uptime=15000ms reset=software wd=true feeds=60 live=5 hb=4 stale=0 stack_warn=0 rx=100 tx=200 rxov=0 txov=0 rxerr=0 txerr=0 txrec=0 rx_pending=0 tx_pending=900 line_drop=0 cmd_drop=0 queue=2'
$sample='health_sample: known=5 unknown=0 stale=0 oldest_age=4000ms steps=8 log_drop=0'
$tasks=@(
    'TASK pid=0 state=Ready prio=7/7 runtime=1 stack_used=40/128w stack_free_low=88w hb=false age=15000 timeout=0 stale=false warn=false',
    'TASK pid=3 state=Running prio=1/1 runtime=1 stack_used=116/1016w stack_free_low=900w hb=true age=0 timeout=1000 stale=false warn=false',
    'TASK pid=5 state=Blocked prio=2/2 runtime=1 stack_used=104/504w stack_free_low=400w hb=true age=100 timeout=1000 stale=false warn=false',
    'TASK pid=2 state=Sleeping prio=3/3 runtime=1 stack_used=104/504w stack_free_low=400w hb=true age=1000 timeout=1000 stale=false warn=false',
    'TASK pid=1 state=Sleeping prio=4/4 runtime=1 stack_used=216/1016w stack_free_low=800w hb=true age=10 timeout=1000 stale=false warn=false')
function Frame($s,[long]$now=1,[string]$text=$header){
    [void](Receive-AppPressureLine $s $text $now)
    foreach($t in $tasks){[void](Receive-AppPressureLine $s $t $now)}
}
class PressureSerial {
    [object]$Clock
    [string[]]$Lines
    [int]$Index=0
    [int]$Writes=0
    [bool]$FailWrite=$false
    [byte[]]$Sent
    [Text.Encoding]$Encoding=[Text.Encoding]::GetEncoding(28591)
    [void]Write([byte[]]$bytes,[int]$offset,[int]$count){
        $this.Writes++;$this.Clock.ElapsedMilliseconds++
        if($this.FailWrite){throw [IO.IOException]::new('synthetic write failure')}
        $this.Sent=$bytes[$offset..($offset+$count-1)]
    }
    [string]ReadLine(){
        $this.Clock.ElapsedMilliseconds++
        if($this.Index -ge $this.Lines.Length){$this.Clock.ElapsedMilliseconds+=3000;throw [TimeoutException]::new()}
        return $this.Lines[$this.Index++]
    }
}
try {
    Check 'single-shared-deadline-four-complete-five-role-frames' {
        $s=State;Start-AppPressureBurst $s 0
        for($i=0;$i -lt 4;$i++){Frame $s ($i+1);if($i -lt 3){Require ($s.Health.Pending.Deadline -eq 3000) 'Deadline renewed'}}
        Require ($s.Bursts -eq 1 -and $s.Remaining -eq 0 -and $s.Health.Frames -eq 4 -and !$s.Health.Pending) 'Missing complete burst'
        Require ($s.TxPendingPeak -eq 900 -and $s.CommandQueuePeak -eq 2) 'Occupancy not retained'
    }
    foreach($start in @([long]3599999,[long]3600000,[long]7200000)) {
        Check "long-run-shared-deadline-$start" {
            $s=State;Start-AppPressureBurst $s $start
            for($i=0;$i -lt 4;$i++){Frame $s ($start+2999)}
            Require ($s.Bursts -eq 1 -and $s.Remaining -eq 0) 'Long-run burst lost a frame'
            Require ($s.Deadline -eq $start+3000) 'Long-run deadline changed'
            $late=State;Start-AppPressureBurst $late $start
            Reject {Frame $late ($start+3000)}
        }
    }
    Check 'header-alone-and-four-task-prefix-never-complete' {
        $s=State;Start-AppPressureBurst $s 0
        [void](Receive-AppPressureLine $s $header 1)
        foreach($t in $tasks[0..3]){[void](Receive-AppPressureLine $s $t 2)}
        Require ($s.Remaining -eq 4 -and $s.Health.Frames -eq 0) 'Partial frame completed'
        Reject {Receive-AppPressureLine $s $tasks[4] 3000}
    }
    foreach($time in @(2999,3000,3001)) {
        Check "whole-burst-boundary-$time" {
            $s=State;Start-AppPressureBurst $s 0
            if($time -lt 3000){for($i=0;$i -lt 4;$i++){Frame $s $time};Require ($s.Bursts -eq 1) 'D-1 rejected'}
            else{Reject {Frame $s $time}}
        }
    }
    Check 'new-pending-frame-retains-original-burst-deadline' {
        $s=State;Start-AppPressureBurst $s 0;Frame $s 100
        Require ($s.Remaining -eq 3 -and $s.Health.Pending.Deadline -eq 3000) 'Per-frame extension'
        Reject {Frame $s 3000}
    }
    Check 'overlap-cannot-register-a-second-burst' {$s=State;Start-AppPressureBurst $s 0;Reject {Start-AppPressureBurst $s 1};Require ($s.Remaining -eq 4) 'Overlap changed owner'}
    Check 'duplicate-header-poisons-without-retry' {
        $s=State;Start-AppPressureBurst $s 0;[void](Receive-AppPressureLine $s $header 1)
        Reject {Receive-AppPressureLine $s $header 2};Reject {Start-AppPressureBurst $s 3}
    }
    Check 'extra-full-frame-after-four-is-unsolicited' {
        $s=State;Start-AppPressureBurst $s 0;for($i=0;$i -lt 4;$i++){Frame $s 1};Reject {Frame $s 2}
    }
    foreach($kind in @('duplicate-role','sender','task-before-header','error','basic','control','queue','tx-capacity','rx-error')) {
        Check "reject-$kind" {
            $s=State;Start-AppPressureBurst $s 0
            switch($kind){
                'duplicate-role' {[void](Receive-AppPressureLine $s $header 1);[void](Receive-AppPressureLine $s $tasks[0] 1);Reject {Receive-AppPressureLine $s $tasks[0] 2}}
                'sender' {Reject {Receive-AppPressureLine $s ($tasks[4].Replace('4/4','5/5')) 1}}
                'task-before-header' {Reject {Receive-AppPressureLine $s $tasks[0] 1}}
                'error' {Reject {Receive-AppPressureLine $s 'ERR unknown' 1}}
                'basic' {Reject {Receive-AppPressureLine $s 'PONG' 1}}
                'control' {Reject {Receive-AppPressureLine $s "STA`0T" 1}}
                'queue' {Reject {Frame $s 1 ($header.Replace('queue=2','queue=9'))}}
                'tx-capacity' {Reject {Frame $s 1 ($header.Replace('tx_pending=900','tx_pending=1025'))}}
                'rx-error' {Reject {Frame $s 1 ($header.Replace('rxerr=0','rxerr=1'))}}
            }
        }
    }
    Check 'pressure-preserves-real-diagnostic-drops-normal-still-rejects' {
        $s=State;[void](Receive-AppPressureLine $s $sample 1)
        [void](Receive-AppPressureLine $s ($sample.Replace('log_drop=0','log_drop=3')) 2)
        Require ($s.LogDropDelta -eq 3 -and $s.Health.Sample.log_drop -eq 3 -and $s.Health.Samples -eq 2) 'Diagnostic loss erased'
        Reject {Receive-AppHealthLine (New-AppHealthSession -Mode protected-reference) ($sample.Replace('log_drop=0','log_drop=3')) 2}
    }
    foreach($value in @('4294967295','4294967296','-1','01')) {
        Check "reject-drop-counter-$value" {$s=State;Reject {Receive-AppPressureLine $s ($sample.Replace('log_drop=0',"log_drop=$value")) 1}}
    }
    Check 'saturating-producer-counter-cannot-wrap-backwards' {
        $s=State;[void](Receive-AppPressureLine $s ($sample.Replace('log_drop=0','log_drop=4294967294')) 1)
        Reject {Receive-AppPressureLine $s ($sample.Replace('log_drop=0','log_drop=1')) 2}
    }
    Check 'backwards-host-clock-refused' {$s=State;[void](Receive-AppPressureLine $s $sample 10);Reject {Receive-AppPressureLine $s $sample 9}}
    Check 'pressure-does-not-accept-old-six-role-session' {Reject {
        $session=New-AppHealthSession
        $session.ExpectedRoles+='retired'
        New-AppPressureState $session
    }}
    foreach($scenario in @('success','write-failure','missing-tail')) {
        Check "owned-single-write-$scenario" {
            $s=State;$clock=[pscustomobject]@{ElapsedMilliseconds=[long]0};$serial=[PressureSerial]::new();$serial.Clock=$clock
            $serial.Lines=@(for($i=0;$i -lt 4;$i++){$header;$tasks})
            if($scenario -eq 'write-failure'){$serial.FailWrite=$true}
            if($scenario -eq 'missing-tail'){$serial.Lines=$serial.Lines[0..($serial.Lines.Length-2)]}
            $invoke={Invoke-AppPressureBurst $s $serial $clock "$run/$scenario-wire.jsonl" "$run/$scenario-frames.jsonl" "$run/$scenario-bursts.jsonl"}
            if($scenario -eq 'success'){
                $lines=[Collections.Generic.List[string]]::new();$writer=[IO.StringWriter]::new()
                $r=Invoke-AppPressureBurst $s $serial $clock "$run/$scenario-wire.jsonl" "$run/$scenario-frames.jsonl" "$run/$scenario-bursts.jsonl" $writer $lines
                Require ($lines.Count -eq 24 -and $writer.ToString().Contains('tx_pending=900')) 'Burst body omitted from summary/session log'
                $writer.Dispose()
                Require ($r.frames -eq 4 -and $r.bytes_written -eq 20) 'Incomplete actual helper result'
                Require ([Text.Encoding]::ASCII.GetString($serial.Sent) -ceq "STAT`nSTAT`nSTAT`nSTAT`n") 'Not a four-command single write'
            }else{Reject $invoke;Reject {Start-AppPressureBurst $s $clock.ElapsedMilliseconds}}
            Require ($serial.Writes -eq 1) 'Pressure input replayed'
        }
    }
    foreach($scenario in @('success','missing-tail','wrong-reply','write-failure','nonzero-start','foreign-gate')) {
        Check "debug-stimulus-single-write-$scenario" {
            $s=State;Start-AppPressureBurst $s 0;for($i=0;$i -lt 4;$i++){Frame $s 1}
            $clock=[pscustomobject]@{ElapsedMilliseconds=[long]1};$serial=[PressureSerial]::new();$serial.Clock=$clock
            $serial.Lines=@(for($i=0;$i -lt 256;$i++){'ERR unknown'})
            if($scenario -eq 'missing-tail'){$serial.Lines=$serial.Lines[0..254]}
            if($scenario -eq 'wrong-reply'){$serial.Lines[2]='ERR other'}
            if($scenario -eq 'write-failure'){$serial.FailWrite=$true}
            if($scenario -eq 'nonzero-start'){$clock.ElapsedMilliseconds=2744}
            $token='0123456789abcdef0123456789abcdef';$gate=Join-Path $run ($scenario+'-armed')
            $actual=if($scenario -eq 'foreign-gate'){'bad-token'}else{$token}
            [IO.File]::WriteAllText($gate,'debug-unknown-pressure-v1|'+$actual)
            $invoke={Invoke-AppDebugBackpressureStimulus -State $s -Serial $serial -Clock $clock -WireLog "$run/$scenario-debug.jsonl" -GatePath $gate -GateToken $token}
            if($scenario -eq 'success' -or $scenario -eq 'nonzero-start') {
                $r=& $invoke
                Require ($r.commands -eq 256 -and $r.expected_error_replies -eq 256 -and $r.bytes_written -eq 512) 'Debug stimulus accounting differs'
                Require ([Text.Encoding]::ASCII.GetString($serial.Sent) -ceq (('?'+"`n")*256)) 'Debug stimulus payload changed'
                Require ($s.Bursts -eq 1 -and $s.Health.Frames -eq 4 -and !$r.backpressure_proven) 'Stimulus changed ordinary accounting or claimed hardware proof'
                Reject $invoke
            } else {Reject $invoke;Reject $invoke}
            Require ($serial.Writes -eq $(if($scenario -eq 'foreign-gate'){0}else{1})) 'Debug stimulus replayed or wrote before gate'
        }
    }
    Check 'debug-stimulus-shared-deadline-does-not-renew' {
        $s=State;Start-AppPressureBurst $s 0;for($i=0;$i -lt 4;$i++){Frame $s 1}
        $clock=[pscustomobject]@{ElapsedMilliseconds=[long]1};$serial=[PressureSerial]::new();$serial.Clock=$clock
        $serial.Lines=@('ERR unknown')
        $token='0123456789abcdef0123456789abcdef';$gate=Join-Path $run 'late-armed'
        [IO.File]::WriteAllText($gate,'debug-unknown-pressure-v1|'+$token)
        $serial|Add-Member -MemberType ScriptMethod -Name ReadLine -Force -Value {$this.Clock.ElapsedMilliseconds=3001;return 'ERR unknown'}
        Reject {Invoke-AppDebugBackpressureStimulus $s $serial $clock "$run/late-debug.jsonl" $gate $token}
        Require ($serial.Writes -eq 1 -and $s.Failure) 'Late debug reply accepted or replayed'
    }
    Check 'debug-stimulus-without-complete-first-burst-never-writes' {
        $s=State;$clock=[pscustomobject]@{ElapsedMilliseconds=[long]0};$serial=[PressureSerial]::new();$serial.Clock=$clock
        Reject {Invoke-AppDebugBackpressureStimulus $s $serial $clock "$run/no-first-debug.jsonl" 'unused' '0123456789abcdef0123456789abcdef'}
        Require ($serial.Writes -eq 0) 'Input sent before ordinary baseline'
    }
    Check 'debug-stimulus-arm-timeout-never-sends-or-replays' {
        $s=State;Start-AppPressureBurst $s 0;for($i=0;$i -lt 4;$i++){Frame $s 1}
        $clock=[pscustomobject]@{Now=[long]0}
        $clock|Add-Member -MemberType ScriptProperty -Name ElapsedMilliseconds -Value {$this.Now+=1000;return $this.Now}
        $serial=[PressureSerial]::new();$serial.Clock=$clock
        Reject {Invoke-AppDebugBackpressureStimulus $s $serial $clock "$run/unarmed-debug.jsonl" "$run/not-published" '0123456789abcdef0123456789abcdef'}
        Require ($serial.Writes -eq 0 -and $s.Failure) 'Input sent without an armed gate'
    }
    foreach($extra in @(@('-DebugBackpressureStimulus'),@('-DebugBackpressureGate','not-used'),
        @('-DebugBackpressureStimulus','-DebugBackpressureGate','not-used','-DebugBackpressureToken','0123456789abcdef0123456789abcdef'))) {
        Check ('debug-stimulus-invalid-config-'+$extra.Count) {
            $arguments=@('-NoProfile','-ExecutionPolicy','Bypass','-File',"$root/scripts/test/soak_default_app.ps1",'-Port','not-opened')+$extra
            $savedPreference=$ErrorActionPreference
            try {$ErrorActionPreference='Continue';$output=& powershell @arguments 2>&1 | Out-String;$code=$LASTEXITCODE}
            finally {$ErrorActionPreference=$savedPreference}
            Require ($code -ne 0 -and $output -match 'APP_PRESSURE_CONFIG:') 'Invalid stimulus configuration reached device setup'
        }
    }
    Check 'native-full-rx-tx-and-command-capacity-is-accepted' {
        $s=State;Start-AppPressureBurst $s 0
        $full=$header.Replace('rx_pending=0','rx_pending=256').Replace('tx_pending=900','tx_pending=1024').Replace('queue=2','queue=8')
        for($i=0;$i -lt 4;$i++){Frame $s 1 $full}
        Require ($s.Bursts -eq 1 -and $s.TxPendingPeak -eq 1024 -and $s.CommandQueuePeak -eq 8) 'Exact capacity rejected'
    }
    foreach($value in @(257,1024,1025)) {
        Check "reject-native-rx-capacity-$value-before-frame-completion" {
            $s=State;Start-AppPressureBurst $s 0
            Reject {Receive-AppPressureLine $s $header.Replace('rx_pending=0',"rx_pending=$value") 1}
            Require ($s.Health.Frames -eq 0 -and $s.Remaining -eq 4 -and $s.Failure) 'Invalid capacity completed a frame or failed to poison'
            Reject {Start-AppPressureBurst $s 2}
        }
    }
    foreach($scenario in @('success','foreign-gate','no-first','timeout')) {
        Check "tx-pause-gate-keeps-original-four-stat-$scenario" {
            $s=State
            if($scenario -ne 'no-first'){Start-AppPressureBurst $s 0;for($i=0;$i -lt 4;$i++){Frame $s 1}}
            $clock=[pscustomobject]@{ElapsedMilliseconds=[long]2}
            if($scenario -eq 'timeout') {
                $clock=[pscustomobject]@{Now=[long]0}
                $clock|Add-Member -MemberType ScriptProperty -Name ElapsedMilliseconds -Value {$this.Now+=1000;return $this.Now}
            }
            $serial=[PressureSerial]::new();$serial.Clock=$clock
            $gate="$run/tx-pause-$scenario.armed";$token='0123456789abcdef0123456789abcdef'
            if($scenario -ne 'timeout') {
                $actual=if($scenario -eq 'foreign-gate'){'bad'}else{$token}
                [IO.File]::WriteAllText($gate,'debug-tx-pause-v1|'+$actual)
            }
            $invoke={Wait-AppTxPauseGate $s $clock $gate $token}
            if($scenario -eq 'success') {
                $r=& $invoke
                Require ($r.input_bytes -eq 20 -and $r.commands -eq 4 -and $r.reply_deadline_ms -eq 3000 -and $r.writes_added -eq 0) 'Gate changed workload'
                Reject $invoke
                $serial.Lines=@(for($i=0;$i -lt 4;$i++){$header;$tasks})
                $b=Invoke-AppPressureBurst $s $serial $clock "$run/tx-pause-wire.jsonl" "$run/tx-pause-frames.jsonl" "$run/tx-pause-bursts.jsonl"
                Require ($b.index -eq 2 -and $b.frames -eq 4 -and $b.deadline_ms -eq $b.start_ms+3000) 'Second original burst changed'
                Require ([Text.Encoding]::ASCII.GetString($serial.Sent) -ceq "STAT`nSTAT`nSTAT`nSTAT`n") 'TX pause added or changed input'
            } else {Reject $invoke;Reject $invoke;Require ($serial.Writes -eq 0) 'Gate failure sent input'}
        }
    }
    foreach($extra in @(@('-DebugTxPause'),@('-TxPauseGate','unused'),
        @('-DebugTxPause','-TxPauseGate','unused','-TxPauseToken','bad'))) {
        Check ('tx-pause-invalid-config-'+$extra.Count) {
            $savedPreference=$ErrorActionPreference
            try {$ErrorActionPreference='Continue';$output=& powershell -NoProfile -ExecutionPolicy Bypass -File "$root/scripts/test/soak_default_app.ps1" -Port not-opened @extra 2>&1 | Out-String;$code=$LASTEXITCODE}
            finally {$ErrorActionPreference=$savedPreference}
            Require ($code -ne 0 -and $output -match 'APP_PRESSURE_CONFIG:') 'Invalid pause reached setup'
        }
    }
    $completed=$true
} finally {
    if(!$completed -and $Error.Count -gt 0){$Error[0]|Out-String|Set-Content -LiteralPath "$run/failure.log" -Encoding UTF8}
    $paths=@('scripts/lib/app_pressure.ps1','scripts/lib/app_health.ps1','scripts/lib/app_serial.ps1','scripts/test/run_app_pressure_tests.ps1')
    $hashes=@(foreach($name in $paths){@{path=$name;sha256=(Get-FileHash -LiteralPath (Join-Path $root $name)).Hash}})
    $hashes|ConvertTo-Json -Depth 4|Set-Content -LiteralPath "$run/source_hashes.json" -Encoding UTF8
    @{completed=$completed;passed=@($checks|Where-Object passed).Count;failed=@($checks|Where-Object{!$_.passed}).Count;
      checks=@($checks);hardware_access=$false;firmware_executed=$false}|ConvertTo-Json -Depth 8|Set-Content -LiteralPath "$run/result.json" -Encoding UTF8
    Write-Host "Artifacts: $run"
}
