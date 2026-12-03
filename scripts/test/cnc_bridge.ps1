param(
    [string]$Board,
    [string]$ControllerPort,
    [string]$F103Port,
    [string]$GrblPort,
    [int]$ControllerBaud = 0,
    [int]$F103Baud = 0,
    [int]$GrblBaud = 115200,
    [int]$RunMs = 6000,
    [switch]$FakeGrbl,
    [switch]$FakeStatusReplies,
    [switch]$ReadOnlyProbe,
    [switch]$AutoSafeJob,
    [string[]]$AutoJobLines = @(),
    [string]$AutoJobFile,
    [switch]$AllowReset,
    [switch]$AllowUnlock,
    [switch]$AllowMotion,
    [switch]$NoResetOnStart,
    [switch]$EnableCheckMode,
    [switch]$DisableCheckModeAfter,
    [switch]$ResetController,
    [switch]$ResetF103,
    [string]$Probe = "",
    [string]$Chip = "",
    [int]$Speed = 100,
    [int]$ControllerCommandGapMs = 120,
    [int]$F103CommandGapMs = 0,
    [int]$ControllerCommandAckMs = 800,
    [int]$F103CommandAckMs = 0,
    [ValidateRange(-1,100)][int]$ControllerCommandRetries = -1,
    [int]$F103CommandRetries = 0,
    [int]$ControllerRxGapMs = 100,
    [int]$F103RxGapMs = 0,
    [int]$BridgeResponseDelayMs = 150,
    [int]$BridgePostWriteDrainMs = 80,
    [int]$BridgeProgramEndSettleMs = 800,
    [bool]$BridgeSuppressProgramEndRx = $true,
    [int]$StartupDrainMs = 1500,
    [int]$FinalStatMs = -1,
    [string[]]$TimedControllerCommands = @(),
    [string[]]$TimedF103Commands = @(),
    [switch]$AllowRealtimeControl,
    [switch]$AllowAbort,
    [ValidateSet('app','protected-app')][string]$Mode='app',
    [string]$BuildMeta,
    [string]$OutputRoot,
    [string]$CapacityFixture,
    [string]$ControlFixture,
    [ValidateSet('hold-abort','grbl-error')][string]$ControlCase
)
Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
. (Join-Path $RepoRoot 'scripts/lib/board_profiles.ps1')
. (Join-Path $RepoRoot 'scripts/lib/app_test_image.ps1')
. (Join-Path $RepoRoot 'scripts/lib/bridge_protocol.ps1')
. (Join-Path $RepoRoot 'scripts/lib/bridge_capacity.ps1')
. (Join-Path $RepoRoot 'scripts/lib/bridge_control.ps1')
$BoardProfile = $null
if (-not [string]::IsNullOrWhiteSpace($Board)) {
    $BoardProfile=Resolve-BoardConfig $Board
}
if($Mode -eq 'protected-app' -and (!$Board -or !$FakeGrbl -or $GrblPort -or $ReadOnlyProbe -or $ResetF103 -or $F103Port)) {
    throw 'APP_IMAGE_PREFLIGHT: Protected bridge requires explicit F411 board and PC FakeGrbl only; no real/legacy GRBL path'
}
if($CapacityFixture -and ($Mode -ne 'protected-app' -or !$FakeGrbl -or $GrblPort -or $AutoSafeJob -or
    $AutoJobLines.Count -gt 0 -or $AutoJobFile -or $TimedControllerCommands.Count -gt 0 -or $TimedF103Commands.Count -gt 0 -or
    $EnableCheckMode -or $NoResetOnStart)) {
    throw 'APP_IMAGE_PREFLIGHT: CapacityFixture requires protected PC FakeGrbl only, without auto/timed/check-mode mixtures'
}
if(($ControlFixture -or $ControlCase) -and (!$ControlFixture -or !$ControlCase -or $Mode -ne 'protected-app' -or !$FakeGrbl -or
    $GrblPort -or $CapacityFixture -or $AutoSafeJob -or $AutoJobLines.Count -gt 0 -or $AutoJobFile -or $TimedControllerCommands.Count -gt 0 -or
    $TimedF103Commands.Count -gt 0 -or $EnableCheckMode -or $NoResetOnStart)) {
    throw 'APP_IMAGE_PREFLIGHT: ControlFixture and ControlCase require protected PC Fake only without other job/timed modes'
}

# Backward-compatible aliases for the original F103-only script interface.
$UsingLegacyF103Port = -not [string]::IsNullOrWhiteSpace($F103Port)
if ([string]::IsNullOrWhiteSpace($ControllerPort) -and $UsingLegacyF103Port) {
    $ControllerPort = $F103Port
}
if ($F103Baud -gt 0 -and $ControllerBaud -le 0) {
    $ControllerBaud = $F103Baud
}
if ($F103CommandGapMs -gt 0) {
    $ControllerCommandGapMs = $F103CommandGapMs
}
if ($F103CommandAckMs -gt 0) {
    $ControllerCommandAckMs = $F103CommandAckMs
}
if ($F103CommandRetries -gt 0) {
    $ControllerCommandRetries = $F103CommandRetries
}
if ($F103RxGapMs -gt 0) {
    $ControllerRxGapMs = $F103RxGapMs
}
if ($TimedF103Commands.Count -gt 0 -and $TimedControllerCommands.Count -eq 0) {
    $TimedControllerCommands = $TimedF103Commands
}
if ($ResetF103) {
    $ResetController = $true
    if ([string]::IsNullOrWhiteSpace($Chip)) {
        $Chip = 'STM32F103RC'
    }
}

