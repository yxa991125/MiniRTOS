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
    [int]$ControllerCommandRetries = 3,
    [int]$F103CommandRetries = 0,
    [int]$ControllerRxGapMs = 100,
    [int]$F103RxGapMs = 0,
    [int]$BridgeResponseDelayMs = 150,
    [int]$BridgePostWriteDrainMs = 80,
    [int]$BridgeProgramEndSettleMs = 800,
    [bool]$BridgeSuppressProgramEndRx = $true,
    [int]$StartupDrainMs = 1500,
    [int]$FinalStatMs = 0,
    [string[]]$TimedControllerCommands = @(),
    [string[]]$TimedF103Commands = @(),
    [switch]$AllowRealtimeControl,
    [switch]$AllowAbort
)
Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot '..\..')
$BoardProfile = $null
if (-not [string]::IsNullOrWhiteSpace($Board)) {
    $profilesPath = Join-Path $RepoRoot 'scripts\config\board_profiles.json'
    if (-not (Test-Path $profilesPath)) {
        throw "board profile file not found: $profilesPath"
    }
    $profiles = Get-Content -Path $profilesPath -Raw | ConvertFrom-Json
    foreach ($candidate in $profiles.boards) {
        if ($candidate.name -eq $Board -or @($candidate.aliases) -contains $Board) {
            $BoardProfile = $candidate
            break
        }
    }
    if ($null -eq $BoardProfile) {
        throw "unknown board profile: $Board"
    }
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

$Script:BridgeProgramEnded = $false

function Open-Serial {
    param(
        [string]$Port,
        [int]$Baud
    )

    $serial = New-Object System.IO.Ports.SerialPort($Port, $Baud, 'None', 8, 'One')
    $serial.NewLine = "`n"
    $serial.ReadTimeout = 30
    $serial.WriteTimeout = 1000
    $serial.Open()
    $serial.DiscardInBuffer()
    $serial.DiscardOutBuffer()
    return $serial
}

function Normalize-Line {
    param([string]$Line)
    if ($null -eq $Line) {
        return ""
    }
    return (($Line -replace "`r|`n", "").Trim())
}

function Read-AvailableLine {
    param([System.IO.Ports.SerialPort]$Serial)
    try {
        $line = Normalize-Line -Line $Serial.ReadLine()
        if ([string]::IsNullOrWhiteSpace($line)) {
            return $null
        }
        return $line
    } catch [System.TimeoutException] {
        return $null
    }
}

function Send-ControllerCommand {
    param(
        [System.IO.Ports.SerialPort]$Controller,
        [string]$Command
    )
    Write-Host "HOST->CTRL $Command"
    if ($Command -match '^CNC\s+(CLEAR|START)') {
        $Script:BridgeProgramEnded = $false
    }
    $Controller.Write($Command + "`r`n")
    if ($ControllerCommandGapMs -gt 0) {
        Start-Sleep -Milliseconds $ControllerCommandGapMs
    }
}

function Test-RetryableControllerStatus {
    param(
        [string]$Status,
        [string]$Command
    )

    if ([string]::IsNullOrWhiteSpace($Status)) {
        return $true
    }

    if ($Status -eq 'ERR line_drop') {
        return $true
    }

    # During long auto-job uploads the App UART can occasionally report a
    # damaged command header as ERR unknown/ERR cnc. The host-side command is
    # known and idempotent while still in LOAD phase, so retrying is safer than
    # aborting a check-mode validation on a single corrupted serial frame.
    if ($Command -match '^CNC\s+LOAD\s+' -and ($Status -eq 'ERR unknown' -or $Status -eq 'ERR cnc')) {
        return $true
    }

    return $false
}

function Send-ControllerRx {
    param(
        [System.IO.Ports.SerialPort]$Controller,
        [string]$Line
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
    $Controller.Write("CNC RX " + $Line + "`r`n")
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

    if ($Line -match '^CNCOUT LINE\s+(\d+)\s+(.*)$') {
        $seq = $Matches[1]
        $gcode = $Matches[2]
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
        $elapsedMs = [int]((Get-Date) - $start).TotalMilliseconds
        foreach ($scheduled in $scheduledCommands) {
            if ($null -eq $scheduled) {
                continue
            }
            if (-not $scheduled.Sent -and $elapsedMs -ge $scheduled.AtMs) {
                Send-ControllerCommand -Controller $Controller -Command $scheduled.Command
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

    Send-ControllerCommand -Controller $Controller -Command $Command
    if ($ControllerCommandAckMs -gt 0) {
        Pump-Bridge -Controller $Controller -Grbl $Grbl -UseFakeGrbl:$UseFakeGrbl -WindowMs $ControllerCommandAckMs
    }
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

    if ($StartupDrainMs -gt 0) {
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
        Send-ControllerCommand -Controller $controller -Command "CNC STAT"
        Pump-Bridge -Controller $controller -Grbl $grbl -UseFakeGrbl:$FakeGrbl -WindowMs $FinalStatMs
    }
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




