. (Join-Path $PSScriptRoot 'app_health.ps1')

function New-AppPressureState($Health) {
    Assert-AppHealth ($Health.Mode -ceq 'protected-reference' -and !$Health.Pending -and $Health.ExpectedRoles.Count -eq 5) 'Pressure requires idle reference health parser'
    [pscustomobject]@{Health=$Health;Remaining=0;Deadline=[long]0;Started=[long]0;Bursts=[long]0;Failure=$null;
        FirstLogDrops=$null;LastLogDrops=$null;LogDropDelta=[uint64]0;CommandQueuePeak=[uint32]0;TxPendingPeak=[uint32]0;DebugStimulusStarted=$false;TxPauseStarted=$false}
}

function Start-AppPressureBurst($State,[long]$NowMs) {
    Assert-AppHealth (!$State.Failure -and $State.Remaining -eq 0 -and !$State.Health.Pending) 'Pressure burst overlaps or is poisoned'
    Start-AppHealthStat $State.Health $NowMs 3000
    $State.Started=$NowMs;$State.Deadline=$NowMs+3000;$State.Remaining=4
}

function Receive-AppPressureLine($State,[AllowEmptyString()][string]$Line,[long]$NowMs) {
    try {
        Assert-AppHealth (!$State.Failure) 'Pressure observation already failed'
        $Line=Convert-AppSerialLine $Line -Mode protected-reference
        if($Line.StartsWith('health_sample:')) {
            Assert-AppHealthTime $State.Health $NowMs
            $r=Convert-AppHealthFields $Line 'health_sample:' @('known','unknown','stale','oldest_age','steps','log_drop')
            foreach($key in @('known','unknown','stale','steps','log_drop')){$r[$key]=Convert-AppHealthNumber $r[$key]}
            $r.oldest_age=Convert-AppHealthNumber $r.oldest_age 'ms'
            Assert-AppHealth ($r.known -eq 5 -and $r.unknown -eq 0 -and $r.stale -eq 0 -and $r.oldest_age -le 10000 -and
                $r.steps -eq 8 -and $r.log_drop -lt [uint32]::MaxValue) 'Invalid pressure sample or saturated drop counter'
            if($null -ne $State.LastLogDrops) {
                Assert-AppHealth ($r.log_drop -ge $State.LastLogDrops) 'Pressure diagnostic drops moved backwards'
                $delta=[uint64]$r.log_drop-[uint64]$State.LastLogDrops
                $State.LogDropDelta+=$delta
            } else {$State.FirstLogDrops=$r.log_drop}
            $State.LastLogDrops=$r.log_drop
            $State.Health.Sample=$r;$State.Health.Samples++
            return 'sample'
        }
        $kind=Receive-AppHealthLine $State.Health $Line $NowMs
        if($kind -eq 'stat-complete') {
            Assert-AppHealth ($State.Remaining -gt 0) 'Unexpected pressure STAT completion'
            $header=$State.Health.LastStat
            Assert-AppHealth ($header.queue -le 8 -and $header.tx_pending -le 1024 -and $header.rx_pending -le 256) 'Pressure queue occupancy exceeds capacity'
            $State.CommandQueuePeak=[Math]::Max($State.CommandQueuePeak,[uint32]$header.queue)
            $State.TxPendingPeak=[Math]::Max($State.TxPendingPeak,[uint32]$header.tx_pending)
            $State.Remaining--
            if($State.Remaining -gt 0) {
                Assert-AppHealth ($NowMs -lt $State.Deadline) 'Pressure burst reached shared deadline'
                Start-AppHealthStat $State.Health $NowMs ([int]($State.Deadline-$NowMs))
            } else {$State.Bursts++}
        }
        return $kind
    } catch {
        $State.Failure=$_.Exception.Message;$State.Health.Failure=$_.Exception.Message;throw
    }
}