if ($ControllerBaud -le 0) {
    if ($null -ne $BoardProfile -and $BoardProfile.baud) {
        $ControllerBaud = [int]$BoardProfile.baud
    } elseif ($UsingLegacyF103Port) {
        $ControllerBaud = 19200
    } else {
        $ControllerBaud = 115200
    }
}
if ([string]::IsNullOrWhiteSpace($Chip) -and $null -ne $BoardProfile) {
    $Chip = [string]$BoardProfile.chip
}
if ([string]::IsNullOrWhiteSpace($Chip)) {
    $Chip = 'STM32F103RC'
}
if($ControllerCommandRetries -lt 0){$ControllerCommandRetries=if($Mode -eq 'protected-app'){1}else{3}}
if($FinalStatMs -lt 0){$FinalStatMs=if($Mode -eq 'protected-app'){2000}else{0}}
if($Mode -eq 'protected-app' -and ($ControllerCommandRetries -ne 1 -or $ControllerCommandAckMs -le 0 -or $FinalStatMs -le 0)) {
    throw 'APP_IMAGE_PREFLIGHT: Protected bridge requires one attempt, positive ACK deadline and final snapshot window'
}
if($Mode -eq 'protected-app' -and !$PSBoundParameters.ContainsKey('FakeStatusReplies')){$FakeStatusReplies=$true}
$imageSelection=$null
$bridgeOutput=$null
$script:WireLog=$null
$script:BridgeState=$null
$script:BridgeClock=$null
$script:FinalSnapshot=$null
$script:JobCompleted=$null
$capacityPlan=$null
$script:CapacityOutputs=$null
$script:CapacityResult=$null
$script:CapacityPhase=$null
$controlPlan=$null
$script:ControlPeer=$null
$bridgeResult='incomplete'
try {
if($null -ne $BoardProfile){
    $imageSelection=Open-AppTestImage -BoardConfig $BoardProfile -Mode $Mode -BuildMeta $BuildMeta -RepoRoot $RepoRoot -Chip $Chip
} elseif($BuildMeta) {throw 'APP_IMAGE_PREFLIGHT: BuildMeta requires explicit Board'}
if($CapacityFixture){
    if($BridgeResponseDelayMs -ne 0 -or $ControllerRxGapMs -ne 0 -or $RunMs -ne 10000 -or $ControllerCommandGapMs -ne 120 -or
        $ControllerCommandAckMs -ne 800 -or !$FakeStatusReplies){throw 'APP_IMAGE_PREFLIGHT: CapacityFixture requires fixed response-delay0/RX-gap0/RunMs10000/command-gap120/ACK800/status workload'}
    $capacityPlan=Open-BridgeCapacityFixture $CapacityFixture
    $script:CapacityResult=[ordered]@{accepted=$false;case=$capacityPlan.Case;payload_bytes=$capacityPlan.Bytes;job_lines=$capacityPlan.Lines.Count;
        expected_rejections=0;before_rejection=$null;after_rejection=$null;capacity_snapshot=$null;capacity_output=$null;recovery_snapshot=$null;recovery_output=$null}
}
if($ControlFixture){
    if($BridgeResponseDelayMs -ne 0 -or $ControllerRxGapMs -ne 0 -or $RunMs -ne 10000 -or $ControllerCommandGapMs -ne 120 -or $ControllerCommandAckMs -ne 800){throw 'APP_IMAGE_PREFLIGHT: ControlFixture requires fixed response0/RXgap0/Run10000/commandgap120/ACK800 workload'}
    $controlPlan=Open-BridgeCapacityFixture $ControlFixture -Purpose control
    $script:ControlPeer=New-BridgeControlPeer $controlPlan $ControlCase
}

$Script:BridgeProgramEnded = $false

function Open-Serial {
    param(
        [string]$Port,
        [int]$Baud
    )

    $serial = New-Object System.IO.Ports.SerialPort -ArgumentList $Port, $Baud, 'None', 8, 'One'
    $serial.NewLine = "`n"
    $serial.ReadTimeout = 30
    $serial.WriteTimeout = 1000
    if($Mode -eq 'protected-app'){$serial.Encoding=[Text.Encoding]::GetEncoding(28591)}
    $serial.Open()
    if($Mode -eq 'app'){$serial.DiscardInBuffer();$serial.DiscardOutBuffer()}
    return $serial
}

function Normalize-Line {
    param([string]$Line)
    if ($null -eq $Line) {
        return ""
    }
    return (Convert-AppSerialLine -Line $Line -Mode $Mode -Style bridge)
}

function Read-AvailableLine {
    param([System.IO.Ports.SerialPort]$Serial)
    try {
        $endpoint=if($Serial.PortName -eq $ControllerPort){'controller'}else{'grbl'}
        $line = Normalize-Line -Line (Read-AppSerialLine -Serial $Serial -Path $script:WireLog -Endpoint $endpoint)
        if ([string]::IsNullOrWhiteSpace($line)) {
            return $null
        }
        return $line
    } catch [System.TimeoutException] {
        return $null
    }
}

function Initialize-ProtectedBridgeEpoch($Controller) {
    $warmup=$script:BridgeClock.ElapsedMilliseconds+[Math]::Max(0,$StartupDrainMs)
    while($script:BridgeClock.ElapsedMilliseconds -lt $warmup){
        $line=Read-AvailableLine $Controller
        if($null -ne $line){Write-Host "STARTUP $line"}
    }
    $nonce='bridge-'+[guid]::NewGuid().ToString('N')
    $command='ECHO '+$nonce
    $deadline=$script:BridgeClock.ElapsedMilliseconds+$ControllerCommandAckMs
    Write-AppSerialCommand -Serial $Controller -Path $script:WireLog -Endpoint controller -Command $command -Mode protected-app
    while($script:BridgeClock.ElapsedMilliseconds -lt $deadline){
        $line=Read-AvailableLine $Controller
        if($null -eq $line){continue}
        Assert-BridgeCapacity ($script:BridgeClock.ElapsedMilliseconds -lt $deadline) 'Bridge epoch reply reached deadline'
        Write-Host "STARTUP $line"
        if(Test-AppSerialReply -Command $command -Line $line){
            Add-AppSerialRecord $script:WireLog controller epoch-established $nonce protocol
            $script:BridgeState=New-BridgeProtocol
            return
        }
    }
    throw 'BRIDGE_PROTOCOL: Unique ECHO epoch barrier timed out; no startup CNCOUT forwarded'
}

function Send-ControllerCommand {
    param(
        [System.IO.Ports.SerialPort]$Controller,
        [string]$Command,
        [string]$ExpectedReply='OK'
    )
    Write-Host "HOST->CTRL $Command"
    if ($Command -match '^CNC\s+(CLEAR|START)') {
        $Script:BridgeProgramEnded = $false
    }
    $token=$null
    if($Mode -eq 'protected-app'){$token=Add-BridgeProtocolCommand -State $script:BridgeState -Command $Command -NowMs $script:BridgeClock.ElapsedMilliseconds -TimeoutMs $ControllerCommandAckMs -ExpectedReply $ExpectedReply}
    try {Write-AppSerialCommand -Serial $Controller -Path $script:WireLog -Endpoint controller -Command $Command -Mode $Mode}
    catch {if($Mode -eq 'protected-app'){Stop-BridgeProtocol $script:BridgeState ('Write failed/uncertain: '+$_.Exception.Message)};throw}
    if ($ControllerCommandGapMs -gt 0) {
        Start-Sleep -Milliseconds $ControllerCommandGapMs
    }
    if($Mode -eq 'protected-app'){return $token}
}

function Test-RetryableControllerStatus {
    param(
        [string]$Status,
        [string]$Command
    )

    if($Mode -eq 'protected-app'){return $false}
    if ([string]::IsNullOrWhiteSpace($Status)) {
        return $true
    }

    if ($Status -eq 'ERR line_drop') {
        return $true
    }

    # Retain the legacy transport-retry policy for trusted workflows only.
    # LOAD LINE is not generally idempotent; protected paths never replay it.
    if ($Command -match '^CNC\s+LOAD\s+' -and ($Status -eq 'ERR unknown' -or $Status -eq 'ERR cnc')) {
        return $true
    }

    return $false
}

function Send-ControllerRx {
    param(
        [System.IO.Ports.SerialPort]$Controller,
        [string]$Line,
        [switch]$WaitReply
    )
    if ($Line -eq '[MSG:Pgm End]' -and $BridgeSuppressProgramEndRx) {
        Write-Host "GRBL->CTRL suppressed $Line"
        $Script:BridgeProgramEnded = $true
        if ($BridgeProgramEndSettleMs -gt 0) {
            Start-Sleep -Milliseconds $BridgeProgramEndSettleMs
        }
        return
    }

    Write-Host "GRBL->CTRL $Line"
    $command='CNC RX '+$Line
    $token=$null
    if($Mode -eq 'protected-app'){$token=Add-BridgeProtocolCommand -State $script:BridgeState -Command $command -Origin rx -NowMs $script:BridgeClock.ElapsedMilliseconds -TimeoutMs $ControllerCommandAckMs}
    try {Write-AppSerialCommand -Serial $Controller -Path $script:WireLog -Endpoint controller -Command $command -Mode $Mode}
    catch {if($Mode -eq 'protected-app'){Stop-BridgeProtocol $script:BridgeState ('RX write failed/uncertain: '+$_.Exception.Message)};throw}
    if($WaitReply){Wait-ProtectedBridgeToken -Controller $Controller -Token $token}
    if ($Line -eq '[MSG:Pgm End]' -and $BridgeProgramEndSettleMs -gt 0) {
        $Script:BridgeProgramEnded = $true
        Start-Sleep -Milliseconds $BridgeProgramEndSettleMs
        return
    }
    if ($ControllerRxGapMs -gt 0) {
        Start-Sleep -Milliseconds $ControllerRxGapMs
    }
}

function Forward-GrblAvailable {
    param(
        [System.IO.Ports.SerialPort]$Controller,
        [System.IO.Ports.SerialPort]$Grbl,
        [int]$WindowMs
    )

    if ($null -eq $Grbl -or $WindowMs -le 0) {
        return
    }

    $deadline = (Get-Date).AddMilliseconds($WindowMs)
    while ((Get-Date) -lt $deadline) {
        $grblLine = Read-AvailableLine -Serial $Grbl
        if ($null -eq $grblLine) {
            continue
        }
        Write-Host "GRBL $grblLine"
        if ($BridgeResponseDelayMs -gt 0) {
            Start-Sleep -Milliseconds $BridgeResponseDelayMs
        }
        Send-ControllerRx -Controller $Controller -Line $grblLine
    }
}

function Send-FakeResponse {
    param(
        [System.IO.Ports.SerialPort]$Controller,
        [string]$Line
    )

    if ($Line -eq '$I') {
        Send-ControllerRx -Controller $Controller -Line "[VER:1.1f.fake:]"
        Send-ControllerRx -Controller $Controller -Line "[OPT:VZ,15,128]"
        Send-ControllerRx -Controller $Controller -Line "ok"
        return
    }

    if ($Line -eq '$G') {
        Send-ControllerRx -Controller $Controller -Line "[GC:G0 G54 G17 G21 G90 G94 M5 M9 T0 F0 S0]"
        Send-ControllerRx -Controller $Controller -Line "ok"
        return
    }

    Send-ControllerRx -Controller $Controller -Line "ok"
}

function Handle-ControllerLine {
    param(
        [System.IO.Ports.SerialPort]$Controller,
        [System.IO.Ports.SerialPort]$Grbl,
        [string]$Line,
        [bool]$UseFakeGrbl
    )

    Write-Host "CTRL $Line"
    if($Mode -eq 'protected-app') {
        $event=Receive-BridgeProtocolLine -State $script:BridgeState -Line $Line -NowMs $script:BridgeClock.ElapsedMilliseconds
        if($event.Kind -eq 'reply') {
            Add-AppSerialRecord -Path $script:WireLog -Endpoint controller -Phase 'reply-owned' -Text ("token={0} origin={1} command={2} status={3}" -f $event.Token.Id,$event.Token.Origin,$event.Token.Command,$event.Token.Status) -Encoding 'protocol'
            if($event.Token.Kind -eq 'snapshot'){$script:FinalSnapshot=$event.Token.Snapshot}
        }
        if($event.Kind -ne 'output'){return}
    }

    if ($Line -match '^CNCOUT LINE\s+(\d+)\s+(.*)$') {
        $seq = $Matches[1]
        $gcode = $Matches[2]
        if($capacityPlan){Receive-BridgeCapacityOutput $script:CapacityOutputs $gcode}
        if($controlPlan){
            Receive-BridgeControlOutput $script:ControlPeer $gcode
            if($script:ControlPeer.Phase -eq 'job'){return}
        }
        Write-Host "BRIDGE line seq=$seq gcode=$gcode"
        if ($UseFakeGrbl) {
            if ($BridgeResponseDelayMs -gt 0) {
                Start-Sleep -Milliseconds $BridgeResponseDelayMs
            }
            Send-FakeResponse -Controller $Controller -Line $gcode
        } else {
            # GRBL expects CR-only command terminators. Do not use WriteLine().
            $Grbl.Write($gcode + "`r")
            Forward-GrblAvailable -Controller $Controller -Grbl $Grbl -WindowMs $BridgePostWriteDrainMs
        }
        return
    }

    if ($Line -match '^CNCOUT RT\s+(\d+)\s+([0-9A-Fa-f]{2})$') {
        $seq = $Matches[1]
        $value = [Convert]::ToByte($Matches[2], 16)
        if($controlPlan){
            Receive-BridgeControlRealtime $script:ControlPeer $Matches[2] $script:BridgeClock.ElapsedMilliseconds
            if($script:ControlPeer.Phase -eq 'job'){return}
        }
        Write-Host ("BRIDGE rt seq={0} byte=0x{1:X2}" -f $seq, $value)
        if ($UseFakeGrbl) {
            if ($BridgeResponseDelayMs -gt 0) {
                Start-Sleep -Milliseconds $BridgeResponseDelayMs
            }
            if ($value -eq 0x18) {
                Send-ControllerRx -Controller $Controller -Line "Grbl 1.1f ['$' for help]"
            } elseif ($value -eq 0x3F -and $FakeStatusReplies) {
                Send-ControllerRx -Controller $Controller -Line "<Idle|MPos:0.000,0.000,0.000|FS:0,0>"
            }
        } else {
            if ($Script:BridgeProgramEnded) {
                Write-Host ("BRIDGE drop post-end rt seq={0} byte=0x{1:X2}" -f $seq, $value)
                return
            }
            $Grbl.Write([byte[]]@($value), 0, 1)
            Forward-GrblAvailable -Controller $Controller -Grbl $Grbl -WindowMs $BridgePostWriteDrainMs
        }
        return
    }
}

function Pump-Bridge {
    param(
        [System.IO.Ports.SerialPort]$Controller,
        [System.IO.Ports.SerialPort]$Grbl,
        [bool]$UseFakeGrbl,
        [int]$WindowMs,
        [object[]]$ScheduledControllerCommands = @()
    )

    [object[]]$scheduledCommands = @($ScheduledControllerCommands)
    $start = Get-Date
    $deadline = (Get-Date).AddMilliseconds($WindowMs)
    while ((Get-Date) -lt $deadline) {
        if($Mode -eq 'protected-app'){Assert-BridgeProtocolTime $script:BridgeState $script:BridgeClock.ElapsedMilliseconds}
        $elapsedMs = [int]((Get-Date) - $start).TotalMilliseconds
        foreach ($scheduled in $scheduledCommands) {
            if ($null -eq $scheduled) {
                continue
            }
            if (-not $scheduled.Sent -and $elapsedMs -ge $scheduled.AtMs) {
                $null=Send-ControllerCommand -Controller $Controller -Command $scheduled.Command
                $scheduled.Sent = $true
            }
        }

        $controllerLine = Read-AvailableLine -Serial $Controller
        if ($null -ne $controllerLine) {
            Handle-ControllerLine -Controller $Controller -Grbl $Grbl -Line $controllerLine -UseFakeGrbl:$UseFakeGrbl
        }

        if (-not $UseFakeGrbl) {
            Forward-GrblAvailable -Controller $Controller -Grbl $Grbl -WindowMs 1
        }
    }
}

function Send-ControllerCommandChecked {
    param(
        [System.IO.Ports.SerialPort]$Controller,
        [System.IO.Ports.SerialPort]$Grbl,
        [string]$Command,
        [bool]$UseFakeGrbl
    )

    if($Mode -eq 'protected-app') {
        $token=Send-ControllerCommand -Controller $Controller -Command $Command
        Wait-ProtectedBridgeToken -Controller $Controller -Token $token
        return $true
    }
    for ($attempt = 1; $attempt -le [Math]::Max(1, $ControllerCommandRetries); $attempt++) {
        Send-ControllerCommand -Controller $Controller -Command $Command
        $status = $null
        $deadline = (Get-Date).AddMilliseconds($ControllerCommandAckMs)
        while ((Get-Date) -lt $deadline) {
            $controllerLine = Read-AvailableLine -Serial $Controller
            if ($null -ne $controllerLine) {
                Write-Host "CTRL $controllerLine"
                if ($controllerLine -eq 'OK') {
                    return $true
                }
                if ($controllerLine -match '^ERR\s+') {
                    $status = $controllerLine
                    break
                }
                Handle-ControllerLine -Controller $Controller -Grbl $Grbl -Line $controllerLine -UseFakeGrbl:$UseFakeGrbl
            }

            if (-not $UseFakeGrbl) {
                Forward-GrblAvailable -Controller $Controller -Grbl $Grbl -WindowMs 1
            }
        }

        if (Test-RetryableControllerStatus -Status $status -Command $Command) {
            Write-Host "HOST retry command attempt=$attempt command=$Command status=$status"
            Start-Sleep -Milliseconds $ControllerCommandGapMs
            continue
        }

        throw "controller rejected command '$Command' with '$status'"
    }

    throw "controller command '$Command' did not receive OK after $ControllerCommandRetries attempts"
}

function Send-ControllerCommandAndPump {
    param(
        [System.IO.Ports.SerialPort]$Controller,
        [System.IO.Ports.SerialPort]$Grbl,
        [string]$Command,
        [bool]$UseFakeGrbl
    )

    $null=Send-ControllerCommand -Controller $Controller -Command $Command
    if ($ControllerCommandAckMs -gt 0) {
        Pump-Bridge -Controller $Controller -Grbl $Grbl -UseFakeGrbl:$UseFakeGrbl -WindowMs $ControllerCommandAckMs
    }
}

function Wait-ProtectedBridgeToken {
    param([System.IO.Ports.SerialPort]$Controller,$Token)
    while($Token.Status -eq 'pending') {
        Assert-BridgeProtocolTime $script:BridgeState $script:BridgeClock.ElapsedMilliseconds
        $line=Read-AvailableLine -Serial $Controller
        if($null -ne $line){Handle-ControllerLine -Controller $Controller -Grbl $null -Line $line -UseFakeGrbl $true}
    }
    if($Token.Status -ne 'ok' -and $Token.Status -ne 'expected-rejection'){Stop-BridgeProtocol $script:BridgeState 'Command did not complete its own reply token'}
}

function Invoke-CapacityCommand($Controller,[string]$Command,[string]$ExpectedReply='OK') {
    $token=Send-ControllerCommand -Controller $Controller -Command $Command -ExpectedReply $ExpectedReply
    Wait-ProtectedBridgeToken -Controller $Controller -Token $token
    Assert-BridgeCapacity ($token.Reply -ceq $ExpectedReply) 'Wrong owned reply'
}
function Get-CapacitySnapshot($Controller) {
    $token=Send-ControllerCommand -Controller $Controller -Command 'CNC STAT'
    Wait-ProtectedBridgeToken -Controller $Controller -Token $token
    return $token.Snapshot
}
function Start-CapacityJob($Controller) {
    Invoke-CapacityCommand $Controller 'CNC LINK BRIDGE'
    Invoke-CapacityCommand $Controller 'CNC CLEAR'
    $empty=Get-CapacitySnapshot $Controller
    Assert-BridgeCapacity ($empty.lines -eq 0 -and $empty.loading -ceq '0' -and $empty.link -ceq 'bridge') 'Empty bridge baseline missing'
    Invoke-CapacityCommand $Controller 'CNC START NORESET' 'ERR no_job'
    Invoke-CapacityCommand $Controller 'CNC LOAD LINE X' 'ERR not_loading'
    Invoke-CapacityCommand $Controller 'CNC LOAD BEGIN'
    Invoke-CapacityCommand $Controller ('CNC LOAD LINE '+('Z'*121)) 'ERR line_too_long'
    $empty=Get-CapacitySnapshot $Controller
    Assert-BridgeCapacity ($empty.lines -eq 0 -and $empty.loading -ceq '1') 'Long-line rejection mutated load'
    foreach($payload in $capacityPlan.Lines){Invoke-CapacityCommand $Controller ('CNC LOAD LINE '+$payload)}
    $before=Get-CapacitySnapshot $Controller
    Assert-BridgeCapacitySnapshot $capacityPlan $before loading
    $script:CapacityResult.before_rejection=$before
    Invoke-CapacityCommand $Controller 'CNC LOAD LINE X' 'ERR job_full'
    $after=Get-CapacitySnapshot $Controller
    Assert-BridgeCapacitySnapshot $capacityPlan $after loading
    foreach($key in $before.Keys){Assert-BridgeCapacity ($before[$key] -ceq $after[$key]) "Rejection mutated snapshot field $key"}
    $script:CapacityResult.after_rejection=$after
    Invoke-CapacityCommand $Controller 'CNC LOAD END'
    Assert-BridgeCapacitySnapshot $capacityPlan (Get-CapacitySnapshot $Controller) ended
    $script:CapacityOutputs=New-BridgeCapacityOutput $capacityPlan.Lines
    $script:CapacityPhase='capacity'
    Invoke-CapacityCommand $Controller 'CNC START'
}
function Complete-CapacityJob($Controller,$Snapshot) {
    Assert-BridgeCapacitySnapshot $capacityPlan $Snapshot completed
    Assert-BridgeCapacity ($script:CapacityOutputs.Pending.Count -eq 0 -and $script:CapacityOutputs.Count -eq $capacityPlan.Lines.Count -and
        $script:CapacityOutputs.Bytes -eq $capacityPlan.Bytes) 'Capacity output conservation failed'
    $script:CapacityResult.capacity_snapshot=$Snapshot
    $script:CapacityResult.capacity_output=[ordered]@{lines=$script:CapacityOutputs.Count;bytes=$script:CapacityOutputs.Bytes}
    Invoke-CapacityCommand $Controller 'CNC CLEAR'
    Invoke-CapacityCommand $Controller 'CNC LOAD BEGIN'
    Invoke-CapacityCommand $Controller 'CNC LOAD LINE $I'
    Invoke-CapacityCommand $Controller 'CNC LOAD END'
    $script:CapacityOutputs=New-BridgeCapacityOutput @('$I')
    $script:CapacityPhase='recovery'
    Invoke-CapacityCommand $Controller 'CNC START'
    Pump-Bridge -Controller $Controller -Grbl $null -UseFakeGrbl $true -WindowMs 6000
    $last=Get-CapacitySnapshot $Controller
    $recovery=[pscustomobject]@{Lines=@('$I')}
    Assert-BridgeCapacitySnapshot $recovery $last completed
    Assert-BridgeCapacity ($script:CapacityOutputs.Pending.Count -eq 0 -and $script:CapacityOutputs.Count -eq 1 -and $script:CapacityOutputs.Bytes -eq 2) 'New-job recovery output incomplete'
    while($script:BridgeState.Pending.Count -gt 0){
        Assert-BridgeProtocolTime $script:BridgeState $script:BridgeClock.ElapsedMilliseconds
        $line=Read-AvailableLine $Controller
        if($null -ne $line){Handle-ControllerLine -Controller $Controller -Grbl $null -Line $line -UseFakeGrbl $true}
    }
    $script:CapacityResult.recovery_snapshot=$last
    $script:CapacityResult.recovery_output=[ordered]@{lines=1;bytes=2}
    $script:CapacityResult.expected_rejections=$script:BridgeState.ExpectedRejections
    Assert-BridgeCapacity ($script:BridgeState.ExpectedRejections -eq 4) 'Expected rejection count differs'
    $script:CapacityResult.accepted=$true
}

function Wait-ControlObservation($Controller,[scriptblock]$Ready,[long]$Deadline) {
    while(!(& $Ready)){
        Assert-BridgeCapacity ($script:BridgeClock.ElapsedMilliseconds -lt $Deadline) 'Control observation deadline reached'
        Assert-BridgeProtocolTime $script:BridgeState $script:BridgeClock.ElapsedMilliseconds
        $line=Read-AvailableLine $Controller
        if($null -ne $line){Handle-ControllerLine -Controller $Controller -Grbl $null -Line $line -UseFakeGrbl $true}
    }
    Assert-BridgeCapacity ($script:BridgeClock.ElapsedMilliseconds -lt $Deadline) 'Control observation arrived late'
}
function Get-ControlSnapshot($Controller,[string]$Name,[string]$Phase) {
    $s=Get-CapacitySnapshot $Controller
    Assert-BridgeControlSnapshot $script:ControlPeer $s $Phase
    $script:ControlPeer.Snapshots[$Name]=$s
}
function Send-ControlTerminalResponse($Controller,[string]$Response) {
    Assert-BridgeCapacity ($script:ControlPeer.Held.Count -eq 1) 'Expected one held peer line'
    [void]$script:ControlPeer.Held.Dequeue()
    Send-ControllerRx -Controller $Controller -Line $Response -WaitReply
    if($Response -ceq 'ok'){$script:ControlPeer.OkResponses++}else{$script:ControlPeer.ErrorResponses++}
}
function Invoke-ControlQuiet($Controller,[string]$Name,[string]$Phase) {
    $before=$script:ControlPeer.Outputs
    $start=$script:BridgeClock.ElapsedMilliseconds
    Pump-Bridge -Controller $Controller -Grbl $null -UseFakeGrbl $true -WindowMs 500
    Assert-BridgeCapacity ($script:BridgeClock.ElapsedMilliseconds-$start -ge 500 -and $script:ControlPeer.Outputs -eq $before) 'Unexpected quiet-window progress'
    Get-ControlSnapshot $Controller $Name $Phase
}
function Invoke-ControlScenario($Controller) {
    Invoke-CapacityCommand $Controller 'CNC LINK BRIDGE'
    Invoke-CapacityCommand $Controller 'CNC CLEAR'
    $empty=Get-CapacitySnapshot $Controller
    Assert-BridgeCapacity ($empty.lines -eq 0 -and $empty.link -ceq 'bridge') 'Control bridge baseline missing'
    Invoke-CapacityCommand $Controller 'CNC LOAD BEGIN'
    foreach($payload in $controlPlan.Lines){Invoke-CapacityCommand $Controller ('CNC LOAD LINE '+$payload)}
    Invoke-CapacityCommand $Controller 'CNC LOAD END'
    Invoke-CapacityCommand $Controller 'CNC START NORESET'
    Wait-ControlObservation $Controller {$script:ControlPeer.Outputs -eq 1} ($script:BridgeClock.ElapsedMilliseconds+10000)
    Get-ControlSnapshot $Controller first first
    if($ControlCase -eq 'hold-abort'){
        Invoke-CapacityCommand $Controller 'CNC PAUSE'
        Send-ControlTerminalResponse $Controller 'ok'
        Get-ControlSnapshot $Controller held-first held
        Invoke-ControlQuiet $Controller held-second held
        $script:ControlPeer.MaxOutputs=2
        Invoke-CapacityCommand $Controller 'CNC RESUME'
        Wait-ControlObservation $Controller {$script:ControlPeer.Outputs -eq 2} ($script:BridgeClock.ElapsedMilliseconds+10000)
        $script:ControlPeer.MaxOutputs=3
        Send-ControlTerminalResponse $Controller 'ok'
        Wait-ControlObservation $Controller {$script:ControlPeer.Outputs -eq 3} ($script:BridgeClock.ElapsedMilliseconds+10000)
        Get-ControlSnapshot $Controller before-abort third
    }else{
        Send-ControlTerminalResponse $Controller 'error:7'
        Get-ControlSnapshot $Controller fault-first faulted
        Invoke-ControlQuiet $Controller fault-second faulted
    }
    $script:ControlPeer.AbortIssued=$script:BridgeClock.ElapsedMilliseconds
    Invoke-CapacityCommand $Controller 'CNC ABORT'
    Send-ControllerRx -Controller $Controller -Line '<Hold:0|MPos:0,0,0>' -WaitReply
    Send-ControllerRx -Controller $Controller -Line '<Hold:0|MPos:0,0,0>' -WaitReply
    Wait-ControlObservation $Controller {$null -ne $script:ControlPeer.ResetAt} ($script:ControlPeer.AbortIssued+1000)
    Get-ControlSnapshot $Controller aborting aborting
    Send-ControllerRx -Controller $Controller -Line "Grbl 1.1f ['$' for help]" -WaitReply
    Get-ControlSnapshot $Controller idle-first idle
    $script:ControlPeer.Cancelled=$script:ControlPeer.Held.Count
    $script:ControlPeer.Held.Clear()
    Invoke-ControlQuiet $Controller idle-second idle
    Assert-BridgeCapacity ($script:ControlPeer.Outputs -eq $(if($ControlCase -eq 'hold-abort'){3}else{1}) -and
        $script:ControlPeer.OkResponses -eq $(if($ControlCase -eq 'hold-abort'){2}else{0}) -and
        $script:ControlPeer.ErrorResponses -eq $(if($ControlCase -eq 'hold-abort'){0}else{1}) -and
        $script:ControlPeer.Cancelled -eq $(if($ControlCase -eq 'hold-abort'){1}else{0})) 'Control response/cancellation conservation failed'
    $script:ControlPeer.Phase='recovery'
    Invoke-CapacityCommand $Controller 'CNC CLEAR'
    Invoke-CapacityCommand $Controller 'CNC LOAD BEGIN'
    Invoke-CapacityCommand $Controller 'CNC LOAD LINE $I'
    Invoke-CapacityCommand $Controller 'CNC LOAD END'
    Invoke-CapacityCommand $Controller 'CNC START'
    Pump-Bridge -Controller $Controller -Grbl $null -UseFakeGrbl $true -WindowMs 6000
    Get-ControlSnapshot $Controller recovery recovery
    Assert-BridgeCapacity ($script:ControlPeer.RecoveryOutputs -eq 1 -and $script:ControlPeer.RecoveryResets -eq 1 -and
        $script:BridgeState.Pending.Count -eq 0 -and $script:BridgeState.ExpectedRejections -eq 0) 'Control recovery replies not drained'
    $script:ControlPeer.Accepted=$true;$script:JobCompleted=$true
}

function Invoke-GrblCommand {
    param(
        [System.IO.Ports.SerialPort]$Grbl,
        [string]$Command,
        [int]$WindowMs = 2000
    )

    Write-Host "HOST->GRBL $Command"
    if ($Command -eq '?') {
        $Grbl.Write('?')
    } else {
        $Grbl.Write($Command + "`r")
    }

    $lines = New-Object System.Collections.Generic.List[string]
    $deadline = (Get-Date).AddMilliseconds($WindowMs)
    while ((Get-Date) -lt $deadline) {
        $line = Read-AvailableLine -Serial $Grbl
        if ($null -ne $line) {
            Write-Host "GRBL $line"
            $lines.Add($line)
            $deadline = (Get-Date).AddMilliseconds(300)
        }
    }
    return @($lines)
}

function Invoke-ReadOnlyProbe {
    param(
        [string]$Port,
        [int]$Baud
    )

    $grbl = $null
    try {
        $grbl = Open-Serial -Port $Port -Baud $Baud
        Write-Host "opened GRBL $Port baud=$Baud"
        foreach ($cmd in @('?', '$I', '$G')) {
            Write-Host "HOST->GRBL $cmd"
            if ($cmd -eq '?') {
                $grbl.Write('?')
            } else {
                $grbl.Write($cmd + "`r")
            }

            $deadline = (Get-Date).AddMilliseconds(1500)
            while ((Get-Date) -lt $deadline) {
                $line = Read-AvailableLine -Serial $grbl
                if ($null -ne $line) {
                    Write-Host "GRBL $line"
                    $deadline = (Get-Date).AddMilliseconds(500)
                }
            }
        }
    } finally {
        if ($null -ne $grbl) {
            if ($grbl.IsOpen) {
                $grbl.Close()
            }
            $grbl.Dispose()
        }
    }
}



function Normalize-AutoJobLine {
    param([string]$Line)

    if ($null -eq $Line) {
        return ""
    }

    $text = ($Line -split ';', 2)[0]
    while ($text -match '\([^()]*\)') {
        $text = [regex]::Replace($text, '\([^()]*\)', '')
    }
    return $text.Trim()
}

function Resolve-AutoJobLines {
    param(
        [string[]]$Lines,
        [string]$File
    )

    $resolved = New-Object System.Collections.Generic.List[string]
    if (-not [string]::IsNullOrWhiteSpace($File)) {
        if (-not (Test-Path $File)) {
            throw "Auto job file not found: $File"
        }
        foreach ($line in (Get-Content -Path $File -Encoding UTF8)) {
            $normalized = Normalize-AutoJobLine -Line $line
            if (-not [string]::IsNullOrWhiteSpace($normalized)) {
                $resolved.Add($normalized)
            }
        }
    }

    foreach ($line in $Lines) {
        $normalized = Normalize-AutoJobLine -Line $line
        if (-not [string]::IsNullOrWhiteSpace($normalized)) {
            $resolved.Add($normalized)
        }
    }

    if ($resolved.Count -eq 0) {
        $resolved.Add('$I')
    }

    return @($resolved)
}

function Expand-AutoJobLines {
    param([string[]]$Lines)

    $expanded = New-Object System.Collections.Generic.List[string]
    foreach ($line in $Lines) {
        if ($null -eq $line) {
            continue
        }
        foreach ($part in ($line -split '\s*,\s*')) {
            if (-not [string]::IsNullOrWhiteSpace($part)) {
                $expanded.Add($part.Trim())
            }
        }
    }
    return @($expanded)
}

function Assert-AutoJobSafety {
    param([string[]]$Lines)

    foreach ($line in $Lines) {
        $cmd = $line.Trim().ToUpperInvariant()
        if ([string]::IsNullOrWhiteSpace($cmd)) {
            continue
        }

        if (($cmd -eq '$X' -or $cmd -eq '$H') -and -not $AllowUnlock) {
            throw "Auto job contains unlock/homing command '$cmd'. Add -AllowUnlock after confirming machine safety."
        }

        if ($cmd -match '^(G0|G00|G1|G01|G2|G02|G3|G03)(\s|$)' -and -not $AllowMotion) {
            throw "Auto job contains motion command '$cmd'. Add -AllowMotion after confirming machine safety."
        }

        if ($cmd -match '^(M3|M03|M4|M04|M5|M05)(\s|$)' -and -not $AllowMotion) {
            throw "Auto job contains spindle command '$cmd'. Add -AllowMotion after confirming machine safety."
        }
    }
}

function Resolve-TimedControllerCommands {
    param([string[]]$Specs)

    $resolved = New-Object System.Collections.Generic.List[object]
    foreach ($spec in $Specs) {
        if ([string]::IsNullOrWhiteSpace($spec)) {
            continue
        }

        foreach ($part in ($spec -split '\s*,\s*')) {
            if ([string]::IsNullOrWhiteSpace($part)) {
                continue
            }
            if ($part -notmatch '^\s*(\d+)\s*:\s*(.+?)\s*$') {
                throw "Timed controller command must use '<ms>:<command>', got '$part'"
            }

            $atMs = [int]$Matches[1]
            $command = $Matches[2].Trim()
            $upper = $command.ToUpperInvariant()

            if ($upper -notmatch '^CNC\s+(PAUSE|RESUME|ABORT|STAT)$') {
                throw "Timed controller command only supports CNC PAUSE, CNC RESUME, CNC ABORT, or CNC STAT. Got '$command'"
            }

            if ($upper -match '^CNC\s+(PAUSE|RESUME|ABORT)$' -and -not $AllowRealtimeControl) {
                throw "Timed realtime command '$command' requires -AllowRealtimeControl"
            }

            if ($upper -eq 'CNC ABORT' -and -not $AllowAbort) {
                throw "Timed abort command requires -AllowAbort"
            }

            $resolved.Add([pscustomobject]@{
                AtMs = $atMs
                Command = $command
                Sent = $false
            })
        }
    }

    return @($resolved | Sort-Object AtMs)
}

if ($ReadOnlyProbe) {
    if ([string]::IsNullOrWhiteSpace($GrblPort)) {
        throw "-GrblPort is required with -ReadOnlyProbe"
    }
    Invoke-ReadOnlyProbe -Port $GrblPort -Baud $GrblBaud
    exit 0
}

if ([string]::IsNullOrWhiteSpace($ControllerPort)) {
    throw "-ControllerPort is required (legacy -F103Port is still accepted)"
}

if (-not $FakeGrbl -and [string]::IsNullOrWhiteSpace($GrblPort)) {
    throw "-GrblPort is required unless -FakeGrbl is used"
}

if ($AutoSafeJob -and -not $FakeGrbl -and -not $AllowReset -and -not $NoResetOnStart) {
    throw "-AutoSafeJob with real GRBL sends a soft reset. Add -AllowReset after confirming this is safe."
}

$RawAutoJobLines = Resolve-AutoJobLines -Lines $AutoJobLines -File $AutoJobFile
$ExpandedAutoJobLines = Expand-AutoJobLines -Lines $RawAutoJobLines
$ScheduledControllerCommands = Resolve-TimedControllerCommands -Specs $TimedControllerCommands

if ($EnableCheckMode -and $FakeGrbl) {
    throw "-EnableCheckMode requires a real GRBL port."
}

if ($EnableCheckMode -and -not $NoResetOnStart) {
    throw "-EnableCheckMode must be used with -NoResetOnStart; otherwise sender soft reset would leave check mode."
}

if ($EnableCheckMode -and $BridgeSuppressProgramEndRx) {
    Write-Host "check mode enabled: forwarding [MSG:Pgm End] to controller for deterministic completion"
    $BridgeSuppressProgramEndRx = $false
}

if ($AutoSafeJob) {
    Assert-AutoJobSafety -Lines $ExpandedAutoJobLines
}
if($Mode -eq 'protected-app') {
    foreach($line in $ExpandedAutoJobLines){
        $command='CNC LOAD LINE '+$line
        if($command.Length -gt 192 -or $command -cmatch '[^\x20-\x7e]'){throw 'APP_IMAGE_PREFLIGHT: Invalid protected job command framing/length'}
    }
}
if(!$OutputRoot){$OutputRoot=Join-Path $RepoRoot 'runs/bridge'}
$bridgeOutput=Join-Path $OutputRoot ((Get-Date -Format 'yyyyMMdd-HHmmss')+'-'+[guid]::NewGuid().ToString('N').Substring(0,6))
[void][IO.Directory]::CreateDirectory($bridgeOutput)
if($null -ne $imageSelection){
    Save-AppTestImage -Selection $imageSelection -OutputDir $bridgeOutput -EntryScript $MyInvocation.MyCommand.Path -AdditionalSources @(
        (Join-Path $RepoRoot 'scripts/lib/app_serial.ps1'),(Join-Path $RepoRoot 'scripts/lib/bridge_protocol.ps1'),
        (Join-Path $RepoRoot 'scripts/lib/bridge_capacity.ps1'),(Join-Path $RepoRoot 'scripts/lib/bridge_control.ps1'))
}
if($capacityPlan){
    Copy-Item -LiteralPath $capacityPlan.Path -Destination (Join-Path $bridgeOutput 'capacity_fixture.json')
    Assert-BridgeCapacity ((Get-FileHash -LiteralPath (Join-Path $bridgeOutput 'capacity_fixture.json')).Hash -eq $capacityPlan.Sha256) 'Fixture snapshot drift'
}
if($controlPlan){
    Copy-Item -LiteralPath $controlPlan.Path -Destination (Join-Path $bridgeOutput 'control_fixture.json')
    Assert-BridgeCapacity ((Get-FileHash -LiteralPath (Join-Path $bridgeOutput 'control_fixture.json')).Hash -eq $controlPlan.Sha256) 'Control fixture drift'
}
$script:WireLog=Join-Path $bridgeOutput 'serial.jsonl'
Open-AppSerialLog $script:WireLog
$script:BridgeClock=[Diagnostics.Stopwatch]::StartNew()
if($Mode -eq 'protected-app'){$script:BridgeState=New-BridgeProtocol}
[ordered]@{mode=$Mode;board=$Board;controller_port=$ControllerPort;fake_grbl=[bool]$FakeGrbl;build_meta=$BuildMeta;
    local_candidate_provenance=$(if($imageSelection){$imageSelection.Provenance}else{$null});
    runtime_image_attested=$false;isolation_verified=$false;resource_budget_verified=$false;timing_verified=$false;status='incomplete'} |
    ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $bridgeOutput 'bridge_meta.json') -Encoding UTF8