function Invoke-AppPressureBurst {
    param($State,$Serial,$Clock,[string]$WireLog,[string]$FrameLog,[string]$BurstLog,$LogWriter=$null,$LogLines=$null)
    Start-AppPressureBurst $State $Clock.ElapsedMilliseconds
    $before=$State.Health.Frames
    $bytes=[Text.Encoding]::ASCII.GetBytes("STAT`nSTAT`nSTAT`nSTAT`n")
    try {
        Add-AppSerialRecord -Path $WireLog -Endpoint app -Phase pressure-tx-attempt -Text ([Convert]::ToBase64String($bytes)) -Encoding base64
        $Serial.Write($bytes,0,$bytes.Length)
        Add-AppSerialRecord -Path $WireLog -Endpoint app -Phase pressure-tx-written -Text ([Convert]::ToBase64String($bytes)) -Encoding base64
        while($State.Remaining -gt 0) {
            Assert-AppHealth ($Clock.ElapsedMilliseconds -lt $State.Deadline) 'Pressure four-STAT deadline; no replay'
            try {$line=Read-AppSerialLine -Serial $Serial -Path $WireLog}
            catch [TimeoutException] {Assert-AppHealthTime $State.Health $Clock.ElapsedMilliseconds;continue}
            $line=Convert-AppSerialLine $line -Mode protected-reference
            if($null -ne $LogLines){[void]$LogLines.Add($line)}
            if($null -ne $LogWriter){$LogWriter.WriteLine($line);$LogWriter.Flush()}
            $kind=Receive-AppPressureLine $State $line $Clock.ElapsedMilliseconds
            Assert-AppHealth ($kind -ne 'basic-reply') 'Unsolicited reply during pressure burst'
            if($kind -eq 'stat-complete') {
                $State.Health.LastFrame | ConvertTo-Json -Depth 8 -Compress | Add-Content -LiteralPath $FrameLog -Encoding UTF8
            }
        }
        $record=[ordered]@{index=$State.Bursts;start_ms=$State.Started;deadline_ms=$State.Deadline;
            completed_ms=$Clock.ElapsedMilliseconds;frames=($State.Health.Frames-$before);bytes_written=$bytes.Length}
        Assert-AppHealth ($record.frames -eq 4 -and $record.completed_ms -lt $record.deadline_ms) 'Pressure burst incomplete/late'
        $record | ConvertTo-Json -Compress | Add-Content -LiteralPath $BurstLog -Encoding UTF8
        return $record
    } catch {
        $State.Failure=$_.Exception.Message;$State.Health.Failure=$_.Exception.Message;throw
    }
}

function Wait-AppTxPauseGate {
    param($State,$Clock,[string]$GatePath,[string]$GateToken)
    Assert-AppHealth (!$State.Failure -and !$State.TxPauseStarted -and !$State.DebugStimulusStarted -and
        $State.Bursts -eq 1 -and $State.Remaining -eq 0 -and !$State.Health.Pending) 'TX pause requires one completed burst and cannot replay'
    Assert-AppHealth ($GatePath -and $GateToken -cmatch '^[0-9a-f]{32}$') 'TX pause requires its owned gate'
    $State.TxPauseStarted=$true
    $start=[long]$Clock.ElapsedMilliseconds
    try {
        while($true) {
            $now=[long]$Clock.ElapsedMilliseconds
            Assert-AppHealth ($now -ge $start -and $now -lt $start+5000) 'TX pause arm gate deadline'
            if([IO.File]::Exists($GatePath)) {
                $content=''
                try {$content=[IO.File]::ReadAllText($GatePath).TrimEnd([char[]]"`r`n")} catch [IO.IOException] {}
                if($content) {
                    Assert-AppHealth ($content -ceq ('debug-tx-pause-v1|'+$GateToken)) 'TX pause gate identity differs'
                    return [ordered]@{protocol='debug-tx-pause-v1';gate_token=$GateToken;gate_wait_start_ms=$start;
                        gate_seen_ms=$now;after_completed_bursts=1;next_burst_index=2;input_bytes=20;commands=4;
                        reply_deadline_ms=3000;writes_added=0;retries=0;performance_sample=$false}
                }
            }
            Start-Sleep -Milliseconds 10
        }
    } catch {$State.Failure=$_.Exception.Message;$State.Health.Failure=$_.Exception.Message;throw}
}

function Wait-AppCtsRelease {
    param($State,$Clock,$Serial,[string]$WireLog,[string]$GatePath,[string]$GateToken,$LogWriter=$null,$LogLines=$null,[switch]$RunningTiming)
    Assert-AppHealth (!$State.Failure -and !$State.TxPauseStarted -and !$State.DebugStimulusStarted -and
        $State.Bursts -eq 1 -and $State.Remaining -eq 0 -and !$State.Health.Pending) 'CTS hold requires one completed burst and no outstanding request'
    $root=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../../runs'))+[IO.Path]::DirectorySeparatorChar
    $gate=[IO.Path]::GetFullPath($GatePath)
    Assert-AppHealth ($gate.StartsWith($root,[StringComparison]::OrdinalIgnoreCase) -and
        [IO.Path]::GetFileName($gate) -ceq 'cts.released' -and $GateToken -cmatch '^[0-9a-f]{32}$' -and
        ![IO.File]::Exists($gate) -and ![IO.File]::Exists($gate+'.ready') -and
        ![IO.File]::Exists($gate+'.ready.pending') -and
        $Serial.ReadTimeout -eq 50 -and $Serial.WriteTimeout -eq 3000) 'CTS gate/serial ownership invalid'
    $start=[long]$Clock.ElapsedMilliseconds
    try {
        $file=[IO.File]::Open($gate+'.ready.pending',[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::Read)
        try {
            $bytes=[Text.Encoding]::ASCII.GetBytes('reference-cts-ready-v1|'+$GateToken+"`n")
            $file.Write($bytes,0,$bytes.Length)
        } finally {$file.Dispose()}
        [IO.File]::Move($gate+'.ready.pending',$gate+'.ready')
        Add-AppSerialRecord -Path $WireLog -Endpoint app -Phase cts-ready -Text $GateToken -Encoding ascii `
            -Scope 'No command outstanding; metadata, not a serial write'
        while($true) {
            $now=[long]$Clock.ElapsedMilliseconds
            Assert-AppHealth ($now -ge $start -and $now -lt $start+55000) 'CTS release gate deadline; no replay'
            Assert-AppHealthTime $State.Health $now
            if([IO.File]::Exists($gate)) {
                $content=[IO.File]::ReadAllText($gate)
                Assert-AppHealth ($content -ceq ('reference-cts-released-v1|'+$GateToken+"`n")) 'CTS release gate identity differs'
                Assert-AppHealth ($now-$start -ge 50000) 'CTS released before fixed hold interval'
                Add-AppSerialRecord -Path $WireLog -Endpoint app -Phase cts-released -Text $GateToken -Encoding ascii `
                    -Scope 'Owned hardware cleanup reported; metadata, not a serial write'
                $receipt=[ordered]@{protocol='reference-cts-phase-v2';gate_token=$GateToken;ready_ms=$start;released_ms=$now;
                    hold_requested_ms=50000;release_deadline_ms=55000;after_completed_bursts=1;next_burst_index=2;
                    outstanding_requests=0;input_bytes_during_hold=0;reply_deadline_ms=3000;retries=0;performance_sample=$false}
                if($RunningTiming) {
                    $receipt.protocol='metrics-cts-phase-v1';$receipt.performance_sample=$true
                    $receipt['cpu_halt_requested']=$false
                }
                return $receipt
            }
            try {$line=Read-AppSerialLine -Serial $Serial -Path $WireLog}
            catch [TimeoutException] {continue}
            $line=Convert-AppSerialLine $line -Mode protected-reference
            if($null -ne $LogLines){[void]$LogLines.Add($line)}
            if($null -ne $LogWriter){$LogWriter.WriteLine($line);$LogWriter.Flush()}
            $kind=Receive-AppPressureLine $State $line $Clock.ElapsedMilliseconds
            Assert-AppHealth ($kind -in @('health','sample','background','diagnostic-unaccepted')) 'Unsolicited reply during CTS no-request hold'
        }
    } catch {$State.Failure=$_.Exception.Message;$State.Health.Failure=$_.Exception.Message;throw}
}

function Invoke-AppDebugBackpressureStimulus {
    param($State,$Serial,$Clock,[string]$WireLog,[string]$GatePath,[string]$GateToken,$LogWriter=$null,$LogLines=$null)
    Assert-AppHealth (!$State.Failure -and !$State.DebugStimulusStarted -and $State.Bursts -eq 1 -and $State.Remaining -eq 0 -and !$State.Health.Pending) 'Debug stimulus requires one complete ordinary burst and cannot replay'
    Assert-AppHealth ($GatePath -and $GateToken -cmatch '^[0-9a-f]{32}$') 'Debug stimulus requires an owned arm gate'
    $State.DebugStimulusStarted=$true
    $gateStart=[long]$Clock.ElapsedMilliseconds
    $gateDeadline=$gateStart+5000
    $armed=$false
    try {
        while(!$armed) {
            Assert-AppHealth ($Clock.ElapsedMilliseconds -lt $gateDeadline) 'Debug stimulus arm gate deadline'
            if([IO.File]::Exists($GatePath)) {
                $content=''
                try {$content=[IO.File]::ReadAllText($GatePath).TrimEnd([char[]]"`r`n")}
                catch [IO.IOException] {}
                if($content) {
                    Assert-AppHealth ($content -ceq ('debug-unknown-pressure-v1|'+$GateToken)) 'Debug stimulus arm gate identity differs'
                    $armed=$true
                }
            }
            if(!$armed){Start-Sleep -Milliseconds 10}
        }
    } catch {$State.Failure=$_.Exception.Message;$State.Health.Failure=$_.Exception.Message;throw}
    $start=[long]$Clock.ElapsedMilliseconds
    $deadline=$start+3000
    $count=0
    $bytes=[Text.Encoding]::ASCII.GetBytes(('?'+"`n")*256)
    try {
        Add-AppSerialRecord -Path $WireLog -Endpoint app -Phase debug-backpressure-tx-attempt -Text ([Convert]::ToBase64String($bytes)) -Encoding base64
        $Serial.Write($bytes,0,$bytes.Length)
        Add-AppSerialRecord -Path $WireLog -Endpoint app -Phase debug-backpressure-tx-written -Text ([Convert]::ToBase64String($bytes)) -Encoding base64
        while($count -lt 256) {
            Assert-AppHealth ($Clock.ElapsedMilliseconds -lt $deadline) 'Debug stimulus shared deadline; no replay'
            try {$line=Read-AppSerialLine -Serial $Serial -Path $WireLog}
            catch [TimeoutException] {Assert-AppHealthTime $State.Health $Clock.ElapsedMilliseconds;continue}
            $line=Convert-AppSerialLine $line -Mode protected-reference
            Assert-AppHealth ($Clock.ElapsedMilliseconds -lt $deadline) 'Debug stimulus reply reached deadline'
            if($null -ne $LogLines){[void]$LogLines.Add($line)}
            if($null -ne $LogWriter){$LogWriter.WriteLine($line);$LogWriter.Flush()}
            if($line -ceq 'ERR unknown') {$count++;continue}
            $kind=Receive-AppPressureLine $State $line $Clock.ElapsedMilliseconds
            Assert-AppHealth ($kind -in @('health','sample','background','diagnostic-unaccepted')) 'Unexpected reply during Debug stimulus'
        }
        return [ordered]@{protocol='debug-unknown-pressure-v1';commands=256;bytes_written=$bytes.Length;
            expected_error_replies=$count;start_ms=$start;deadline_ms=$deadline;completed_ms=$Clock.ElapsedMilliseconds;
            input_base64=[Convert]::ToBase64String($bytes);gate_token=$GateToken;gate_wait_start_ms=$gateStart;gate_seen_ms=$start;
            retries=0;wire_timing_proven=$false;backpressure_proven=$false}
    } catch {
        $State.Failure=$_.Exception.Message;$State.Health.Failure=$_.Exception.Message;throw
    }
}