$controller = $null
$grbl = $null
try {
    $controller = Open-Serial -Port $ControllerPort -Baud $ControllerBaud
    Write-Host "opened controller $ControllerPort baud=$ControllerBaud"

    if (-not $FakeGrbl) {
        $grbl = Open-Serial -Port $GrblPort -Baud $GrblBaud
        Write-Host "opened GRBL $GrblPort baud=$GrblBaud"
    } else {
        Write-Host "using fake GRBL"
    }

    if ($ResetController) {
        Write-Host "resetting controller via probe-rs..."
        $resetArgs = @('reset')
        if (-not [string]::IsNullOrWhiteSpace($Probe)) {
            $resetArgs += @('--probe', $Probe)
        }
        $resetArgs += @('--chip', $Chip, '--protocol', 'swd', '--speed', $Speed)
        & probe-rs @resetArgs
        if ($LASTEXITCODE -ne 0) {
            throw "probe-rs reset failed"
        }
        Start-Sleep -Milliseconds 150
    }

    if($Mode -eq 'protected-app') {
        Initialize-ProtectedBridgeEpoch $controller
    } elseif ($StartupDrainMs -gt 0) {
        Pump-Bridge -Controller $controller -Grbl $grbl -UseFakeGrbl:$FakeGrbl -WindowMs $StartupDrainMs
    }

    if ($EnableCheckMode) {
        $checkLines = Invoke-GrblCommand -Grbl $grbl -Command '$C' -WindowMs 2500
        $enabled = $false
        foreach ($line in $checkLines) {
            if ($line -match 'Enabled' -or $line -match '^<Check') {
                $enabled = $true
            }
        }
        $statusLines = Invoke-GrblCommand -Grbl $grbl -Command '?' -WindowMs 1500
        foreach ($line in $statusLines) {
            if ($line -match '^<Check') {
                $enabled = $true
            }
        }
        if (-not $enabled) {
            throw "GRBL check mode was not confirmed; refusing to send auto job."
        }
    }

    if($controlPlan){Invoke-ControlScenario $controller}else{
    if ($AutoSafeJob) {
        Send-ControllerCommandChecked -Controller $controller -Grbl $grbl -Command "CNC LINK BRIDGE" -UseFakeGrbl:$FakeGrbl | Out-Null
        Send-ControllerCommandChecked -Controller $controller -Grbl $grbl -Command "CNC CLEAR" -UseFakeGrbl:$FakeGrbl | Out-Null
        Send-ControllerCommandChecked -Controller $controller -Grbl $grbl -Command "CNC LOAD BEGIN" -UseFakeGrbl:$FakeGrbl | Out-Null
        foreach ($jobLine in $ExpandedAutoJobLines) {
            if (-not [string]::IsNullOrWhiteSpace($jobLine)) {
                Send-ControllerCommandChecked -Controller $controller -Grbl $grbl -Command ("CNC LOAD LINE " + $jobLine) -UseFakeGrbl:$FakeGrbl | Out-Null
            }
        }
        Send-ControllerCommandChecked -Controller $controller -Grbl $grbl -Command "CNC LOAD END" -UseFakeGrbl:$FakeGrbl | Out-Null
        if ($NoResetOnStart) {
            Send-ControllerCommandChecked -Controller $controller -Grbl $grbl -Command "CNC START NORESET" -UseFakeGrbl:$FakeGrbl | Out-Null
        } else {
            Send-ControllerCommandChecked -Controller $controller -Grbl $grbl -Command "CNC START" -UseFakeGrbl:$FakeGrbl | Out-Null
        }
    }
    if($capacityPlan){Start-CapacityJob $controller}

    Pump-Bridge -Controller $controller -Grbl $grbl -UseFakeGrbl:$FakeGrbl -WindowMs $RunMs -ScheduledControllerCommands $ScheduledControllerCommands

    if ($DisableCheckModeAfter -and -not $FakeGrbl) {
        $disableLines = Invoke-GrblCommand -Grbl $grbl -Command '$C' -WindowMs 2500
        foreach ($line in $disableLines) {
            if ($line -match 'Disabled') {
                break
            }
        }
        if ($EnableCheckMode) {
            $statusLines = Invoke-GrblCommand -Grbl $grbl -Command '?' -WindowMs 1500
            foreach ($line in $statusLines) {
                if ($line -match '^<') {
                    Send-ControllerRx -Controller $controller -Line $line
                    break
                }
            }
        }
    }

    if ($FinalStatMs -gt 0 -and $Script:BridgeProgramEnded -and -not $FakeGrbl) {
        $statusLines = Invoke-GrblCommand -Grbl $grbl -Command '?' -WindowMs 1500
        foreach ($line in $statusLines) {
            if ($line -match '^<') {
                Send-ControllerRx -Controller $controller -Line $line
                break
            }
        }
    }

    if ($FinalStatMs -gt 0) {
        if($Mode -eq 'protected-app') {
            $token=Send-ControllerCommand -Controller $controller -Command 'CNC STAT'
            Wait-ProtectedBridgeToken -Controller $controller -Token $token
            $drainDeadline=$script:BridgeClock.ElapsedMilliseconds+$FinalStatMs
            while($script:BridgeState.Pending.Count -gt 0) {
                if($script:BridgeClock.ElapsedMilliseconds -ge $drainDeadline){Stop-BridgeProtocol $script:BridgeState 'Final host replies did not drain'}
                Assert-BridgeProtocolTime $script:BridgeState $script:BridgeClock.ElapsedMilliseconds
                $line=Read-AvailableLine $controller
                if($null -ne $line){Handle-ControllerLine -Controller $controller -Grbl $null -Line $line -UseFakeGrbl $true}
            }
            $s=$token.Snapshot
            $script:JobCompleted=($s.state -ceq 'completed' -and $s.machine -ceq 'idle' -and $s.loading -ceq '0' -and
                $s.lines -gt 0 -and $s.sent -eq $s.lines -and $s.acked -eq $s.lines -and $s.inflight -eq 0 -and
                $s.inflight_lines -eq 0 -and $s.errors -eq 0 -and $s.last_error -eq 0)
            if($AutoSafeJob -and !$script:JobCompleted){Stop-BridgeProtocol $script:BridgeState 'Auto job was not observed completed without errors'}
            if($capacityPlan){Complete-CapacityJob $controller $s}
        } else {
            $null=Send-ControllerCommand -Controller $controller -Command "CNC STAT"
            Pump-Bridge -Controller $controller -Grbl $grbl -UseFakeGrbl:$FakeGrbl -WindowMs $FinalStatMs
        }
    }
    }
    $bridgeResult='completed'
} finally {
    if ($null -ne $controller) {
        if ($controller.IsOpen) {
            $controller.Close()
        }
        $controller.Dispose()
    }
    if ($null -ne $grbl) {
        if ($grbl.IsOpen) {
            $grbl.Close()
        }
        $grbl.Dispose()
    }
}

} finally {
    try {
    if($bridgeOutput) {
        if($script:ControlPeer){
            $p=$script:ControlPeer
            [ordered]@{accepted=$p.Accepted;case=$p.Case;phase=$p.Phase;fixture_sha256=$controlPlan.Sha256;outputs=$p.Outputs;
                ok_responses=$p.OkResponses;error_responses=$p.ErrorResponses;cancelled=$p.Cancelled;controls=@($p.Controls);
                abort_issued_ms=$p.AbortIssued;reset_at_ms=$p.ResetAt;recovery_outputs=$p.RecoveryOutputs;recovery_resets=$p.RecoveryResets;
                snapshots=$p.Snapshots;full_normal_APP_accepted=$false;isolation_verified=$false;resource_budget_verified=$false;timing_verified=$false}|
                ConvertTo-Json -Depth 9|Set-Content -LiteralPath (Join-Path $bridgeOutput 'control_summary.json') -Encoding UTF8
        }
        if($script:CapacityResult){$script:CapacityResult|ConvertTo-Json -Depth 8|Set-Content -LiteralPath (Join-Path $bridgeOutput 'capacity_summary.json') -Encoding UTF8}
        [ordered]@{status=$bridgeResult;mode=$Mode;job_completed=$script:JobCompleted;final_snapshot=$script:FinalSnapshot;
            registered_commands=$(if($script:BridgeState){$script:BridgeState.Sent}else{$null});
            completed_replies=$(if($script:BridgeState){$script:BridgeState.Completed}else{$null});
            expected_business_rejections=$(if($script:BridgeState){$script:BridgeState.ExpectedRejections}else{$null});
            pending_replies=$(if($script:BridgeState){$script:BridgeState.Pending.Count}else{$null});
            protocol_poisoned=$(if($script:BridgeState){$script:BridgeState.Poisoned}else{$null});
            protocol_error=$(if($script:BridgeState){$script:BridgeState.Reason}else{$null});
            runtime_image_attested=$false;isolation_verified=$false;resource_budget_verified=$false;timing_verified=$false} |
            ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $bridgeOutput 'summary.json') -Encoding UTF8
    }
    }finally{
        try{Close-AppSerialLog $script:WireLog}finally{
            try{Close-AppTestImage $imageSelection}finally{if($capacityPlan){$capacityPlan.Lease.Dispose()};if($controlPlan){$controlPlan.Lease.Dispose()}}
        }
    }
}




